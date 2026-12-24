//! Read-only diary discovery and literal Unicode search, shared by GUI and MCP.
use super::valid_day;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};
const MAX_DIRECTORY: usize = 100_000;
const SEARCH_BYTES: u64 = 64 * 1024 * 1024;
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Entry {
    pub day: String,
    pub path: PathBuf,
    pub bytes: u64,
    pub modified_unix_ms: Option<u64>,
}
#[derive(Clone, Debug, Serialize)]
pub struct EntryPage {
    pub entries: Vec<Entry>,
    pub next_before: Option<String>,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Previous,
    Next,
}
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct SearchHit {
    pub entry: Entry,
    /// Zero-based source line and scalar columns, suitable for editor selection.
    pub query: String,
    pub line: usize,
    pub column: usize,
    pub end_line: usize,
    pub end_column: usize,
    pub byte_start: usize,
    pub byte_end: usize,
    pub excerpt: String,
}
#[derive(Clone, Debug, Serialize)]
pub struct SearchPage {
    pub hits: Vec<SearchHit>,
    pub next_before: Option<String>,
    pub examined: usize,
    pub skipped: usize,
}
fn check(cancelled: &impl Fn() -> bool) -> Result<(), String> {
    if cancelled() {
        Err("Diary request cancelled".into())
    } else {
        Ok(())
    }
}
pub fn catalog(root: &Path, cancelled: &impl Fn() -> bool) -> Result<Vec<Entry>, String> {
    let directory = match fs::read_dir(root) {
        Ok(d) => d,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    let mut entries = Vec::new();
    for (n, item) in directory.enumerate() {
        check(cancelled)?;
        if n >= MAX_DIRECTORY {
            return Err("Diary directory exceeds 100,000 items".into());
        }
        let item = item.map_err(|e| e.to_string())?;
        let name = item.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let Some(day) = name.strip_suffix(".txt").filter(|day| valid_day(day)) else {
            continue;
        };
        // Do not open directories, FIFOs or symlinks while browsing/searching.
        if !item.file_type().map_err(|e| e.to_string())?.is_file() {
            continue;
        }
        let meta = match item.metadata() {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.to_string()),
        };
        entries.push(Entry {
            day: day.into(),
            path: item.path(),
            bytes: meta.len(),
            modified_unix_ms: meta
                .modified()
                .ok()
                .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
                .and_then(|d| u64::try_from(d.as_millis()).ok()),
        });
    }
    entries.sort_unstable_by(|a, b| b.day.cmp(&a.day));
    Ok(entries)
}
fn validate(before: Option<&str>, limit: usize) -> Result<(), String> {
    if before.is_some_and(|day| !valid_day(day)) {
        return Err("before must be a valid YYYY-MM-DD date".into());
    }
    if !(1..=500).contains(&limit) {
        return Err("limit must be between 1 and 500".into());
    }
    Ok(())
}
pub fn list_entries(root: &Path, before: Option<&str>, limit: usize) -> Result<EntryPage, String> {
    list_entries_cancelled(root, before, limit, &|| false)
}
pub fn list_entries_cancelled(
    root: &Path,
    before: Option<&str>,
    limit: usize,
    cancelled: &impl Fn() -> bool,
) -> Result<EntryPage, String> {
    validate(before, limit)?;
    let entries = catalog(root, cancelled)?;
    let mut available = entries
        .into_iter()
        .filter(|e| before.is_none_or(|d| e.day.as_str() < d));
    let entries: Vec<_> = available.by_ref().take(limit).collect();
    let next_before = available
        .next()
        .and_then(|_| entries.last().map(|e| e.day.clone()));
    Ok(EntryPage {
        entries,
        next_before,
    })
}
pub fn adjacent_entry(
    root: &Path,
    day: &str,
    direction: Direction,
) -> Result<Option<Entry>, String> {
    adjacent_entry_cancelled(root, day, direction, &|| false)
}
pub fn adjacent_entry_cancelled(
    root: &Path,
    day: &str,
    direction: Direction,
    cancelled: &impl Fn() -> bool,
) -> Result<Option<Entry>, String> {
    if !valid_day(day) {
        return Err("Use a valid diary date: YYYY-MM-DD".into());
    }
    let entries = catalog(root, cancelled)?;
    Ok(match direction {
        Direction::Previous => entries.into_iter().find(|e| e.day.as_str() < day),
        Direction::Next => entries.into_iter().rev().find(|e| e.day.as_str() > day),
    })
}
/// Find the first lowercase-equivalent literal match and map expanding Unicode
/// lowercase back to the original UTF-8 boundaries, without a per-byte index.
fn location(text: &str, needle: &str) -> Option<(usize, usize)> {
    let folded = text.to_lowercase();
    let found = folded.find(needle)?;
    let end = found + needle.len();
    let mut at = 0;
    let mut start = None;
    for (byte, ch) in text.char_indices() {
        let next = at + ch.to_lowercase().map(char::len_utf8).sum::<usize>();
        if start.is_none() && next > found {
            start = Some(byte);
        }
        if next >= end {
            return Some((start?, byte + ch.len_utf8()));
        }
        at = next;
    }
    None
}
pub fn find_range(text: &str, query: &str) -> Option<(usize, usize)> {
    if query.is_empty() {
        None
    } else {
        location(text, &query.to_lowercase())
    }
}
fn hit(entry: Entry, text: &str, start: usize, end: usize, query: &str) -> SearchHit {
    let line = text[..start].bytes().filter(|&b| b == b'\n').count();
    let line_start = text[..start].rfind('\n').map_or(0, |n| n + 1);
    let end_line = text[..end].bytes().filter(|&b| b == b'\n').count();
    let end_start = text[..end].rfind('\n').map_or(0, |n| n + 1);
    let excerpt: String = text[line_start..]
        .lines()
        .next()
        .unwrap_or("")
        .chars()
        .skip(text[line_start..start].chars().count().saturating_sub(35))
        .take(140)
        .collect();
    SearchHit {
        entry,
        query: query.into(),
        line,
        column: text[line_start..start].chars().count(),
        end_line,
        end_column: text[end_start..end].chars().count(),
        byte_start: start,
        byte_end: end,
        excerpt,
    }
}
pub fn search_entries(
    root: &Path,
    query: &str,
    before: Option<&str>,
    limit: usize,
) -> Result<SearchPage, String> {
    search_entries_cancelled(root, query, before, limit, &|| false)
}
pub fn search_entries_cancelled(
    root: &Path,
    query: &str,
    before: Option<&str>,
    limit: usize,
    cancelled: &impl Fn() -> bool,
) -> Result<SearchPage, String> {
    validate(before, limit)?;
    if query.trim().is_empty() || query.chars().count() > 256 || query.chars().any(char::is_control)
    {
        return Err("Search needs 1–256 characters on one line".into());
    }
    let needle = query.to_lowercase();
    let entries = catalog(root, cancelled)?;
    let mut hits = Vec::new();
    let mut examined = 0;
    let mut skipped = 0;
    let mut bytes = 0;
    let mut last = None;
    let mut next_before = None;
    for entry in entries
        .into_iter()
        .filter(|e| before.is_none_or(|d| e.day.as_str() < d))
    {
        check(cancelled)?;
        if hits.len() >= limit || (bytes + entry.bytes > SEARCH_BYTES && examined > 0) {
            next_before = last;
            break;
        }
        last = Some(entry.day.clone());
        examined += 1;
        if entry.bytes > 8 * 1024 * 1024 {
            skipped += 1;
            continue;
        }
        let mut text = String::new();
        let read = fs::File::open(&entry.path)
            .and_then(|file| file.take(8 * 1024 * 1024 + 1).read_to_string(&mut text));
        bytes += text
            .len()
            .max(entry.bytes.min(8 * 1024 * 1024 + 1) as usize) as u64;
        if read.is_err() || text.len() > 8 * 1024 * 1024 {
            skipped += 1;
            continue;
        }
        check(cancelled)?;
        if let Some((start, end)) = location(&text, &needle) {
            hits.push(hit(entry, &text, start, end, query));
        }
    }
    Ok(SearchPage {
        hits,
        next_before,
        examined,
        skipped,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dates_pagination_neighbors_and_unicode_search_preserve_sources() {
        let root = std::env::temp_dir().join(format!("suviy-catalog-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        for (day, text) in [
            ("2026-11-14", "Ранок. ЇЖАК office"),
            ("2026-11-12", "İ Ґанок — їжак"),
            ("2026-11-07", "Нема збігу"),
        ] {
            fs::write(root.join(format!("{day}.txt")), text).unwrap();
        }
        fs::write(root.join("2026-02-30.txt"), "wrong").unwrap();
        fs::create_dir_all(root.join("2026-11-15.txt")).unwrap();
        let page = list_entries(&root, None, 2).unwrap();
        assert_eq!(
            page.entries
                .iter()
                .map(|e| e.day.as_str())
                .collect::<Vec<_>>(),
            ["2026-11-14", "2026-11-12"]
        );
        assert_eq!(
            list_entries(&root, page.next_before.as_deref(), 2)
                .unwrap()
                .entries[0]
                .day,
            "2026-11-07"
        );
        assert_eq!(
            adjacent_entry(&root, "2026-11-13", Direction::Previous)
                .unwrap()
                .unwrap()
                .day,
            "2026-11-12"
        );
        assert_eq!(
            adjacent_entry(&root, "2026-11-12", Direction::Next)
                .unwrap()
                .unwrap()
                .day,
            "2026-11-14"
        );
        assert!(adjacent_entry(&root, "2026-11-14", Direction::Next)
            .unwrap()
            .is_none());
        let page = search_entries(&root, "їжак", None, 1).unwrap();
        assert_eq!(page.hits.len(), 1);
        assert_eq!(page.hits[0].column, 7);
        let next = search_entries(&root, "Їжак", page.next_before.as_deref(), 1).unwrap();
        let h = &next.hits[0];
        let text = fs::read_to_string(&h.entry.path).unwrap();
        assert_eq!(&text[h.byte_start..h.byte_end], "їжак");
        assert_eq!(h.column, 10);
        let expanding = search_entries(&root, "i", Some("2026-11-14"), 10).unwrap();
        let h = &expanding.hits[0];
        let text = fs::read_to_string(&h.entry.path).unwrap();
        assert_eq!(&text[h.byte_start..h.byte_end], "İ");
        assert!(list_entries(&root, Some("bad"), 1).is_err());
        assert!(search_entries(&root, "\n", None, 1).is_err());
        assert!(catalog(&root, &|| true).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
