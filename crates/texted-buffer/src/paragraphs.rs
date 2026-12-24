//! Sparse, source-bound paragraph roles. Coordinates are Unicode scalar offsets.
use ropey::Rope;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, ops::Range, sync::Arc};

pub const MAX_MARKS: usize = 256;
pub const MAX_ID: u64 = (1 << 53) - 1;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParagraphRole {
    Body,
    Heading,
    Section,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParagraphStyle {
    pub role: ParagraphRole,
    #[serde(default)]
    pub new_page: bool,
    #[serde(default)]
    pub seed: Option<u32>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParagraphMark {
    pub id: u64,
    pub range: Range<usize>,
    pub style: ParagraphStyle,
    #[serde(with = "checksum")]
    pub fingerprint: u64,
}
// JSON clients commonly use IEEE-754 numbers; a hexadecimal string keeps all
// 64 checksum bits intact across MCP/project round-trips.
mod checksum {
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(value: &u64, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&format!("{value:016x}"))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
        let value = String::deserialize(deserializer)?;
        if value.len() != 16 {
            return Err(serde::de::Error::custom(
                "Expected a 16-digit hexadecimal paragraph checksum",
            ));
        }
        u64::from_str_radix(&value, 16).map_err(serde::de::Error::custom)
    }
}
fn blank(text: &Rope, line: usize) -> bool {
    text.line(line).chars().all(char::is_whitespace)
}
/// A paragraph consists of adjacent nonblank physical lines. Blank lines have no role.
pub fn range(text: &Rope, at: usize) -> Option<Range<usize>> {
    let line = text.char_to_line(at.min(text.len_chars()));
    if blank(text, line) {
        return None;
    }
    let mut first = line;
    while first > 0 && !blank(text, first - 1) {
        first -= 1;
    }
    let mut last = line;
    while last + 1 < text.len_lines() && !blank(text, last + 1) {
        last += 1;
    }
    let start = text.line_to_char(first);
    let mut end = text.line_to_char(last) + text.line(last).len_chars();
    while end > start && matches!(text.char(end - 1), '\r' | '\n') {
        end -= 1;
    }
    Some(start..end)
}
pub fn fingerprint(text: &Rope, span: Range<usize>) -> u64 {
    text.slice(span)
        .bytes()
        .fold(0xcbf29ce484222325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
        })
}
/// Reject stale or malformed bindings rather than silently styling unrelated text.
pub fn validate(text: &Rope, marks: &[ParagraphMark]) -> Result<(), String> {
    if marks.len() > MAX_MARKS {
        return Err(format!("At most {MAX_MARKS} paragraph roles are supported"));
    }
    let mut ids = HashSet::new();
    let mut end = 0;
    for mark in marks {
        if mark.id == 0
            || mark.id > MAX_ID
            || !ids.insert(mark.id)
            || mark.range.start < end
            || mark.range.end > text.len_chars()
            || mark.range.is_empty()
            || range(text, mark.range.start) != Some(mark.range.clone())
            || fingerprint(text, mark.range.clone()) != mark.fingerprint
        {
            return Err("Paragraph roles do not match this document".into());
        }
        end = mark.range.end;
    }
    Ok(())
}
/// The smallest single edit turning `old` into `new`: the replaced scalar range and
/// the number of scalars that take its place.
pub fn minimal_edit(old: &Rope, new: &Rope) -> (Range<usize>, usize) {
    let (a, b) = (old.len_chars(), new.len_chars());
    let shortest = a.min(b);
    let prefix = old
        .chars()
        .zip(new.chars())
        .take_while(|(x, y)| x == y)
        .count();
    let suffix = old
        .chars_at(a)
        .reversed()
        .zip(new.chars_at(b).reversed())
        .take(shortest - prefix)
        .take_while(|(x, y)| x == y)
        .count();
    (prefix..a - suffix, b - suffix - prefix)
}
/// Moves roles from `old` to `new`, a rewritten version of the same document.
/// A role is dropped when its paragraph's beginning was replaced, never moved to other text.
pub fn carry(marks: &[ParagraphMark], old: &Rope, new: &Rope) -> Vec<ParagraphMark> {
    if marks.is_empty() {
        return Vec::new();
    }
    let (edit, inserted) = minimal_edit(old, new);
    let mut result: Vec<ParagraphMark> = Vec::with_capacity(marks.len());
    for mark in marks {
        let start = if mark.range.start >= edit.end {
            mark.range.start - edit.end + edit.start + inserted
        } else if mark.range.start < edit.start {
            mark.range.start
        } else {
            continue;
        };
        let Some(span) = range(new, start) else {
            continue;
        };
        if result.last().is_some_and(|p| p.range == span) {
            continue;
        }
        result.push(ParagraphMark {
            fingerprint: fingerprint(new, span.clone()),
            range: span,
            ..mark.clone()
        });
    }
    result
}
/// Tracks sparse anchors through one or many edits without collecting every replacement.
struct Tracked {
    mark: ParagraphMark,
    first: usize,
    last: usize,
    dirty: bool,
}
pub(crate) struct Tracker(Vec<Tracked>);
impl Tracker {
    pub fn new(marks: &[ParagraphMark], text: &Rope) -> Self {
        Self(
            marks
                .iter()
                .map(|mark| Tracked {
                    mark: mark.clone(),
                    first: text.char_to_line(mark.range.start),
                    last: text.char_to_line(mark.range.end),
                    dirty: false,
                })
                .collect(),
        )
    }
    pub fn edit(&mut self, a: usize, b: usize, inserted: usize, first: usize, last: usize) {
        self.0.retain_mut(|tracked| {
            tracked.dirty |=
                first <= tracked.last.saturating_add(1) && last.saturating_add(1) >= tracked.first;
            let mark = &mut tracked.mark;
            let old = mark.range.clone();
            if a <= old.start && b >= old.end && inserted == 0 {
                return false;
            }
            let shift = |p: usize| p.saturating_add(inserted).saturating_sub(b - a);
            // Right affinity at the beginning preserves the original paragraph
            // when another paragraph is inserted before it. Splits retain the first part.
            let start = if old.start >= b {
                shift(old.start)
            } else if old.start >= a {
                a
            } else {
                old.start
            };
            let end = if old.end <= a {
                old.end
            } else if old.end >= b {
                shift(old.end)
            } else {
                a + inserted
            };
            mark.range = start..end.max(start);
            true
        });
    }
    pub fn finish(self, text: &Rope) -> Arc<Vec<ParagraphMark>> {
        let mut result: Vec<ParagraphMark> = Vec::with_capacity(self.0.len());
        for tracked in self.0 {
            let mut mark = tracked.mark;
            if !tracked.dirty {
                result.push(mark);
                continue;
            }
            let mut at = mark.range.start;
            // Deleting the first physical line can leave a blank line before the
            // surviving part. Keep that part's identity, without crossing its end.
            while at < mark.range.end && blank(text, text.char_to_line(at)) {
                let line = text.char_to_line(at);
                let next = text.line_to_char(line) + text.line(line).len_chars();
                if next <= at {
                    break;
                }
                at = next;
            }
            let Some(span) = range(text, at) else {
                continue;
            };
            if result.last().is_some_and(|p| p.range == span) {
                continue;
            }
            mark.fingerprint = fingerprint(text, span.clone());
            mark.range = span;
            result.push(mark);
        }
        Arc::new(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TextBuffer;
    fn section() -> ParagraphStyle {
        ParagraphStyle {
            role: ParagraphRole::Section,
            new_page: true,
            seed: Some(7),
        }
    }
    fn marks(b: &TextBuffer) -> Vec<ParagraphMark> {
        b.create_snapshot().paragraphs.as_ref().clone()
    }
    #[test]
    fn unicode_anchors_follow_prefix_split_merge_and_history() {
        let mut b =
            TextBuffer::from_string("Передмова\n\nРозділ перший\n\nРозділ другий\n\nКінець".into());
        let first = b.to_string().find("Розділ").unwrap();
        b.set_paragraph_style(
            b.create_snapshot().content.byte_to_char(first),
            Some(section()),
        )
        .unwrap();
        let second = b.to_string().find("Розділ другий").unwrap();
        b.set_paragraph_style(
            b.create_snapshot().content.byte_to_char(second),
            Some(section()),
        )
        .unwrap();
        let original = marks(&b);
        b.insert(0, "Їжак\n\n");
        assert_eq!(marks(&b)[0].id, original[0].id);
        assert_eq!(marks(&b)[0].range.start, original[0].range.start + 6);
        b.undo();
        assert_eq!(marks(&b), original);
        b.redo();
        let at = b.to_string().find(" перший").unwrap();
        b.insert(at, "\n\n");
        let split = marks(&b);
        assert_eq!(
            b.create_snapshot()
                .content
                .slice(split[0].range.clone())
                .to_string(),
            "Розділ"
        );
        assert_eq!(split[0].id, original[0].id);
        assert_eq!(split[1].id, original[1].id);
        b.undo();
        let before_merge = marks(&b);
        let a = b
            .create_snapshot()
            .content
            .char_to_byte(before_merge[0].range.end);
        let z = b
            .create_snapshot()
            .content
            .char_to_byte(before_merge[1].range.start);
        b.delete(a, z);
        assert_eq!(marks(&b).len(), 1);
        assert_eq!(marks(&b)[0].id, original[0].id);
        b.undo();
        assert_eq!(marks(&b), before_merge);
        b.redo();
        assert_eq!(marks(&b).len(), 1);
    }
    #[test]
    fn insertion_at_start_preserves_original_and_partial_deletion_keeps_survivor() {
        let mut b = TextBuffer::from_string("Назва\nпідназва\n\nТекст".into());
        b.set_paragraph_style(0, Some(section())).unwrap();
        let id = marks(&b)[0].id;
        b.insert(0, "Новий\n\n");
        let m = marks(&b)[0].clone();
        assert_eq!(m.id, id);
        assert_eq!(
            b.create_snapshot().content.slice(m.range).to_string(),
            "Назва\nпідназва"
        );
        let at = b.to_string().find("Назва").unwrap();
        b.delete(at, at + "Назва".len());
        assert_eq!(
            b.create_snapshot()
                .content
                .slice(marks(&b)[0].range.clone())
                .to_string(),
            "підназва"
        );
        assert_eq!(marks(&b)[0].id, id);
        validate(&b.create_snapshot().content, &marks(&b)).unwrap();
    }
    #[test]
    fn metadata_only_edits_are_undoable_and_transactions_restore_roles() {
        let mut b = TextBuffer::from_string("Заголовок\n\nТекст".into());
        b.set_paragraph_style(0, Some(section())).unwrap();
        let original = marks(&b);
        b.undo();
        assert!(marks(&b).is_empty());
        b.redo();
        assert_eq!(marks(&b), original);
        let result = b.try_transaction(|b| {
            b.set_paragraph_style(0, None)?;
            b.insert(0, "помилка");
            Err::<(), String>("rollback".into())
        });
        assert!(result.is_err());
        assert_eq!(marks(&b), original);
        assert!(b.to_string().starts_with("Заголовок"));
        b.transaction(|b| b.set_paragraph_style(0, None).unwrap());
        assert!(marks(&b).is_empty());
        b.undo();
        assert_eq!(marks(&b), original);
        b.undo();
        b.set_paragraph_style(0, Some(section())).unwrap();
        assert!(
            marks(&b)[0].id > original[0].id,
            "IDs cannot be recycled after undo"
        );
    }
    #[test]
    fn replace_all_rebases_roles_and_snapshot_commit_undo_restores_both() {
        let mut b = TextBuffer::from_string("кіт\n\nНазва кіт\n\nкіт\n\nІнша назва".into());
        b.set_paragraph_style(5, Some(section())).unwrap();
        let last = b.create_snapshot().content.len_chars() - 2;
        b.set_paragraph_style(last, Some(section())).unwrap();
        let before = b.create_snapshot();
        let plan = crate::replacement::plan(&before, "кіт", "їжачок", true, 0, || false)
            .unwrap()
            .unwrap();
        let mut worker = TextBuffer::from_snapshot(&before);
        worker.install_replacement(plan);
        assert!(b.commit_snapshot(
            before.revision,
            before.cursor_offset,
            worker.create_snapshot()
        ));
        let after = b.create_snapshot();
        validate(&after.content, &after.paragraphs).unwrap();
        assert_eq!(after.paragraphs[1].id, before.paragraphs[1].id);
        assert!(after.paragraphs[1].range.start > before.paragraphs[1].range.start);
        b.undo();
        assert_eq!(b.to_string(), before.content.to_string());
        assert_eq!(b.create_snapshot().paragraphs, before.paragraphs);
        b.redo();
        assert_eq!(b.create_snapshot().paragraphs, after.paragraphs);
        assert!(!b.commit_snapshot(
            before.revision,
            before.cursor_offset,
            worker.create_snapshot()
        ));
    }
    #[test]
    fn stale_or_ambiguous_metadata_is_rejected() {
        let mut b = TextBuffer::from_string("Один\n\nДва".into());
        b.set_paragraph_style(0, Some(section())).unwrap();
        let original = marks(&b);
        let mut other = TextBuffer::from_string("Інше\n\nДва".into());
        assert!(other.restore_paragraphs(original.clone()).is_err());
        let mut duplicate = original.clone();
        duplicate.push(original[0].clone());
        assert!(b.restore_paragraphs(duplicate).is_err());
        assert_eq!(marks(&b), original);
    }
    #[test]
    fn random_edits_never_produce_overlapping_or_stale_bindings() {
        let mut b =
            TextBuffer::from_string((0..30).map(|i| format!("Розділ {i}\nрядок\n\n")).collect());
        for at in (0..b.create_snapshot().content.len_chars()).step_by(19) {
            let _ = b.set_paragraph_style(at, Some(section()));
        }
        let mut seed = 91u64;
        for i in 0..500 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let snap = b.create_snapshot();
            let at = (seed >> 32) as usize % (snap.content.len_chars() + 1);
            let byte = snap.content.char_to_byte(at);
            if i % 3 == 0 && at < snap.content.len_chars() {
                b.delete(
                    byte,
                    snap.content
                        .char_to_byte((at + 3).min(snap.content.len_chars())),
                );
            } else {
                b.insert(byte, ["Ї", "\n\n", "", "\n"][i % 4]);
            }
            let snap = b.create_snapshot();
            validate(&snap.content, &snap.paragraphs).unwrap_or_else(|e| {
                panic!(
                    "{e}: step {i}, at {at}, source {:?}, marks {:?}",
                    snap.content.to_string(),
                    snap.paragraphs
                )
            });
            if i % 7 == 0 {
                b.undo();
                let snap = b.create_snapshot();
                validate(&snap.content, &snap.paragraphs).unwrap();
                b.redo();
            }
        }
    }
    #[test]
    fn rewritten_text_carries_roles_only_to_their_own_paragraphs() {
        let old = Rope::from_str("Вступ\n\nРозділ\n\nКінець\n");
        let mut b = TextBuffer::from_rope(old.clone());
        for at in [0, 7, 15] {
            b.set_paragraph_style(at, Some(section())).unwrap();
        }
        let roles = marks(&b);
        let starts = |text: &str| {
            let new = Rope::from_str(text);
            let carried = carry(&roles, &old, &new);
            validate(&new, &carried).unwrap();
            carried
                .iter()
                .map(|m| (m.id, m.range.start))
                .collect::<Vec<_>>()
        };
        assert_eq!(carry(&roles, &old, &old), roles);
        assert_eq!(
            starts("Вступ\n\nРозділ перший\n\nКінець\n"),
            [(1, 0), (2, 7), (3, 22)]
        );
        assert_eq!(
            starts("Нове\n\nВступ\n\nРозділ\n\nКінець\n"),
            [(1, 6), (2, 13), (3, 21)]
        );
        assert_eq!(starts("Вступ\n\nКінець\n"), [(1, 0), (3, 7)]);
        assert!(starts("Zovsim inshe").is_empty());
        assert!(starts("").is_empty());
    }
}
