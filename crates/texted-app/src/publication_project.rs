//! Portable, versioned document plus page settings.
use crate::{
    dialog_ui::{Answer, Client, Kind, Ticket},
    publication,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::mpsc,
};
use texted_buffer::{paragraphs::ParagraphMark, BufferSnapshot};

const MAX_TEXT_BYTES: usize = 8 * 1024 * 1024;
const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;
const FORMAT: &str = "texted-publication";

#[derive(Serialize, Deserialize)]
struct File {
    format: String,
    version: u16,
    text: String,
    settings: publication::Settings,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    paragraphs: Vec<ParagraphMark>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    handwriting: Option<texted_buffer::character_ids::SavedCharacterIds>,
}
pub struct Project {
    pub text: String,
    pub settings: publication::Settings,
    pub paragraphs: Vec<ParagraphMark>,
    pub handwriting: Option<texted_buffer::character_ids::SavedCharacterIds>,
}
impl Project {
    pub fn snapshot(&self) -> Result<BufferSnapshot, String> {
        let mut buffer = texted_buffer::TextBuffer::from_string(self.text.clone());
        buffer.restore_paragraphs(self.paragraphs.clone())?;
        if let Some(saved) = &self.handwriting {
            buffer.restore_character_ids(saved)?;
        }
        Ok(buffer.create_snapshot())
    }
}
enum Operation {
    Open,
    Save(BufferSnapshot, publication::Settings),
}
pub(crate) enum Done {
    Open(Project),
    Saved,
}
pub(crate) struct Controller {
    client: Client,
    wake: crate::Wake,
    dialog: Option<(Operation, Ticket)>,
    worker: Option<mpsc::Receiver<Result<Done, String>>>,
}
impl Controller {
    pub fn new(client: Client, wake: crate::Wake) -> Self {
        Self {
            client,
            wake,
            dialog: None,
            worker: None,
        }
    }
    pub fn open(&mut self) -> Result<(), String> {
        if self.busy() {
            return Err("A publication project operation is already running".into());
        }
        let ticket = self.client.request(Kind::ProjectOpen {
            directory: std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| std::env::current_dir().unwrap_or_default()),
        })?;
        self.dialog = Some((Operation::Open, ticket));
        Ok(())
    }
    pub fn save(
        &mut self,
        snapshot: &BufferSnapshot,
        settings: publication::Settings,
    ) -> Result<(), String> {
        if self.busy() {
            return Err("A publication project operation is already running".into());
        }
        if snapshot.content.len_bytes() > MAX_TEXT_BYTES {
            return Err("Publication projects are limited to 8 MiB of UTF-8 text".into());
        }
        let ticket = self.client.request(Kind::ProjectSave {
            path: std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| std::env::current_dir().unwrap_or_default())
                .join("publication.textedpub"),
        })?;
        self.dialog = Some((Operation::Save(snapshot.clone(), settings), ticket));
        Ok(())
    }
    pub fn busy(&self) -> bool {
        self.dialog.is_some() || self.worker.is_some()
    }
    pub fn poll(&mut self) -> Option<Result<Done, String>> {
        if let Some(answer) = self.dialog.as_ref().and_then(|(_, ticket)| ticket.poll()) {
            let (operation, _) = self.dialog.take()?;
            let operation = match (operation, answer) {
                (Operation::Open, Answer::Path(path)) => Some((path, None)),
                (Operation::Save(snapshot, settings), Answer::Path(path)) => {
                    Some((path, Some((snapshot, settings))))
                }
                (_, Answer::Cancel) => return None,
                _ => return Some(Err("The project dialog returned an invalid result".into())),
            };
            let (path, save_data) = operation?;
            let (send, receive) = mpsc::channel();
            let wake = self.wake.clone();
            std::thread::spawn(move || {
                let result = match save_data {
                    None => load(&path).map(Done::Open),
                    Some((snapshot, settings)) => {
                        save_snapshot(&path, &snapshot, settings).map(|()| Done::Saved)
                    }
                };
                let _ = send.send(result);
                wake();
            });
            self.worker = Some(receive);
        }
        match self.worker.as_ref()?.try_recv() {
            Ok(result) => {
                self.worker = None;
                Some(result)
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.worker = None;
                Some(Err("Project worker stopped".into()))
            }
            Err(mpsc::TryRecvError::Empty) => None,
        }
    }
}
pub fn load(path: &Path) -> Result<Project, String> {
    let metadata = fs::metadata(path).map_err(|e| e.to_string())?;
    if metadata.len() > MAX_FILE_BYTES {
        return Err("Publication project exceeds the 16 MiB file limit".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("Publication project exceeds the 16 MiB file limit".into());
    }
    let file: File =
        serde_json::from_slice(&bytes).map_err(|e| format!("Invalid publication project: {e}"))?;
    if file.format != FORMAT || file.version != 1 {
        return Err("Unsupported publication project format or version".into());
    }
    if file.text.len() > MAX_TEXT_BYTES {
        return Err("Publication project text exceeds the 8 MiB limit".into());
    }
    texted_buffer::paragraphs::validate(&ropey::Rope::from_str(&file.text), &file.paragraphs)?;
    if let Some(saved) = &file.handwriting {
        saved.restore(&ropey::Rope::from_str(&file.text))?;
    }
    Ok(Project {
        handwriting: file.handwriting,
        paragraphs: file.paragraphs,
        text: file.text,
        settings: file.settings.validated()?,
    })
}
pub fn save(path: &Path, text: &str, settings: publication::Settings) -> Result<(), String> {
    save_annotated(path, text, settings, &[])
}
pub fn save_annotated(
    path: &Path,
    text: &str,
    settings: publication::Settings,
    paragraphs: &[ParagraphMark],
) -> Result<(), String> {
    save_data(path, text, settings, paragraphs, None)
}
/// Writes a project for an external client. Handwriting, and roles when `paragraphs` is
/// None, are carried over from the project being replaced. Any other file is refused.
pub fn update(
    path: &Path,
    text: &str,
    settings: publication::Settings,
    paragraphs: Option<Vec<ParagraphMark>>,
) -> Result<(), String> {
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("textedpub"))
    {
        return Err("Use a path ending in .textedpub".into());
    }
    let previous = match fs::symlink_metadata(path) {
        Ok(_) => {
            let project =
                load(path).map_err(|e| format!("Refusing to replace an existing file: {e}"))?;
            let snapshot = project.snapshot()?;
            Some((project, snapshot))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.to_string()),
    };
    let Some((project, old)) = previous else {
        return save_annotated(path, text, settings, &paragraphs.unwrap_or_default());
    };
    let new = ropey::Rope::from_str(text);
    let paragraphs = paragraphs
        .unwrap_or_else(|| texted_buffer::paragraphs::carry(&old.paragraphs, &old.content, &new));
    let handwriting = project.handwriting.is_some().then(|| {
        let (edit, inserted) = texted_buffer::paragraphs::minimal_edit(&old.content, &new);
        old.character_ids.replace(edit, inserted).archive(&new)
    });
    save_data(path, text, settings, &paragraphs, handwriting)
}
pub fn save_snapshot(
    path: &Path,
    snapshot: &BufferSnapshot,
    settings: publication::Settings,
) -> Result<(), String> {
    if snapshot.content.len_bytes() > MAX_TEXT_BYTES {
        return Err("Publication projects are limited to 8 MiB of UTF-8 text".into());
    }
    save_data(
        path,
        &snapshot.content.to_string(),
        settings,
        &snapshot.paragraphs,
        Some(snapshot.character_ids.archive(&snapshot.content)),
    )
}
fn save_data(
    path: &Path,
    text: &str,
    settings: publication::Settings,
    paragraphs: &[ParagraphMark],
    handwriting: Option<texted_buffer::character_ids::SavedCharacterIds>,
) -> Result<(), String> {
    if text.len() > MAX_TEXT_BYTES {
        return Err("Publication projects are limited to 8 MiB of UTF-8 text".into());
    }
    texted_buffer::paragraphs::validate(&ropey::Rope::from_str(text), paragraphs)?;
    let settings = settings.validated()?;
    let file = File {
        handwriting,
        paragraphs: paragraphs.to_vec(),
        format: FORMAT.into(),
        version: 1,
        text: text.into(),
        settings,
    };
    let bytes = serde_json::to_vec(&file).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("Publication project exceeds the 16 MiB file limit".into());
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = path
        .file_name()
        .ok_or("Choose a file name")?
        .to_string_lossy();
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let temp = parent.join(format!(".{name}.{}-{nonce}.tmp", std::process::id()));
    let result = (|| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        fs::rename(&temp, path)?;
        Ok::<_, std::io::Error>(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result.map_err(|e| format!("Could not save publication project: {e}"))
}

#[cfg(test)]
mod handwriting_tests {
    use super::*;
    #[test]
    fn portable_project_preserves_edited_handwriting_and_reads_legacy_projects() {
        let path = std::env::temp_dir().join(format!("suviy-ink-{}.textedpub", std::process::id()));
        let mut buffer = texted_buffer::TextBuffer::from_string("Україна".into());
        buffer.insert(0, "Ї\n");
        buffer.insert("Ї\nУк".len(), "щ");
        let original = buffer.create_snapshot();
        save_snapshot(&path, &original, Default::default()).unwrap();
        let restored = load(&path).unwrap().snapshot().unwrap();
        assert_eq!(
            original.character_ids.archive(&original.content),
            restored.character_ids.archive(&restored.content)
        );
        let mut value: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        value["text"] = "інший текст".into();
        fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(load(&path).is_err());
        value.as_object_mut().unwrap().remove("handwriting");
        fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(load(&path).unwrap().handwriting.is_none());
        fs::remove_file(path).unwrap();
    }
}
