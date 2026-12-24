//! Compact persistent identities for Unicode scalars. Consecutive allocations
//! occupy one span. Spans live in shared chunks, so an edit copies one chunk and
//! the chunk list, and snapshots and undo steps share everything else.
use ropey::Rope;
use serde::{Deserialize, Serialize};
use std::{ops::Range, sync::Arc};
/// Chunks are split above the maximum and joined to a neighbour below the minimum.
const MAX_CHUNK: usize = 256;
const MIN_CHUNK: usize = 64;
/// `end` is relative to the start of the span's chunk.
#[derive(Clone, Debug)]
struct Span {
    end: usize,
    first: u64,
}
/// `end` is the chunk's end in the whole text.
#[derive(Clone, Debug)]
struct Chunk {
    end: usize,
    spans: Arc<[Span]>,
}
#[derive(Clone, Debug)]
pub struct CharacterIds {
    chunks: Arc<[Chunk]>,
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
        let mut runs = Runs::default();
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
            runs.push(first, end - start);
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
            chunks: runs.chunks(0).into(),
            next: self.next,
            len: self.chars,
        })
    }
}
/// Consecutive (first identity, length) runs, joined where identities continue.
#[derive(Default)]
struct Runs(Vec<(u64, usize)>);
impl Runs {
    fn push(&mut self, first: u64, len: usize) {
        if len == 0 {
            return;
        }
        match self.0.last_mut() {
            Some((start, count)) if *start + *count as u64 == first => *count += len,
            _ => self.0.push((first, len)),
        }
    }
    /// Splits the runs into chunks for text beginning at `start`.
    fn chunks(&self, start: usize) -> Vec<Chunk> {
        let size = if self.0.len() <= MAX_CHUNK {
            MAX_CHUNK
        } else {
            MAX_CHUNK / 2
        };
        let mut at = start;
        self.0
            .chunks(size)
            .map(|runs| {
                let mut end = 0;
                let spans = runs
                    .iter()
                    .map(|&(first, len)| {
                        end += len;
                        Span { end, first }
                    })
                    .collect();
                at += end;
                Chunk { end: at, spans }
            })
            .collect()
    }
}
impl CharacterIds {
    /// Hashing runs on persistence workers, never in the input callback.
    pub fn archive(&self, text: &Rope) -> SavedCharacterIds {
        let mut end = 0;
        SavedCharacterIds {
            version: 1,
            chars: self.len,
            next: self.next,
            spans: self
                .runs()
                .0
                .into_iter()
                .map(|(first, len)| {
                    end += len;
                    (end, first)
                })
                .collect(),
            fingerprint: fingerprint(text.bytes()),
        }
    }

