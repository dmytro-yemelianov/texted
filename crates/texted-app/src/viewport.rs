//! Viewport geometry, scrolling and caret pacing; no document mutation or IPC.
use crate::{
    editor_view::compute_gutter_metrics,
    graphics::FontEngine,
    horizontal_scroll::{HorizontalScroll, Scrollbar, BAR_HEIGHT},
};
use std::time::{Duration, Instant};
use texted_app::lace::layer::Row;
use texted_buffer::BufferSnapshot;
use texted_layout::{LayoutEngine, ViewportConfig, ViewportLayout, VisibleLine};
pub(crate) struct Frame {
    pub layout: ViewportLayout,
    pub config: ViewportConfig,
    pub text_height: usize,

    pub line_digits: usize,
    pub cur_line: usize,
    pub cur_col: usize,
    pub layout_time: Duration,
    /// The text these rows show.
    pub revision: u64,
}
pub(crate) struct Viewport {
    pub top_line: usize,
    pub top_wrap_row: usize,
    pub wrap: bool,
    pub line_numbers: bool,
    /// Room before the text in pixels, from the Visuals panel inset.
    pub text_inset: f32,
    pub typewriter: bool,
    pub writing_columns: u16,
    pub initials: texted_layout::initial::Settings,
    pub current: Option<Frame>,
    pub bar: Option<Scrollbar>,
    pub caret: bool,
    pub blink: Instant,
    pub snap: bool,
    pub horizontal: HorizontalScroll,
    vertical_remainder: f64,
    follow_caret: bool,
    top_padding_rows: usize,
    /// Pages for reading by touch: no caret or line numbers, wide margins, and the
    /// paper stops anywhere, not only at a whole row.
    pub reading: bool,
    /// The character that must stay in the top row while rows are laid out anew.
    anchor: Option<(usize, usize)>,
    /// The page's last pixels that something of the shell covers.
    pub covered: f32,
    /// Where words above the line were drawn last, and where their end is in the document.
    pub lifted: Vec<([f32; 4], (usize, usize))>,
}
/// Rows drawn below the page, so a page moved up by part of a row has no gap.
const READING_MARGIN: f32 = 2.0;
impl Viewport {
    pub fn new(wake: impl Fn() + Send + 'static) -> Self {
        Self {
            top_line: 0,
            top_wrap_row: 0,
            wrap: true,
            line_numbers: true,
            text_inset: 0.0,
            typewriter: false,
            writing_columns: 76,
            initials: Default::default(),
            current: None,
            bar: None,
            caret: true,
            blink: Instant::now(),
            snap: false,
            horizontal: HorizontalScroll::new(wake),
            vertical_remainder: 0.0,
            follow_caret: true,
            top_padding_rows: 0,
            reading: false,
            anchor: None,
            covered: 0.0,
            lifted: Vec::new(),
        }
    }
    /// How far the page is moved up from its top row, in pixels.
    pub fn shift(&self) -> f32 {
        match self.current.as_ref().filter(|_| self.reading) {
            Some(frame) => (self.vertical_remainder as f32 * frame.config.line_height_px).round(),
            None => 0.0,
        }
    }
    /// Keeps the same text at the top when the next frame has other letters or width.
    pub fn hold(&mut self) {
        self.anchor = self
            .current
            .as_ref()
            .and_then(|frame| frame.layout.visible_lines.first())
            .map(|row| (row.line_index, row.start_col));
    }
    /// Brings the row of this character to the top.
    pub fn go_to(&mut self, line: usize, col: usize) {
        self.vertical_remainder = 0.0;
        self.anchor = Some((line, col));
    }
    /// Whether rows laid out this way are the ones the page now shows.
    pub fn stands_at(&self, config: &ViewportConfig) -> bool {
        self.anchor.is_none()
            && (config.top_line, config.top_wrap_row) == (self.top_line, self.top_wrap_row)
    }
    /// How much of the document lies above the page, from 0 to 1.
    pub fn progress(&self, snapshot: &BufferSnapshot) -> f32 {
        let last = snapshot.total_lines.saturating_sub(1).max(1);
        (self.top_line as f32 / last as f32).min(1.0)
    }
    /// Moves the page up by `dy` pixels; false when it is already at that end.
    pub fn read_on(&mut self, dy: f64, snapshot: &BufferSnapshot, font: &FontEngine) -> bool {
        let Some(frame) = self.current.as_ref() else {
            return false;
        };
        let line = f64::from(font.line_height_px);
        let before = (self.top_line, self.top_wrap_row, self.vertical_remainder);
        self.vertical_remainder += dy / line;
        let rows = self.vertical_remainder.floor();
        self.vertical_remainder -= rows;
        let mut config = frame.config;
        (config.top_line, config.top_wrap_row) = (self.top_line, self.top_wrap_row);
        let rows = rows as i32;
        let moved = config.scroll_rows_counted_with(snapshot, rows, font.measurer());
        if rows < 0 && moved < rows.unsigned_abs() as usize {
            self.vertical_remainder = 0.0;
        }
        // The last line comes to rest at the bottom, never above it.
        let page =
            f64::from(frame.config.height_px - self.covered) / line - f64::from(READING_MARGIN);
        let mut end = config;
        end.top_line = snapshot.total_lines - 1;
        end.top_wrap_row = end
            .wrap_rows_with(snapshot, end.top_line, font.measurer())
            .count()
            - 1;
        let above = (page - 1.0).max(0.0);
        let whole = above.ceil() as i32;
        let end_rows = end.scroll_rows_counted_with(snapshot, -whole, font.measurer());
        let head = f64::from(font.head()) / line;
        let rest = if (end.top_line, end.top_wrap_row) == (0, 0) {
            // The room over the first row pushes the last one down.
            let over = end_rows as f64 + head - above;
            (over / (1. + head)).clamp(0., 1.)
        } else if end_rows < whole as usize {
            0.0
        } else {
            f64::from(whole) - above
        };
        if (
            config.top_line,
            config.top_wrap_row,
            self.vertical_remainder,
        ) > (end.top_line, end.top_wrap_row, rest)
        {
            config = end;
            self.vertical_remainder = rest;
        }
        self.top_line = config.top_line;
        self.top_wrap_row = config.top_wrap_row;
        before != (self.top_line, self.top_wrap_row, self.vertical_remainder)
    }
    pub fn input(&mut self, snap: bool) {
        self.caret = true;
        self.blink = Instant::now();
        let snap = snap && !self.reading;
        self.snap |= snap;
        if snap {
            self.follow_caret = true;
        }
    }
    pub fn reset(&mut self) {
        self.top_line = 0;
        self.top_wrap_row = 0;
        self.top_padding_rows = 0;
        self.vertical_remainder = 0.0;
        self.anchor = None;
        self.current = None;
        self.horizontal.reset();
        self.bar = None;
        self.input(true);
    }
    /// Keep the paper still under a pointer gesture. Typing/navigation resumes
    /// caret following through input(true) after the edit completes.
    pub fn pause_follow(&mut self) {
        self.snap = false;
        self.follow_caret = false;
    }
    pub fn point(&self, x: f32, y: f32) -> (usize, usize) {
        let on =
            |[left, top, w, h]: [f32; 4]| x >= left && x <= left + w && y >= top && y < top + h;
        if let Some((_, place)) = self.lifted.iter().find(|(rect, _)| on(*rect)) {
            return *place;
        }
        self.current.as_ref().map_or((self.top_line, 0), |f| {
            f.layout
                .screen_to_line_col(&f.config, x, (y - 2.0).max(0.0))
        })
    }
    pub fn wheel(
        &mut self,
        dx: f64,
        dy: f64,
        shift: bool,
        snapshot: &BufferSnapshot,
        font: &FontEngine,
    ) {
        let Some(frame) = self.current.as_ref() else {
            return;
        };
        if self.reading {
            self.read_on(-dy, snapshot, font);
            return;
        }
        let mut dy = dy;
        if !self.wrap {
            let (h, v) = crate::horizontal_scroll::wheel_axes(dx, dy, shift);
            dy = v;
            self.horizontal.wheel(
                -h,
                if font.is_vector() {
                    1.0
                } else {
                    font.char_width_px
                },
                if font.is_vector() {
                    (frame.config.width_px - frame.config.text_x() - 8.0).max(1.0) as usize
                } else {
                    frame.config.columns()
                },
            );
        }
        self.vertical_remainder -= dy / f64::from(font.line_height_px);
        let rows = self.vertical_remainder.trunc() as i32;
        self.vertical_remainder -= f64::from(rows);
        if rows != 0 {
            let mut config = frame.config;
            if self.typewriter {
                if rows > 0 {
                    let blank = self.top_padding_rows.min(rows as usize);
                    self.top_padding_rows -= blank;
                    config.scroll_rows_counted_with(snapshot, rows - blank as i32, font.measurer());
                } else {
                    let moved = config.scroll_rows_counted_with(snapshot, rows, font.measurer());
                    let target =
                        (frame.text_height as f32 / font.line_height_px).floor() as usize / 2;
                    self.top_padding_rows =
                        (self.top_padding_rows + rows.unsigned_abs() as usize - moved).min(target);
                }
            } else {
                config.scroll_rows_counted_with(snapshot, rows, font.measurer());
            }
            self.top_line = config.top_line;
            self.top_wrap_row = config.top_wrap_row;
        }
        self.snap = false;
        self.follow_caret = false;
    }
    pub fn scroll_press(&mut self, x: f32, y: f32) -> bool {
        if let (Some(bar), Some(frame)) = (self.bar, self.current.as_ref()) {
            if bar.contains(x, y) {
                self.horizontal.press(
                    bar,
                    x,
                    if self.current.as_ref().is_some_and(|f| {
                        f.layout
                            .visible_lines
                            .first()
                            .is_some_and(|r| r.carets.is_some())
                    }) {
                        (frame.config.width_px - frame.config.text_x() - 8.0).max(1.0) as usize
                    } else {
                        frame.config.columns()
                    },
                );
                self.snap = false;
                self.follow_caret = false;
                return true;
            }
        }
        false
    }
    pub fn scroll_drag(&mut self, x: f32) -> bool {
        self.bar.is_some_and(|bar| self.horizontal.drag(bar, x))
    }
    pub fn prepare(
        &mut self,
        snap: &BufferSnapshot,
        font: &FontEngine,
        width: usize,
        height: usize,
    ) -> Frame {
        if self.blink.elapsed() >= Duration::from_millis(500) {
            self.caret = !self.caret;
            self.blink = Instant::now();
        }
        let centred = self.typewriter || self.reading;
        let height = if self.reading {
            height + (READING_MARGIN * font.line_height_px).ceil() as usize
        } else {
            height
        };
        let text_height = height.saturating_sub(if self.wrap { 0 } else { BAR_HEIGHT });
        let (cur_line, cur_col) = snap.offset_to_line_col(snap.cursor_offset);
        let visible_rows = (text_height as f32 / font.line_height_px).floor() as usize;
        let snap_horizontal = self.snap;
        if self.snap {
            if cur_line < self.top_line {
                self.top_line = cur_line;
            } else if cur_line >= self.top_line + visible_rows.saturating_sub(1) {
                self.top_line = cur_line.saturating_sub(visible_rows.saturating_sub(2));
            }
        }
        let (gutter_w, _, line_digits) = compute_gutter_metrics(
            snap.total_lines,
            self.line_numbers && !centred,
            font.char_width_px,
        );
        let inset = if centred {
            self.text_inset
                .max(
                    (width as f32
                        - (f32::from(self.writing_columns.clamp(32, 120)) * font.char_width_px
                            + 18.0))
                        * 0.5,
                )
                .max((width as f32 * 0.04).max(16.0))
                .min(((width as f32 - font.char_width_px) * 0.5).max(0.0))
        } else {
            self.text_inset
        };
        let mut config = ViewportConfig {
            width_px: width as f32 - if centred { inset } else { 0.0 },
            height_px: text_height as f32,
            line_height_px: font.line_height_px,
            char_width_px: font.char_width_px,
            top_line: self.top_line,
            top_wrap_row: self.top_wrap_row,
            left_px: if !self.wrap && font.is_vector() {
                self.horizontal.first_col as f32
            } else {
                0.0
            },
            left_col: if self.wrap || font.is_vector() {
                0
            } else {
                self.horizontal.first_col
            },
            word_wrap: self.wrap,
            show_line_numbers: self.line_numbers && !centred,
            line_number_gutter_width_px: gutter_w,
            text_inset_px: inset.round(),
            text_top_px: 0.0,
            initials: self.initials,
        };
        if let Some((line, col)) = self.anchor.take().filter(|_| self.reading) {
            config.top_line = line.min(snap.total_lines - 1);
            config.top_wrap_row = config
                .wrap_rows_with(snap, config.top_line, font.measurer())
                .row_of(col);
        }
        config.top_line = config.top_line.min(snap.total_lines - 1);
        if !self.wrap {
            config.top_wrap_row = 0;
        }
        if self.wrap {
            if self.snap && !(self.typewriter && self.follow_caret) {
                let caret_row = config
                    .wrap_rows_with(snap, cur_line, font.measurer())
                    .row_of(cur_col);
                if cur_line == config.top_line && caret_row < config.top_wrap_row {
                    config.top_wrap_row = caret_row;
                }
                let probe = LayoutEngine::compute_layout_with(snap, &config, None, font.measurer());
                if probe.caret_rect.y < 0.0 {
                    config.top_line = cur_line;
                    config.top_wrap_row = caret_row.saturating_sub(visible_rows.saturating_sub(2));
                }
            }
            self.horizontal.reset();
            self.bar = None;
        } else if font.is_vector() {
            let columns = (config.width_px - config.text_x() - 8.0).max(1.0) as usize;
            let longest = (config.top_line
                ..(config.top_line + visible_rows + 1).min(snap.total_lines))
                .map(|line| font.line_width(snap, line))
                .fold(0.0_f32, f32::max);
            self.horizontal
                .refresh_width(longest.ceil() as usize, columns);
            if snap_horizontal {
                let text = snap.line(cur_line);
                let caret = if text.len_chars() <= texted_layout::WORD_WRAP_LIMIT {
                    let metrics = font
                        .measurer()
                        .unwrap()
                        .measure_at(&text.to_string(), (cur_line, 0));
                    metrics.carets[cur_col.min(metrics.carets.len() - 1)]
                } else {
                    cur_col as f32 * font.measurer().unwrap().maximum_advance()
                };
                self.horizontal.ensure_caret(caret.ceil() as usize, columns);
            }
            config.left_px = self.horizontal.first_col as f32;
            self.bar = self.horizontal.scrollbar(
                config.text_x(),
                text_height as f32,
                columns as f32,
                columns,
            );
        } else {
            self.horizontal
                .refresh(snap, config.top_line, visible_rows + 1, config.columns());
            if snap_horizontal {
                self.horizontal.ensure_caret(cur_col, config.columns());
            }
            config.left_col = self.horizontal.first_col;
            self.bar = self.horizontal.scrollbar(
                config.text_x(),
                text_height as f32,
                (config.width_px - config.text_x()).max(0.0),
                config.columns(),
            );
        }
        let target_rows = visible_rows / 2;
        if self.typewriter && self.follow_caret {
            config.top_line = cur_line;
            config.top_wrap_row = config
                .wrap_rows_with(snap, cur_line, font.measurer())
                .row_of(cur_col);
            let moved =
                config.scroll_rows_counted_with(snap, -(target_rows as i32), font.measurer());
            self.top_padding_rows = target_rows - moved;
        }
        self.top_padding_rows = if self.typewriter {
            self.top_padding_rows.min(target_rows)
        } else {
            0
        };
        config.text_top_px = self.top_padding_rows as f32 * font.line_height_px;
        if !self.typewriter && (config.top_line, config.top_wrap_row) == (0, 0) {
            // It goes away little by little with the first row, so the page never jumps.
            let gone = if self.reading {
                self.vertical_remainder as f32
            } else {
                0.
            };
            config.text_top_px = (font.head() * (1. - gone)).round();
        }
        self.top_line = config.top_line;
        self.top_wrap_row = config.top_wrap_row;
        self.snap = false;
        let now = Instant::now();
        let layout = LayoutEngine::compute_layout_with(snap, &config, None, font.measurer());
        Frame {
            layout,
            config,
            text_height,
            line_digits,
            cur_line,
            cur_col,
            layout_time: now.elapsed(),
            revision: snap.revision,
        }
    }
}

