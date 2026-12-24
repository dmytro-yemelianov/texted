//! Compact persistent identities for Unicode scalars. Consecutive allocations
//! occupy one span; snapshots and undo share the spans without copying text.
use ropey::Rope;
use serde::{Deserialize, Serialize};
use std::{ops::Range, sync::Arc};
#[derive(Clone, Debug)]
struct Span {
    end: usize,
    first: u64,
}
#[derive(Clone, Debug)]
pub struct CharacterIds {
    spans: Arc<Vec<Span>>,
    next: u64,
    len: usize,
}
/// Content-bound handwriting identities; never embedded in ordinary text files.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedCharacterIds {
    version: u8,
    chars: usize,
    next: u64,
    spans: Vec<(usize, u64)>,
    fingerprint: [u64; 2],
}
/// Stable non-cryptographic checksum, independent of Rope chunk boundaries.
/// Used to reject stale presentation metadata, not for authentication.
pub fn fingerprint(bytes: impl Iterator<Item = u8>) -> [u64; 2] {
    let mut a = 0xcbf29ce484222325u64;
    let mut b = 0x84222325cbf29ce4u64;
    for byte in bytes {
        a = (a ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        b = (b ^ u64::from(byte))
            .rotate_left(7)
            .wrapping_mul(0x9e3779b185ebca87);
    }
    [a, b]
}
impl SavedCharacterIds {
    pub fn restore(&self, text: &Rope) -> Result<CharacterIds, String> {
        let invalid = || "Invalid or stale handwriting metadata".to_owned();
        if self.version != 1
            || self.chars != text.len_chars()
            || self.next > u64::MAX / 2
            || self.spans.len() > self.chars
            || self.fingerprint != fingerprint(text.bytes())
        {
            return Err(invalid());
        }
        let mut start = 0;
        let mut ranges = Vec::with_capacity(self.spans.len());
        let mut spans = Vec::with_capacity(self.spans.len());
        for &(end, first) in &self.spans {
            if end <= start || end > self.chars {
                return Err(invalid());
            }
            let last = first
                .checked_add((end - start) as u64)
                .ok_or_else(invalid)?;
            if last > self.next {
                return Err(invalid());
            }
            ranges.push((first, last));
            spans.push(Span { end, first });
            start = end;
        }
        if start != self.chars {
            return Err(invalid());
        }
        ranges.sort_unstable();
        if ranges.windows(2).any(|pair| pair[0].1 > pair[1].0) {
            return Err(invalid());
        }
        Ok(CharacterIds {
            spans: Arc::new(spans),
            next: self.next,
            len: self.chars,
        })
    }
}
impl CharacterIds {
    /// Hashing runs on persistence workers, never in the input callback.
    pub fn archive(&self, text: &Rope) -> SavedCharacterIds {
        SavedCharacterIds {
            version: 1,
            chars: self.len,
            next: self.next,
            spans: self.spans.iter().map(|s| (s.end, s.first)).collect(),
            fingerprint: fingerprint(text.bytes()),
        }
    }

    pub fn new(len: usize) -> Self {
        Self {
            spans: Arc::new(if len == 0 {
                vec![]
            } else {
                vec![Span { end: len, first: 0 }]
            }),
            next: len as u64,
            len,
        }
    }
    pub fn get(&self, at: usize) -> Option<u64> {
        if at >= self.len {
            return None;
        }
        let i = self.spans.partition_point(|s| s.end <= at);
        let start = if i == 0 { 0 } else { self.spans[i - 1].end };
        Some(self.spans[i].first + (at - start) as u64)
    }
    pub fn replace(&self, removed: Range<usize>, inserted: usize) -> Self {
        let mut b = self.builder();
        b.keep(0..removed.start);
        b.insert(inserted);
        b.keep(removed.end..self.len);
        b.finish()
    }
    pub fn builder(&self) -> Builder<'_> {
        Builder {
            source: self,
            spans: Vec::new(),
            next: self.next,
            len: 0,
        }
    }
}
pub struct Builder<'a> {
    source: &'a CharacterIds,
    spans: Vec<Span>,
    next: u64,
    len: usize,
}
impl Builder<'_> {
    fn push(&mut self, first: u64, len: usize) {
        if len == 0 {
            return;
        }
        let previous_start = if self.spans.len() < 2 {
            0
        } else {
            self.spans[self.spans.len() - 2].end
        };
        if let Some(last) = self.spans.last_mut() {
            if last.first + (last.end - previous_start) as u64 == first {
                last.end += len;
                self.len += len;
                return;
            }
        }
        self.len += len;
        self.spans.push(Span {
            end: self.len,
            first,
        });
    }
    pub fn keep(&mut self, range: Range<usize>) {
        assert!(range.start <= range.end && range.end <= self.source.len);
        let mut i = self.source.spans.partition_point(|s| s.end <= range.start);
        let mut at = range.start;
        while at < range.end {
            let span = &self.source.spans[i];
            let start = if i == 0 {
                0
            } else {
                self.source.spans[i - 1].end
            };
            let end = span.end.min(range.end);
            self.push(span.first + (at - start) as u64, end - at);
            at = end;
            i += 1;
        }
    }
    pub fn insert(&mut self, len: usize) {
        let first = self.next;
        self.next += len as u64;
        self.push(first, len);
    }
    pub fn finish(self) -> CharacterIds {
        CharacterIds {
            spans: Arc::new(self.spans),
            next: self.next,
            len: self.len,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn large_untouched_text_is_one_span_and_typing_coalesces() {
        let mut ids = CharacterIds::new(10_000_000);
        for i in 0..100 {
            ids = ids.replace(50 + i..50 + i, 1);
        }
        assert_eq!(ids.spans.len(), 3);
        assert_eq!(ids.get(49), Some(49));
        assert_eq!(ids.get(150), Some(50));
        assert_eq!(ids.get(50), Some(10_000_000));
    }
}

#[cfg(test)]
mod integration_tests {
    use crate::TextBuffer;
    fn ids(b: &TextBuffer) -> Vec<u64> {
        let s = b.create_snapshot();
        (0..s.content.len_chars())
            .map(|i| s.character_ids.get(i).unwrap())
            .collect()
    }
    #[test]
    fn unicode_edits_history_rollback_and_background_commit_preserve_survivors() {
        let mut b = TextBuffer::from_string("мама їй".into());
        let original = ids(&b);
        let old = b.create_snapshot();
        b.insert(0, "Є\n");
        assert_eq!(&ids(&b)[2..], original.as_slice());
        assert_eq!(old.character_ids.get(0), Some(original[0]));
        b.delete(0, "Є\n".len());
        assert_eq!(ids(&b), original);
        assert!(b.undo());
        let prefixed = ids(&b);
        assert_eq!(&prefixed[2..], original.as_slice());
        assert!(b.redo());
        assert_eq!(ids(&b), original);
        b.replace_all("а", "ї");
        let replaced = ids(&b);
        for i in [0, 2, 4, 5, 6] {
            assert_eq!(replaced[i], original[i]);
        }
        for i in [1, 3] {
            assert!(!original.contains(&replaced[i]));
        }
        assert!(b.undo());
        assert_eq!(ids(&b), original);
        let before = b.create_snapshot();
        let mut work = TextBuffer::from_snapshot(&before);
        work.insert(0, "Ґ");
        let expected = ids(&work);
        assert!(b.commit_snapshot(
            before.revision,
            before.cursor_offset,
            work.create_snapshot()
        ));
        assert_eq!(ids(&b), expected);
        assert!(b.undo());
        assert_eq!(ids(&b), original);
        let result = b.try_transaction(|b| {
            b.insert(0, "інші");
            Err::<(), _>("cancel")
        });
        assert!(result.is_err());
        assert_eq!(ids(&b), original);
    }
    #[test]
    fn random_splices_keep_every_surviving_identity() {
        let mut b = TextBuffer::from_string("абвгґдеє".into());
        let mut state = 73u32;
        for _ in 0..400 {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            let old = b.create_snapshot();
            let before = ids(&b);
            let n = before.len();
            let at = state as usize % (n + 1);
            if state & 2 == 0 || n == 0 {
                b.insert(old.content.char_to_byte(at), "їй");
                let after = ids(&b);
                assert_eq!(&before[..at], &after[..at]);
                assert_eq!(&before[at..], &after[at + 2..]);
            } else if at < n {
                let end = (at + 2).min(n);
                b.delete(old.content.char_to_byte(at), old.content.char_to_byte(end));
                let after = ids(&b);
                assert_eq!(&before[..at], &after[..at]);
                assert_eq!(&before[end..], &after[at..]);
            }
            let after = ids(&b);
            let unique: std::collections::HashSet<_> = after.iter().collect();
            assert_eq!(unique.len(), after.len());
        }
    }
}

#[cfg(test)]
mod persistence_tests {
    use super::*;
    #[test]
    fn archive_retains_unicode_variants_and_next_allocation_after_restart() {
        let mut buffer = crate::TextBuffer::from_string("Її щастя".into());
        buffer.insert(0, "Ґ\n");
        buffer.delete(0, "Ґ".len());
        let snapshot = buffer.create_snapshot();
        let saved = snapshot.character_ids.archive(&snapshot.content);
        let mut fresh = crate::TextBuffer::from_rope(snapshot.content.clone());
        fresh.restore_character_ids(&saved).unwrap();
        assert_eq!(
            fresh
                .create_snapshot()
                .character_ids
                .archive(&snapshot.content),
            saved
        );
        buffer.insert(0, "Є");
        fresh.insert(0, "Є");
        let expected = buffer.create_snapshot();
        assert_eq!(
            fresh
                .create_snapshot()
                .character_ids
                .archive(&expected.content),
            expected.character_ids.archive(&expected.content)
        );
        assert!(fresh.undo());
        assert_eq!(
            fresh
                .create_snapshot()
                .character_ids
                .archive(&snapshot.content),
            saved
        );
    }
    #[test]
    fn rejects_stale_corrupt_overlapping_and_overflowing_archives() {
        let text = Rope::from_str("абвг");
        let saved = CharacterIds::new(4).archive(&text);
        assert!(saved.restore(&Rope::from_str("абвґ")).is_err());
        for spans in [
            vec![(0, 0)],
            vec![(5, 0)],
            vec![(3, 0)],
            vec![(2, 0), (4, 1)],
            vec![(4, u64::MAX)],
        ] {
            let mut bad = saved.clone();
            bad.spans = spans;
            assert!(bad.restore(&text).is_err());
        }
        let mut bad = saved.clone();
        bad.version = 2;
        assert!(bad.restore(&text).is_err());
        bad = saved;
        bad.next = u64::MAX;
        assert!(bad.restore(&text).is_err());
        let empty = Rope::new();
        let ids = CharacterIds::new(17).replace(0..17, 0);
        assert_eq!(ids.archive(&empty).restore(&empty).unwrap().next, 17);
    }
}
