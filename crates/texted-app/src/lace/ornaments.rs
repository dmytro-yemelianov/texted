//! Paragraph ornaments use full document lines, independently of viewport clipping.
//! Long lines and blank runs are scanned on a cancellable worker, never in a frame.
use super::{
    layer::{Row, Spot, SpotKind},
    service::DocumentKey,
};
use ropey::Rope;
use std::{
    ops::Range,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Condvar, Mutex,
    },
    thread::{self, JoinHandle},
};
use texted_buffer::BufferSnapshot;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Anchor {
    pub line: usize,
    pub col: usize,
    pub kind: SpotKind,
}

/// Project document anchors onto rows. A clipped anchor may start left of the view;
/// the painter clips its sprite, preserving both its position and chosen style.
pub fn project(
    anchors: &[Anchor],
    rows: &[Row],
    wrap_columns: Option<usize>,
    dividers: bool,
    flourishes: bool,
) -> Vec<Spot> {
    anchors
        .iter()
        .filter_map(|a| {
            if !match a.kind {
                SpotKind::Divider { .. } => dividers,
                SpotKind::Flourish => flourishes,
            } {
                return None;
            }
            let first = rows.iter().position(|r| r.line == a.line)?;
            if wrap_columns.is_some() && a.col < rows[first].start_col {
                return None;
            }
            let row = match a.kind {
                SpotKind::Divider { .. } => first,
                SpotKind::Flourish => rows
                    .iter()
                    .enumerate()
                    .skip(first)
                    .take_while(|(_, r)| r.line == a.line)
                    .filter(|(_, r)| r.start_col <= a.col)
                    .map(|(i, _)| i)
                    .last()
                    .unwrap_or(first),
            };
            // A wrapped continuation alone must not inherit a flourish above its start.
            // Horizontal clipping is allowed; the caller supplies all visible wraps, so
            // the painter clips a far-left anchor naturally.
            let (col, kind) = match (wrap_columns, a.kind) {
                (Some(columns), SpotKind::Divider { cells }) => {
                    // Reflow a rule to the wrap width, without measuring clipped rows.
                    let cells = usize::from(cells).min((columns / 2).clamp(6, 40));
                    (
                        a.col.min((columns / 2).saturating_sub(cells / 2)),
                        SpotKind::Divider {
                            cells: cells as u16,
                        },
                    )
                }
                _ => (a.col, a.kind),
            };
            Some(Spot { row, col, kind })
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Key {
    document: DocumentKey,
    lines: Range<usize>,
}
struct Request {
    key: Key,
    text: Rope,
    sequence: u64,
}
#[derive(Default)]
struct Slots {
    pending: Option<Request>,
    result: Option<(Key, Vec<Anchor>)>,
    stop: bool,
}
struct Shared {
    slots: Mutex<Slots>,
    wake: Condvar,
    sequence: AtomicU64,
}
pub struct Ornaments {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
    requested: Option<Key>,
}

/// (Trimmed width, leading whitespace). Cancellation bounds work even on one huge line.
fn measure(text: &Rope, line: usize, cancelled: &impl Fn() -> bool) -> Option<(usize, usize)> {
    let mut width = 0;
    let mut indent = 0;
    for (i, c) in text.line(line).chars().enumerate() {
        if i % 1024 == 0 && cancelled() {
            return None;
        }
        if !c.is_whitespace() {
            if width == 0 {
                indent = i;
            }
            width = i + 1;
        }
    }
    Some((width, indent))
}

fn scan(text: &Rope, lines: Range<usize>, cancelled: impl Fn() -> bool) -> Option<Vec<Anchor>> {
    let mut out = Vec::new();
    let mut above = if lines.start > 0 {
        measure(text, lines.start - 1, &cancelled)?.0
    } else {
        0
    };
    for line in lines.start..lines.end.min(text.len_lines()) {
        if cancelled() {
            return None;
        }
        let (width, indent) = measure(text, line, &cancelled)?;
        if line > 0 && width == 0 && above > 0 {
            for next in line + 1..text.len_lines() {
                if cancelled() {
                    return None;
                }
                let below = measure(text, next, &cancelled)?.0;
                if below > 0 {
                    let shorter = above.min(below);
                    let cells = (shorter / 2).clamp(6, 40);
                    out.push(Anchor {
                        line,
                        col: (shorter / 2).saturating_sub(cells / 2),
                        kind: SpotKind::Divider {
                            cells: cells as u16,
                        },
                    });
                    break;
                }
            }
        }
        if line > 0 && width > 0 && above == 0 {
            out.push(Anchor {
                line,
                col: indent,
                kind: SpotKind::Flourish,
            });
        }
        above = width;
    }
    (!cancelled()).then_some(out)
}

impl Ornaments {
    /// Cancel a hidden layer's scan and release its pending document snapshot.
    pub fn clear(&mut self) {
        if self.requested.take().is_some() {
            self.shared.sequence.fetch_add(1, Ordering::Relaxed);
            let mut slots = self.shared.slots.lock().unwrap();
            slots.pending = None;
            slots.result = None;
        }
    }
    pub fn new(changed: impl Fn() + Send + 'static) -> Self {
        let shared = Arc::new(Shared {
            slots: Mutex::new(Slots::default()),
            wake: Condvar::new(),
            sequence: AtomicU64::new(0),
        });
        let work = shared.clone();
        let worker = thread::spawn(move || loop {
            let request = {
                let mut slots = work.slots.lock().unwrap();
                while slots.pending.is_none() && !slots.stop {
                    slots = work.wake.wait(slots).unwrap();
                }
                if slots.stop {
                    return;
                }
                slots.pending.take().unwrap()
            };
            let cancelled = || work.sequence.load(Ordering::Relaxed) != request.sequence;
            if let Some(anchors) = scan(&request.text, request.key.lines.clone(), cancelled) {
                let mut slots = work.slots.lock().unwrap();
                if !slots.stop && !cancelled() {
                    slots.result = Some((request.key, anchors));
                    drop(slots);
                    changed();
                }
            }
        });
        Self {
            shared,
            worker: Some(worker),
            requested: None,
        }
    }
    pub fn update(
        &mut self,
        document: DocumentKey,
        snapshot: &BufferSnapshot,
        rows: &[Row],
    ) -> Vec<Anchor> {
        let lines = rows.first().map_or(0, |r| r.line)..rows.last().map_or(0, |r| r.line + 1);
        let key = Key { document, lines };
        let mut slots = self.shared.slots.lock().unwrap();
        if self.requested.as_ref() != Some(&key) {
            let sequence = self.shared.sequence.fetch_add(1, Ordering::Relaxed) + 1;
            slots.pending = Some(Request {
                key: key.clone(),
                text: snapshot.content.clone(),
                sequence,
            });
            self.requested = Some(key.clone());
            self.shared.wake.notify_one();
        }
        slots
            .result
            .as_ref()
            .filter(|(k, _)| k.document == key.document)
            // Keep overlapping anchors while new edge lines are measured after a scroll.
            .map_or_else(Vec::new, |(_, a)| {
                a.iter()
                    .filter(|a| key.lines.contains(&a.line))
                    .copied()
                    .collect()
            })
    }
}
impl Drop for Ornaments {
    fn drop(&mut self) {
        self.shared.sequence.fetch_add(1, Ordering::Relaxed);
        {
            let mut slots = self.shared.slots.lock().unwrap();
            slots.stop = true;
            slots.pending = None;
        }
        self.shared.wake.notify_one();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn anchors(text: &str, lines: Range<usize>) -> Vec<Anchor> {
        scan(&Rope::from_str(text), lines, || false).unwrap()
    }
    #[test]
    fn scrolling_preserves_document_positions_and_finds_paragraphs_outside_the_view() {
        let paragraph = "office staff first fifth lattice".repeat(4);
        let text = format!("{paragraph}\n\n\n\n{paragraph}");
        let all = anchors(&text, 0..5);
        assert_eq!(anchors(&text, 1..2), all[..1]);
        assert_eq!(anchors(&text, 4..5), all[1..]);
        let mut positions = Vec::new();
        for left in [0, 20, 50, 100] {
            let rows = [Row {
                line: 1,
                start_col: left,
                text: "",
            }];
            let found = project(&all, &rows, None, true, true);
            assert_eq!(found.len(), 1);
            assert_eq!(found[0].kind, SpotKind::Divider { cells: 40 });
            positions.push(found[0].col);
        }
        assert!(positions.iter().all(|c| *c == positions[0]));
        let rows = [Row {
            line: 1,
            start_col: 0,
            text: "",
        }];
        let wrapped = project(&all, &rows, Some(40), true, false);
        assert_eq!(
            wrapped[0],
            Spot {
                row: 0,
                col: 10,
                kind: SpotKind::Divider { cells: 20 }
            }
        );
    }
    #[test]
    fn clipped_short_lines_cannot_invent_blank_paragraphs() {
        let all = anchors("office staff\nx\noffice staff", 0..3);
        let clipped = [Row {
            line: 1,
            start_col: 10,
            text: "",
        }];
        assert!(project(&all, &clipped, None, true, true).is_empty());
    }
    #[test]
    fn flourish_uses_the_wrap_containing_its_first_letter_and_can_be_clipped_on_the_left() {
        let all = anchors("first\n\n    second paragraph", 0..3);
        let rows = [
            Row {
                line: 2,
                start_col: 0,
                text: "    ",
            },
            Row {
                line: 2,
                start_col: 4,
                text: "second",
            },
        ];
        let found = project(&all, &rows, Some(6), false, true);
        assert_eq!(
            found,
            [Spot {
                row: 1,
                col: 4,
                kind: SpotKind::Flourish
            }]
        );
        let clipped = [Row {
            line: 2,
            start_col: 6,
            text: "cond",
        }];
        assert!(project(&all, &clipped, Some(6), false, true).is_empty());
        let left = project(&all, &clipped, None, false, true);
        assert_eq!(left[0].col as isize - clipped[0].start_col as isize, -2);
        assert!(project(&all, &rows, None, false, false).is_empty());
    }
    #[test]
    fn scans_cancel_inside_long_lines_and_blank_runs() {
        use std::cell::Cell;
        for text in [
            "word".repeat(100_000),
            format!("first\n{}last", "\n".repeat(100_000)),
        ] {
            let polls = Cell::new(0);
            assert_eq!(
                scan(&Rope::from_str(&text), 0..2, || {
                    polls.set(polls.get() + 1);
                    polls.get() == 3
                }),
                None
            );
            assert_eq!(polls.get(), 3);
        }
    }
    #[test]
    fn worker_publishes_only_the_requested_document_revision_and_range() {
        let (send, recv) = std::sync::mpsc::channel();
        let mut worker = Ornaments::new(move || {
            let _ = send.send(());
        });
        let old = texted_buffer::TextBuffer::from_string("old ".repeat(100_000)).create_snapshot();
        let current =
            texted_buffer::TextBuffer::from_string("first\n\nsecond".into()).create_snapshot();
        let rows = [Row {
            line: 1,
            start_col: 0,
            text: "",
        }];
        worker.update(DocumentKey { id: 1, revision: 0 }, &old, &rows);
        let key = DocumentKey { id: 2, revision: 1 };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            let found = worker.update(key, &current, &rows);
            if !found.is_empty() {
                assert_eq!(found, anchors("first\n\nsecond", 1..2));
                break;
            }
            recv.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
                .unwrap();
        }
        assert!(worker
            .update(DocumentKey { revision: 2, ..key }, &current, &rows)
            .is_empty());
        worker.clear();
        let slots = worker.shared.slots.lock().unwrap();
        assert!(slots.pending.is_none() && slots.result.is_none());
    }
}
