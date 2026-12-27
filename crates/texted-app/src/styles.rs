//! The styles drawn by hand, as the caret and the selection meet them.
use crate::selection::{SelectionMode, SelectionState};
use std::ops::Range;
use suviy_hand::{
    signs::{self, Style},
    Over,
};
use texted_buffer::BufferSnapshot;

/// Longer lines and selections of more lines are not searched for signs.
const LONGEST: usize = 20_000;
const MOST_LINES: usize = 2_000;

type Pairs = Vec<(Style, Range<usize>)>;
/// What is selected of one line, without the gaps around it, or where the caret stands.
struct Part {
    line: usize,
    text: Vec<char>,
    range: Range<usize>,
    /// The styled stretches of the line, with their signs.
    pairs: Pairs,
}
impl Part {
    fn new(snap: &BufferSnapshot, line: usize, range: Range<usize>) -> Self {
        let whole = snap.line(line);
        let text: Vec<char> = if whole.len_chars() <= LONGEST {
            whole.chars().collect()
        } else {
            Vec::new()
        };
        let pairs = signs::pairs(&text);
        let range = range.start.min(text.len())..range.end.min(text.len());
        Self {
            line,
            text,
            range,
            pairs,
        }
    }
    /// The stretches the caret stands in or beside, or that the selection has a part of.
    fn met(&self) -> impl Iterator<Item = &(Style, Range<usize>)> {
        let Range { mut start, mut end } = self.range;
        let caret = start == end;
        // Signs in signs: the caret behind the outer one is beside the inner stretch too.
        while caret && start > 0 && self.sign_at(start - 1).is_some() {
            start -= 1;
        }
        while caret && self.sign_at(end).is_some() {
            end += 1;
        }
        self.pairs.iter().filter(move |(_, p)| {
            if caret {
                p.start <= end && start <= p.end
            } else {
                p.start < end && start < p.end
            }
        })
    }
    /// Whether all of it has a style.
    fn has(&self, style: Style) -> bool {
        self.met().any(|(s, p)| {
            // Hidden signs at the edges do not count.
            let words = p.start + 2..p.end - 2;
            let start = self.range.start.max(words.start);
            let end = self.range.end.min(words.end);
            *s == style
                && (self.range.is_empty()
                    || self.bare(self.range.start..start) && self.bare(end..self.range.end))
        })
    }
    /// Nothing but signs.
    fn bare(&self, range: Range<usize>) -> bool {
        range.into_iter().all(|at| self.sign_at(at).is_some())
    }
    fn sign_at(&self, at: usize) -> Option<Range<usize>> {
        let signs = |p: &Range<usize>| [p.start..p.start + 2, p.end - 2..p.end];
        let mut all = self.pairs.iter().flat_map(|(_, p)| signs(p));
        all.find(|sign| sign.contains(&at))
    }
    /// The word at the caret, or the styled stretch it stands beside.
    fn word(&self) -> Range<usize> {
        let at = self.range.start;
        let part = |c: &char| c.is_alphanumeric() || "'’ʼ-\u{301}".contains(*c);
        let before = self.text[..at].iter().rev().take_while(|c| part(c)).count();
        let after = self.text[at..].iter().take_while(|c| part(c)).count();
        if before + after > 0 {
            return at - before..at + after;
        }
        let beside = self.met().map(|(_, p)| p);
        let widest = beside.max_by_key(|p| p.len());
        widest.cloned().unwrap_or(at..at)
    }
}
fn parts(snap: &BufferSnapshot, selection: &SelectionState) -> Vec<Part> {
    match selection.mode {
        SelectionMode::Block => Vec::new(),
        SelectionMode::None => {
            let (line, col) = snap.offset_to_line_col(snap.cursor_offset);
            vec![Part::new(snap, line, col..col)]
        }
        SelectionMode::Stream => {
            let (a, b) = selection.offsets(snap);
            let (first, last) = (snap.offset_to_line_col(a), snap.offset_to_line_col(b));
            if last.0 - first.0 > MOST_LINES {
                return Vec::new();
            }
            let part = |line: usize| {
                let from = if line == first.0 { first.1 } else { 0 };
                let to = if line == last.0 { last.1 } else { usize::MAX };
                let mut part = Part::new(snap, line, from..to);
                let gap = |at: usize| part.text[at].is_whitespace();
                let Range { mut start, mut end } = part.range.clone();
                while start < end && gap(start) {
                    start += 1;
                }
                while start < end && gap(end - 1) {
                    end -= 1;
                }
                part.range = start..end;
                (start < end).then_some(part)
            };
            (first.0..=last.0).filter_map(part).collect()
        }
    }
}
/// The styles all of the selection has, or the word at the caret, a bit for each place in
/// `Style::ALL`; and whether any of it has one, so there is something to clear.
pub(crate) fn at(snap: &BufferSnapshot, selection: &SelectionState) -> (u16, bool) {
    let parts = parts(snap, selection);
    let on = |style: Style| !parts.is_empty() && parts.iter().all(|p| p.has(style));
    let styles = Style::ALL.iter().map(|s| s.0).filter(|&s| on(s));
    (
        styles.fold(0, |bits, s| bits | s.bit()),
        parts.iter().any(|p| p.met().any(|p| look(p.0))),
    )
}

