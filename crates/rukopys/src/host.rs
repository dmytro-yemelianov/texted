//! One desk for everyone: the window calls it directly, agents through a socket.
use crate::{
    export::Export,
    files::{self, Files},
    hands::Hands,
    look::Looks,
    pages::Pages,
    press::Press,
    text::Texts,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use rukopys_kernel::{Call, Desk, Module, Reply};
use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};
use suviy_live::Shape;

/// A call is a text and little else.
const LONGEST_CALL: u64 = 4 << 20;
const MOST_GUESTS: usize = 16;
type Watcher = Box<dyn Fn(u64) + Send + Sync>;

#[derive(Clone)]
pub struct Host(Arc<Shared>);
struct Shared {
    desk: Mutex<Desk>,
    press: Arc<Press>,
    faults: Vec<String>,
    watcher: Mutex<Option<Watcher>>,
}
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
impl Host {
    /// `hands` is a folder with faces of one's own; it need not exist.
    pub fn new(hands: &Path) -> Result<Self, String> {
        let (hands, faults) = Hands::open(hands);
        let hands = Arc::new(hands);
        let press = Arc::new(Press::new(hands.clone()));
        let modules = || -> Vec<Box<dyn Module>> {
            vec![
                Box::new(Texts),
                Box::new(Looks::new(&hands)),
                Box::new(Pages {
                    press: press.clone(),
                }),
                Box::new(Export {
                    press: press.clone(),
                }),
            ]
        };
        let clean = Desk::new(modules())?.clean().clone();
        let mut all = modules();
        all.push(Box::new(Files::new(clean)));
        Ok(Self(Arc::new(Shared {
            desk: Mutex::new(Desk::new(all)?),
            press,
            faults,
            watcher: Mutex::default(),
        })))
    }
    /// Where Suviy keeps hands, which are shared with it.
    pub fn hands_folder() -> PathBuf {
        home().join("Library/Application Support/Texted/hands")
    }
    /// Where agents find the desk of an open window. `RUKOPYS_FOLDER` names another folder, for
    /// a trial beside the window in use.
    pub fn socket() -> PathBuf {
        let folder = std::env::var_os("RUKOPYS_FOLDER").map(PathBuf::from);
        let usual = || home().join("Library/Application Support/Rukopys");
        folder.unwrap_or_else(usual).join("desk.sock")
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
    /// The ink of a sheet for a window to fill, as far as the pen comes in `seconds`, or what
    /// was rubbed out. Ribbons are their count of points and the points; dots are 1, their
    /// middle and their radius.
    pub fn ink(&self, page: usize, seconds: f64, trace: bool) -> Result<Vec<f32>, String> {
        let state = lock(&self.0.desk).state().clone();
        let layout = self.0.press.lay(&state)?;
        let sheet = layout.sheet(page)?;
        let shapes = match trace {
            true => layout.trace(sheet),
            false => layout.ink(sheet, seconds),
        };
        let mut out = Vec::new();
        for shape in shapes {
            match shape {
                Shape::Ribbon(points) => {
                    out.push(points.len() as f32);
                    out.extend(points.into_iter().flatten());
                }
                Shape::Dot([x, y], r) => out.extend([1., x, y, r]),
            }
        }
        Ok(out)
    }
    /// Keeps the document between two runs of the program, saved or not.
    pub fn keep(&self, path: &Path) -> Result<(), String> {
        let state = lock(&self.0.desk).state().clone();
        let mut file = files::pack(&state);
        file["kept_from"] = state.get(files::SLICE)["path"].clone();
        files::write(path, file.to_string().as_bytes(), true)
    }
    /// Brings back what [`Host::keep`] kept.
    pub fn recall(&self, path: &Path) -> Result<(), String> {
        let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
        let mut slices = files::unpack(&text)?;
        let file: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        slices.insert(files::SLICE.into(), json!({ "path": file["kept_from"] }));
        lock(&self.0.desk).begin(slices)
    }
    /// Lets agents of this user in through a socket at `path`. Fails if another window has it.
    pub fn serve(&self, path: &Path) -> Result<(), String> {
        let wrong = |e: std::io::Error| format!("{}: {e}", path.display());
        if UnixStream::connect(path).is_ok() {
            return Err("another Rukopys is open already".into());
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
fn home() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("/"), PathBuf::from)
}
/// Asks the desk of an open window over its socket.
pub fn ask(stream: &mut BufReader<UnixStream>, call: &Call) -> Result<Value, String> {
    let mut line = serde_json::to_string(call).map_err(|e| e.to_string())?;
    line.push('\n');
    let gone = |e: std::io::Error| format!("the window of Rukopys is gone: {e}");
    stream.get_mut().write_all(line.as_bytes()).map_err(gone)?;
    let mut answer = String::new();
    if stream.read_line(&mut answer).map_err(gone)? == 0 {
        return Err("the window of Rukopys is gone".into());
    }
    serde_json::from_str(&answer).map_err(|e| e.to_string())
}