/// How many hidden rows lace selects over beyond each edge of the drawn rows. A
/// connection touching a drawn row depends on the in-row choices of the row next to
/// it, and those on the ink of the row after that (the clearance check), so two rows
/// keep the edges' connections exactly as they are when those rows are on screen.
pub(crate) const LACE_MARGIN: usize = 2;

/// Up to `margin` rows above `drawn` (top to bottom) and below it, laid out as
/// `compute_layout` lays out visible rows, one line height apart. Lace selects over
/// them too, so connections across the window's top and bottom edges stay put while
/// rows scroll in and out.
pub(crate) fn edge_rows(
    snap: &BufferSnapshot,
    config: &ViewportConfig,
    drawn: &[VisibleLine],
    margin: usize,
) -> [Vec<VisibleLine>; 2] {
    edge_rows_with(snap, config, drawn, margin, None)
}
pub(crate) fn edge_rows_with(
    snap: &BufferSnapshot,
    config: &ViewportConfig,
    drawn: &[VisibleLine],
    margin: usize,
    metrics: Option<&dyn texted_layout::measured::TextMeasurer>,
) -> [Vec<VisibleLine>; 2] {
    // Wrap row `wrap` of `line`, as `compute_layout` builds it.
    let row = |line: usize, wrap: usize, y_px: f32| {
        if metrics.is_some() || config.initials.lines > 0 {
            let local = ViewportConfig {
                top_line: line,
                top_wrap_row: wrap,
                text_top_px: 0.,
                height_px: config.line_height_px,
                ..*config
            };
            let mut row = LayoutEngine::compute_layout_with(snap, &local, None, metrics)
                .visible_lines
                .remove(0);
            if let Some(cap) = &mut row.initial {
                cap.rect.y += y_px;
            }
            row.y_px = y_px;
            return row;
        }
        let rows = config.wrap_rows(snap, line);
        let text = snap.line(line);
        let len = text.len_chars();
        let (start, end) = if config.word_wrap {
            (rows.start(wrap), rows.end(wrap))
        } else {
            let end = config.left_col.saturating_add(config.columns()).min(len);
            (config.left_col, end)
        };
        VisibleLine {
            initial: None,
            line_index: line,
            carets: None,
            is_continuation: wrap > 0,
            continues: wrap + 1 < rows.count(),
            start_col: start,
            end_col: end,
            text: text.slice(start.min(len)..end).to_string(),
            y_px,
        }
    };
    // Which wrap row of its line a drawn row is; without wrapping every line is one row.
    let wrap_of = |l: &VisibleLine| {
        if config.word_wrap {
            config
                .wrap_rows_with(snap, l.line_index, metrics)
                .row_of(l.start_col)
        } else {
            0
        }
    };
    let count = |line: usize| config.wrap_rows_with(snap, line, metrics).count();
    let before = |(line, wrap): (usize, usize)| match wrap {
        0 if line == 0 => None,
        0 => Some((line - 1, count(line - 1) - 1)),
        wrap => Some((line, wrap - 1)),
    };
    let after = |(line, wrap): (usize, usize)| {
        if wrap + 1 < count(line) {
            Some((line, wrap + 1))
        } else if line + 1 < snap.total_lines {
            Some((line + 1, 0))
        } else {
            None
        }
    };
    let step = config.line_height_px;
    let mut above = Vec::new();
    if let Some(first) = drawn.first() {
        let mut at = (first.line_index, wrap_of(first));
        for i in 1..=margin {
            let Some(next) = before(at) else {
                break;
            };
            above.push(row(next.0, next.1, first.y_px - step * i as f32));
            at = next;
        }
        above.reverse();
    }
    let mut below = Vec::new();
    if let Some(last) = drawn.last() {
        let mut at = (last.line_index, wrap_of(last));
        for i in 1..=margin {
            let Some(next) = after(at) else {
                break;
            };
            below.push(row(next.0, next.1, last.y_px + step * i as f32));
            at = next;
        }
    }
    [above, below]
}

