//! Viewport-bounded layout and a single coordinate mapping for drawing and input.
use texted_buffer::BufferSnapshot;
pub mod initial;
pub mod measured;
use measured::TextMeasurer;
pub mod page;
pub mod search;
/// Lines longer than this wrap at character cells, so deep scrolling stays O(1).
pub const WORD_WRAP_LIMIT: usize = 64 * 1024;
/// Where each wrapped row of one line starts. Rows break after whitespace, and a
/// word longer than a row is split at the row edge.
#[derive(Clone, Debug)]
pub struct WrapRows {
    /// `None` for lines that fit one row or wrap at character cells.
    starts: Option<Vec<usize>>,
    len: usize,
    columns: usize,
    initial: Option<initial::Flow>,
    content_rows: usize,
}
impl WrapRows {
    fn compute(chars: impl Iterator<Item = char>, len: usize, columns: usize) -> Self {
        if len <= columns || len > WORD_WRAP_LIMIT {
            return Self {
                starts: None,
                len,
                columns,
                initial: None,
                content_rows: 0,
            };
        }
        let mut starts = vec![0];
        let mut row_start = 0;
        let mut after_space = None;
        for (i, c) in chars.enumerate() {
            if i - row_start == columns {
                row_start = after_space.filter(|&b| b > row_start).unwrap_or(i);
                starts.push(row_start);
                after_space = None;
            }
            if c.is_whitespace() {
                after_space = Some(i + 1);
            }
        }
        Self {
            starts: Some(starts),
            len,
            columns,
            initial: None,
            content_rows: 0,
        }
    }
    pub fn count(&self) -> usize {
        match &self.starts {
            Some(starts) => starts.len(),
            None => self.len.div_ceil(self.columns).max(1),
        }
    }
    pub fn is_padding(&self, row: usize) -> bool {
        self.content_rows > 0 && row >= self.content_rows
    }
    pub fn start(&self, row: usize) -> usize {
        match &self.starts {
            Some(starts) => starts[row],
            None => row.saturating_mul(self.columns),
        }
    }
    /// Exclusive end column; the last row ends at the line's end.
    pub fn end(&self, row: usize) -> usize {
        if row + 1 < self.count() {
            self.start(row + 1)
        } else {
            self.len
        }
    }
    /// The row showing `col`; a column on a soft break belongs to the row it starts.
    pub fn row_of(&self, col: usize) -> usize {
        match &self.starts {
            Some(starts) => starts[..if self.content_rows > 0 {
                self.content_rows
            } else {
                starts.len()
            }]
                .partition_point(|&s| s <= col)
                .saturating_sub(1),
            None => (col / self.columns).min(self.count() - 1),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ViewportConfig {
    pub width_px: f32,
    pub height_px: f32,
    pub line_height_px: f32,
    pub char_width_px: f32,
    /// Physical document line at the top of the viewport.
    pub top_line: usize,
    /// Wrapped row within top_line.
    pub top_wrap_row: usize,
    /// First visible character column in no-wrap mode. Ignored when wrapping.
    pub left_col: usize,
    /// Horizontal offset for proportional text, in pixels; cell text uses left_col.
    pub left_px: f32,
    pub word_wrap: bool,
    pub show_line_numbers: bool,
    pub line_number_gutter_width_px: f32,
    /// Extra room before the text, in pixels (ShaderWallpaper's horizontal panel inset).
    pub text_inset_px: f32,
    /// Virtual paper above the first visible row, in the same coordinate space as glyphs.
    pub text_top_px: f32,
    /// Drop caps share source coordinates with ordinary text. Disabled by default.
    pub initials: initial::Settings,
}
impl Default for ViewportConfig {
    fn default() -> Self {
        Self {
            width_px: 800.0,
            height_px: 600.0,
            line_height_px: 20.0,
            char_width_px: 9.0,
            top_line: 0,
            top_wrap_row: 0,
            left_col: 0,
            left_px: 0.0,
            word_wrap: false,
            show_line_numbers: true,
            line_number_gutter_width_px: 50.0,
            text_inset_px: 0.0,
            text_top_px: 0.0,
            initials: Default::default(),
        }
    }
}
impl ViewportConfig {
    pub fn text_x(&self) -> f32 {
        self.text_inset_px
            + if self.show_line_numbers {
                self.line_number_gutter_width_px + 8.0
            } else {
                10.0
            }
    }
    pub fn columns(&self) -> usize {
        ((self.width_px - self.text_x() - 8.0).max(self.char_width_px) / self.char_width_px)
            .floor()
            .max(1.0) as usize
    }
    /// Row breaks for `line`; without wrapping the whole line is one row.
    pub fn wrap_rows(&self, snapshot: &BufferSnapshot, line: usize) -> WrapRows {
        self.wrap_rows_with(snapshot, line, None)
    }
    pub fn wrap_rows_with(
        &self,
        snapshot: &BufferSnapshot,
        line: usize,
        metrics: Option<&dyn TextMeasurer>,
    ) -> WrapRows {
        let columns = if self.word_wrap {
            self.columns()
        } else {
            usize::MAX
        };
        let text = snapshot.line(line);
        if self.word_wrap {
            if let Some(flow) = initial::Flow::for_line(snapshot, line, self, metrics) {
                return flow.wrap(&text.to_string(), self, metrics);
            }
            if let Some(metrics) = metrics {
                let len = text.len_chars();
                let width = (self.width_px - self.text_x() - 8.0).max(1.0);
                if len > WORD_WRAP_LIMIT {
                    return WrapRows::compute(
                        text.chars(),
                        len,
                        (width / metrics.maximum_advance()).floor().max(1.0) as usize,
                    );
                }
                let text = text.to_string();
                let measured = metrics.measure_at(&text, (line, 0));
                let mut starts = vec![0];
                let mut start = 0;
                let mut previous = 0;
                let mut space = None;
                for (i, ch) in text.chars().enumerate() {
                    let end = i + 1;
                    if !measured.breaks[end] {
                        continue;
                    }
                    if measured.carets[end] - measured.carets[start] > width && previous > start {
                        start = space.filter(|&s| s > start).unwrap_or(previous);
                        starts.push(start);
                        space = None;
                    }
                    if ch.is_whitespace() {
                        space = Some(end);
                    }
                    previous = end;
                }
                return WrapRows {
                    starts: Some(starts),
                    len,
                    columns,
                    initial: None,
                    content_rows: 0,
                };
            }
        }
        WrapRows::compute(text.chars(), text.len_chars(), columns)
    }
    pub fn rows_for_line(&self, snapshot: &BufferSnapshot, line: usize) -> usize {
        if self.word_wrap {
            self.wrap_rows(snapshot, line).count()
        } else {
            1
        }
    }
    pub fn scroll_rows(&mut self, snapshot: &BufferSnapshot, delta: i32) {
        self.scroll_rows_counted(snapshot, delta);
    }
    /// Return the distance actually moved, excluding attempts past either end.
    pub fn scroll_rows_counted(&mut self, snapshot: &BufferSnapshot, delta: i32) -> usize {
        self.scroll_rows_counted_with(snapshot, delta, None)
    }
    pub fn scroll_rows_counted_with(
        &mut self,
        snapshot: &BufferSnapshot,
        delta: i32,
        metrics: Option<&dyn TextMeasurer>,
    ) -> usize {
        let mut moved = 0;
        self.top_line = self.top_line.min(snapshot.total_lines - 1);
        self.top_wrap_row = self.top_wrap_row.min(
            self.wrap_rows_with(snapshot, self.top_line, metrics)
                .count()
                - 1,
        );
        for _ in 0..delta.unsigned_abs() {
            let before = (self.top_line, self.top_wrap_row);
            if delta > 0 {
                if self.top_wrap_row + 1
                    < self
                        .wrap_rows_with(snapshot, self.top_line, metrics)
                        .count()
                {
                    self.top_wrap_row += 1;
                } else if self.top_line + 1 < snapshot.total_lines {
                    self.top_line += 1;
                    self.top_wrap_row = 0;
                }
            } else if self.top_wrap_row > 0 {
                self.top_wrap_row -= 1;
            } else if self.top_line > 0 {
                self.top_line -= 1;
                self.top_wrap_row = self
                    .wrap_rows_with(snapshot, self.top_line, metrics)
                    .count()
                    - 1;
            }
            if before == (self.top_line, self.top_wrap_row) {
                break;
            }
            moved += 1;
        }
        moved
    }
}
#[derive(Clone, Debug)]
pub struct VisibleLine {
    pub line_index: usize,
    pub is_continuation: bool,
    /// Another wrapped row of the same line follows this one.
    pub continues: bool,
    pub start_col: usize,
    pub end_col: usize,
    pub text: String,
    pub y_px: f32,
    /// Local x positions relative to text_x, including the end caret. None for cells.
    pub carets: Option<std::sync::Arc<[f32]>>,
    pub initial: Option<initial::Visible>,
}
impl VisibleLine {
    /// Scalar column at which ordinary body painting starts on this row.
    pub fn body_start(&self) -> usize {
        self.initial
            .filter(|_| self.start_col == 0)
            .map_or(self.start_col, |i| i.col + 1)
    }
    pub fn x_for_col(&self, config: &ViewportConfig, col: usize) -> f32 {
        let relative = col.saturating_sub(self.start_col);
        config.text_x()
            + self
                .carets
                .as_ref()
                .map_or(relative as f32 * config.char_width_px, |xs| {
                    xs.get(relative).copied().unwrap_or_else(|| {
                        xs.last().copied().unwrap_or(0.0)
                            + relative.saturating_sub(xs.len().saturating_sub(1)) as f32
                                * config.char_width_px
                    })
                })
    }
    pub fn col_at(&self, config: &ViewportConfig, x: f32) -> usize {
        let col = if let Some(xs) = &self.carets {
            let x = x - config.text_x();
            let right = xs.partition_point(|&p| p < x);
            if right == 0 {
                0
            } else if right == xs.len() {
                xs.len() - 1
            } else if x - xs[right - 1] < xs[right] - x {
                right - 1
            } else {
                right
            }
        } else {
            ((x - config.text_x()).max(0.0) / config.char_width_px).round() as usize
        };
        let col = self.start_col + col;
        if self.continues {
            col.min(self.end_col.saturating_sub(1).max(self.start_col))
        } else {
            col
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}
#[derive(Clone, Debug)]
pub struct ViewportLayout {
    pub visible_lines: Vec<VisibleLine>,
    pub caret_rect: Rect,
    pub cursor_line: usize,
    pub cursor_col: usize,
    pub selection_rects: Vec<Rect>,
}
#[derive(Debug)]
pub struct MatchHighlight {
    pub rect: Rect,
    pub active: bool,
}
#[derive(Debug, Default)]
pub struct HighlightPlan {
    pub highlights: Vec<MatchHighlight>,
    pub candidates: usize,
    pub row_visits: usize,
}
impl ViewportLayout {
    pub fn initial_highlight(&self, line: usize, from: usize, to: usize) -> Option<Rect> {
        self.visible_lines
            .iter()
            .filter(|r| r.line_index == line)
            .find_map(|r| r.initial)
            .filter(|cap| from <= cap.col && to > cap.col)
            .map(|cap| cap.rect)
    }

    /// Clips sorted, non-overlapping matches against visible byte windows.
    /// The slice may be a bounded viewport page; a full-document index is not required.
    pub fn search_highlights(
        &self,
        snapshot: &BufferSnapshot,
        config: &ViewportConfig,
        revision: u64,
        matches: &[(usize, usize)],
        active: Option<(usize, usize)>,
    ) -> HighlightPlan {
        let mut plan = HighlightPlan::default();
        if revision != snapshot.revision {
            return plan;
        }
        let mut previous_cap = None;
        for row in &self.visible_lines {
            if previous_cap == Some(row.line_index) {
                continue;
            }
            if let Some(cap) = row.initial {
                previous_cap = Some(row.line_index);
                let at = snapshot.line_col_to_offset(row.line_index, cap.col);
                let first = matches.partition_point(|&(_, end)| end <= at);
                if let Some(&(a, b)) = matches.get(first).filter(|&&(a, b)| a <= at && b > at) {
                    plan.highlights.push(MatchHighlight {
                        rect: cap.rect,
                        active: active == Some((a, b)),
                    });
                }
            }
        }
        let rows: Vec<_> = self
            .visible_lines
            .iter()
            .filter_map(|row| {
                let start = snapshot.line_col_to_offset(row.line_index, row.start_col);
                let end = snapshot.line_col_to_offset(row.line_index, row.end_col);
                (start < end).then_some((row, start, end))
            })
            .collect();
        let mut windows: Vec<(usize, usize)> = Vec::new();
        for &(_, start, end) in &rows {
            if let Some(window) = windows.last_mut().filter(|w| start <= w.1) {
                window.1 = window.1.max(end);
            } else {
                windows.push((start, end));
            }
        }
        let mut previous = None;
        for (start, end) in windows {
            let first = matches.partition_point(|&(_, b)| b <= start);
            for (index, &(a, b)) in matches
                .iter()
                .enumerate()
                .skip(first)
                .take_while(|(_, &(a, _))| a < end)
            {
                if previous == Some(index) {
                    continue;
                }
                previous = Some(index);
                plan.candidates += 1;
                let first_row = rows.partition_point(|&(_, _, end)| end <= a);
                let (sl, sc) = snapshot.offset_to_line_col(a);
                let (el, ec) = snapshot.offset_to_line_col(b);
                for &(row, _, _) in rows
                    .iter()
                    .skip(first_row)
                    .take_while(|&&(_, start, _)| start < b)
                {
                    plan.row_visits += 1;
                    let from = if row.line_index == sl {
                        sc
                    } else {
                        row.start_col
                    };
                    let to = if row.line_index == el {
                        ec
                    } else {
                        row.end_col
                    };
                    if let Some(rect) = self.highlight(config, row, from, to) {
                        plan.highlights.push(MatchHighlight {
                            rect,
                            active: active == Some((a, b)),
                        });
                    }
                }
            }
        }
        plan
    }
    pub fn screen_to_line_col(&self, config: &ViewportConfig, x: f32, y: f32) -> (usize, usize) {
        for line in &self.visible_lines {
            if let Some(cap) = line.initial {
                if x >= cap.rect.x
                    && x < cap.rect.x + cap.rect.width
                    && y >= cap.rect.y
                    && y < cap.rect.y + cap.rect.height
                {
                    return (
                        line.line_index,
                        cap.col + usize::from(x > cap.rect.x + cap.rect.width * 0.65),
                    );
                }
            }
        }
        let row = ((y - config.text_top_px).max(0.0) / config.line_height_px).floor() as usize;
        if let Some(line) = self
            .visible_lines
            .get(row)
            .or_else(|| self.visible_lines.last())
        {
            (line.line_index, line.col_at(config, x))
        } else {
            (config.top_line, 0)
        }
    }
    pub fn highlight(
        &self,
        config: &ViewportConfig,
        row: &VisibleLine,
        from: usize,
        to: usize,
    ) -> Option<Rect> {
        let a = from.max(row.start_col);
        let limit = if config.word_wrap || row.carets.is_some() {
            row.end_col
        } else {
            row.start_col + config.columns()
        };
        let b = to.min(limit);
        if b <= a {
            return None;
        }
        let left = row.x_for_col(config, a).max(config.text_x());
        let right = row.x_for_col(config, b).min(config.width_px - 8.0);
        if right <= left {
            return None;
        }
        Some(Rect {
            x: left,
            y: row.y_px,
            width: right - left,
            height: config.line_height_px,
        })
    }
}
pub struct LayoutEngine;
impl LayoutEngine {
    pub fn compute_layout(
        snapshot: &BufferSnapshot,
        config: &ViewportConfig,
        selection: Option<(usize, usize)>,
    ) -> ViewportLayout {
        Self::compute_layout_with(snapshot, config, selection, None)
    }
    pub fn compute_layout_with(
        snapshot: &BufferSnapshot,
        config: &ViewportConfig,
        selection: Option<(usize, usize)>,
        metrics: Option<&dyn TextMeasurer>,
    ) -> ViewportLayout {
        let available = (config.height_px - config.text_top_px).max(0.0);
        let capacity = ((available / config.line_height_px).floor().max(0.0) as usize)
            .max(usize::from(available > 0.0));
        let columns = config.columns();
        let mut visible_lines = Vec::with_capacity(capacity);
        let mut line = config.top_line.min(snapshot.total_lines - 1);
        let mut rows = config.wrap_rows_with(snapshot, line, metrics);
        let mut wrap = config.top_wrap_row.min(rows.count() - 1);
        while line < snapshot.total_lines && visible_lines.len() < capacity {
            let text = snapshot.line(line);
            let len = text.len_chars();
            let mut offset = 0.0;
            let (start, end) = if config.word_wrap {
                (rows.start(wrap), rows.end(wrap))
            } else if let Some(metrics) = metrics {
                if len <= WORD_WRAP_LIMIT {
                    let measured = metrics.measure_at(&text.to_string(), (line, 0));
                    let mut start = measured
                        .carets
                        .partition_point(|&x| x <= config.left_px)
                        .saturating_sub(1)
                        .min(len);
                    while start > 0 && !measured.breaks[start] {
                        start -= 1;
                    }
                    let mut end = measured
                        .carets
                        .partition_point(|&x| {
                            x < config.left_px + (config.width_px - config.text_x()).max(1.0)
                        })
                        .min(len);
                    while end < len && !measured.breaks[end] {
                        end += 1;
                    }
                    offset = measured.carets[start] - config.left_px;
                    (start, end)
                } else {
                    let cell = metrics.maximum_advance();
                    let start = (config.left_px / cell).floor() as usize;
                    offset = start as f32 * cell - config.left_px;
                    (
                        start.min(len),
                        (start + (config.width_px / cell).ceil() as usize + 1).min(len),
                    )
                }
            } else {
                (
                    config.left_col,
                    config.left_col.saturating_add(columns).min(len),
                )
            };
            let has_next = wrap + 1 < rows.count();
            let continues = wrap + 1
                < if rows.content_rows > 0 {
                    rows.content_rows
                } else {
                    rows.count()
                };
            let text = text.slice(start.min(len)..end).to_string();
            let initial = rows.initial.filter(|flow| wrap < flow.rows).map(|flow| {
                flow.visible(
                    config,
                    config.text_top_px + visible_lines.len() as f32 * config.line_height_px
                        - wrap as f32 * config.line_height_px,
                )
            });
            let carets = if let Some(flow) = rows.initial {
                Some(flow.carets(&text, start, wrap, config, metrics).into())
            } else {
                metrics.map(|m| {
                    m.measure_at(&text, (line, start))
                        .carets
                        .iter()
                        .map(|x| x + offset)
                        .collect::<std::sync::Arc<[f32]>>()
                })
            };
            visible_lines.push(VisibleLine {
                line_index: line,
                is_continuation: wrap > 0,
                continues,
                start_col: start,
                end_col: end,
                text,
                carets,
                initial,
                y_px: config.text_top_px + visible_lines.len() as f32 * config.line_height_px,
            });
            if has_next {
                wrap += 1;
            } else {
                line += 1;
                wrap = 0;
                if line < snapshot.total_lines {
                    rows = config.wrap_rows_with(snapshot, line, metrics);
                }
            }
        }
        let (cursor_line, cursor_col) = snapshot.offset_to_line_col(snapshot.cursor_offset);
        let mut result = ViewportLayout {
            visible_lines,
            caret_rect: Rect {
                x: -100.0,
                y: -100.0,
                width: 2.0,
                height: config.line_height_px,
            },
            cursor_line,
            cursor_col,
            selection_rects: Vec::new(),
        };
        for row in &result.visible_lines {
            if row.line_index == cursor_line
                && cursor_col >= row.start_col
                && cursor_col <= row.end_col
                && (!config.word_wrap || cursor_col < row.end_col || !row.continues)
            {
                result.caret_rect.x = row.x_for_col(config, cursor_col);
                result.caret_rect.y = row.y_px;
                break;
            }
        }
        for row in &result.visible_lines {
            if let Some(cap) = row.initial {
                if cursor_line == row.line_index && cursor_col == cap.col {
                    result.caret_rect = Rect {
                        width: 2.0,
                        ..cap.rect
                    };
                    break;
                }
            }
        }
        if let Some((a, b)) = selection {
            let (sl, sc) = snapshot.offset_to_line_col(a.min(b));
            let (el, ec) = snapshot.offset_to_line_col(a.max(b));
            let mut previous_initial = None;
            for row in &result.visible_lines {
                if row.line_index >= sl && row.line_index <= el {
                    let from = if row.line_index == sl { sc } else { 0 };
                    let to = if row.line_index == el {
                        ec
                    } else {
                        snapshot.line(row.line_index).len_chars()
                    };
                    if row.initial.is_some() && previous_initial != Some(row.line_index) {
                        previous_initial = Some(row.line_index);
                        if let Some(rect) = result.initial_highlight(row.line_index, from, to) {
                            result.selection_rects.push(rect);
                        }
                    }
                    if let Some(rect) = result.highlight(config, row, from, to) {
                        result.selection_rects.push(rect);
                    }
                }
            }
        }
        result
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use texted_buffer::TextBuffer;
    fn wrapped(text: &str, columns: usize) -> (BufferSnapshot, ViewportConfig) {
        let snap = TextBuffer::from_string(text.into()).create_snapshot();
        let config = ViewportConfig {
            word_wrap: true,
            show_line_numbers: false,
            char_width_px: 9.0,
            width_px: 10.0 + 8.0 + 9.0 * columns as f32,
            ..Default::default()
        };
        assert_eq!(config.columns(), columns);
        (snap, config)
    }
    #[test]
    fn a_text_inset_moves_text_caret_and_clicks_together() {
        let mut snap = TextBuffer::from_string("abcdef".into()).create_snapshot();
        snap.cursor_offset = 2;
        let flat = ViewportConfig::default();
        let inset = ViewportConfig {
            text_inset_px: 18.0,
            ..flat
        };
        assert_eq!(inset.text_x(), flat.text_x() + 18.0);
        let a = LayoutEngine::compute_layout(&snap, &flat, None);
        let b = LayoutEngine::compute_layout(&snap, &inset, None);
        assert_eq!(b.caret_rect.x, a.caret_rect.x + 18.0);
        let x = flat.text_x() + 3.0 * flat.char_width_px;
        assert_eq!(a.screen_to_line_col(&flat, x, 1.0), (0, 3));
        assert_eq!(b.screen_to_line_col(&inset, x + 18.0, 1.0), (0, 3));
    }
    #[test]
    fn word_wrap_breaks_after_spaces_and_splits_only_words_longer_than_a_row() {
        let (snap, config) = wrapped("hello world again\nsupercalifragilistic", 10);
        let layout = LayoutEngine::compute_layout(&snap, &config, None);
        let rows: Vec<_> = layout
            .visible_lines
            .iter()
            .map(|r| r.text.as_str())
            .collect();
        assert_eq!(
            rows,
            ["hello ", "world ", "again", "supercalif", "ragilistic"]
        );
        assert_eq!(config.rows_for_line(&snap, 0), 3);
    }
    #[test]
    fn caret_and_clicks_follow_word_wrapped_rows() {
        let (mut snap, config) = wrapped("hello world again", 10);
        snap.cursor_offset = 6; // The start of "world", which moved to the second row.
        let layout = LayoutEngine::compute_layout(&snap, &config, None);
        assert_eq!(
            (layout.caret_rect.x, layout.caret_rect.y),
            (config.text_x(), config.line_height_px)
        );
        // Past the end of a wrapped row lands before its trailing space, not on the next row.
        assert_eq!(layout.screen_to_line_col(&config, 500.0, 1.0), (0, 5));
        // The last row keeps virtual columns past the text for block selection.
        let last_row = config.line_height_px * 2.0 + 1.0;
        let (line, col) = layout.screen_to_line_col(&config, 500.0, last_row);
        assert!(line == 0 && col >= 17, "{line}:{col}");
    }
    #[test]
    fn a_match_across_a_soft_break_highlights_each_rows_own_cells() {
        let (snap, config) = wrapped("hello world again", 10);
        let layout = LayoutEngine::compute_layout(&snap, &config, None);
        let plan = layout.search_highlights(&snap, &config, snap.revision, &[(4, 7)], None);
        let cells: Vec<_> = plan
            .highlights
            .iter()
            .map(|h| (h.rect.y, h.rect.width / config.char_width_px))
            .collect();
        assert_eq!(cells, [(0.0, 2.0), (config.line_height_px, 1.0)]);
    }
    #[test]
    fn search_work_is_bounded_at_a_million_column_offset_and_deep_wrap() {
        let snap = TextBuffer::from_string("a".repeat(2_000_000)).create_snapshot();
        let matches = snap.find_matches("a");
        for wrap in [false, true] {
            let mut config = ViewportConfig {
                left_col: 1_000_000,
                word_wrap: wrap,
                ..Default::default()
            };
            config.top_wrap_row = 1_000_000 / config.columns();
            let layout = LayoutEngine::compute_layout(&snap, &config, None);
            let plan = layout.search_highlights(
                &snap,
                &config,
                snap.revision,
                &matches,
                Some((1_000_000, 1_000_001)),
            );
            let visible = layout.visible_lines.len() * config.columns();
            assert_eq!(plan.highlights.len(), visible);
            assert!(plan.candidates <= visible + 2);
            assert_eq!(plan.row_visits, visible);
            assert_eq!(plan.highlights.iter().filter(|h| h.active).count(), 1);
        }
    }
    #[test]
    fn multiline_match_visits_visible_rows_instead_of_its_document_span() {
        let snap = TextBuffer::from_string("ї\n".repeat(100_000)).create_snapshot();
        let config = ViewportConfig {
            top_line: 50_000,
            height_px: 60.0,
            ..Default::default()
        };
        let layout = LayoutEngine::compute_layout(&snap, &config, None);
        let plan = layout.search_highlights(
            &snap,
            &config,
            snap.revision,
            &[(0, snap.total_bytes)],
            None,
        );
        assert_eq!(plan.candidates, 1);
        assert_eq!(plan.row_visits, 3);
        assert_eq!(plan.highlights.len(), 3);
        assert!(plan
            .highlights
            .iter()
            .all(|h| h.rect.width == config.char_width_px));
    }
    #[test]
    fn highlight_boundaries_empty_view_and_stale_revision() {
        let mut buffer = TextBuffer::from_string("їїї\nabc".into());
        let snap = buffer.create_snapshot();
        let config = ViewportConfig {
            left_col: 1,
            width_px: 78.0,
            show_line_numbers: false,
            char_width_px: 10.0,
            ..Default::default()
        };
        let layout = LayoutEngine::compute_layout(&snap, &config, None);
        let plan = layout.search_highlights(
            &snap,
            &config,
            snap.revision,
            &[(0, 2), (2, 4), (4, 6)],
            Some((2, 4)),
        );
        assert_eq!(plan.candidates, 2);
        assert_eq!(plan.highlights.len(), 2);
        assert!(plan.highlights[0].active);
        assert_eq!(plan.highlights[0].rect.x, config.text_x());
        buffer.insert(0, "x");
        assert!(layout
            .search_highlights(
                &buffer.create_snapshot(),
                &config,
                snap.revision,
                &[(2, 4)],
                None
            )
            .highlights
            .is_empty());
        let empty = LayoutEngine::compute_layout(
            &snap,
            &ViewportConfig {
                height_px: 0.0,
                ..config
            },
            None,
        );
        assert_eq!(
            empty
                .search_highlights(&snap, &config, snap.revision, &[(0, 6)], None)
                .candidates,
            0
        );
    }
    #[test]
    fn horizontal_offset_aligns_unicode_text_caret_mouse_and_highlights() {
        let mut b = TextBuffer::from_string("абвгґдеєжзиіїйклмн".into());
        b.set_cursor_offset(24);
        let config = ViewportConfig {
            left_col: 9,
            width_px: 108.0,
            char_width_px: 10.0,
            show_line_numbers: false,
            ..Default::default()
        };
        let snap = b.create_snapshot();
        let layout = LayoutEngine::compute_layout(&snap, &config, Some((16, 26)));
        assert_eq!(
            layout.visible_lines[0].text,
            snap.line(0).slice(9..18).to_string()
        );
        assert_eq!(layout.caret_rect.x, 40.0);
        assert_eq!(layout.screen_to_line_col(&config, 40.0, 0.0), (0, 12));
        assert_eq!(layout.selection_rects[0].x, 10.0);
        assert_eq!(layout.selection_rects[0].width, 40.0);
        let wrapped = ViewportConfig {
            word_wrap: true,
            ..config
        };
        let layout = LayoutEngine::compute_layout(&snap, &wrapped, None);
        assert_eq!(layout.visible_lines[0].start_col, 0);
    }
    #[test]
    fn horizontally_scrolled_short_lines_are_empty_and_caret_is_hidden() {
        let b = TextBuffer::from_string("hi\n".into());
        let config = ViewportConfig {
            left_col: 200,
            ..Default::default()
        };
        let layout = LayoutEngine::compute_layout(&b.create_snapshot(), &config, None);
        assert!(layout.visible_lines.iter().all(|row| row.text.is_empty()));
        assert!(layout.caret_rect.x < 0.0);
    }
    #[test]
    fn exact_width_line_does_not_add_a_blank_row_and_caret_remains_visible() {
        let mut b = TextBuffer::from_string("123456789\nx".into());
        b.set_cursor_offset(9);
        let config = ViewportConfig {
            width_px: 108.0,
            char_width_px: 10.0,
            show_line_numbers: false,
            word_wrap: true,
            ..Default::default()
        };
        let layout = LayoutEngine::compute_layout(&b.create_snapshot(), &config, None);
        assert_eq!(layout.visible_lines.len(), 2);
        assert_eq!(layout.caret_rect.y, 0.0);
        assert_eq!(layout.caret_rect.x, 100.0);
    }
    #[test]
    fn wrapped_caret_and_click_share_coordinates() {
        let mut b = TextBuffer::from_string("ї".repeat(30));
        b.set_cursor_offset(24);
        let snap = b.create_snapshot();
        let config = ViewportConfig {
            width_px: 108.0,
            char_width_px: 10.0,
            show_line_numbers: false,
            word_wrap: true,
            ..Default::default()
        };
        let layout = LayoutEngine::compute_layout(&snap, &config, Some((4, 24)));
        assert_eq!(layout.visible_lines[1].start_col, 9);
        assert_eq!(layout.caret_rect.y, 20.0);
        assert_eq!(
            layout.screen_to_line_col(&config, layout.caret_rect.x, layout.caret_rect.y),
            (0, 12)
        );
        assert_eq!(layout.selection_rects.len(), 2);
    }
    #[test]
    fn deep_viewport_and_long_line_are_bounded() {
        let b =
            TextBuffer::from_string(format!("{}{}", "x\n".repeat(100_000), "a".repeat(100_000)));
        let config = ViewportConfig {
            top_line: 100_000,
            ..Default::default()
        };
        let layout = LayoutEngine::compute_layout(&b.create_snapshot(), &config, None);
        assert_eq!(layout.visible_lines.len(), 1);
        assert!(layout.visible_lines[0].text.len() <= config.columns());
    }
    #[test]
    fn scroll_inside_one_wrapped_line() {
        let snap = TextBuffer::from_string("x".repeat(1000)).create_snapshot();
        let mut config = ViewportConfig {
            word_wrap: true,
            ..Default::default()
        };
        config.scroll_rows(&snap, 3);
        assert_eq!(config.top_line, 0);
        assert_eq!(config.top_wrap_row, 3);
        config.scroll_rows(&snap, -2);
        assert_eq!(config.top_wrap_row, 1);
    }
}