/// Words above the line are more than a look, so they are not cleared with the others.
fn look(style: Style) -> bool {
    style != Style::Insert
}
/// Where words above the line begin when none are chosen for it: in the gap at the caret, or
/// over the struck out words that are selected or hold the caret. Gives the place, what to put
/// there and how many characters of it stay behind the caret.
pub(crate) fn opening(
    snap: &BufferSnapshot,
    selection: &SelectionState,
) -> Option<((usize, usize), String, usize)> {
    let parts = parts(snap, selection);
    let [part] = &parts[..] else { return None };
    let struck = [Over::Strike, Over::Scribble, Over::Crosses].map(Style::Over);
    let mut struck = struck.into_iter().chain([Style::Erase]);
    let caret = part.range.is_empty();
    if part.has(Style::Insert) {
        return None;
    }
    let mut at = part.range.start;
    if let Some(style) = struck.find(|&s| part.has(s)) {
        at = part.met().filter(|p| p.0 == style).map(|p| p.1.end).max()?;
        // Behind the signs of its other styles too.
        while let Some(sign) = part.sign_at(at) {
            at = sign.end;
        }
    } else {
        let word = |at: Option<usize>| {
            at.and_then(|at| part.text.get(at))
                .is_some_and(|c| c.is_alphanumeric())
        };
        // A whole word was meant.
        if !caret || word(at.checked_sub(1)) && word(Some(at)) {
            return None;
        }
    }
    let line_end = |c: &char| matches!(c, '\n' | '\r');
    let before = at > 0 && !part.text[at - 1].is_whitespace();
    let after = part.text.get(at).filter(|c| !line_end(c));
    let after = after.is_some_and(|c| c.is_alphanumeric() || part.sign_at(at).is_some());
    let [before, after] = [before, after].map(|gap| if gap { " " } else { "" });
    let back = 2 + after.len();
    Some(((part.line, at), format!("{before}{{{{}}}}{after}"), back))
}
/// Where signs for words above the line stand with nothing between them, around the caret.
pub(crate) fn unused(snap: &BufferSnapshot, selection: &SelectionState) -> Option<(usize, usize)> {
    let parts = parts(snap, selection);
    let part = parts.first().filter(|p| p.range.is_empty())?;
    let at = part.range.start.checked_sub(2)?;
    let signs = part.text.get(at..at + 4)?;
    (signs == ['{', '{', '}', '}']).then_some((part.line, at))
}

/// A change to two characters of a line: signs go in or out.
#[derive(Debug)]
pub(crate) struct Change {
    pub line: usize,
    pub col: usize,
    /// The sign to put there; none takes away the one that is there.
    pub sign: Option<&'static str>,
}
/// What gives the selection a style or takes it away, from the end of the text to its start.
/// No style takes all of them away. Also where the caret goes, if not with its letter.
pub(crate) fn changes(
    snap: &BufferSnapshot,
    selection: &SelectionState,
    style: Option<usize>,
) -> (Vec<Change>, Option<(usize, usize)>) {
    let style = match style.map(|at| Style::ALL.get(at)) {
        None => None,
        Some(Some(style)) => Some(style),
        Some(None) => return Default::default(),
    };
    let parts = parts(snap, selection);
    let away = style.is_none_or(|s| parts.iter().all(|p| p.has(s.0)));
    let mut changes = Vec::new();
    let mut caret = None;
    for part in &parts {
        let mut change = |col, sign| {
            changes.push(Change {
                line: part.line,
                col,
                sign,
            });
        };
        let mine = |p: &&(Style, Range<usize>)| style.map_or(look(p.0), |s| s.0 == p.0);
        let mut gone: Vec<Range<usize>> = part.met().filter(mine).map(|p| p.1.clone()).collect();
        if let (Some((_, _, [open, close])), false) = (style, away) {
            let mut range = part.range.clone();
            if range.is_empty() {
                range = part.word();
                if range.is_empty() {
                    continue;
                }
            } else if part.has(style.unwrap().0) {
                continue;
            } else {
                // A hidden sign may be selected by half: an opening one belongs to its words.
                if let Some(sign) = part.sign_at(range.start) {
                    let opens = part.pairs.iter().any(|(_, p)| p.start == sign.start);
                    range.start = if opens || range.start == sign.start {
                        sign.start
                    } else {
                        sign.end
                    };
                }
                if let Some(sign) = part.sign_at(range.end).filter(|s| s.start < range.end) {
                    let opens = part.pairs.iter().any(|(_, p)| p.start == sign.start);
                    range.end = if opens { sign.start } else { sign.end };
                }
                while range.start < range.end && part.text[range.start].is_whitespace() {
                    range.start += 1;
                }
                while range.start < range.end && part.text[range.end - 1].is_whitespace() {
                    range.end -= 1;
                }
                if range.start >= range.end {
                    continue;
                }
            }
            // What had the style already becomes one with it.
            for old in &gone {
                range = range.start.min(old.start)..range.end.max(old.end);
            }
            change(range.start, Some(*open));
            change(range.end, Some(*close));
            caret = Some((part.line, range.end));
        }
        for pair in gone.drain(..) {
            change(pair.start, None);
            change(pair.end - 2, None);
        }
    }
    if selection.mode != SelectionMode::None {
        caret = None;
    }
    // Where one goes and one comes, the old one goes first.
    changes.sort_by_key(|c| std::cmp::Reverse((c.line, c.col, c.sign.is_none())));
    (changes, caret)
}
/// Where a place in the text is after the changes. At a new sign, `inside` is towards the
/// words of a selection's start, and before the sign for its end.
pub(crate) fn moved(
    changes: &[Change],
    (line, col): (usize, usize),
    inside: bool,
) -> (usize, usize) {
    let mut now = col;
    for change in changes.iter().filter(|c| c.line == line) {
        match change.sign {
            Some(_) if change.col < col || change.col == col && inside => now += 2,
            None => now -= col.saturating_sub(change.col).min(2),
            _ => {}
        }
    }
    (line, now)
}
