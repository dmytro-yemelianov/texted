//! What a system keyboard asks of a text: edits that are done when the call returns,
//! and places given in UTF-16 units, as Apple's text system counts them.
use super::*;
use std::ops::Range;
use texted_buffer::BufferSnapshot;
use texted_layout::VisibleLine;
/// Left, top, width and height in pixels.
pub type Box4 = [f32; 4];
/// How long the keyboard may wait for an edit; a letter takes far less than one frame.
const PATIENCE: Duration = Duration::from_millis(500);
fn units(snap: &BufferSnapshot, byte: usize) -> usize {
    snap.content
        .char_to_utf16_cu(snap.content.byte_to_char(byte.min(snap.total_bytes)))
}
fn byte(snap: &BufferSnapshot, units: usize) -> usize {
    let text = &snap.content;
    text.char_to_byte(text.utf16_cu_to_char(units.min(text.len_utf16_cu())))
}
fn bytes(snap: &BufferSnapshot, range: &Range<usize>) -> Range<usize> {
    let (a, b) = (byte(snap, range.start), byte(snap, range.end));
    a.min(b)..a.max(b)
}
/// Whether a caret before `col` stands on this row, not at the end of the one above.
fn holds(row: &VisibleLine, line: usize, col: usize) -> bool {
    row.line_index == line
        && col >= row.start_col
        && (col < row.end_col || (col == row.end_col && !row.continues))
}
impl App {
    fn text(&self) -> std::sync::Arc<texted_app::buffer_service::Published> {
        self.session.buffer.client.latest()
    }
    #[cfg(test)]
    pub fn text_snapshot(&self) -> BufferSnapshot {
        self.text().snapshot.clone()
    }
    #[cfg(test)]
    pub fn pen_queue(&self) -> String {
        // A letter and its join are separate strokes.
        let mut letters: Vec<_> = self.typing_pen.queue().into_iter().map(|q| q.0).collect();
        letters.dedup();
        letters.into_iter().flatten().collect()
    }
    /// Does an edit and waits until the text has it.
    fn now(&mut self, command: EditorCommand) -> bool {
        if self.locked() {
            return false;
        }
        self.intent(Intent::Edit(command));
        let client = &self.session.buffer.client;
        client.wait(client.barrier(), PATIENCE)
    }
    /// The rows of the present text, laid out before the next frame needs them.
    fn lay_out(&mut self) {
        let p = self.text();
        let view = &self.session.viewport;
        if view.current.as_ref().is_some_and(|frame| {
            let caret = p.snapshot.offset_to_line_col(p.snapshot.cursor_offset);
            frame.revision == p.snapshot.revision
                && (frame.cur_line, frame.cur_col) == caret
                && view.stands_at(&frame.config)
        }) {
            return;
        }
        self.font.bind_snapshot(&p.snapshot, self.editing);
        let (width, height) = self.document_size();
        let frame =
            self.session
                .viewport
                .prepare(&p.snapshot, &self.font, width as usize, height as usize);
        self.session.viewport.current = Some(frame);
        self.window.request_redraw();
    }
    pub fn len(&self) -> usize {
        self.text().snapshot.content.len_utf16_cu()
    }
    pub fn text_in(&self, range: Range<usize>) -> String {
        let p = self.text();
        p.snapshot
            .content
            .byte_slice(bytes(&p.snapshot, &range))
            .to_string()
    }
    pub fn selected(&self) -> Range<usize> {
        let p = self.text();
        let (start, end) = match p.selection.mode {
            texted_app::selection::SelectionMode::None => {
                (p.snapshot.cursor_offset, p.snapshot.cursor_offset)
            }
            _ => p.selection.offsets(&p.snapshot),
        };
        units(&p.snapshot, start)..units(&p.snapshot, end)
    }
    pub fn select(&mut self, range: Range<usize>) -> bool {
        let snap = &self.text().snapshot;
        let range = bytes(snap, &range);
        if range.is_empty() {
            let (line, col) = snap.offset_to_line_col(range.start);
            let caret = texted_app::selection::SelectionState::caret(line, col);
            return self.now(EditorCommand::SetSelection(caret));
        }
        self.now(EditorCommand::SelectOffsets {
            revision: snap.revision,
            start: range.start,
            end: range.end,
        })
    }
    /// Writes in place of the selection, a single letter by hand.
    pub fn write(&mut self, text: &str) -> bool {
        self.now(EditorCommand::Insert(text.into()))
    }
    pub fn erase(&mut self) -> bool {
        self.now(EditorCommand::Delete {
            backward: true,
            unit: texted_app::commands::DeleteUnit::Character,
        })
    }
    /// Puts `text` in place of `range`. Letters both have at the ends stay as written.
    pub fn replace(&mut self, range: Range<usize>, text: &str) -> bool {
        let old = self.text_in(range.clone());
        let from = range.start.min(range.end);
        let end = from + text.encode_utf16().count();
        let same = |a: &mut dyn Iterator<Item = char>, b: &mut dyn Iterator<Item = char>| {
            a.zip(b).take_while(|(a, b)| a == b).count()
        };
        let head = same(&mut old.chars(), &mut text.chars());
        let left = old.chars().count().min(text.chars().count()) - head;
        let tail = same(&mut old.chars().rev(), &mut text.chars().rev()).min(left);
        let middle = |s: &str| -> String {
            let count = s.chars().count();
            s.chars().skip(head).take(count - head - tail).collect()
        };
        let (gone, new) = (middle(&old), middle(text));
        let start = from + old.chars().take(head).map(char::len_utf16).sum::<usize>();
        let gone = gone.encode_utf16().count();
        let done = (gone == 0 && new.is_empty()
            || self.select(start..start + gone)
                && if new.is_empty() {
                    self.erase()
                } else {
                    self.now(EditorCommand::Insert(new))
                })
            && self.select(end..end);
        if tail > 0 {
            // The caret is not where the new letters are, so the pen would write others.
            let p = self.text();
            self.spark_feedback.forget(self.session.id, &p);
        }
        done
    }
    /// Whether the file lacks something of the text.
    pub fn unsaved(&self) -> bool {
        self.session.files.documents.path.is_some()
            && self.session.files.idle()
            && self.session.files.documents.dirty(&self.text().snapshot)
    }
    /// The file's bytes for the shell to write, and whether its encoding had to become UTF-8.
    /// A text that is not read yet has none: an empty page must never replace a file.
    pub fn contents(&mut self) -> Result<(Vec<u8>, bool), String> {
        let files = &mut self.session.files;
        if files.documents.path.is_none() || !files.idle() {
            return Err("Текст ще не прочитано".into());
        }
        let snapshot = self.session.buffer.client.latest().snapshot.clone();
        let result = files.documents.encoded(&snapshot.content)?;
        self.writing = Some(snapshot);
        Ok(result)
    }
    /// The bytes last given are now in the file at `path`.
    pub fn written(&mut self, path: std::path::PathBuf) {
        if let Some(snapshot) = self.writing.take() {
            self.session.files.documents.written(path, snapshot);
        }
    }
    /// Another program or device replaced the file.
    pub fn reread(&mut self, path: std::path::PathBuf) {
        self.writing = None;
        self.session.files.documents.reread(path);
        self.window.request_redraw();
    }
    /// What the styles drawn by hand are called.
    pub fn styles(&self) -> &'static [&'static str] {
        &crate::menus::SIGNS
    }
    /// Puts a style, by its place in [`Self::styles`], on the selection or the word at the
    /// caret, or takes it away.
    pub fn style(&mut self, style: usize) -> bool {
        self.now(EditorCommand::Sign(style))
    }
    /// Takes every style from the selection or the stretch the caret stands in.
    pub fn clear_styles(&mut self) -> bool {
        self.now(EditorCommand::ClearSigns)
    }
    /// The styles all of the selection has, or the place of the caret, a bit for each; and
    /// whether there is one to clear.
    pub fn styles_here(&self) -> (u16, bool) {
        let p = self.text();
        texted_app::styles::at(&p.snapshot, &p.selection)
    }
    pub fn undo(&mut self, back: bool) -> bool {
        self.now(if back {
            EditorCommand::Undo
        } else {
            EditorCommand::Redo
        })
    }
    /// Whether there is something to undo and to redo.
    pub fn history(&self) -> (bool, bool) {
        let p = self.text();
        (p.can_undo, p.can_redo)
    }
    /// Where a caret stands. Outside the page only its side is true, above or below.
    pub fn caret_box(&mut self, at: usize) -> Box4 {
        self.lay_out();
        let snap = &self.text().snapshot;
        let (line, col) = snap.offset_to_line_col(byte(snap, at));
        let view = &self.session.viewport;
        let frame = view.current.as_ref().expect("laid out");
        let high = frame.config.line_height_px;
        let rows = &frame.layout.visible_lines;
        if let Some(row) = rows.iter().find(|row| holds(row, line, col)) {
            let x = row.x_for_col(&frame.config, col);
            return [x, row.y_px - view.shift(), 0.0, high];
        }
        let above = rows
            .first()
            .is_some_and(|row| (line, col) < (row.line_index, row.start_col));
        let y = if above {
            -2.0 * high
        } else {
            frame.config.height_px + high
        };
        [frame.config.text_x(), y, 0.0, high]
    }
    /// The visible rows of a range, one box each.
    pub fn boxes(&mut self, range: Range<usize>) -> Vec<Box4> {
        self.lay_out();
        let snap = &self.text().snapshot;
        let range = bytes(snap, &range);
        let from = snap.offset_to_line_col(range.start);
        let to = snap.offset_to_line_col(range.end);
        let view = &self.session.viewport;
        let frame = view.current.as_ref().expect("laid out");
        let rows = frame.layout.visible_lines.iter().filter_map(|row| {
            let start = (row.line_index, row.start_col).max(from);
            let end = (row.line_index, row.end_col).min(to);
            (start < end).then(|| {
                let x = row.x_for_col(&frame.config, start.1);
                let right = row.x_for_col(&frame.config, end.1);
                let y = row.y_px - view.shift();
                [x, y, right - x, frame.config.line_height_px]
            })
        });
        rows.collect()
    }
    /// The place between letters nearest to a point.
    pub fn nearest(&mut self, x: f32, y: f32) -> usize {
        self.lay_out();
        let snap = &self.text().snapshot;
        let view = &self.session.viewport;
        let (line, col) = view.point(x, y + view.shift());
        units(snap, snap.line_col_to_offset(line, col))
    }
    /// Whether someone writes now. The signs of styles show around the caret only then.
    pub fn set_editing(&mut self, editing: bool) {
        if self.editing == editing {
            return;
        }
        self.editing = editing;
        // The rows may break elsewhere now.
        self.session.viewport.hold();
        self.session.viewport.current = None;
        self.window.request_redraw();
    }
    /// Something of the shell, such as a keyboard, covers the page's last `pixels`.
    pub fn cover(&mut self, pixels: f32) {
        self.session.viewport.covered = pixels.max(0.0);
    }
    /// Moves the page as little as needed to show the caret; true if it moved.
    pub fn reveal(&mut self) -> bool {
        let at = self.selected().end;
        let [_, y, _, high] = self.caret_box(at);
        let (_, height) = self.document_size();
        let room = height as f32 - self.session.viewport.covered;
        if y >= 0.0 && y + high <= room {
            return false;
        }
        if y <= -high || y >= height as f32 {
            // Far away: the caret's row comes to the top, then a third of the page down.
            let snap = &self.text().snapshot;
            let (line, col) = snap.offset_to_line_col(snap.cursor_offset);
            self.session.viewport.go_to(line, col);
            self.lay_out();
            self.read_on(f64::from(-room / 3.0));
        } else if y < 0.0 {
            self.read_on(f64::from(y));
        } else {
            self.read_on(f64::from(y + high - room));
        }
        self.window.request_redraw();
        true
    }
}