    pub fn new(len: usize) -> Self {
        let mut runs = Runs::default();
        runs.push(0, len);
        Self {
            chunks: runs.chunks(0).into(),
            next: len as u64,
            len,
        }
    }
    fn runs(&self) -> Runs {
        let mut runs = Runs::default();
        self.copy(0..self.len, &mut runs);
        runs
    }
    fn chunk_start(&self, index: usize) -> usize {
        index.checked_sub(1).map_or(0, |i| self.chunks[i].end)
    }
    fn copy(&self, range: Range<usize>, runs: &mut Runs) {
        let mut at = range.start;
        let mut index = self.chunks.partition_point(|c| c.end <= at);
        while at < range.end {
            let base = self.chunk_start(index);
            let spans = &self.chunks[index].spans;
            let mut i = spans.partition_point(|s| base + s.end <= at);
            while at < range.end && i < spans.len() {
                let start = base + if i == 0 { 0 } else { spans[i - 1].end };
                let end = (base + spans[i].end).min(range.end);
                runs.push(spans[i].first + (at - start) as u64, end - at);
                at = end;
                i += 1;
            }
            index += 1;
        }
    }
    pub fn get(&self, at: usize) -> Option<u64> {
        if at >= self.len {
            return None;
        }
        let index = self.chunks.partition_point(|c| c.end <= at);
        let at = at - self.chunk_start(index);
        let spans = &self.chunks[index].spans;
        let i = spans.partition_point(|s| s.end <= at);
        let start = if i == 0 { 0 } else { spans[i - 1].end };
        Some(spans[i].first + (at - start) as u64)
    }
    pub fn replace(&self, removed: Range<usize>, inserted: usize) -> Self {
        assert!(removed.start <= removed.end && removed.end <= self.len);
        // Rebuild only the chunks that touch the edit. The one ending where it starts is
        // included, so that typing extends the previous run.
        let mut low = self.chunks.partition_point(|c| c.end < removed.start);
        let mut high =
            (self.chunks.partition_point(|c| c.end <= removed.end) + 1).min(self.chunks.len());
        let build = |low: usize, high: usize| {
            let mut runs = Runs::default();
            self.copy(self.chunk_start(low)..removed.start, &mut runs);
            runs.push(self.next, inserted);
            self.copy(removed.end..self.chunk_start(high), &mut runs);
            runs
        };
        let mut runs = build(low, high);
        if runs.0.len() < MIN_CHUNK && high - low < self.chunks.len() {
            if high < self.chunks.len() {
                high += 1;
            } else {
                low -= 1;
            }
            runs = build(low, high);
        }
        let middle = runs.chunks(self.chunk_start(low));
        let chunks = self.chunks[..low]
            .iter()
            .cloned()
            .chain(middle)
            .chain(self.chunks[high..].iter().map(|chunk| Chunk {
                end: chunk.end - removed.len() + inserted,
                spans: chunk.spans.clone(),
            }))
            .collect::<Vec<_>>();
        Self {
            chunks: chunks.into(),
            next: self.next + inserted as u64,
            len: self.len - removed.len() + inserted,
        }
    }
    pub fn builder(&self) -> Builder<'_> {
        Builder {
            source: self,
            runs: Runs::default(),
            next: self.next,
            len: 0,
        }
    }
}
pub struct Builder<'a> {
    source: &'a CharacterIds,
    runs: Runs,
    next: u64,
    len: usize,
}
impl Builder<'_> {
    pub fn keep(&mut self, range: Range<usize>) {
        assert!(range.start <= range.end && range.end <= self.source.len);
        self.len += range.len();
        self.source.copy(range, &mut self.runs);
    }
    pub fn insert(&mut self, len: usize) {
        self.runs.push(self.next, len);
        self.next += len as u64;
        self.len += len;
    }
    pub fn finish(self) -> CharacterIds {
        CharacterIds {
            chunks: self.runs.chunks(0).into(),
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
        assert_eq!(ids.runs().0.len(), 3);
        assert_eq!(ids.get(49), Some(49));
        assert_eq!(ids.get(150), Some(50));
        assert_eq!(ids.get(50), Some(10_000_000));
    }
    /// Checks chunk bounds and sizes, and returns every identity by two routes.
    fn checked(ids: &CharacterIds) -> Vec<u64> {
        let mut start = 0;
        for chunk in ids.chunks.iter() {
            assert!((1..=MAX_CHUNK).contains(&chunk.spans.len()));
            assert_eq!(chunk.end - start, chunk.spans.last().unwrap().end);
            start = chunk.end;
        }
        assert_eq!(start, ids.len);
        let all: Vec<u64> = (0..ids.len).map(|i| ids.get(i).unwrap()).collect();
        let runs = ids.runs().0;
        assert!(runs
            .iter()
            .flat_map(|&(first, len)| first..first + len as u64)
            .eq(all.iter().copied()));
        all
    }
    #[test]
    fn chunked_edits_match_a_plain_list_of_identities() {
        let mut ids = CharacterIds::new(3000);
        let mut plain: Vec<u64> = (0..3000).collect();
        let mut state = 73u64;
        for step in 0..3000 {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let pick = (state >> 33) as usize;
            let at = pick % (plain.len() + 1);
            // Mostly scattered insertions, with a few removals that cross many chunks.
            let removed = match step % 100 {
                99 => 1500,
                n if n % 3 == 0 => 1,
                _ => 0,
            }
            .min(plain.len() - at);
            let inserted = pick % 4;
            let next = ids.next;
            ids = ids.replace(at..at + removed, inserted);
            plain.splice(at..at + removed, next..next + inserted as u64);
            if step % 50 == 49 {
                assert_eq!(checked(&ids), plain);
            }
        }
        ids = ids.replace(0..ids.len, 0);
        assert!(checked(&ids).is_empty() && ids.chunks.is_empty());
        assert_eq!(checked(&ids.replace(0..0, 2)).len(), 2);
    }
    #[test]
    fn an_edit_shares_almost_all_of_a_fragmented_document() {
        let mut ids = CharacterIds::new(20_000);
        for at in (0..20_000).rev().step_by(2) {
            ids = ids.replace(at..at, 1);
        }
        assert!(ids.chunks.len() > 50 && ids.chunks.len() < 20_000 / MIN_CHUNK);
        let edited = ids.replace(9_001..9_001, 1);
        let shared = edited
            .chunks
            .iter()
            .filter(|c| {
                ids.chunks
                    .iter()
                    .any(|old| Arc::ptr_eq(&c.spans, &old.spans))
            })
            .count();
        assert!(shared + 3 >= edited.chunks.len());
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
