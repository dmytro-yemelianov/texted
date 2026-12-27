//! Canonical editing and selection transitions. The buffer owner alone mutates the live model.
use crate::{
    commands::{DeleteUnit, EditorCommand, Motion, PointerKind},
    selection::{SelectionMode, SelectionState},
};
use texted_buffer::{word, BufferSnapshot, TextBuffer};
#[derive(Clone, Copy)]
enum DragAnchor {
    Character,
    Word {
        line: usize,
        start: usize,
        end: usize,
    },
    Line(usize),
}
pub struct EditorModel {
    visual_navigation: Option<crate::editor_typography::VisualNavigation>,
    pub buffer: TextBuffer,
    pub selection: SelectionState,
    drag: DragAnchor,
}
impl EditorModel {
    pub fn new(content: ropey::Rope) -> Self {
        Self {
            visual_navigation: None,
            buffer: TextBuffer::from_rope(content),
            selection: SelectionState::default(),
            drag: DragAnchor::Character,
        }
    }
    pub fn from_snapshot(snapshot: &BufferSnapshot, selection: SelectionState) -> Self {
        let mut result = Self::new(snapshot.content.clone());
        result.buffer = TextBuffer::from_snapshot(snapshot);
        result.selection = selection;
        result
    }
    pub fn estimated_work(&self, command: &EditorCommand) -> usize {
        if !matches!(
            command,
            EditorCommand::Insert(_) | EditorCommand::Write { .. } | EditorCommand::Delete { .. }
        ) {
            return 0;
        }
        let snap = self.buffer.create_snapshot();
        let selected = match self.selection.mode {
            SelectionMode::Block => {
                let (a, b, c, d) = self.selection.block();
                (b - a + 1).saturating_mul(d.saturating_sub(c).max(256))
            }
            SelectionMode::Stream => {
                let (a, b) = self.selection.offsets(&snap);
                b - a
            }
            _ => 0,
        };
        selected.saturating_add(match command {
            EditorCommand::Insert(text) | EditorCommand::Write { text, .. } => text
                .len()
                .saturating_mul(if self.selection.mode == SelectionMode::Block {
                    self.selection.block().1 - self.selection.block().0 + 1
                } else {
                    1
                }),
            _ => 0,
        })
    }
    pub fn apply(&mut self, command: EditorCommand) -> Result<(), String> {
        self.apply_cancellable(command, &|| false, &|_, _| {})
    }
    pub fn apply_cancellable(
        &mut self,
        command: EditorCommand,
        cancelled: &impl Fn() -> bool,
        progress: &impl Fn(usize, usize),
    ) -> Result<(), String> {
        if cancelled() {
            return Err("Operation cancelled".into());
        }
        if !matches!(command, EditorCommand::MoveVisual { .. }) {
            if let Some(nav) = &mut self.visual_navigation {
                nav.reset_goal();
            }
        }
        match command {
            EditorCommand::Insert(text) => self.insert(&text, 0, cancelled, progress)?,
            EditorCommand::Write { text, pace } => self.insert(&text, pace, cancelled, progress)?,
            EditorCommand::Delete { backward, unit } => {
                self.delete(backward, unit, cancelled, progress)?
            }
            EditorCommand::Move {
                motion,
                extend,
                block,
            } => self.move_cursor(motion, extend, block),
            EditorCommand::MoveVisual {
                motion,
                extend,
                config,
                typography,
            } => {
                let nav = self.visual_navigation.get_or_insert_with(|| {
                    crate::editor_typography::VisualNavigation::new(typography)
                });
                let snap = self.buffer.create_snapshot();
                let (line, col) = nav.target(&snap, config, typography, motion);
                if extend {
                    if self.selection.mode != SelectionMode::Stream {
                        self.selection = self.current_caret();
                        self.selection.mode = SelectionMode::Stream;
                    }
                } else {
                    self.selection.mode = SelectionMode::None;
                }
                self.buffer
                    .set_cursor_offset(snap.line_col_to_offset(line, col));
                if extend {
                    self.selection.extend(line, col);
                }
            }
            EditorCommand::SelectLiteral { query } => {
                if query.is_empty() || query.chars().count() > 256 {
                    return Err("Invalid diary search query".into());
                }
                let snap = self.buffer.create_snapshot();
                let (a, b) = crate::journal::find_range(&snap.content.to_string(), &query)
                    .ok_or("The diary match is no longer in this document")?;
                if cancelled() {
                    return Err("Operation cancelled".into());
                }
                let (sl, sc) = snap.offset_to_line_col(a);
                let (el, ec) = snap.offset_to_line_col(b);
                self.selection = SelectionState {
                    mode: SelectionMode::Stream,
                    anchor_line: sl,
                    anchor_col: sc,
                    active_line: el,
                    active_col: ec,
                };
                self.buffer.set_cursor_offset(b);
            }
            EditorCommand::SelectAll => {
                let snap = self.buffer.create_snapshot();
                let (l, c) = snap.offset_to_line_col(snap.total_bytes);
                self.selection = SelectionState {
                    mode: SelectionMode::Stream,
                    anchor_line: 0,
                    anchor_col: 0,
                    active_line: l,
                    active_col: c,
                };
                self.buffer.set_cursor_offset(snap.total_bytes);
            }
            EditorCommand::ClearSelection => self.selection.mode = SelectionMode::None,
            EditorCommand::ToggleBlock => {
                if self.selection.mode == SelectionMode::Block {
                    self.selection.mode = SelectionMode::None;
                } else {
                    self.selection = self.current_caret();
                    self.selection.mode = SelectionMode::Block;
                }
            }
            EditorCommand::Undo => {
                self.buffer.undo();
                self.selection.mode = SelectionMode::None;
            }
            EditorCommand::Redo => {
                self.buffer.redo();
                self.selection.mode = SelectionMode::None;
            }
            EditorCommand::Pointer {
                line,
                col,
                kind,
                extend,
                block,
            } => self.pointer(line, col, kind, extend, block),
            EditorCommand::Drag { line, col } => self.drag_to(line, col),
            EditorCommand::SelectOffsets {
                revision,
                start,
                end,
            } => {
                if revision != self.buffer.create_snapshot().revision {
                    return Err("Selection skipped: document changed".into());
                }
                self.select_offsets(start, end);
            }
            EditorCommand::DuplicateLines => self.duplicate_lines(),
            EditorCommand::MoveLines { up } => self.move_lines(up),
            EditorCommand::Sign(style) => self.sign(Some(style)),
            EditorCommand::ClearSigns => self.sign(None),
            EditorCommand::TrimTrailingWhitespace => self.trim_trailing_whitespace(),
            EditorCommand::SetSelection(selection) => {
                self.selection = selection;
                let snap = self.buffer.create_snapshot();
                self.buffer.set_cursor_offset(
                    snap.line_col_to_offset(selection.active_line, selection.active_col),
                );
            }
        }
        if cancelled() {
            return Err("Operation cancelled".into());
        }
        Ok(())
    }
    /// Whole lines under the caret or selection; a selection ending at a line start stops before it.
    fn touched_lines(&self) -> (usize, usize) {
        let snap = self.buffer.create_snapshot();
        match self.selection.mode {
            SelectionMode::Stream => {
                let (a, b) = self.selection.offsets(&snap);
                let (first, _) = snap.offset_to_line_col(a);
                let (last, col) = snap.offset_to_line_col(b);
                (
                    first,
                    if b > a && col == 0 && last > first {
                        last - 1
                    } else {
                        last
                    },
                )
            }
            SelectionMode::Block => {
                let (a, b, _, _) = self.selection.block();
                (a, b.min(snap.total_lines - 1))
            }
            SelectionMode::None => {
                let (line, _) = snap.offset_to_line_col(snap.cursor_offset);
                (line, line)
            }
        }
    }
    /// Moves the caret, or the selection, by whole lines after a line edit.
    fn follow_lines(&mut self, caret: (usize, usize), delta: isize) {
        let shift = |line: usize| line.saturating_add_signed(delta);
        let (line, col) = if self.selection.mode == SelectionMode::None {
            (shift(caret.0), caret.1)
        } else {
            self.selection.anchor_line = shift(self.selection.anchor_line);
            self.selection.active_line = shift(self.selection.active_line);
            (self.selection.active_line, self.selection.active_col)
        };
        let snap = self.buffer.create_snapshot();
        self.buffer
            .set_cursor_offset(snap.line_col_to_offset(line, col));
    }
    fn duplicate_lines(&mut self) {
        let snap = self.buffer.create_snapshot();
        let caret = snap.offset_to_line_col(snap.cursor_offset);
        let (first, last) = self.touched_lines();
        let start = snap.line_col_to_offset(first, 0);
        let end = snap.line_col_to_offset(last, usize::MAX);
        let copy = format!("\n{}", snap.content.byte_slice(start..end));
        self.buffer.transaction(|buffer| buffer.insert(end, &copy));
        self.follow_lines(caret, (last - first + 1) as isize);
    }
    fn move_lines(&mut self, up: bool) {
        let snap = self.buffer.create_snapshot();
        let caret = snap.offset_to_line_col(snap.cursor_offset);
        let (first, last) = self.touched_lines();
        if (up && first == 0) || (!up && last + 1 >= snap.total_lines) {
            return;
        }
        let (low, high) = if up {
            (first - 1, last)
        } else {
            (first, last + 1)
        };
        let mut lines: Vec<String> = (low..=high).map(|l| snap.line(l).to_string()).collect();
        if up {
            lines.rotate_left(1);
        } else {
            lines.rotate_right(1);
        }
        let start = snap.line_col_to_offset(low, 0);
        let end = snap.line_col_to_offset(high, usize::MAX);
        let text = lines.join("\n");
        self.buffer.transaction(|buffer| {
            buffer.delete(start, end);
            buffer.insert(start, &text);
        });
        self.follow_lines(caret, if up { -1 } else { 1 });
    }
    /// Gives the selection or the word at the caret a style by its place in `Style::ALL`, or
    /// takes it away if all of it has the style. No style takes every one away.
    fn sign(&mut self, style: Option<usize>) {
        let snap = self.buffer.create_snapshot();
        let above = suviy_hand::signs::Style::Insert;
        if style.is_some_and(|at| {
            suviy_hand::signs::Style::ALL
                .get(at)
                .is_some_and(|s| s.0 == above)
        }) {
            if let Some((line, col)) = crate::styles::unused(&snap, &self.selection) {
                let at = |col| snap.line_col_to_offset(line, col);
                self.buffer.delete(at(col), at(col + 4));
                return;
            }
            if let Some(((line, col), signs, back)) = crate::styles::opening(&snap, &self.selection)
            {
                let at = snap.line_col_to_offset(line, col);
                self.selection.mode = SelectionMode::None;
                self.buffer.insert(at, &signs);
                self.buffer.set_cursor_offset(at + signs.len() - back);
                return;
            }
        }
        let (changes, caret) = crate::styles::changes(&snap, &self.selection, style);
        if changes.is_empty() {
            return;
        }
        self.buffer.transaction(|buffer| {
            // Bottom-up, so the snapshot's offsets stay valid for what is above.
            for change in &changes {
                let at = |col| snap.line_col_to_offset(change.line, col);
                match change.sign {
                    Some(sign) => {
                        buffer.insert(at(change.col), sign);
                    }
                    None => {
                        buffer.delete(at(change.col), at(change.col + 2));
                    }
                }
            }
        });
        let now = self.buffer.create_snapshot();
        let place = |offset: usize, inside: bool| {
            let at = snap.offset_to_line_col(offset);
            let (line, col) = crate::styles::moved(&changes, at, inside);
            now.line_col_to_offset(line, col)
        };
        if self.selection.mode == SelectionMode::Stream {
            let (a, b) = self.selection.offsets(&snap);
            self.select_offsets(place(a, true), place(b, false));
        } else {
            // Behind a word that got a style, where writing goes on.
            let caret = caret.map(|(line, col)| snap.line_col_to_offset(line, col));
            let at = place(caret.unwrap_or(snap.cursor_offset), caret.is_some());
            self.buffer.set_cursor_offset(at);
        }
    }
    /// Spaces and tabs only, so a raw `\r` before a newline is kept.
    fn trim_trailing_whitespace(&mut self) {
        let snap = self.buffer.create_snapshot();
        let caret = snap.offset_to_line_col(snap.cursor_offset);
        self.buffer.transaction(|buffer| {
            // Bottom-up, so the snapshot's offsets stay valid for the lines above.
            for line in (0..snap.total_lines).rev() {
                let text = snap.line(line);
                let len = text.len_chars();
                let mut keep = len;
                while keep > 0 && matches!(text.char(keep - 1), ' ' | '\t') {
                    keep -= 1;
                }
                if keep < len {
                    buffer.delete(
                        snap.line_col_to_offset(line, keep),
                        snap.line_col_to_offset(line, len),
                    );
                }
            }
        });
        self.selection.mode = SelectionMode::None;
        let snap = self.buffer.create_snapshot();
        self.buffer
            .set_cursor_offset(snap.line_col_to_offset(caret.0, caret.1));
    }
    fn current_caret(&self) -> SelectionState {
        let s = self.buffer.create_snapshot();
        let (l, c) = s.offset_to_line_col(s.cursor_offset);
        SelectionState::caret(l, c)
    }
    pub fn select_offsets(&mut self, start: usize, end: usize) {
        let snap = self.buffer.create_snapshot();
        let (sl, sc) = snap.offset_to_line_col(start);
        let (el, ec) = snap.offset_to_line_col(end);
        self.selection = SelectionState {
            mode: SelectionMode::Stream,
            anchor_line: sl,
            anchor_col: sc,
            active_line: el,
            active_col: ec,
        };
        self.buffer.set_cursor_offset(end);
    }
    fn insert(
        &mut self,
        text: &str,
        pace: u8,
        cancelled: &impl Fn() -> bool,
        progress: &impl Fn(usize, usize),
    ) -> Result<(), String> {
        let snap = self.buffer.create_snapshot();
        if text.len() > texted_buffer::replacement::MAX_GENERATED_GROWTH {
            return Err("Insertion exceeds 128 MiB capacity".into());
        }
        if self.selection.mode == SelectionMode::Block {
            let mut edited = Self::from_snapshot(&snap, self.selection);
            edited.block_edit(
                if text == "\n" { "" } else { text },
                false,
                false,
                cancelled,
                progress,
            )?;
            if text == "\n" {
                edited.buffer.insert(edited.buffer.cursor_offset(), text);
                edited.selection.mode = SelectionMode::None;
            }
            let result = edited.buffer.create_snapshot();
            if !result.content.is_instance(&snap.content) {
                self.buffer
                    .commit_snapshot(snap.revision, snap.cursor_offset, result);
            } else {
                self.buffer.set_cursor_offset(result.cursor_offset);
            }
            self.selection = edited.selection;
            return Ok(());
        }
        let (a, b) = self.selection.offsets(&snap);
        if self.selection.mode == SelectionMode::Stream && a < b {
            self.buffer.transaction(|buffer| {
                buffer.delete(a, b);
                buffer.insert_at_pace(a, text, pace);
            });
        } else {
            self.buffer
                .insert_at_pace(self.buffer.cursor_offset(), text, pace);
        }
        self.selection.mode = SelectionMode::None;
        Ok(())
    }
    fn delete(
        &mut self,
        backward: bool,
        unit: DeleteUnit,
        cancelled: &impl Fn() -> bool,
        progress: &impl Fn(usize, usize),
    ) -> Result<(), String> {
        if self.selection.mode == SelectionMode::Block {
            return self.block_edit("", true, backward, cancelled, progress);
        }
        if self.selection.mode == SelectionMode::Stream {
            let s = self.buffer.create_snapshot();
            let (a, b) = self.selection.offsets(&s);
            if a < b {
                self.buffer.delete(a, b);
                self.selection.mode = SelectionMode::None;
                return Ok(());
            }
        }
        match (backward, unit) {
            (true, DeleteUnit::Character) => self.buffer.backspace(),
            (false, DeleteUnit::Character) => self.buffer.delete_forward(),
            (true, DeleteUnit::Word) => self.buffer.delete_word_left(),
            (false, DeleteUnit::Word) => self.buffer.delete_word_right(),
            (true, DeleteUnit::Line) => self.buffer.delete_to_line_start(),
            (false, DeleteUnit::Line) => self.buffer.delete_to_line_end(),
        }
        self.selection.mode = SelectionMode::None;
        Ok(())
    }
    fn block_edit(
        &mut self,
        text: &str,
        deleting: bool,
        backward: bool,
        cancelled: &impl Fn() -> bool,
        progress: &impl Fn(usize, usize),
    ) -> Result<(), String> {
        let (a, b, c, d) = self.selection.block();
        let capacity = self
            .buffer
            .total_bytes()
            .saturating_add(texted_buffer::replacement::MAX_GENERATED_GROWTH);
        if c > capacity
            || text
                .len()
                .checked_mul(b.saturating_sub(a).saturating_add(1))
                .is_none_or(|n| n > capacity)
        {
            return Err("Block edit exceeds generated-text capacity".into());
        }
        let max = b.min(self.buffer.total_lines() - 1);
        if a > max {
            return Ok(());
        }
        let (from, to) = if deleting && c == d {
            if backward {
                (c.saturating_sub(1), c)
            } else {
                (c, c.saturating_add(1))
            }
        } else {
            (c, d)
        };
        let snapshot = self.buffer.create_snapshot();
        let mut predicted = snapshot.total_bytes;
        for line in a..=max {
            if cancelled() {
                return Err("Operation cancelled".into());
            }
            let start = snapshot.line_col_to_offset(line, from);
            let end = snapshot.line_col_to_offset(line, to);
            let padding = if text.is_empty() {
                0
            } else {
                from.saturating_sub(snapshot.line(line).len_chars())
            };
            predicted = predicted
                .saturating_sub(end - start)
                .checked_add(padding)
                .and_then(|n| n.checked_add(text.len()))
                .ok_or("Block edit exceeds generated-text capacity")?;
            if predicted > capacity {
                return Err("Block edit exceeds generated-text capacity".into());
            }
        }
        self.buffer.try_transaction(|buffer| {
            for (index, line) in (a..=max).rev().enumerate() {
                if cancelled() {
                    return Err("Operation cancelled".to_owned());
                }
                buffer.block_delete(line, line, from, to);
                if !text.is_empty() {
                    buffer.block_insert(line, line, from, text);
                }
                if index % 64 == 0 {
                    progress(index + 1, max - a + 1);
                }
            }
            Ok(())
        })?;
        let col = from + text.chars().count();
        self.selection = SelectionState {
            mode: SelectionMode::Block,
            anchor_line: a,
            active_line: max,
            anchor_col: col,
            active_col: col,
        };
        let snap = self.buffer.create_snapshot();
        self.buffer
            .set_cursor_offset(snap.line_col_to_offset(a, col));
        Ok(())
    }
    fn move_cursor(&mut self, motion: Motion, extend: bool, block: bool) {
        let before = self.current_caret();
        let virtual_col = if block && self.selection.mode == SelectionMode::Block {
            self.selection.active_col
        } else {
            before.active_col
        };
        if extend {
            let mode = if block {
                SelectionMode::Block
            } else {
                SelectionMode::Stream
            };
            if self.selection.mode != mode {
                self.selection = before;
                self.selection.mode = mode;
            }
        } else if self.selection.mode == SelectionMode::Stream
            && matches!(motion, Motion::Left | Motion::Right)
        {
            let snap = self.buffer.create_snapshot();
            let (a, b) = self.selection.offsets(&snap);
            self.buffer
                .set_cursor_offset(if motion == Motion::Left { a } else { b });
            self.selection.mode = SelectionMode::None;
            return;
        } else {
            self.selection.mode = SelectionMode::None;
        }
        match motion {
            Motion::Left => self.buffer.move_cursor_left(),
            Motion::Right => self.buffer.move_cursor_right(),
            Motion::Up => self.buffer.move_cursor_up(),
            Motion::Down => self.buffer.move_cursor_down(),
            Motion::LineStart => self.buffer.move_cursor_home(),
            Motion::LineEnd => self.buffer.move_cursor_end(),
            Motion::DocumentStart => self.buffer.set_cursor_offset(0),
            Motion::DocumentEnd => self.buffer.set_cursor_offset(self.buffer.total_bytes()),
            Motion::WordLeft => self.buffer.move_word_left(),
            Motion::WordRight => self.buffer.move_word_right(),
            Motion::Rows(delta) => {
                for _ in 0..delta.unsigned_abs() {
                    if delta < 0 {
                        self.buffer.move_cursor_up()
                    } else {
                        self.buffer.move_cursor_down()
                    }
                }
            }
        }
        if extend {
            let pos = self.current_caret();
            self.selection.extend(
                pos.active_line,
                if block {
                    match motion {
                        Motion::Left => virtual_col.saturating_sub(1),
                        Motion::Right => virtual_col.saturating_add(1),
                        Motion::Up | Motion::Down | Motion::Rows(_) => virtual_col,
                        _ => pos.active_col,
                    }
                } else {
                    pos.active_col
                },
            );
        }
    }
    fn line_edge(snap: &BufferSnapshot, line: usize) -> (usize, usize) {
        if line + 1 < snap.total_lines {
            (line + 1, 0)
        } else {
            (line, snap.line(line).len_chars())
        }
    }
    fn pointer(&mut self, line: usize, col: usize, kind: PointerKind, extend: bool, block: bool) {
        let snap = self.buffer.create_snapshot();
        let line = line.min(snap.total_lines - 1);
        self.drag = DragAnchor::Character;
        if block {
            self.selection = SelectionState::caret(line, col);
            self.selection.mode = SelectionMode::Block;
        } else {
            match kind {
                PointerKind::Word => {
                    let b = word::bounds(snap.line(line), col);
                    self.selection = SelectionState {
                        mode: SelectionMode::Stream,
                        anchor_line: line,
                        anchor_col: b.start,
                        active_line: line,
                        active_col: b.end,
                    };
                    self.drag = DragAnchor::Word {
                        line,
                        start: b.start,
                        end: b.end,
                    };
                }
                PointerKind::Line => {
                    let (l, c) = Self::line_edge(&snap, line);
                    self.selection = SelectionState {
                        mode: SelectionMode::Stream,
                        anchor_line: line,
                        anchor_col: 0,
                        active_line: l,
                        active_col: c,
                    };
                    self.drag = DragAnchor::Line(line);
                }
                PointerKind::Character => {
                    if extend {
                        if self.selection.mode != SelectionMode::Stream {
                            self.selection = self.current_caret();
                            self.selection.mode = SelectionMode::Stream;
                        }
                        self.selection.extend(line, col);
                    } else {
                        self.selection = SelectionState::caret(line, col);
                    }
                }
            }
        }
        self.buffer.set_cursor_offset(
            snap.line_col_to_offset(self.selection.active_line, self.selection.active_col),
        );
    }
    fn drag_to(&mut self, line: usize, col: usize) {
        let snap = self.buffer.create_snapshot();
        let line = line.min(snap.total_lines - 1);
        match self.drag {
            DragAnchor::Character => {
                if self.selection.mode != SelectionMode::Block {
                    self.selection.mode = SelectionMode::Stream;
                }
                self.selection.extend(line, col);
            }
            DragAnchor::Word {
                line: anchor,
                start,
                end,
            } => {
                let b = word::bounds(snap.line(line), col);
                self.selection.mode = SelectionMode::Stream;
                if (line, col) > (anchor, end) {
                    self.selection.anchor_line = anchor;
                    self.selection.anchor_col = start;
                    self.selection.extend(line, b.end);
                } else if (line, col) < (anchor, start) {
                    self.selection.anchor_line = anchor;
                    self.selection.anchor_col = end;
                    self.selection.extend(line, b.start);
                } else {
                    self.selection.anchor_line = anchor;
                    self.selection.anchor_col = start;
                    self.selection.extend(anchor, end);
                }
            }
            DragAnchor::Line(anchor) => {
                self.selection.mode = SelectionMode::Stream;
                if line >= anchor {
                    self.selection.anchor_line = anchor;
                    self.selection.anchor_col = 0;
                    let (l, c) = Self::line_edge(&snap, line);
                    self.selection.extend(l, c);
                } else {
                    let (l, c) = Self::line_edge(&snap, anchor);
                    self.selection.anchor_line = l;
                    self.selection.anchor_col = c;
                    self.selection.extend(line, 0);
                }
            }
        }
        self.buffer.set_cursor_offset(
            snap.line_col_to_offset(self.selection.active_line, self.selection.active_col),
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn block_navigation_keeps_virtual_columns_across_short_lines() {
        let mut model = EditorModel::new(ropey::Rope::from_str(
            "123456
x
123456",
        ));
        model
            .apply(EditorCommand::SetSelection(SelectionState {
                mode: SelectionMode::Block,
                anchor_line: 0,
                active_line: 0,
                anchor_col: 5,
                active_col: 5,
            }))
            .unwrap();
        for _ in 0..2 {
            model
                .apply(EditorCommand::Move {
                    motion: Motion::Down,
                    extend: true,
                    block: true,
                })
                .unwrap();
        }
        assert_eq!(
            (model.selection.active_line, model.selection.active_col),
            (2, 5)
        );
        model
            .apply(EditorCommand::Move {
                motion: Motion::Left,
                extend: true,
                block: true,
            })
            .unwrap();
        assert_eq!(model.selection.active_col, 4);
    }
    #[test]
    fn block_enter_is_one_undo_transaction() {
        let mut model = EditorModel::new(ropey::Rope::from_str(
            "one
two",
        ));
        let original = model.buffer.create_snapshot();
        model.selection = SelectionState {
            mode: SelectionMode::Block,
            anchor_line: 0,
            active_line: 1,
            anchor_col: 1,
            active_col: 2,
        };
        model
            .apply(EditorCommand::Insert(
                "
"
                .into(),
            ))
            .unwrap();
        assert!(model.buffer.undo());
        assert!(model
            .buffer
            .create_snapshot()
            .content
            .is_instance(&original.content));
        assert!(!model.buffer.undo());
    }
    #[test]
    fn replacing_stream_selection_is_one_undo_and_subsequent_typing_groups() {
        let mut e = EditorModel::new(ropey::Rope::from_str("їжак"));
        e.select_offsets(0, 8);
        e.apply(EditorCommand::Insert("a".into())).unwrap();
        e.apply(EditorCommand::Insert("b".into())).unwrap();
        assert_eq!(e.buffer.to_string(), "ab");
        e.apply(EditorCommand::Undo).unwrap();
        assert_eq!(e.buffer.to_string(), "їжак");
    }
    #[test]
    fn block_replacement_is_atomic_and_padding_is_preserved() {
        let mut e = EditorModel::new(ropey::Rope::from_str("abc\nx\nabc"));
        e.selection = SelectionState {
            mode: SelectionMode::Block,
            anchor_line: 0,
            active_line: 2,
            anchor_col: 1,
            active_col: 3,
        };
        e.apply(EditorCommand::Insert("ї".into())).unwrap();
        assert_eq!(e.buffer.to_string(), "aї\nxї\naї");
        assert!(e.buffer.undo());
        assert_eq!(e.buffer.to_string(), "abc\nx\nabc");
        assert!(!e.buffer.undo());
    }
    #[test]
    fn cancelled_block_delete_leaves_the_model_unchanged() {
        let mut e = EditorModel::new(ropey::Rope::from_str("abc\nabc\nabc"));
        e.selection = SelectionState {
            mode: SelectionMode::Block,
            anchor_line: 0,
            active_line: 2,
            anchor_col: 1,
            active_col: 2,
        };
        let original = e.buffer.create_snapshot();
        // Progress is reported after the first line changes, so this cancels mid-edit.
        let edited = std::cell::Cell::new(false);
        let result = e.apply_cancellable(
            EditorCommand::Delete {
                backward: true,
                unit: DeleteUnit::Character,
            },
            &|| edited.get(),
            &|_, _| edited.set(true),
        );
        assert!(result.is_err());
        assert_eq!(e.buffer.to_string(), "abc\nabc\nabc");
        assert!(e
            .buffer
            .create_snapshot()
            .content
            .is_instance(&original.content));
        assert!(!e.buffer.undo());
    }
    fn caret_at(e: &mut EditorModel, line: usize, col: usize) {
        e.apply(EditorCommand::SetSelection(SelectionState::caret(
            line, col,
        )))
        .unwrap();
    }
    fn caret(e: &EditorModel) -> (usize, usize) {
        let snap = e.buffer.create_snapshot();
        snap.offset_to_line_col(snap.cursor_offset)
    }
    #[test]
    fn duplicating_copies_the_caret_line_below_and_follows_it() {
        let mut e = EditorModel::new(ropey::Rope::from_str("one\ntwo\nthree"));
        caret_at(&mut e, 1, 2);
        e.apply(EditorCommand::DuplicateLines).unwrap();
        assert_eq!(e.buffer.to_string(), "one\ntwo\ntwo\nthree");
        assert_eq!(caret(&e), (2, 2));
        // The last line has no newline after it; the copy still lands on its own line.
        caret_at(&mut e, 3, 0);
        e.apply(EditorCommand::DuplicateLines).unwrap();
        assert_eq!(e.buffer.to_string(), "one\ntwo\ntwo\nthree\nthree");
        assert!(e.buffer.undo());
        assert_eq!(e.buffer.to_string(), "one\ntwo\ntwo\nthree");
    }
    #[test]
    fn duplicating_a_selection_copies_every_line_it_touches() {
        let mut e = EditorModel::new(ropey::Rope::from_str("a\nb\nc\n"));
        e.select_offsets(0, 3); // "a\nb": two lines.
        e.apply(EditorCommand::DuplicateLines).unwrap();
        assert_eq!(e.buffer.to_string(), "a\nb\na\nb\nc\n");
        let snap = e.buffer.create_snapshot();
        assert_eq!(e.selection.offsets(&snap), (4, 7));
    }
    #[test]
    fn moving_lines_swaps_them_with_a_neighbour_in_one_undo_step() {
        let mut e = EditorModel::new(ropey::Rope::from_str("one\ntwo\nthree"));
        caret_at(&mut e, 1, 1);
        e.apply(EditorCommand::MoveLines { up: true }).unwrap();
        assert_eq!(e.buffer.to_string(), "two\none\nthree");
        assert_eq!(caret(&e), (0, 1));
        e.apply(EditorCommand::MoveLines { up: true }).unwrap(); // Already at the top.
        assert_eq!(e.buffer.to_string(), "two\none\nthree");
        caret_at(&mut e, 1, 0);
        e.apply(EditorCommand::MoveLines { up: false }).unwrap();
        assert_eq!(e.buffer.to_string(), "two\nthree\none");
        assert_eq!(caret(&e), (2, 0));
        assert!(e.buffer.undo());
        assert_eq!(e.buffer.to_string(), "two\none\nthree");
    }
    #[test]
    fn trimming_removes_trailing_spaces_and_tabs_but_keeps_carriage_returns() {
        let mut e = EditorModel::new(ropey::Rope::from_str("a  \nb\t\nc \r\n  \nїжак "));
        e.apply(EditorCommand::TrimTrailingWhitespace).unwrap();
        assert_eq!(e.buffer.to_string(), "a\nb\nc \r\n\nїжак");
        assert!(e.buffer.undo());
        assert!(!e.buffer.undo());
    }
    #[test]
    fn word_drag_keeps_anchor_word_when_pointer_jitters() {
        let mut e = EditorModel::new(ropey::Rope::from_str("one two three"));
        e.apply(EditorCommand::Pointer {
            line: 0,
            col: 5,
            kind: PointerKind::Word,
            extend: false,
            block: false,
        })
        .unwrap();
        e.apply(EditorCommand::Drag { line: 0, col: 5 }).unwrap();
        assert_eq!((e.selection.anchor_col, e.selection.active_col), (4, 7));
        e.apply(EditorCommand::Drag { line: 0, col: 10 }).unwrap();
        assert_eq!((e.selection.anchor_col, e.selection.active_col), (4, 13));
        e.apply(EditorCommand::Drag { line: 0, col: 1 }).unwrap();
        assert_eq!((e.selection.anchor_col, e.selection.active_col), (7, 0));
    }
    #[test]
    fn shift_navigation_keeps_its_first_anchor_and_arrow_collapses_selection() {
        let mut e = EditorModel::new(ropey::Rope::from_str("abc"));
        for _ in 0..2 {
            e.apply(EditorCommand::Move {
                motion: Motion::Right,
                extend: true,
                block: false,
            })
            .unwrap();
        }
        assert_eq!((e.selection.anchor_col, e.selection.active_col), (0, 2));
        e.apply(EditorCommand::Move {
            motion: Motion::Left,
            extend: false,
            block: false,
        })
        .unwrap();
        assert_eq!(e.buffer.cursor_offset(), 0);
    }
    #[test]
    fn diary_search_resolves_against_unsaved_text_without_editing_it() {
        let text = "Нова незбережена передмова.\nİ ҐАНОК і обрій";
        let mut model = EditorModel::new(ropey::Rope::from_str(text));
        model
            .apply(EditorCommand::SelectLiteral {
                query: "ґанок".into(),
            })
            .unwrap();
        let snap = model.buffer.create_snapshot();
        let (a, b) = model.selection.offsets(&snap);
        assert_eq!(&text[a..b], "ҐАНОК");
        assert_eq!(snap.content.to_string(), text);
        let selected = model.selection;
        assert!(model
            .apply(EditorCommand::SelectLiteral {
                query: "немає".into()
            })
            .is_err());
        assert_eq!(model.selection, selected);
    }
    #[test]
    fn signs_go_around_words_and_away_again() {
        let mut e = EditorModel::new(ropey::Rope::from_str("перша думка\n\n  друга  "));
        let text = |e: &EditorModel| e.buffer.create_snapshot().content.to_string();
        // The word at the caret, and again to take the signs away.
        e.buffer.set_cursor_offset("пер".len());
        e.apply(EditorCommand::Sign(3)).unwrap();
        assert_eq!(text(&e), "~~перша~~ думка\n\n  друга  ");
        e.apply(EditorCommand::Undo).unwrap();
        assert_eq!(text(&e), "перша думка\n\n  друга  ");
        // Every line of a selection, without the gaps around it.
        e.apply(EditorCommand::SelectAll).unwrap();
        e.apply(EditorCommand::Sign(6)).unwrap();
        assert_eq!(text(&e), "((перша думка))\n\n  ((друга))  ");
        e.apply(EditorCommand::Sign(6)).unwrap();
        assert_eq!(text(&e), "перша думка\n\n  друга  ");
        // Selected with its signs.
        e.apply(EditorCommand::Sign(0)).unwrap();
        e.apply(EditorCommand::SelectAll).unwrap();
        e.apply(EditorCommand::Sign(0)).unwrap();
        assert_eq!(text(&e), "перша думка\n\n  друга  ");
        // Nothing to mark.
        e.selection.mode = SelectionMode::None;
        e.buffer.set_cursor_offset("перша думка\n".len());
        e.apply(EditorCommand::Sign(0)).unwrap();
        assert_eq!(text(&e), "перша думка\n\n  друга  ");
    }
    #[test]
    fn styles_are_known_where_the_caret_stands_and_can_be_cleared() {
        use suviy_hand::signs::Style;
        let bits = |names: &[&str]| {
            let one = |name: &&str| Style::named(name).unwrap().bit();
            names.iter().map(one).sum::<u16>()
        };
        let start = |text: &str| EditorModel::new(ropey::Rope::from_str(text));
        let text = |e: &EditorModel| e.buffer.create_snapshot().content.to_string();
        let caret = |e: &mut EditorModel, col: usize| {
            let snap = e.buffer.create_snapshot();
            e.selection.mode = SelectionMode::None;
            e.buffer.set_cursor_offset(snap.line_col_to_offset(0, col));
        };
        let select = |e: &mut EditorModel, a: usize, b: usize| {
            let snap = e.buffer.create_snapshot();
            let at = |col| snap.line_col_to_offset(0, col);
            e.select_offsets(at(a), at(b));
        };
        let col = |e: &EditorModel| {
            let snap = e.buffer.create_snapshot();
            snap.offset_to_line_col(snap.cursor_offset).1
        };
        let at = |e: &EditorModel| crate::styles::at(&e.buffer.create_snapshot(), &e.selection);

        // Right after a style is put on, it is on, takes another, and goes away again.
        let mut e = start("синє море");
        e.apply(EditorCommand::Sign(3)).unwrap();
        assert_eq!((at(&e), col(&e)), ((bits(&["strike"]), true), 8));
        e.apply(EditorCommand::Sign(8)).unwrap();
        assert_eq!(text(&e), "**~~синє~~** море");
        assert_eq!((at(&e), col(&e)), ((bits(&["strike", "press"]), true), 12));
        e.apply(EditorCommand::Sign(3)).unwrap();
        assert_eq!(text(&e), "**синє** море");
        e.apply(EditorCommand::ClearSigns).unwrap();
        assert_eq!((text(&e).as_str(), col(&e)), ("синє море", 4));
        assert_eq!(at(&e), (0, false));
        e.apply(EditorCommand::Undo).unwrap();
        assert_eq!(text(&e), "**синє** море");

        // In a stretch of several words one press takes it from all, and the caret stays.
        let mut e = start("а __синє море__ {{б}}");
        for (place, on) in [(1, 0), (2, 1), (6, 1), (15, 1), (16, 512), (18, 512)] {
            caret(&mut e, place);
            assert_eq!(at(&e).0, on, "{place}");
        }
        caret(&mut e, 6);
        e.apply(EditorCommand::Sign(0)).unwrap();
        assert_eq!((text(&e).as_str(), col(&e)), ("а синє море {{б}}", 4));
        // Words above the line are not a look to be cleared.
        caret(&mut e, 14);
        e.apply(EditorCommand::ClearSigns).unwrap();
        assert_eq!(text(&e), "а синє море {{б}}");

        // A selection has a style only if all of it has.
        let mut e = start("__синє__ море");
        for (a, b, on) in [(0, 8, 1), (2, 6, 1), (1, 7, 1), (3, 4, 1), (2, 13, 0)] {
            select(&mut e, a, b);
            assert_eq!(at(&e), (on, true), "{a} {b}");
        }
        // The rest gets it too, as one stretch.
        e.apply(EditorCommand::Sign(0)).unwrap();
        assert_eq!(text(&e), "__синє море__");
        e.apply(EditorCommand::ClearSigns).unwrap();
        assert_eq!(text(&e), "синє море");
        // Half of a hidden sign is not cut off.
        let mut e = start("~~синє~~ море");
        for (a, b, text_now) in [
            (1, 13, "__~~синє~~ море__"),
            (7, 13, "~~синє~~ __море__"),
            (0, 7, "__~~синє~~__ море"),
        ] {
            select(&mut e, a, b);
            e.apply(EditorCommand::Sign(0)).unwrap();
            assert_eq!(text(&e), text_now);
            e.apply(EditorCommand::Undo).unwrap();
            assert_eq!(text(&e), "~~синє~~ море");
        }
        // Every style in every line at once.
        let mut e = start("**а** __б__\n\n==~~в~~==");
        e.apply(EditorCommand::SelectAll).unwrap();
        assert_eq!(at(&e), (0, true));
        e.apply(EditorCommand::ClearSigns).unwrap();
        assert_eq!(text(&e), "а б\n\nв");
    }
    #[test]
    fn words_are_put_in_above_a_gap_and_above_struck_out_words() {
        // `|` is the caret, or two around a selection.
        let press = |text: &str| {
            let places: Vec<_> = text.match_indices('|').map(|(at, _)| at).collect();
            let mut e = EditorModel::new(ropey::Rope::from_str(&text.replace('|', "")));
            e.buffer.set_cursor_offset(places[0]);
            if let Some(end) = places.get(1) {
                e.select_offsets(places[0], end - 1);
            }
            e.apply(EditorCommand::Sign(9)).unwrap();
            let snap = e.buffer.create_snapshot();
            let mut now = snap.content.to_string();
            now.insert(snap.cursor_offset, '|');
            (now, e)
        };
        for (before, after) in [
            // Between words, with gaps where there were none.
            ("синє | море", "синє {{|}} море"),
            ("синє| море", "синє {{|}} море"),
            ("синє |море", "синє {{|}} море"),
            ("синє|, море", "синє {{|}}, море"),
            ("синє|\nморе", "синє {{|}}\nморе"),
            ("|синє", "{{|}} синє"),
            // Over what is struck out, wherever the caret is in it.
            ("~~си|нє~~ море", "~~синє~~ {{|}} море"),
            ("**~~синє~~|** море", "**~~синє~~** {{|}} море"),
            ("|##синє##| море", "##синє## {{|}} море"),
            // A word or a selection goes up itself, and comes down again.
            ("си|нє море", "{{синє}}| море"),
            ("|синє море|", "{{синє море|}}"),
            ("{{си|нє}} море", "си|нє море"),
            ("синє {{|}} море", "синє | море"),
        ] {
            assert_eq!(press(before).0, after, "{before}");
        }
        let (_, mut e) = press("~~синє~~| море");
        e.apply(EditorCommand::Insert("тепле".into())).unwrap();
        let text = |e: &EditorModel| e.buffer.create_snapshot().content.to_string();
        assert_eq!(text(&e), "~~синє~~ {{тепле}} море");
        e.apply(EditorCommand::Undo).unwrap();
        e.apply(EditorCommand::Undo).unwrap();
        assert_eq!(text(&e), "~~синє~~ море");
    }
}
