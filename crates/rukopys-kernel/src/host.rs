//! One desk for everyone: the window calls it directly, agents through a socket.
use crate::{
    files::{self, Files},
    Call, Desk, Module, Reply, State,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    any::Any,
    fs,
    io::{BufRead, BufReader, Read, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

/// What tells one app from another.
#[derive(Clone, Copy, Debug)]
pub struct App {
    pub name: &'static str,
    /// The ending of its files.
    pub extension: &'static str,
    /// Names another folder, for a trial beside the window in use.
    pub variable: &'static str,
}
impl App {
    /// Where agents find the desk of an open window.
    pub fn socket(&self) -> PathBuf {
        let folder = std::env::var_os(self.variable).map(PathBuf::from);
        let usual = || home().join("Library/Application Support").join(self.name);
        folder.unwrap_or_else(usual).join("desk.sock")
    }
}
/// A call is a text and little else.
const LONGEST_CALL: u64 = 4 << 20;
const MOST_GUESTS: usize = 16;
type Watcher = Box<dyn Fn(u64) + Send + Sync>;

#[derive(Clone)]
pub struct Host(Arc<Shared>);
struct Shared {
    app: App,
    desk: Mutex<Desk>,
    parts: Box<dyn Any + Send + Sync>,
    faults: Vec<String>,
    watcher: Mutex<Option<Watcher>>,
}
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
impl Host {
    /// `modules` makes those of the app; the one that keeps files is added here. `parts` is
    /// whatever the app itself wants to reach again with [`Host::part`].
    pub fn new(
        app: App,
        modules: impl Fn() -> Vec<Box<dyn Module>>,
        faults: Vec<String>,
        parts: impl Any + Send + Sync,
    ) -> Result<Self, String> {
        let clean = Desk::new(modules())?.clean().clone();
        let mut all = modules();
        all.push(Box::new(Files::new(clean, app.extension)));
        Ok(Self(Arc::new(Shared {
            app,
            desk: Mutex::new(Desk::new(all)?),
            parts: Box::new(parts),
            faults,
            watcher: Mutex::default(),
        })))
    }
    pub fn part<T: Any>(&self) -> Option<&T> {
        self.0.parts.downcast_ref()
    }
    /// The document as it is now.
    pub fn state(&self) -> State {
        lock(&self.0.desk).state().clone()
    }
    /// Does what is asked. Slow work does not keep others from the desk.
    pub fn call(&self, call: Call) -> Result<Reply, String> {
        let (outcome, before, after) = {
            let mut desk = lock(&self.0.desk);
            let before = desk.revision();
            (desk.call(call)?, before, desk.revision())
        };
        if before != after {
            if let Some(watcher) = &*lock(&self.0.watcher) {
                watcher(after);
            }
        }
        outcome.finish()
    }
    /// Is told the revision after each change, on the thread that made it.
    pub fn watch(&self, watcher: impl Fn(u64) + Send + Sync + 'static) {
        *lock(&self.0.watcher) = Some(Box::new(watcher));
    }
    /// Everything there is to do here, for an agent or a window that has just come.
    pub fn about(&self) -> Value {
        let desk = lock(&self.0.desk);
        json!({"commands": desk.commands(), "panels": desk.panels(), "faults": self.0.faults})
    }
    /// A call as JSON and its answer: `{"ok": …, "pictures": […], "revision": n}` or
    /// `{"error": "…"}`. The call `{"command": "about"}` gives [`Host::about`].
    pub fn answer(&self, call: &str) -> Value {
        let result = serde_json::from_str::<Call>(call)
            .map_err(|e| e.to_string())
            .and_then(|call| match call.command.as_str() {
                "about" => Ok(self.about().into()),
                _ => self.call(call),
            });
        match result {
            Ok(Reply { value, pictures }) => {
                let pictures = pictures.iter();
                let pictures: Vec<_> = pictures
                    .map(|p| json!({"mime": p.mime, "data": STANDARD.encode(&p.data)}))
                    .collect();
                json!({"ok": value, "pictures": pictures, "revision": lock(&self.0.desk).revision()})
            }
            Err(error) => json!({ "error": error }),
        }
    }
    /// Keeps the document between two runs of the program, saved or not.
    pub fn keep(&self, path: &Path) -> Result<(), String> {
        let state = self.state();
        let mut file = files::pack(&state, self.0.app.extension);
        file["kept_from"] = state.get(files::SLICE)["path"].clone();
        files::write(path, file.to_string().as_bytes(), true)
    }
    /// Brings back what [`Host::keep`] kept.
    pub fn recall(&self, path: &Path) -> Result<(), String> {
        let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
        let mut slices = files::unpack(&text, self.0.app.extension)?;
        let file: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        slices.insert(files::SLICE.into(), json!({ "path": file["kept_from"] }));
        lock(&self.0.desk).begin(slices)
    }
    /// Lets agents of this user in through a socket at `path`. Fails if another window has it.
    pub fn serve(&self, path: &Path) -> Result<(), String> {
        let wrong = |e: std::io::Error| format!("{}: {e}", path.display());
        if UnixStream::connect(path).is_ok() {
            return Err(format!("another {} is open already", self.0.app.name));
        }
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(wrong)?;
            fs::set_permissions(folder, fs::Permissions::from_mode(0o700)).map_err(wrong)?;
        }
        // Left by a window that did not close in order.
        let _ = fs::remove_file(path);
        let listener = UnixListener::bind(path).map_err(wrong)?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).map_err(wrong)?;
        let host = self.clone();
        let guests = Arc::new(());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                if Arc::strong_count(&guests) > MOST_GUESTS {
                    continue;
                }
                let (host, guest) = (host.clone(), guests.clone());
                std::thread::spawn(move || {
                    let _ = host.attend(&stream);
                    drop(guest);
                });
            }
        });
        Ok(())
    }
    /// A line for each call, a line for each answer.
    fn attend(&self, stream: &UnixStream) -> std::io::Result<()> {
        let mut reader = BufReader::new(stream);
        let mut writer = stream;
        loop {
            let mut line = String::new();
            let read = (&mut reader).take(LONGEST_CALL).read_line(&mut line)?;
            if read == 0 || !line.ends_with('\n') {
                return Ok(());
            }
            let mut answer = self.answer(&line).to_string();
            answer.push('\n');
            writer.write_all(answer.as_bytes())?;
        }
    }
}
pub fn home() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("/"), PathBuf::from)
}
/// Asks the desk of an open window over its socket.
pub fn ask(stream: &mut BufReader<UnixStream>, call: &Call) -> Result<Value, String> {
    let mut line = serde_json::to_string(call).map_err(|e| e.to_string())?;
    line.push('\n');
    let gone = |e: std::io::Error| format!("the window is gone: {e}");
    stream.get_mut().write_all(line.as_bytes()).map_err(gone)?;
    let mut answer = String::new();
    if stream.read_line(&mut answer).map_err(gone)? == 0 {
        return Err("the window is gone".into());
    }
    serde_json::from_str(&answer).map_err(|e| e.to_string())
}
