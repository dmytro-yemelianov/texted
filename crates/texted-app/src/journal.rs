//! Local daily UTF-8 files. Creation never replaces an existing entry.
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};
mod catalog;
pub use catalog::{
    adjacent_entry, adjacent_entry_cancelled, catalog, find_range, list_entries,
    list_entries_cancelled, search_entries, search_entries_cancelled, Direction, Entry, EntryPage,
    SearchHit, SearchPage,
};
pub fn directory() -> Result<PathBuf, String> {
    std::env::var_os("SUVIY_DIARY_DIR")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Documents/Suviy/Diary"))
        })
        .ok_or_else(|| "Diary directory is unavailable".into())
}
pub fn valid_day(day: &str) -> bool {
    let bytes = day.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !bytes
            .iter()
            .enumerate()
            .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
    {
        return false;
    }
    let year = day[..4].parse::<u32>().unwrap();
    let month = day[5..7].parse::<usize>().unwrap();
    let d = day[8..].parse::<u32>().unwrap();
    if year == 0 || !(1..=12).contains(&month) {
        return false;
    }
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    d > 0 && d <= days[month - 1]
}
pub fn today() -> Result<String, String> {
    #[cfg(unix)]
    {
        // libc converts the current instant with the user's local timezone rules.
        let now = unsafe { libc::time(std::ptr::null_mut()) };
        let mut local: libc::tm = unsafe { std::mem::zeroed() };
        if unsafe { libc::localtime_r(&now, &mut local) }.is_null() {
            return Err("Could not read the local date".into());
        }
        Ok(format!(
            "{:04}-{:02}-{:02}",
            local.tm_year + 1900,
            local.tm_mon + 1,
            local.tm_mday
        ))
    }
    #[cfg(not(unix))]
    {
        Err("Pass an explicit diary date on this platform".into())
    }
}
pub fn entry_path(root: &Path, day: &str) -> Result<PathBuf, String> {
    if !valid_day(day) {
        return Err("Use a valid diary date: YYYY-MM-DD".into());
    }
    Ok(root.join(format!("{day}.txt")))
}
pub fn prepare(root: &Path, day: &str) -> Result<PathBuf, String> {
    let path = entry_path(root, day)?;
    match fs::metadata(&path) {
        Ok(m) if m.is_file() => return Ok(path),
        Ok(_) => return Err("Diary entry is not a file".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.to_string()),
    }
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let temp = root.join(format!(".{day}.{}-{nonce}.tmp", std::process::id()));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let result = (|| {
        let mut file = options.open(&temp).map_err(|e| e.to_string())?;
        file.write_all(format!("{day}\n\n").as_bytes())
            .and_then(|_| file.sync_all())
            .map_err(|e| e.to_string())?;
        // Publishing a fully written inode with a hard link is atomic and cannot
        // replace an entry another process just created.
        match fs::hard_link(&temp, &path) {
            Ok(()) => Ok(path.clone()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && path.is_file() => {
                Ok(path.clone())
            }
            Err(e) => Err(e.to_string()),
        }
    })();
    let _ = fs::remove_file(temp);
    result
}
/// Default page composition used by the GUI and returned by diary MCP tools.
pub fn publication_settings() -> crate::publication::Settings {
    let mut settings = crate::publication_styles::builtins()
        .into_iter()
        .find(|style| style.id == "journal")
        .map(|style| style.settings)
        .unwrap_or_default();
    settings.render_mode = crate::publication::RenderMode::Vector;
    settings.opening = crate::publication::Opening::Rubric;
    settings.initial_art.pattern = crate::publication::InitialPattern::Interlaced;
    settings
}
pub fn read(root: &Path, day: &str) -> Result<String, String> {
    let file = fs::File::open(entry_path(root, day)?).map_err(|e| e.to_string())?;
    let mut text = String::new();
    file.take(8 * 1024 * 1024 + 1)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    if text.len() > 8 * 1024 * 1024 {
        return Err("Diary entry exceeds 8 MiB".into());
    }
    Ok(text)
}
/// Holds a diary directory's writer lock until dropped.
pub struct WriterLock(#[allow(dead_code)] fs::File);
/// Serializes writers of a dated entry. The directory is locked rather than the entry,
/// because saves replace the entry by rename and a lock on its old inode protects nothing.
/// Returns None for files that are not dated entries.
pub fn lock_entry(path: &Path) -> Result<Option<WriterLock>, String> {
    if !dated(path) {
        return Ok(None);
    }
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let directory = fs::File::open(parent).map_err(|e| e.to_string())?;
        while unsafe { libc::flock(directory.as_raw_fd(), libc::LOCK_EX) } != 0 {
            let error = std::io::Error::last_os_error();
            if error.kind() != std::io::ErrorKind::Interrupted {
                return Err(format!("Could not lock the diary: {error}"));
            }
        }
        Ok(Some(WriterLock(directory)))
    }
    #[cfg(not(unix))]
    {
        Ok(None)
    }
}
fn dated(path: &Path) -> bool {
    path.file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(valid_day)
        && path.extension().is_some_and(|s| s == "txt")
}
pub fn append(root: &Path, day: &str, text: &str) -> Result<PathBuf, String> {
    if text.len() > 1024 * 1024 {
        return Err("Append is limited to 1 MiB".into());
    }
    let path = prepare(root, day)?;
    // Open only after locking: a save may have just replaced the file.
    let _lock = lock_entry(&path)?;
    let mut file = OpenOptions::new()
        .append(true)
        .open(&path)
        .map_err(|e| e.to_string())?;
    file.write_all(text.as_bytes())
        .and_then(|_| file.sync_all())
        .map_err(|e| e.to_string())?;
    Ok(path)
}
pub fn managed(path: &Path) -> bool {
    directory().is_ok_and(|root| path.parent() == Some(root.as_path()) && dated(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dates_are_real_and_entries_never_replace_existing_text() {
        for day in ["2024-02-29", "2026-11-14", "2000-02-29"] {
            assert!(valid_day(day));
        }
        for day in [
            "2026-02-29",
            "1900-02-29",
            "2026-13-01",
            "../secret",
            "0000-01-01",
            "2026-04-31",
            "2026-1-01",
        ] {
            assert!(!valid_day(day));
        }
        let root = std::env::temp_dir().join(format!("suviy-diary-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let day = "2026-11-14";
        let path = prepare(&root, day).unwrap();
        append(&root, day, "Їжак пише щоденник.\n").unwrap();
        let before = read(&root, day).unwrap();
        assert!(before.starts_with("2026-11-14\n\n"));
        assert_eq!(prepare(&root, day).unwrap(), path);
        assert_eq!(read(&root, day).unwrap(), before);
        let writers: Vec<_> = (0..8)
            .map(|i| {
                let root = root.clone();
                std::thread::spawn(move || append(&root, day, &format!("Запис {i}\n")).unwrap())
            })
            .collect();
        for writer in writers {
            writer.join().unwrap();
        }
        let after = read(&root, day).unwrap();
        assert!(after.starts_with(&before));
        for i in 0..8 {
            assert_eq!(after.matches(&format!("Запис {i}\n")).count(), 1);
        }
        assert!(prepare(&root, "../bad").is_err());
        fs::remove_dir_all(root).unwrap();
    }
    #[cfg(unix)]
    #[test]
    fn an_append_waits_for_a_save_and_writes_to_the_replaced_file() {
        let root = std::env::temp_dir().join(format!("suviy-diary-lock-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let day = "2026-11-14";
        let path = prepare(&root, day).unwrap();
        let lock = lock_entry(&path).unwrap().expect("dated entries lock");
        let (done, finished) = std::sync::mpsc::channel();
        let writer = {
            let root = root.clone();
            std::thread::spawn(move || {
                append(&root, day, "з MCP\n").unwrap();
                done.send(()).unwrap();
            })
        };
        assert!(finished
            .recv_timeout(std::time::Duration::from_millis(150))
            .is_err());
        let replacement = root.join("replacement");
        fs::write(&replacement, "збережено\n").unwrap();
        fs::rename(&replacement, &path).unwrap();
        drop(lock);
        writer.join().unwrap();
        assert_eq!(read(&root, day).unwrap(), "збережено\nз MCP\n");
        assert!(lock_entry(&root.join("notes.txt")).unwrap().is_none());
        fs::remove_dir_all(root).unwrap();
    }
}
