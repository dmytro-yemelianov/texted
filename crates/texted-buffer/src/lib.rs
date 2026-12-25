//! Persistent UTF-8 rope buffer with shared snapshots and bounded transaction history.
use ropey::{Rope, RopeSlice};
pub mod character_ids;
pub mod paragraphs;
use character_ids::CharacterIds;
pub mod replacement;
pub mod search;
pub mod word;
use std::{
    collections::VecDeque,
    fmt,
    sync::Arc,
    time::{Duration, Instant},
};

const HISTORY_LIMIT: usize = 1000;
#[derive(Clone, Debug)]
struct Revision {
    text: Rope,
    character_ids: CharacterIds,
    cursor: usize,
    paragraphs: Arc<Vec<paragraphs::ParagraphMark>>,
}
#[derive(Clone, Debug)]
pub struct TextBuffer {
    text: Rope,
    character_ids: CharacterIds,
    paragraphs: Arc<Vec<paragraphs::ParagraphMark>>,
    next_paragraph_id: u64,
    cursor_offset: usize,
    undo_stack: VecDeque<Revision>,
    redo_stack: Vec<Revision>,
    typing: Option<(usize, Instant)>,
    revision: u64,
    history_suspended: bool,
    /// How hurriedly the text being inserted was typed.
    pace: u8,
}
impl Default for TextBuffer {
    fn default() -> Self {
        Self::new()
    }
}
impl fmt::Display for TextBuffer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.text.fmt(f)
    }
}
impl TextBuffer {
    pub fn new() -> Self {
        Self::from_string(String::new())
    }
    pub fn from_string(content: String) -> Self {
        Self::from_rope(Rope::from_str(&content))
    }
    pub fn from_rope(text: Rope) -> Self {
        Self {
            character_ids: CharacterIds::new(text.len_chars()),
            text,
            paragraphs: Arc::new(Vec::new()),
            next_paragraph_id: 1,
            cursor_offset: 0,
            undo_stack: VecDeque::new(),
            redo_stack: Vec::new(),
            typing: None,
            revision: 0,
            history_suspended: false,
            pace: 0,
        }
    }
    /// Clone text and role bindings for background editing, without copying history.
    pub fn from_snapshot(snapshot: &BufferSnapshot) -> Self {
        let mut buffer = Self::from_rope(snapshot.content.clone());
        buffer.character_ids = snapshot.character_ids.clone();
        buffer.paragraphs = snapshot.paragraphs.clone();
        buffer.next_paragraph_id = snapshot.next_paragraph_id;
        buffer.cursor_offset = snapshot.cursor_offset;
        buffer
    }
    /// Restore presentation identity without creating an undo step.
    pub fn restore_character_ids(
        &mut self,
        saved: &character_ids::SavedCharacterIds,
    ) -> Result<(), String> {
        self.character_ids = saved.restore(&self.text)?;
        Ok(())
    }
    /// Restore paired project/session metadata without creating an undo step.
    pub fn restore_paragraphs(
        &mut self,
        marks: Vec<paragraphs::ParagraphMark>,
    ) -> Result<(), String> {
        paragraphs::validate(&self.text, &marks)?;
        self.next_paragraph_id = self
            .next_paragraph_id
            .max(marks.iter().map(|p| p.id + 1).max().unwrap_or(1));
        self.paragraphs = Arc::new(marks);
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }
    /// Set or clear an explicit role at a Unicode scalar position. Undo restores it.
    pub fn set_paragraph_style(
        &mut self,
        at: usize,
        style: Option<paragraphs::ParagraphStyle>,
    ) -> Result<(), String> {
        if at > self.text.len_chars() {
            return Err("Paragraph offset is outside the document".into());
        }
        let span = paragraphs::range(&self.text, at).ok_or("Select a nonblank paragraph")?;
        let index = self.paragraphs.iter().position(|p| p.range == span);
        if index.and_then(|i| self.paragraphs.get(i)).map(|p| p.style) == style {
            return Ok(());
        }
        if index.is_none()
            && (self.paragraphs.len() >= paragraphs::MAX_MARKS
                || self.next_paragraph_id > paragraphs::MAX_ID)
        {
            return Err("Too many paragraph roles".into());
        }
        self.checkpoint();
        let marks = Arc::make_mut(&mut self.paragraphs);
        match (index, style) {
            (Some(i), Some(style)) => marks[i].style = style,
            (Some(i), None) => {
                marks.remove(i);
            }
            (None, Some(style)) => {
                marks.push(paragraphs::ParagraphMark {
                    id: self.next_paragraph_id,
                    fingerprint: paragraphs::fingerprint(&self.text, span.clone()),
                    range: span,
                    style,
                });
                self.next_paragraph_id += 1;
                marks.sort_by_key(|p| p.range.start);
            }
            (None, None) => {}
        }
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }
    pub fn break_undo_group(&mut self) {
        self.typing = None;
    }
    pub fn load_document(&mut self, text: Rope) {
        self.character_ids = CharacterIds::new(text.len_chars());
        self.text = text;
        self.paragraphs = Arc::new(Vec::new());
        self.next_paragraph_id = 1;
        self.cursor_offset = 0;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.typing = None;
        self.revision = self.revision.wrapping_add(1);
    }
    pub fn cursor_offset(&self) -> usize {
        self.cursor_offset
    }
    pub fn set_cursor_offset(&mut self, offset: usize) {
        self.cursor_offset = self.clamp_byte(offset);
        self.typing = None;
    }
    fn clamp_byte(&self, offset: usize) -> usize {
        self.text
            .char_to_byte(self.text.byte_to_char(offset.min(self.total_bytes())))
    }
    pub fn total_bytes(&self) -> usize {
        self.text.len_bytes()
    }
    pub fn total_lines(&self) -> usize {
        self.text.len_lines()
    }
    fn checkpoint(&mut self) {
        if self.history_suspended {
            self.typing = None;
            return;
        }
        if self.undo_stack.len() == HISTORY_LIMIT {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(Revision {
            text: self.text.clone(),
            character_ids: self.character_ids.clone(),
            cursor: self.cursor_offset,
            paragraphs: self.paragraphs.clone(),
        });
        self.redo_stack.clear();
        self.typing = None;
    }
    /// Groups a compound edit into one undo entry, preserving ordinary typing grouping.
    pub fn transaction<R>(&mut self, edit: impl FnOnce(&mut Self) -> R) -> R {
        match self.try_transaction(|buffer| Ok::<R, std::convert::Infallible>(edit(buffer))) {
            Ok(value) => value,
            Err(never) => match never {},
        }
    }
    /// Like `transaction`, but an `Err` restores the document as if the edit never ran.
    pub fn try_transaction<R, E>(
        &mut self,
        edit: impl FnOnce(&mut Self) -> Result<R, E>,
    ) -> Result<R, E> {
        if self.history_suspended {
            return edit(self);
        }
        let before = Revision {
            text: self.text.clone(),
            character_ids: self.character_ids.clone(),
            cursor: self.cursor_offset,
            paragraphs: self.paragraphs.clone(),
        };
        self.history_suspended = true;
        self.typing = None;
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| edit(self)));
        self.history_suspended = false;
        let result = match result {
            Ok(Ok(value)) => Ok(value),
            Ok(Err(error)) => {
                self.roll_back(before);
                return Err(error);
            }
            Err(panic) => {
                self.roll_back(before);
                std::panic::resume_unwind(panic);
            }
        };
        if !self.text.is_instance(&before.text) || self.paragraphs != before.paragraphs {
            if self.undo_stack.len() == HISTORY_LIMIT {
                self.undo_stack.pop_front();
            }
            self.undo_stack.push_back(before);
            self.redo_stack.clear();
        }
        result
    }
    fn roll_back(&mut self, before: Revision) {
        self.character_ids = before.character_ids;
        self.text = before.text;
        self.paragraphs = before.paragraphs;
        self.cursor_offset = before.cursor;
        self.typing = None;
        self.revision = self.revision.wrapping_add(1);
    }
    fn replace_range_raw(&mut self, start: usize, end: usize, text: &str) {
        let a = self.text.byte_to_char(self.clamp_byte(start));
        let b = self.text.byte_to_char(self.clamp_byte(end));
        let mut tracker = paragraphs::Tracker::new(&self.paragraphs, &self.text);
        tracker.edit(
            a,
            b,
            text.chars().count(),
            self.text.char_to_line(a),
            self.text.char_to_line(b),
        );
        self.character_ids =
            self.character_ids
                .replace_at_pace(a..b, text.chars().count(), self.pace);
        if a < b {
            self.text.remove(a..b);
        }
        if !text.is_empty() {
            self.text.insert(a, text);
        }
        if !self.paragraphs.is_empty() {
            self.paragraphs = tracker.finish(&self.text);
        }
        self.cursor_offset = self.text.char_to_byte(a + text.chars().count());
        self.revision = self.revision.wrapping_add(1);
    }
    pub fn insert(&mut self, offset: usize, text: &str) {
        if text.is_empty() {
            return;
        }
        let offset = self.clamp_byte(offset);
        let single = text.chars().count() == 1 && !text.contains(['\n', '\r']);
        let group = single
            && self.typing.is_some_and(|(end, at)| {
                end == offset && at.elapsed() < Duration::from_millis(750)
            });
        if !group {
            self.checkpoint();
        }
        self.replace_range_raw(offset, offset, text);
        self.typing = single.then(|| (self.cursor_offset, Instant::now()));
    }
    /// Inserts typed text that remembers how hurriedly it was typed.
    pub fn insert_at_pace(&mut self, offset: usize, text: &str, pace: u8) {
        self.pace = pace;
        self.insert(offset, text);
        self.pace = 0;
    }
    pub fn delete(&mut self, start: usize, end: usize) {
        let (start, end) = (self.clamp_byte(start), self.clamp_byte(end));
        if start >= end {
            return;
        }
        self.checkpoint();
        self.replace_range_raw(start, end, "");
    }
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }
    pub fn undo(&mut self) -> bool {
        self.typing = None;
        if let Some(r) = self.undo_stack.pop_back() {
            self.redo_stack.push(Revision {
                text: self.text.clone(),
                character_ids: self.character_ids.clone(),
                cursor: self.cursor_offset,
                paragraphs: self.paragraphs.clone(),
            });
            self.character_ids = r.character_ids;
            self.text = r.text;
            self.paragraphs = r.paragraphs;
            self.cursor_offset = r.cursor;
            self.revision = self.revision.wrapping_add(1);
            true
        } else {
            false
        }
    }
    pub fn redo(&mut self) -> bool {
        self.typing = None;
        if let Some(r) = self.redo_stack.pop() {
            self.undo_stack.push_back(Revision {
                text: self.text.clone(),
                character_ids: self.character_ids.clone(),
                cursor: self.cursor_offset,
                paragraphs: self.paragraphs.clone(),
            });
            self.character_ids = r.character_ids;
            self.text = r.text;
            self.paragraphs = r.paragraphs;
            self.cursor_offset = r.cursor;
            self.revision = self.revision.wrapping_add(1);
            true
        } else {
            false
        }
    }
    pub fn offset_to_line_col(&self, offset: usize) -> (usize, usize) {
        self.create_snapshot().offset_to_line_col(offset)
    }
    pub fn offset_to_line_col_str(text: &str, offset: usize) -> (usize, usize) {
        let mut offset = offset.min(text.len());
        while !text.is_char_boundary(offset) {
            offset -= 1;
        }
        let prefix = &text[..offset];
        (
            prefix.bytes().filter(|&b| b == b'\n').count(),
            prefix.rsplit('\n').next().unwrap_or("").chars().count(),
        )
    }
    pub fn line_col_to_offset_str(text: &str, line: usize, col: usize) -> usize {
        let mut start = 0;
        for _ in 0..line {
            match text[start..].find('\n') {
                Some(i) => start += i + 1,
                None => return text.len(),
            }
        }
        let s = text[start..].split('\n').next().unwrap_or("");
        start + s.char_indices().nth(col).map_or(s.len(), |(b, _)| b)
    }
    pub fn move_cursor_left(&mut self) {
        let c = self.text.byte_to_char(self.cursor_offset);
        self.set_cursor_offset(self.text.char_to_byte(c.saturating_sub(1)));
    }
    pub fn move_cursor_right(&mut self) {
        let c = self.text.byte_to_char(self.cursor_offset);
        self.set_cursor_offset(self.text.char_to_byte((c + 1).min(self.text.len_chars())));
    }
    pub fn move_cursor_up(&mut self) {
        let (l, c) = self.offset_to_line_col(self.cursor_offset);
        self.set_cursor_offset(
            self.create_snapshot()
                .line_col_to_offset(l.saturating_sub(1), c),
        );
    }
    pub fn move_cursor_down(&mut self) {
        let (l, c) = self.offset_to_line_col(self.cursor_offset);
        self.set_cursor_offset(
            self.create_snapshot()
                .line_col_to_offset((l + 1).min(self.total_lines() - 1), c),
        );
    }
    pub fn move_cursor_home(&mut self) {
        let (l, _) = self.offset_to_line_col(self.cursor_offset);
        self.set_cursor_offset(self.create_snapshot().line_col_to_offset(l, 0));
    }
    pub fn move_cursor_end(&mut self) {
        let (l, _) = self.offset_to_line_col(self.cursor_offset);
        self.set_cursor_offset(self.create_snapshot().line_col_to_offset(l, usize::MAX));
    }
    pub fn move_word_left(&mut self) {
        let mut c = self.text.byte_to_char(self.cursor_offset);
        c = c.saturating_sub(1);
        while c > 0 && !is_word(self.text.char(c)) {
            c -= 1;
        }
        while c > 0 && is_word(self.text.char(c - 1)) {
            c -= 1;
        }
        self.set_cursor_offset(self.text.char_to_byte(c));
    }
    pub fn move_word_right(&mut self) {
        let mut c = self.text.byte_to_char(self.cursor_offset);
        while c < self.text.len_chars() && is_word(self.text.char(c)) {
            c += 1;
        }
        while c < self.text.len_chars() && !is_word(self.text.char(c)) {
            c += 1;
        }
        self.set_cursor_offset(self.text.char_to_byte(c));
    }
    pub fn backspace(&mut self) {
        let end = self.cursor_offset;
        if end > 0 {
            self.move_cursor_left();
            let start = self.cursor_offset;
            self.cursor_offset = end;
            self.delete(start, end);
        }
    }
    pub fn delete_forward(&mut self) {
        let start = self.cursor_offset;
        self.move_cursor_right();
        let end = self.cursor_offset;
        self.cursor_offset = start;
        self.delete(start, end);
    }
    pub fn delete_word_left(&mut self) {
        let end = self.cursor_offset;
        self.move_word_left();
        let start = self.cursor_offset;
        self.cursor_offset = end;
        self.delete(start, end);
    }
    pub fn delete_word_right(&mut self) {
        let start = self.cursor_offset;
        self.move_word_right();
        let end = self.cursor_offset;
        self.cursor_offset = start;
        self.delete(start, end);
    }
    pub fn delete_to_line_start(&mut self) {
        let end = self.cursor_offset;
        self.move_cursor_home();
        let start = self.cursor_offset;
        self.cursor_offset = end;
        self.delete(start, end);
    }
    pub fn delete_to_line_end(&mut self) {
        let start = self.cursor_offset;
        self.move_cursor_end();
        let end = self.cursor_offset;
        self.cursor_offset = start;
        self.delete(start, end);
    }
    pub fn block_extract(&self, a: usize, b: usize, c: usize, d: usize) -> String {
        let snap = self.create_snapshot();
        let mut out = Vec::new();
        for l in a.min(b)..=a.max(b).min(self.total_lines() - 1) {
            let s = snap.line(l);
            let mut row: String = s.chars().skip(c.min(d)).take(c.abs_diff(d)).collect();
            row.push_str(&" ".repeat(c.abs_diff(d).saturating_sub(row.chars().count())));
            out.push(row);
        }
        out.join("\n")
    }
    pub fn block_delete(&mut self, a: usize, b: usize, c: usize, d: usize) {
        if c == d || a.min(b) >= self.total_lines() {
            return;
        }
        let snap = self.create_snapshot();
        self.checkpoint();
        for l in (a.min(b)..=a.max(b).min(snap.total_lines - 1)).rev() {
            let start = snap.line_col_to_offset(l, c.min(d));
            let end = snap.line_col_to_offset(l, c.max(d));
            if start < end {
                self.replace_range_raw(start, end, "");
            }
        }
        self.cursor_offset = self
            .create_snapshot()
            .line_col_to_offset(a.min(b), c.min(d));
    }
    pub fn block_insert(&mut self, a: usize, b: usize, col: usize, text: &str) {
        if text.is_empty() || a.min(b) >= self.total_lines() {
            return;
        }
        let snap = self.create_snapshot();
        self.checkpoint();
        for l in (a.min(b)..=a.max(b).min(snap.total_lines - 1)).rev() {
            let len = snap.line(l).len_chars();
            let at = snap.line_col_to_offset(l, col);
            let insertion = format!("{}{}", " ".repeat(col.saturating_sub(len)), text);
            self.replace_range_raw(at, at, &insertion);
        }
        self.cursor_offset = self
            .create_snapshot()
            .line_col_to_offset(a.min(b), col + text.chars().count());
    }
    pub fn find_matches(&self, query: &str) -> Vec<(usize, usize)> {
        if query.is_empty() {
            return Vec::new();
        }
        // Full-document search is explicitly linear; editing/layout never flatten the rope.
        self.create_snapshot().find_matches(query)
    }
    pub fn find_next(&self, query: &str, start: usize) -> Option<(usize, usize)> {
        search::SearchSession::new(self.create_snapshot(), query, || false)
            .ok()?
            .seek(self.clamp_byte(start), true, || false)
            .ok()?
            .map(|m| (m.start, m.end))
    }
    pub fn find_prev(&self, query: &str, start: usize) -> Option<(usize, usize)> {
        search::SearchSession::new(self.create_snapshot(), query, || false)
            .ok()?
            .seek(self.clamp_byte(start), false, || false)
            .ok()?
            .map(|m| (m.start, m.end))
    }
    pub fn replace_next(
        &mut self,
        query: &str,
        replacement: &str,
        start: usize,
    ) -> Option<(usize, usize)> {
        let start = self.clamp_byte(start);
        let (a, _) = self.find_next(query, start)?;
        let plan = replacement::plan(
            &self.create_snapshot(),
            query,
            replacement,
            false,
            start,
            || false,
        )
        .ok()??;
        self.install_replacement(plan);
        Some((a, a + replacement.len()))
    }
    pub fn replace_all(&mut self, query: &str, replacement: &str) -> usize {
        match replacement::plan(&self.create_snapshot(), query, replacement, true, 0, || {
            false
        }) {
            Ok(Some(plan)) => {
                let count = plan.count;
                self.install_replacement(plan);
                count
            }
            _ => 0,
        }
    }
    pub fn install_replacement(&mut self, plan: replacement::ReplacementPlan) {
        self.checkpoint();
        self.character_ids = plan.character_ids;
        self.text = plan.content;
        self.paragraphs = plan.paragraphs;
        self.cursor_offset = self.clamp_byte(plan.cursor);
        self.revision = self.revision.wrapping_add(1);
    }
    /// Commit background work only while its base document and cursor are current.
    pub fn commit_snapshot(
        &mut self,
        base_revision: u64,
        base_cursor: usize,
        edited: BufferSnapshot,
    ) -> bool {
        if self.revision != base_revision || self.cursor_offset != base_cursor {
            return false;
        }
        self.checkpoint();
        self.character_ids = edited.character_ids;
        self.text = edited.content;
        self.paragraphs = edited.paragraphs;
        self.next_paragraph_id = self.next_paragraph_id.max(edited.next_paragraph_id);
        self.cursor_offset = self.clamp_byte(edited.cursor_offset);
        self.revision = self.revision.wrapping_add(1);
        true
    }
    pub fn create_snapshot(&self) -> BufferSnapshot {
        BufferSnapshot {
            content: self.text.clone(),
            character_ids: self.character_ids.clone(),
            paragraphs: self.paragraphs.clone(),
            next_paragraph_id: self.next_paragraph_id,
            total_bytes: self.total_bytes(),
            total_lines: self.total_lines(),
            cursor_offset: self.cursor_offset,
            revision: self.revision,
        }
    }
}
fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}
#[derive(Clone, Debug)]
pub struct BufferSnapshot {
    pub content: Rope,
    pub character_ids: CharacterIds,
    pub paragraphs: Arc<Vec<paragraphs::ParagraphMark>>,
    pub next_paragraph_id: u64,
    pub total_bytes: usize,
    pub total_lines: usize,
    pub cursor_offset: usize,
    pub revision: u64,
}
impl BufferSnapshot {
    /// KMP search across rope chunks without flattening; matches do not overlap.
    pub fn find_matches(&self, query: &str) -> Vec<(usize, usize)> {
        let pattern = query.as_bytes();
        if pattern.is_empty() {
            return Vec::new();
        }
        let mut failure = vec![0; pattern.len()];
        let mut j = 0;
        for i in 1..pattern.len() {
            while j > 0 && pattern[i] != pattern[j] {
                j = failure[j - 1];
            }
            if pattern[i] == pattern[j] {
                j += 1;
            }
            failure[i] = j;
        }
        let mut result = Vec::new();
        j = 0;
        for (i, b) in self.content.bytes().enumerate() {
            while j > 0 && b != pattern[j] {
                j = failure[j - 1];
            }
            if b == pattern[j] {
                j += 1;
            }
            if j == pattern.len() {
                result.push((i + 1 - j, i + 1));
                j = 0;
            }
        }
        result
    }
    pub fn line(&self, line: usize) -> RopeSlice<'_> {
        let s = self.content.line(line.min(self.total_lines - 1));
        let end =
            s.len_chars() - usize::from(s.len_chars() > 0 && s.char(s.len_chars() - 1) == '\n');
        s.slice(..end)
    }
    pub fn line_col_to_offset(&self, line: usize, col: usize) -> usize {
        if line >= self.total_lines {
            return self.total_bytes;
        }
        let c = self.content.line_to_char(line) + col.min(self.line(line).len_chars());
        self.content.char_to_byte(c)
    }
    pub fn offset_to_line_col(&self, offset: usize) -> (usize, usize) {
        let c = self.content.byte_to_char(offset.min(self.total_bytes));
        let l = self.content.char_to_line(c);
        (l, c - self.content.line_to_char(l))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_transaction_restores_root_cursor_and_undo_history() {
        let mut b = TextBuffer::from_string("base".into());
        b.insert(4, "ї");
        let before = b.create_snapshot();
        let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            b.transaction(|b| {
                b.delete(0, 4);
                b.insert(0, "partial");
                panic!("injected");
            })
        }));
        assert!(failure.is_err());
        assert!(b.create_snapshot().content.is_instance(&before.content));
        assert_eq!(b.cursor_offset(), before.cursor_offset);
        assert!(b.undo());
        assert_eq!(b.create_snapshot().content.to_string(), "base");
        b.insert(4, "ok");
        assert!(b.undo());
        assert_eq!(b.create_snapshot().content.to_string(), "base");
    }
    #[test]
    fn replacement_start_inside_utf8_uses_the_same_clamped_seek() {
        let mut b = TextBuffer::from_string("її".into());
        assert_eq!(b.replace_next("ї", "x", 1), Some((0, 1)));
        assert_eq!(b.create_snapshot().content.to_string(), "xї");
    }
    #[test]
    fn document_load_clears_history_and_invalidates_background_revisions() {
        let mut b = TextBuffer::from_string("old".into());
        let base = b.create_snapshot();
        b.insert(0, "edited");
        b.load_document(Rope::from_str("new"));
        let loaded = b.create_snapshot();
        assert!(loaded.revision > base.revision);
        assert_eq!(loaded.cursor_offset, 0);
        assert!(!b.undo());
        assert!(!b.redo());
        assert!(!b.commit_snapshot(base.revision, base.cursor_offset, base));
        assert_eq!(b.to_string(), "new");
    }
    #[test]
    fn save_boundary_keeps_undo_from_crossing_the_saved_typing_group() {
        let mut b = TextBuffer::new();
        b.insert(0, "a");
        b.break_undo_group();
        b.insert(1, "b");
        assert!(b.undo());
        assert_eq!(b.to_string(), "a");
    }
    #[test]
    fn background_commit_rejects_stale_edits_and_is_undoable() {
        let mut b = TextBuffer::from_string("aб".into());
        let base = b.create_snapshot();
        let mut work = TextBuffer::from_rope(base.content.clone());
        work.replace_all("a", "яя");
        b.insert(0, "!");
        assert!(!b.commit_snapshot(base.revision, base.cursor_offset, work.create_snapshot()));
        assert_eq!(b.to_string(), "!aб");
        let base = b.create_snapshot();
        let mut work = TextBuffer::from_rope(base.content.clone());
        work.replace_all("a", "яя");
        assert!(b.commit_snapshot(base.revision, base.cursor_offset, work.create_snapshot()));
        assert_eq!(b.to_string(), "!яяб");
        assert!(b.undo());
        assert_eq!(b.to_string(), "!aб");
    }
    #[test]
    fn history_is_bounded_and_new_edits_clear_redo() {
        let mut b = TextBuffer::new();
        for _ in 0..1500 {
            b.insert(usize::MAX, "line\n");
        }
        assert_eq!(b.undo_stack.len(), HISTORY_LIMIT);
        assert!(b.undo());
        b.insert(0, "new");
        assert!(!b.redo());
    }
    #[test]
    fn replace_all_preserves_history_and_unicode_cursor() {
        let mut b = TextBuffer::from_string("aб aб".into());
        b.set_cursor_offset(3);
        b.insert(3, "!");
        let before = b.to_string();
        let cursor = b.cursor_offset();
        assert_eq!(b.replace_all("a", "яя"), 2);
        assert!(b.to_string().is_char_boundary(b.cursor_offset()));
        assert_eq!(b.to_string(), "яяб! яяб");
        assert!(b.undo());
        assert_eq!(b.to_string(), before);
        assert_eq!(b.cursor_offset(), cursor);
        assert!(b.undo());
        assert_eq!(b.to_string(), "aб aб");
        assert!(b.redo());
        assert_eq!(b.to_string(), before);
        assert!(b.redo());
        assert_eq!(b.to_string(), "яяб! яяб");
    }
    #[test]
    fn snapshots_remain_immutable_and_typing_is_grouped() {
        let mut b = TextBuffer::new();
        let old = b.create_snapshot();
        for _ in 0..10_000 {
            b.insert(usize::MAX, "ї");
        }
        assert_eq!(b.undo_stack.len(), 1);
        assert_eq!(old.total_bytes, 0);
        assert_eq!(old.content.len_bytes(), 0);
        let typed = b.create_snapshot();
        assert!(b.undo());
        assert_eq!(b.total_bytes(), 0);
        assert_eq!(typed.content.len_chars(), 10_000);
        assert!(b.redo());
        assert_eq!(b.total_bytes(), 20_000);
    }
    #[test]
    fn block_and_replace_next_are_single_transactions() {
        let mut b = TextBuffer::from_string("abc\nabc\nabc".into());
        b.block_delete(0, 2, 1, 2);
        assert_eq!(b.to_string(), "ac\nac\nac");
        assert!(b.undo());
        assert_eq!(b.to_string(), "abc\nabc\nabc");
        b.replace_next("abc", "ї", 0);
        assert!(b.undo());
        assert_eq!(b.to_string(), "abc\nabc\nabc");
    }
    #[test]
    fn byte_offsets_are_clamped_to_unicode_boundaries() {
        let mut b = TextBuffer::from_string("їжак".into());
        b.set_cursor_offset(1);
        assert_eq!(b.cursor_offset(), 0);
        b.insert(1, "!");
        assert_eq!(b.to_string(), "!їжак");
        b.delete(2, 4);
        assert_eq!(b.to_string(), "!жак");
        assert_eq!(
            TextBuffer::line_col_to_offset_str("їжак\nabc", 0, usize::MAX),
            8
        );
        assert_eq!(TextBuffer::line_col_to_offset_str("їжак\nabc", 1, 1), 10);
    }
    #[test]
    fn search_matches_across_rope_chunks_and_does_not_overlap() {
        let text = format!("{}їжак{}", "x".repeat(1023), "ї".repeat(3000));
        let b = TextBuffer::from_string(text.clone());
        for query in ["xї", "їжак", "її", "missing", ""] {
            let expected: Vec<_> = if query.is_empty() {
                Vec::new()
            } else {
                text.match_indices(query)
                    .map(|(i, s)| (i, i + s.len()))
                    .collect()
            };
            assert_eq!(b.find_matches(query), expected);
        }
    }
    #[test]
    fn randomized_edits_and_history_match_string_model() {
        let mut b = TextBuffer::new();
        let mut model = String::new();
        let mut seed = 42u64;
        for i in 0..2000 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let boundaries: Vec<_> = model
                .char_indices()
                .map(|(i, _)| i)
                .chain(std::iter::once(model.len()))
                .collect();
            let a = boundaries[seed as usize % boundaries.len()];
            b.set_cursor_offset(a);
            let before = model.clone();
            if i % 3 == 0 && !model.is_empty() {
                let z = boundaries[(seed >> 32) as usize % boundaries.len()];
                let (start, end) = (a.min(z), a.max(z));
                b.delete(start, end);
                model.replace_range(start..end, "");
            } else {
                let text = if i % 2 == 0 { "ї\n" } else { "ab" };
                b.insert(a, text);
                model.insert_str(a, text);
            }
            assert_eq!(b.to_string(), model);
            if before != model && i % 7 == 0 {
                assert!(b.undo());
                assert_eq!(b.to_string(), before);
                assert!(b.redo());
                assert_eq!(b.to_string(), model);
            }
        }
    }

    #[test]
    fn test_piece_table_basic_edits() {
        let mut buf = TextBuffer::from_string("Hello World!".to_string());
        assert_eq!(buf.to_string(), "Hello World!");
        assert_eq!(buf.total_lines(), 1);

        // Insert in middle
        buf.insert(5, ", Beautiful");
        assert_eq!(buf.to_string(), "Hello, Beautiful World!");

        // Delete " Beautiful"
        buf.delete(5, 16);
        assert_eq!(buf.to_string(), "Hello World!");

        // Undo delete
        assert!(buf.undo());
        assert_eq!(buf.to_string(), "Hello, Beautiful World!");

        // Redo delete
        assert!(buf.redo());
        assert_eq!(buf.to_string(), "Hello World!");
    }

    #[test]
    fn test_line_col_conversion() {
        let text = "Line 1\nLine 2\nLine 3".to_string();
        let buf = TextBuffer::from_string(text);
        assert_eq!(buf.total_lines(), 3);

        // Offset 0 -> (0, 0)
        assert_eq!(buf.offset_to_line_col(0), (0, 0));
        // Offset 7 -> start of Line 2 -> (1, 0)
        assert_eq!(buf.offset_to_line_col(7), (1, 0));
        // Offset 10 -> (1, 3)
        assert_eq!(buf.offset_to_line_col(10), (1, 3));
    }

    #[test]
    fn test_ukrainian_text_support() {
        let text = "Привіт, світе!\nЦе українська мова: Їжак, Євген, Ґрунт, Ігор.".to_string();
        let mut buf = TextBuffer::from_string(text.clone());
        assert_eq!(buf.to_string(), text);
        assert_eq!(buf.total_lines(), 2);

        // Insert Ukrainian word at offset 14 (start of "світе!")
        buf.insert(14, "чудовий ");
        assert_eq!(
            buf.to_string(),
            "Привіт, чудовий світе!\nЦе українська мова: Їжак, Євген, Ґрунт, Ігор."
        );
    }

    #[test]
    fn test_block_selection_operations() {
        let mut buf = TextBuffer::from_string("Apple\nBanana\nCherry".to_string());

        // Extract block [0..2] on lines 0..2
        let extracted = buf.block_extract(0, 2, 0, 2);
        assert_eq!(extracted, "Ap\nBa\nCh");

        // Block insert "[x] " at col 0 on lines 0..2
        buf.block_insert(0, 2, 0, "[x] ");
        assert_eq!(buf.to_string(), "[x] Apple\n[x] Banana\n[x] Cherry");

        // Block delete columns 0..4 on lines 0..2 (removes "[x] ")
        buf.block_delete(0, 2, 0, 4);
        assert_eq!(buf.to_string(), "Apple\nBanana\nCherry");

        // Test inserting at exact end of line does NOT prepend
        let mut buf2 = TextBuffer::from_string("Apple\nPeach".to_string());
        buf2.block_insert(0, 0, 5, "!"); // col 5 is exact end of "Apple"
        assert_eq!(buf2.to_string(), "Apple!\nPeach");

        // Test block replacement (delete selected block, then insert)
        let mut buf3 = TextBuffer::from_string("Hello World\nHello Rust\nHello Block".to_string());
        buf3.block_delete(0, 2, 6, 11);
        buf3.block_insert(0, 2, 6, "Zed");
        assert_eq!(buf3.to_string(), "Hello Zed\nHello Zed\nHello Zed");

        // Test block replacement with Ukrainian Cyrillic
        let mut buf_ua =
            TextBuffer::from_string("Привіт Світ\nПривіт Руст\nПривіт Блок".to_string());
        buf_ua.block_delete(0, 2, 7, 11);
        buf_ua.block_insert(0, 2, 7, "Друг");
        assert_eq!(buf_ua.to_string(), "Привіт Друг\nПривіт Друг\nПривіт Друг");
    }

    #[test]
    fn test_search_and_replace() {
        let mut buf = TextBuffer::from_string("apple orange apple banana apple".to_string());

        let matches = buf.find_matches("apple");
        assert_eq!(matches.len(), 3);

        // Find next after 6 -> finds second apple at 13
        let next = buf.find_next("apple", 6);
        assert_eq!(next, Some((13, 18)));

        // Replace next
        let rep = buf.replace_next("apple", "peach", 13);
        assert_eq!(rep, Some((13, 18)));
        assert_eq!(buf.to_string(), "apple orange peach banana apple");

        // Replace all remaining "apple" with "grape"
        let count = buf.replace_all("apple", "grape");
        assert_eq!(count, 2);
        assert_eq!(buf.to_string(), "grape orange peach banana grape");
    }
}