/// The rows lace selects over, top to bottom: the hidden rows above, the drawn rows
/// and the hidden rows below.
pub(crate) fn lace_rows<'a>(
    edges: &'a [Vec<VisibleLine>; 2],
    drawn: &'a [VisibleLine],
) -> Vec<Row<'a>> {
    edges[0]
        .iter()
        .chain(drawn)
        .chain(&edges[1])
        .map(|l| Row {
            line: l.line_index,
            start_col: l.start_col,
            text: &l.text,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typewriter_zoom_width_and_initials_keep_the_caret_centered_and_clickable() {
        use crate::appearance::{Appearance, EditorRender, Typography, VectorTypography};
        let text = format!(
            "2026-11-14\n\n{}\n\nЄдність.",
            "Їжак office і щоденник. ".repeat(80)
        );
        let mut buffer = texted_buffer::TextBuffer::from_string(text);
        for mode in [EditorRender::Pixel, EditorRender::Vector] {
            for zoom in [50, 100, 250, 500] {
                let font = FontEngine::with_editor_settings(&Appearance {
                    editor_render: mode,
                    vector_typography: VectorTypography {
                        zoom_percent: zoom,
                        ..Default::default()
                    },
                    typography: Typography {
                        zoom_percent: zoom,
                        ..Default::default()
                    },
                    pixel_typography: Typography {
                        zoom_percent: zoom,
                        ..Default::default()
                    },
                    ..Default::default()
                });
                for (width, height) in [(320, 220), (640, 220), (1100, 700)] {
                    for lines in [0, 3] {
                        for (line, col) in [(2, 0), (2, 450), (4, 8)] {
                            let snap = buffer.create_snapshot();
                            buffer.set_cursor_offset(snap.line_col_to_offset(line, col));
                            let snap = buffer.create_snapshot();
                            let mut view = Viewport::new(|| {});
                            view.typewriter = true;
                            view.initials = texted_layout::initial::Settings {
                                lines,
                                every_paragraph: true,
                                em_px: if mode == EditorRender::Vector {
                                    32. * f32::from(zoom) / 100.
                                } else {
                                    font.line_height_px
                                },
                                ..Default::default()
                            };
                            view.input(true);
                            let frame = view.prepare(&snap, &font, width, height);
                            let target = ((height as f32 / font.line_height_px).floor() as usize
                                / 2) as f32
                                * font.line_height_px;
                            assert!(
                                (frame.layout.caret_rect.y - target).abs() < 0.1,
                                "{mode:?} {zoom}% {width}x{height} initial{lines} {line}:{col}"
                            );
                            assert!(!frame.layout.visible_lines.is_empty());
                            let point = [frame.layout.caret_rect.x, frame.layout.caret_rect.y + 2.];
                            view.current = Some(frame);
                            assert_eq!(
                                view.point(point[0], point[1]),
                                snap.offset_to_line_col(snap.cursor_offset),
                                "{mode:?} {zoom}% {width}x{height} initial{lines}"
                            );
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn typewriter_virtual_paper_scrolls_one_row_and_recenters_after_resize() {
        let mut buffer = texted_buffer::TextBuffer::from_string(
            "Перший рядок\nДругий рядок\nТретій рядок".into(),
        );
        let font = FontEngine::new(16.0);
        let mut view = Viewport::new(|| {});
        view.typewriter = true;
        view.input(true);
        let snapshot = buffer.create_snapshot();
        let first = view.prepare(&snapshot, &font, 1200, 800);
        let initial = first.layout.caret_rect.y;
        assert!(initial > 0.0);
        view.current = Some(first);
        view.wheel(
            0.0,
            -f64::from(font.line_height_px),
            false,
            &snapshot,
            &font,
        );
        let down = view.prepare(&snapshot, &font, 1200, 800);
        assert!((down.layout.visible_lines[0].y_px - (initial - font.line_height_px)).abs() < 0.1);
        let point = [down.layout.caret_rect.x, down.layout.caret_rect.y + 2.0];
        view.current = Some(down);
        assert_eq!(view.point(point[0], point[1]), (0, 0));
        view.wheel(0.0, f64::from(font.line_height_px), false, &snapshot, &font);
        let up = view.prepare(&snapshot, &font, 1200, 800);
        assert!((up.layout.caret_rect.y - initial).abs() < 0.1);
        buffer.insert(0, &"Довший рядок для прокручування.\n".repeat(100));
        buffer.set_cursor_offset(buffer.total_bytes());
        view.input(true);
        let snapshot = buffer.create_snapshot();
        let resized = view.prepare(&snapshot, &font, 700, 400);
        let target = ((resized.text_height as f32 / font.line_height_px).floor() as usize / 2)
            as f32
            * font.line_height_px;
        assert!((resized.layout.caret_rect.y - target).abs() < 0.1);
        assert!(resized
            .layout
            .visible_lines
            .iter()
            .all(|row| row.y_px + font.line_height_px <= resized.text_height as f32));
        view.wrap = false;
        view.input(true);
        let unwrapped = view.prepare(&snapshot, &font, 700, 400);
        assert!(!unwrapped.config.word_wrap);
    }
    #[test]
    fn typewriter_centers_empty_and_deep_wrapped_carets_with_inverse_hits() {
        let mut buffer = texted_buffer::TextBuffer::from_string("Їжак починає щоденник.".into());
        let font = FontEngine::new(16.0);
        let mut viewport = Viewport::new(|| {});
        viewport.typewriter = true;
        viewport.writing_columns = 60;
        for deep in [false, true] {
            if deep {
                buffer.insert(
                    0,
                    &"Ще один рядок у щоденнику, з довгим продовженням. ".repeat(250),
                );
            }
            buffer.set_cursor_offset(buffer.total_bytes());
            let snapshot = buffer.create_snapshot();
            viewport.input(true);
            let frame = viewport.prepare(&snapshot, &font, 1200, 800);
            let target =
                ((800.0 / font.line_height_px).floor() as usize / 2) as f32 * font.line_height_px;
            assert!((frame.layout.caret_rect.y - target).abs() < 1.0);
            assert!(!frame.config.show_line_numbers);
            assert!(frame.config.columns() <= 60);
            assert!(frame.config.text_x() > 100.0);
            let x = frame.layout.caret_rect.x;
            let y = frame.layout.caret_rect.y + 2.0;
            viewport.current = Some(frame);
            assert_eq!(
                viewport.point(x, y),
                snapshot.offset_to_line_col(snapshot.cursor_offset)
            );
        }
    }
    #[test]
    fn lace_at_the_window_edges_does_not_depend_on_the_rows_beyond_them() {
        use crate::lace::{
            layer::{select, Placed, Settings},
            table::{Relation, Tables},
            vectorize::FaceMetrics,
        };
        use texted_app::{appearance::FontFamily, bitmap_fonts::face};
        const WORDS: [&str; 12] = [
            "листопад",
            "щастя",
            "ступінь",
            "пташка",
            "плетиво",
            "мереживо",
            "office",
            "fifth",
            "staff",
            "lattice",
            "thrifty",
            "first",
        ];
        let text = (0..14)
            .map(|i| {
                (0..9)
                    .map(|k| WORDS[(i * 5 + k * 7) % WORDS.len()])
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join("\n");
        let snapshot = texted_buffer::TextBuffer::from_string(text).create_snapshot();
        let font = FontEngine::new(16.0);
        let vga = face(FontFamily::Vga);
        let glyphs = |c| vga.glyph(c).map(<[u8]>::to_vec);
        let metrics = FaceMetrics::measure(glyphs, vga.width, vga.height).unwrap();
        let mut tables = Tables::new(metrics, false, [8, 16]);
        let settings = Settings {
            density: 1.0,
            spacing: 1,
            seed: 3,
        };
        // A frame `rows` rows tall whose top is (line, wrap row).
        let frame = |wrap: bool, top: (usize, usize), rows: usize| {
            let mut viewport = Viewport::new(|| {});
            (viewport.wrap, viewport.top_line, viewport.top_wrap_row) = (wrap, top.0, top.1);
            let bar = if wrap { 0 } else { BAR_HEIGHT };
            viewport.prepare(&snapshot, &font, 400, rows * 16 + bar)
        };
        type Joined = ((usize, usize), (usize, usize), usize, Relation, usize);
        let id = |l: &VisibleLine| (l.line_index, l.start_col);
        // Every connection as (upper row, lower row, column, relation, entry), filling
        // the tables until nothing is missing.
        let joined = |f: &Frame, tables: &mut Tables| -> Vec<Joined> {
            let edges = edge_rows(&snapshot, &f.config, &f.layout.visible_lines, LACE_MARGIN);
            let rows = lace_rows(&edges, &f.layout.visible_lines);
            let row_id = |r: &Row| (r.line, r.start_col);
            loop {
                let selection = select(&rows, tables, &settings);
                if selection.missing.is_empty() {
                    let below = |p: &Placed| match p.rel {
                        Relation::H | Relation::S(_) => p.row,
                        _ => p.row + 1,
                    };
                    let mut out: Vec<Joined> = selection
                        .placed
                        .iter()
                        .map(|p| {
                            (
                                row_id(&rows[p.row]),
                                row_id(&rows[below(p)]),
                                p.col,
                                p.rel,
                                std::sync::Arc::as_ptr(&p.entry) as usize,
                            )
                        })
                        .collect();
                    out.sort();
                    return out;
                }
                for need in selection.missing {
                    tables.supply(need, &glyphs);
                }
            }
        };
        let (mut across_top, mut across_bottom) = (0, 0);
        let m = LACE_MARGIN;
        // Every top whose wider frame still ends before the last line.
        let tops =
            (0..5).flat_map(|line| [(true, (line, 0)), (true, (line, 1)), (false, (line, 0))]);
        for (wrap, top) in tops {
            let n = 6;
            // `wide` shows `m` rows more above and below than `narrow`.
            let wide = frame(wrap, top, n + 2 * m);
            let start = &wide.layout.visible_lines[m];
            let wrap_row = if wrap {
                wide.config
                    .wrap_rows(&snapshot, start.line_index)
                    .row_of(start.start_col)
            } else {
                0
            };
            let narrow = frame(wrap, (start.line_index, wrap_row), n);
            let rows = &narrow.layout.visible_lines;
            assert_eq!(rows.len(), n);
            assert_eq!(id(&rows[0]), id(start));
            // The hidden rows are the rows `wide` shows there, line heights away.
            let edges = edge_rows(&snapshot, &narrow.config, rows, m);
            let shown = &wide.layout.visible_lines;
            assert_eq!((edges[0].len(), edges[1].len()), (m, m));
            let hidden = edges[0].iter().zip(0..).chain(edges[1].iter().zip(n + m..));
            for (edge, at) in hidden {
                let mut edge = edge.clone();
                assert_eq!(edge.y_px, (at as f32 - m as f32) * 16.0);
                edge.y_px = shown[at].y_px;
                assert_eq!(format!("{edge:?}"), format!("{:?}", shown[at]));
            }
            let (first, last) = (id(&rows[0]), id(&rows[n - 1]));
            let touching = |j: &Joined| [j.0, j.1].iter().any(|r| *r == first || *r == last);
            let a: Vec<Joined> = joined(&narrow, &mut tables)
                .into_iter()
                .filter(touching)
                .collect();
            let b: Vec<Joined> = joined(&wide, &mut tables)
                .into_iter()
                .filter(touching)
                .collect();
            assert_eq!(a, b, "wrap {wrap}, top {top:?}");
            across_top += a.iter().filter(|j| j.1 == first && j.0 != first).count();
            across_bottom += a.iter().filter(|j| j.0 == last && j.1 != last).count();
        }
        assert!(
            across_top > 0 && across_bottom > 0,
            "{across_top} {across_bottom}"
        );
    }
    #[test]
    fn caret_at_the_end_of_a_long_word_wrapped_line_scrolls_into_view() {
        // Rows end at spaces, so this line takes more rows than characters / columns.
        let text = format!("{} ", "x".repeat(51)).repeat(400);
        let mut buffer = texted_buffer::TextBuffer::from_string(text);
        let snapshot = buffer.create_snapshot();
        buffer.set_cursor_offset(snapshot.total_bytes);
        let snapshot = buffer.create_snapshot();
        let font = FontEngine::new(16.0);
        let mut viewport = Viewport::new(|| {});
        viewport.input(true);
        let frame = viewport.prepare(&snapshot, &font, 980, 600);
        assert!(frame.layout.caret_rect.y >= 0.0, "caret off screen");
    }
    #[test]
    fn document_uses_all_space_above_the_one_command_panel() {
        let snapshot =
            texted_buffer::TextBuffer::from_string("one\ntwo\nthree".into()).create_snapshot();
        let font = FontEngine::new(16.0);
        for (width, height, compact) in [(256, 192, true), (980, 700, false)] {
            let g = crate::chrome::Geometry::new(width, height, compact, true);
            let mut viewport = Viewport::new(|| {});
            let frame = viewport.prepare(&snapshot, &font, width, g.document_height());
            assert_eq!(frame.text_height, height - g.top - g.bottom);
            viewport.wrap = false;
            assert_eq!(
                viewport
                    .prepare(&snapshot, &font, width, g.document_height())
                    .text_height,
                height - g.top - g.bottom - BAR_HEIGHT
            );
        }
    }
}
