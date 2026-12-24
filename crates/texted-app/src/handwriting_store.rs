//! Local presentation metadata for plain text. Text files remain byte-for-byte
//! ordinary text; cache entries are accepted only for the exact decoded content.
use ropey::Rope;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};
use texted_buffer::character_ids::{fingerprint, CharacterIds, SavedCharacterIds};
const MAX_BYTES: u64 = 16 * 1024 * 1024;
#[derive(Serialize, Deserialize)]
struct Entry {
    path: PathBuf,
    handwriting: SavedCharacterIds,
}
fn root() -> Option<PathBuf> {
    // Unit tests exercise real file workers without writing into user metadata.
    if cfg!(test) {
        return Some(std::env::temp_dir().join(format!(
            "suviy-handwriting-test-cache-{}",
            std::process::id()
        )));
    }
    Some(
        crate::preferences::default_path()?
            .parent()?
            .join("handwriting"),
    )
}
fn location(root: &Path, path: &Path) -> std::io::Result<(PathBuf, PathBuf)> {
    let canonical = fs::canonicalize(path)?;
    let hash = fingerprint(canonical.as_os_str().as_encoded_bytes().iter().copied());
    Ok((
        root.join(format!("{:016x}{:016x}.json", hash[0], hash[1])),
        canonical,
    ))
}
pub(crate) fn load(path: &Path) -> Option<SavedCharacterIds> {
    load_from(&root()?, path)
}
fn load_from(root: &Path, path: &Path) -> Option<SavedCharacterIds> {
    let (file, canonical) = location(root, path).ok()?;
    let mut bytes = Vec::new();
    fs::File::open(file)
        .ok()?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_BYTES {
        return None;
    }
    let entry: Entry = serde_json::from_slice(&bytes).ok()?;
    (entry.path == canonical).then_some(entry.handwriting)
}
/// Called only after a successful text save, on the same I/O worker.
pub(crate) fn save(path: &Path, text: &Rope, ids: &CharacterIds) -> std::io::Result<()> {
    match root() {
        Some(root) => save_to(&root, path, text, ids),
        None => Ok(()),
    }
}
fn save_to(root: &Path, path: &Path, text: &Rope, ids: &CharacterIds) -> std::io::Result<()> {
    let (file, canonical) = location(root, path)?;
    let entry = Entry {
        path: canonical,
        handwriting: ids.archive(text),
    };
    let json = serde_json::to_string(&entry)?;
    if json.len() as u64 > MAX_BYTES {
        return Err(std::io::Error::other("Handwriting metadata exceeds 16 MiB"));
    }
    fs::create_dir_all(root)?;
    texted_io::IoManager::save_rope(
        &file,
        &Rope::from_str(&json),
        false,
        texted_io::LineEnding::Lf,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plain_text_cache_reopens_without_touching_file_and_rejects_external_edits() {
        let dir = std::env::temp_dir().join(format!("suviy-handwriting-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("рукопис.txt");
        let mut buffer = texted_buffer::TextBuffer::from_string("мама їй".into());
        buffer.insert(0, "Щ\n");
        let snapshot = buffer.create_snapshot();
        fs::write(&file, snapshot.content.to_string()).unwrap();
        let before = fs::read(&file).unwrap();
        let cache = dir.join("cache");
        save_to(&cache, &file, &snapshot.content, &snapshot.character_ids).unwrap();
        assert_eq!(fs::read(&file).unwrap(), before);
        let loaded = texted_io::IoManager::open_file_as(&file, None).unwrap();
        let saved = load_from(&cache, &file).unwrap();
        let restored = saved.restore(&loaded.content).unwrap();
        assert_eq!(
            restored.archive(&loaded.content),
            snapshot.character_ids.archive(&snapshot.content)
        );
        fs::write(&file, "змінили зовні").unwrap();
        let changed = texted_io::IoManager::open_file_as(&file, None).unwrap();
        assert!(saved.restore(&changed.content).is_err());
        let (entry, _) = location(&cache, &file).unwrap();
        fs::write(&entry, "{incomplete").unwrap();
        assert!(load_from(&cache, &file).is_none());
        fs::remove_dir_all(dir).unwrap();
    }
}
