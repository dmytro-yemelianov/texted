//! Keeps the document in a file: JSON with a slice for each module. Every app has its own ending.
use crate::{arguments, Command, Effect, Module, Outcome, State};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

pub const SLICE: &str = "file";
const LARGEST: u64 = 16 << 20;
const VERSION: u64 = 1;

/// Writes a file whole or not at all. One that is there already stays unless `replace` is set.
pub fn write(path: &Path, data: &[u8], replace: bool) -> Result<(), String> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let wrong = |e: std::io::Error| format!("{}: {e}", path.display());
    if !path.is_absolute() {
        return Err(format!("{} must be a full path", path.display()));
    }
    if !replace && path.symlink_metadata().is_ok() {
        return Err(format!(
            "{} is there already: set replace to write over it, or take another name",
            path.display()
        ));
    }
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let name = path.file_name().ok_or("the path has no file name")?;
    let name = name.to_string_lossy();
    let part = path.with_file_name(format!(".{name}.{}-{count}", std::process::id()));
    let done = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&part)
        .and_then(|mut file| file.write_all(data).and_then(|()| file.sync_all()))
        .and_then(|()| fs::rename(&part, path));
    done.map_err(|e| {
        let _ = fs::remove_file(&part);
        wrong(e)
    })
}
/// Whether the name of a file ends as it should.
pub fn ends(path: &Path, endings: &[&str]) -> Result<(), String> {
    let end = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    if endings.iter().any(|e| end.eq_ignore_ascii_case(e)) {
        return Ok(());
    }
    Err(format!("the name must end in .{}", endings.join(" or .")))
}
/// What goes into the file. Where it is does not.
pub fn pack(state: &State, extension: &str) -> Value {
    let mut slices = state.to_json();
    if let Some(slices) = slices.as_object_mut() {
        slices.remove(SLICE);
    }
    json!({"format": extension, "version": VERSION, "document": slices})
}
/// The slices in a file.
pub fn unpack(text: &str, extension: &str) -> Result<Map<String, Value>, String> {
    let mut file: Value = serde_json::from_str(text).map_err(|e| format!("not a document: {e}"))?;
    if file["format"] != extension {
        return Err("this file is from another program".into());
    }
    if file["version"].as_u64().is_none_or(|v| v > VERSION) {
        return Err("the file is from a newer version of this program".into());
    }
    match file["document"].take() {
        Value::Object(mut slices) => {
            slices.remove(SLICE);
            Ok(slices)
        }
        _ => Err("the file has no document".into()),
    }
}

pub struct Files {
    extension: &'static str,
    clean: State,
    /// What the file held when it was last read or written.
    kept: Option<Value>,
}
impl Files {
    /// `clean` is a new document of the other modules.
    pub fn new(clean: State, extension: &'static str) -> Self {
        Self {
            extension,
            clean,
            kept: None,
        }
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Open {
    path: PathBuf,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Save {
    path: Option<PathBuf>,
    #[serde(default)]
    replace: bool,
}
fn place(state: &State) -> Option<PathBuf> {
    state.get(SLICE)["path"].as_str().map(PathBuf::from)
}
impl Module for Files {
    fn name(&self) -> &'static str {
        SLICE
    }
    fn clean(&self) -> Option<Value> {
        Some(json!({ "path": null }))
    }
    fn commands(&self) -> Vec<Command> {
        let nothing = json!({"type": "object", "properties": {}, "additionalProperties": false});
        let path = json!({"type": "string", "description": format!("A full path that ends in .{}", self.extension)});
        vec![
            Command {
                name: "file_info",
                about: "Where the document is kept and whether everything is saved.",
                input: nothing.clone(),
                effect: Effect::Read,
            },
            Command {
                name: "file_new",
                about: "Begins an empty document. The one before comes back with desk_undo.",
                input: nothing,
                effect: Effect::Change,
            },
            Command {
                name: "file_open",
                about: "Opens a document. The one before comes back with desk_undo.",
                input: json!({"type": "object", "additionalProperties": false, "required": ["path"], "properties": {"path": path}}),
                effect: Effect::Change,
            },
            Command {
                name: "file_save",
                about: "Saves the document in its file, or in a new one at path.",
                input: json!({"type": "object", "additionalProperties": false, "properties": {
                    "path": path,
                    "replace": {"type": "boolean", "default": false, "description": "Write over another file at path"}}}),
                effect: Effect::Change,
            },
        ]
    }
    fn call(&mut self, command: &str, args: Value, state: &mut State) -> Result<Outcome, String> {
        match command {
            "file_new" => {
                *state = self.clean.clone();
                state.put(SLICE, json!({ "path": null }))?;
                self.kept = Some(pack(state, self.extension));
            }
            "file_open" => {
                let Open { path } = arguments(args)?;
                let wrong = |e: std::io::Error| format!("{}: {e}", path.display());
                if fs::metadata(&path).map_err(wrong)?.len() > LARGEST {
                    return Err("the file is too large".into());
                }
                let slices = unpack(&fs::read_to_string(&path).map_err(wrong)?, self.extension)?;
                state.replace(slices, &self.clean);
                state.put(SLICE, json!({ "path": path }))?;
                self.kept = Some(pack(state, self.extension));
            }
            "file_save" => {
                let Save { path, replace } = arguments(args)?;
                let own = place(state);
                let path = path
                    .or_else(|| own.clone())
                    .ok_or("the document has no file yet: give a path")?;
                ends(&path, &[self.extension])?;
                let file = pack(state, self.extension);
                let text = serde_json::to_string(&file).map_err(|e| e.to_string())?;
                write(
                    &path,
                    text.as_bytes(),
                    replace || own.as_ref() == Some(&path),
                )?;
                state.put(SLICE, json!({ "path": path }))?;
                self.kept = Some(file);
            }
            _ => {}
        }
        let now = pack(state, self.extension);
        let saved = match &self.kept {
            Some(kept) => *kept == now,
            None => now == pack(&self.clean, self.extension),
        };
        Ok(json!({"path": place(state), "saved": saved}).into())
    }
}
