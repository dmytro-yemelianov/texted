//! Gives agents the commands of Rukopys as tools. None is listed here: they come from the desk
//! itself, so a new module needs no change.
//!
//! When the window is open, its sheet is the one agents work on. Otherwise, or with `--alone`,
//! this program has a desk of its own and the sheet is kept with `file_save`.
use rmcp::{
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ListToolsResult,
        PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
    },
    service::RequestContext,
    transport::stdio,
    ErrorData, RoleServer, ServerHandler, ServiceExt,
};
use rukopys::{ask, Call, Host};
use serde_json::{json, Map, Value};
use std::{
    io::BufReader,
    os::unix::net::UnixStream,
    sync::{Arc, Mutex, PoisonError},
};

enum Desk {
    Own(Host),
    /// The window's. None after it closed, until it opens again.
    Window(Mutex<Option<BufReader<UnixStream>>>),
}
impl Desk {
    fn answer(&self, call: &Call) -> Result<Value, String> {
        match self {
            Self::Own(host) => {
                let call = serde_json::to_string(call).map_err(|e| e.to_string())?;
                Ok(host.answer(&call))
            }
            Self::Window(stream) => {
                let mut stream = stream.lock().unwrap_or_else(PoisonError::into_inner);
                if stream.is_none() {
                    *stream = window();
                }
                let open = stream.as_mut().ok_or("the window of Rukopys is closed")?;
                let answer = ask(open, call);
                if answer.is_err() {
                    *stream = None;
                }
                answer
            }
        }
    }
}
fn window() -> Option<BufReader<UnixStream>> {
    UnixStream::connect(Host::socket()).ok().map(BufReader::new)
}
#[derive(Clone)]
struct Server {
    desk: Arc<Desk>,
    tools: Vec<Tool>,
}
/// Every tool that changes the sheet may say which revision it has seen.
const SEEN: &str = "if_revision";

fn tool(command: &Value) -> Option<Tool> {
    let text = |key: &str| command[key].as_str().map(str::to_owned);
    let effect = text("effect")?;
    let mut input: Map<String, Value> = command["input"].as_object()?.clone();
    if effect == "change" {
        let properties = input.entry("properties").or_insert(json!({}));
        properties.as_object_mut()?.insert(
            SEEN.into(),
            json!({"type": "integer", "minimum": 0, "description": "Refuse if the sheet has changed since this revision, which every answer gives"}),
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
            Desk::Window(_) => "You share the sheet with the person who has the window open: they see each change at once, and may change it too. desk_journal tells who did what.",
            Desk::Own(_) => "No window is open, so this sheet is yours alone: keep it with file_save.",
        };
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_instructions(
            format!("Rukopys writes a text by hand on sheets of paper. Set the text with text_set, how it is written with look_preset and look_set, see it with pages_look, and take it out with export_pdf. {whose}"),
        )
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
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let alone = match std::env::args().nth(1).as_deref() {
        None => false,
        Some("--alone") => true,
        Some("--version") => {
            println!("rukopys-mcp {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some(_) => {
            eprintln!("rukopys-mcp [--alone]: gives agents the sheet in the open window of Rukopys, or one of its own");
            std::process::exit(2);
        }
    };
    let desk = match window().filter(|_| !alone) {
        Some(stream) => Desk::Window(Mutex::new(Some(stream))),
        None => Desk::Own(Host::new(&Host::hands_folder())?),
    };
    let about = desk.answer(&Call {
        command: "about".into(),
        ..Call::default()
    })?;
    let commands = about["ok"]["commands"].as_array().into_iter().flatten();
    let server = Server {
        desk: Arc::new(desk),
        tools: commands.filter_map(tool).collect(),
    };
    server.serve(stdio()).await?.waiting().await?;
    Ok(())
}
