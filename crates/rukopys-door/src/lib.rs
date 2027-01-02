//! Gives agents the commands of an app as tools. None is listed here: they come from the desk
//! itself, so a new module needs no change.
//!
//! When the window is open, its document is the one agents work on. Otherwise, or with `--alone`,
//! the door has a desk of its own and the document is kept with `file_save`.
use rmcp::{
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ListToolsResult,
        PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
    },
    service::RequestContext,
    transport::stdio,
    ErrorData, RoleServer, ServerHandler, ServiceExt,
};
use rukopys_kernel::{ask, App, Call, Host};
use serde_json::{json, Map, Value};
use std::{
    io::BufReader,
    os::unix::net::UnixStream,
    sync::{Arc, Mutex, PoisonError},
};

/// An app as its door needs it.
pub struct Door {
    pub app: App,
    pub version: &'static str,
    /// Tells an agent how to begin.
    pub guide: &'static str,
    /// Makes a desk when no window is open.
    pub own: fn() -> Result<Host, String>,
}
enum Desk {
    Own(Host),
    /// The window's. None after it closed, until it opens again.
    Window(App, Mutex<Option<BufReader<UnixStream>>>),
}
impl Desk {
    fn answer(&self, call: &Call) -> Result<Value, String> {
        match self {
            Self::Own(host) => {
                let call = serde_json::to_string(call).map_err(|e| e.to_string())?;
                Ok(host.answer(&call))
            }
            Self::Window(app, stream) => {
                let mut stream = stream.lock().unwrap_or_else(PoisonError::into_inner);
                if stream.is_none() {
                    *stream = window(app);
                }
                let open = stream.as_mut().ok_or("the window is closed")?;
                let answer = ask(open, call);
                if answer.is_err() {
                    *stream = None;
                }
                answer
            }
        }
    }
}
fn window(app: &App) -> Option<BufReader<UnixStream>> {
    UnixStream::connect(app.socket()).ok().map(BufReader::new)
}
#[derive(Clone)]
struct Server {
    guide: &'static str,
    desk: Arc<Desk>,
    tools: Vec<Tool>,
}
/// Every tool that changes the document may say which revision it has seen.
const SEEN: &str = "if_revision";

fn tool(command: &Value) -> Option<Tool> {
    let text = |key: &str| command[key].as_str().map(str::to_owned);
    let effect = text("effect")?;
    let mut input: Map<String, Value> = command["input"].as_object()?.clone();
    if effect == "change" {
        let properties = input.entry("properties").or_insert(json!({}));
        properties.as_object_mut()?.insert(
            SEEN.into(),
            json!({"type": "integer", "minimum": 0, "description": "Refuse if the document has changed since this revision, which every answer gives"}),
        );
    }
    let hints = ToolAnnotations::new()
        .read_only(effect == "read")
        // A change can be undone, and files are not written over unasked.
        .destructive(false)
        .open_world(false);
    Some(Tool::new(text("name")?, text("about")?, Arc::new(input)).with_annotations(hints))
}
impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        let whose = match *self.desk {
            Desk::Window(..) => "You share the document with the person who has the window open: they see each change at once, and may change it too. desk_journal tells who did what.",
            Desk::Own(_) => "No window is open, so this document is yours alone: keep it with file_save.",
        };
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_instructions(format!("{} {whose}", self.guide))
    }
    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(self.tools.clone()))
    }
    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let mut args = request.arguments.unwrap_or_default();
        let call = Call {
            command: request.name.into(),
            if_revision: args.remove(SEEN).and_then(|v| v.as_u64()),
            args: Value::Object(args),
            by: "agent".into(),
            group: None,
        };
        let desk = self.desk.clone();
        let answer = tokio::task::spawn_blocking(move || desk.answer(&call));
        let answer = answer
            .await
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        Ok(result(answer).into())
    }
}
fn result(answer: Result<Value, String>) -> CallToolResult {
    let wrong = |e: &str| CallToolResult::error(vec![ContentBlock::text(e)]);
    let answer = match answer {
        Ok(answer) => answer,
        Err(error) => return wrong(&error),
    };
    if let Some(error) = answer["error"].as_str() {
        return wrong(error);
    }
    let text = json!({"result": answer["ok"], "revision": answer["revision"]});
    let mut content = vec![ContentBlock::text(text.to_string())];
    for picture in answer["pictures"].as_array().into_iter().flatten() {
        if let (Some(data), Some(mime)) = (picture["data"].as_str(), picture["mime"].as_str()) {
            content.push(ContentBlock::image(data, mime));
        }
    }
    CallToolResult::success(content)
}
/// Serves agents on the standard input and output until they leave.
pub fn run(door: Door) -> Result<(), Box<dyn std::error::Error>> {
    let name = format!("{}-mcp", door.app.extension);
    let alone = match std::env::args().nth(1).as_deref() {
        None => false,
        Some("--alone") => true,
        Some("--version") => {
            println!("{name} {}", door.version);
            return Ok(());
        }
        Some(_) => {
            eprintln!("{name} [--alone]: gives agents the document in the open window of {}, or one of its own", door.app.name);
            std::process::exit(2);
        }
    };
    let desk = match window(&door.app).filter(|_| !alone) {
        Some(stream) => Desk::Window(door.app, Mutex::new(Some(stream))),
        None => Desk::Own((door.own)()?),
    };
    let about = desk.answer(&Call {
        command: "about".into(),
        ..Call::default()
    })?;
    let commands = about["ok"]["commands"].as_array().into_iter().flatten();
    let server = Server {
        guide: door.guide,
        desk: Arc::new(desk),
        tools: commands.filter_map(tool).collect(),
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        server.serve(stdio()).await?.waiting().await?;
        Ok(())
    })
}
