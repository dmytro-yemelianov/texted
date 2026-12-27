//! Source-preserving drop-cap exclusion for the editing viewport. No font or UI dependencies.
use crate::{measured::TextMeasurer, Rect, ViewportConfig, WrapRows, WORD_WRAP_LIMIT};
use texted_buffer::{paragraphs::ParagraphRole, BufferSnapshot};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, Debug, Default)]
pub struct Settings {
    pub lines: u8,
    pub every_paragraph: bool,
    pub em_px: f32,
    pub supports: Option<fn(char) -> bool>,
    pub opening_line: Option<usize>,
}
#[derive(Clone, Copy, Debug)]
pub struct Visible {
    pub ch: char,
    pub col: usize,
    pub seed: Option<u32>,
    pub rect: Rect,
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Flow {
    ch: char,
    line: usize,
    col: usize,
    seed: Option<u32>,
    prefix: f32,
    width: f32,
    height: f32,
    pub(crate) rows: usize,
    inset: f32,
}
fn xs(
    text: &str,
    place: (usize, usize),
    c: &ViewportConfig,
    m: Option<&dyn TextMeasurer>,
) -> Vec<f32> {
    m.map_or_else(
        || {
            (0..=text.chars().count())
                .map(|i| i as f32 * c.char_width_px)
                .collect()
        },
        |m| m.measure_at(text, place).carets.to_vec(),
    )
}
fn blank(snap: &BufferSnapshot, line: usize) -> bool {
    // Bound inspection even for pathological whitespace-only physical lines.
    let t = snap.line(line);
    t.len_chars() <= WORD_WRAP_LIMIT && t.chars().all(char::is_whitespace)
}
impl Flow {
    pub fn for_line(
        snap: &BufferSnapshot,
        line: usize,
        c: &ViewportConfig,
        m: Option<&dyn TextMeasurer>,
    ) -> Option<Self> {
        if c.initials.lines == 0 || !c.word_wrap || (line > 0 && !blank(snap, line - 1)) {
            return None;
        }
        let at = snap.content.line_to_char(line);
        let style = snap
            .paragraphs
            .iter()
            .find(|p| p.range.start == at)
            .map(|p| p.style);
        if style.is_some_and(|s| s.role != ParagraphRole::Body) {
            return None;
        }
        if c.initials.opening_line == Some(line) && style.is_none() {
            return None;
        }
        if !c.initials.every_paragraph {
            // A section resets first-body scope, as it does in publication layout.
            let scope = snap
                .paragraphs
                .iter()
                .rfind(|p| p.range.end <= at && p.style.role == ParagraphRole::Section)
                .map_or(0, |p| {
                    snap.content.char_to_line(p.range.end).saturating_add(1)
                });
            if line.saturating_sub(scope) >= 256 {
                return None;
            }
            let mut opening = false;
            for previous in scope..line {
                if blank(snap, previous) {
                    opening = false;
                    continue;
                }
                if c.initials.opening_line == Some(previous) {
                    opening = true;
                }
                let offset = snap.content.line_to_char(previous);
                let role = snap
                    .paragraphs
                    .iter()
                    .find(|p| p.range.contains(&offset))
                    .map(|p| p.style.role);
                if (opening && role.is_none()) || role.is_some_and(|r| r != ParagraphRole::Body) {
                    continue;
                }
                return None;
            }
        }

        let t = snap.line(line);
        if t.len_chars() > WORD_WRAP_LIMIT {
            return None;
        }
        let text = t.to_string();
        let mut col = 0;
        let mut prefix = String::new();
        let mut chosen = None;
        for g in text.graphemes(true).take(5) {
            let mut chars = g.chars();
            let ch = chars.next()?;
            if chars.next().is_some() {
                return None;
            } // Keep complex clusters intact as body text.
            if col < 4
                && (ch.is_whitespace() || matches!(ch, '«' | '“' | '„' | '"' | '(' | '[' | '{'))
            {
                prefix.push(ch);
                col += 1;
                continue;
            }
            if ch.is_alphabetic() {
                chosen = Some(ch);
            }
            break;
        }
        let ch = chosen?;
        if c.initials.supports.is_some_and(|supports| !supports(ch)) {
            return None;
        }
        let rows = usize::from(c.initials.lines.clamp(2, 4));
        let height = c.line_height_px * (rows - 1) as f32 + c.initials.em_px.max(1.0);
        let width = height * 0.85;
        let prefix = *xs(&prefix, (line, 0), c, m).last()?;
        let inset = prefix + width + c.char_width_px;
        if inset >= (c.width_px - c.text_x() - 8.0) * 0.45 {
            return None;
        }
        Some(Self {
            ch,
            line,
            col,
            seed: snap
                .paragraphs
                .iter()
                .take_while(|p| p.range.start <= at)
                .filter_map(|p| p.style.seed)
                .last(),
            prefix,
            width,
            height,
            rows,
            inset,
        })
    }
    pub fn visible(self, c: &ViewportConfig, y: f32) -> Visible {
        Visible {
            ch: self.ch,
            col: self.col,
            seed: self.seed,
            rect: Rect {
                x: c.text_x() + self.prefix,
                y,
                width: self.width,
                height: self.height,
            },
        }
    }
    pub fn wrap(self, text: &str, c: &ViewportConfig, m: Option<&dyn TextMeasurer>) -> WrapRows {
        let chars: Vec<_> = text.chars().collect();
        let skip = self.col + 1;
        let body: String = chars[skip..].iter().collect();
        let place = (self.line, skip);
        let measured = xs(&body, place, c, m);
        let breaks = m.map(|m| m.measure_at(&body, place).breaks);
        let mut starts = vec![0];
        let mut start = skip;
        let mut previous = skip;
        let mut space = None;
        for (i, ch) in chars.iter().enumerate().skip(skip) {
            let end = i + 1;
            if breaks.as_ref().is_some_and(|b| !b[end - skip]) {
                continue;
            }
            let width = c.width_px
                - c.text_x()
                - 8.0
                - if starts.len() <= self.rows {
                    self.inset
                } else {
                    0.0
                };
            if measured[end - skip] - measured[start - skip] > width && previous > start {
                start = space.filter(|&s| s > start).unwrap_or(previous);
                starts.push(start);
                space = None;
            }
            if ch.is_whitespace() {
                space = Some(end);
            }
            previous = end;
        }
        let content_rows = starts.len();
        while starts.len() < self.rows {
            starts.push(chars.len());
        }
        WrapRows {
            starts: Some(starts),
            len: chars.len(),
            columns: c.columns(),
            initial: Some(self),
            content_rows,
        }
    }
    pub fn carets(
        self,
        text: &str,
        start: usize,
        row: usize,
        c: &ViewportConfig,
        m: Option<&dyn TextMeasurer>,
    ) -> Vec<f32> {
        if row == 0 {
            let prefix: String = text.chars().take(self.col).collect();
            let body: String = text.chars().skip(self.col + 1).collect();
            let mut result = xs(&prefix, (self.line, 0), c, m);
            let body = xs(&body, (self.line, self.col + 1), c, m);
            result.extend(body.into_iter().map(|x| self.inset + x));
            result
        } else {
            let inset = if row < self.rows { self.inset } else { 0.0 };
            let xs = xs(text, (self.line, start), c, m);
            xs.into_iter().map(|x| inset + x).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LayoutEngine;
    use texted_buffer::TextBuffer;
    fn config() -> ViewportConfig {
        ViewportConfig {
            word_wrap: true,
            show_line_numbers: false,
            width_px: 400.,
            height_px: 1200.,
            line_height_px: 30.,
            char_width_px: 10.,
            initials: Settings {
                lines: 3,
                every_paragraph: true,
                em_px: 20.,
                supports: None,
                opening_line: None,
            },
            ..Default::default()
        }
    }
    #[test]
    fn drop_cap_flow_preserves_source_carets_wrapping_and_scrolled_hit_boxes() {
        let text = format!("«Їжак {}", "і ґанок. ".repeat(25));
        let mut snap = TextBuffer::from_string(text.clone()).create_snapshot();
        let c = config();
        let layout = LayoutEngine::compute_layout(&snap, &c, None);
        assert_eq!(
            layout
                .visible_lines
                .iter()
                .map(|r| r.text.as_str())
                .collect::<String>(),
            text
        );
        let cap = layout.visible_lines[0].initial.unwrap();
        assert_eq!((cap.ch, cap.col), ('Ї', 1));
        assert_eq!(
            layout.screen_to_line_col(&c, cap.rect.x + 1., cap.rect.y + 40.),
            (0, 1)
        );
        for row in &layout.visible_lines {
            if row.y_px < cap.rect.height {
                assert!(row.x_for_col(&c, row.body_start()) >= cap.rect.x + cap.rect.width);
            } else {
                assert_eq!(row.x_for_col(&c, row.start_col), c.text_x());
            }
            for col in row.body_start()..=row.end_col {
                if col == row.end_col && row.continues {
                    continue;
                }
                let x = row.x_for_col(&c, col);
                assert_eq!(layout.screen_to_line_col(&c, x, row.y_px + 1.), (0, col));
                snap.cursor_offset = snap.line_col_to_offset(0, col);
                let cursor = LayoutEngine::compute_layout(&snap, &c, None);
                assert_eq!((cursor.caret_rect.x, cursor.caret_rect.y), (x, row.y_px));
            }
        }
        let scrolled = ViewportConfig {
            top_wrap_row: 1,
            ..c
        };
        let view = LayoutEngine::compute_layout(&snap, &scrolled, None);
        assert_eq!(
            view.visible_lines[0].initial.unwrap().rect.y,
            -c.line_height_px
        );
        assert_eq!(
            view.screen_to_line_col(&scrolled, cap.rect.x + 1., 1.),
            (0, cap.col)
        );
        let found = snap.find_matches("Ї");
        assert!(view
            .search_highlights(&snap, &scrolled, snap.revision, &found, None)
            .highlights
            .iter()
            .any(|h| h.rect.height == cap.rect.height));
    }
    #[test]
    fn short_initials_reserve_space_and_do_not_move_the_end_caret_into_padding() {
        let mut snap = TextBuffer::from_string("Їжак\n\nЄдність".into()).create_snapshot();
        snap.cursor_offset = snap.line_col_to_offset(0, 4);
        let c = config();
        let rows = c.wrap_rows(&snap, 0);
        assert_eq!(rows.count(), 3);
        assert_eq!(rows.row_of(4), 0);
        assert!(rows.is_padding(1));
        let view =
            LayoutEngine::compute_layout(&snap, &c, Some((0, snap.line_col_to_offset(0, 1))));
        assert_eq!(view.caret_rect.y, 0.);
        assert!(view.selection_rects.iter().any(|r| r.height == 80.));
        assert_eq!(
            view.visible_lines
                .iter()
                .find(|r| r.line_index == 1)
                .unwrap()
                .y_px,
            90.
        );
        let mut scroll = c;
        assert_eq!(scroll.scroll_rows_counted(&snap, 2), 2);
        assert_eq!(scroll.top_wrap_row, 2);
        assert_eq!(scroll.scroll_rows_counted(&snap, -2), 2);
        assert_eq!(scroll.top_wrap_row, 0);
    }
    #[test]
    fn narrow_unwrapped_complex_and_nonletter_openings_keep_ordinary_layout() {
        for text in ["І\u{308}жак", "12 пункт", "- список", "👩‍💻 текст"]
        {
            let snap = TextBuffer::from_string(text.into()).create_snapshot();
            assert!(
                LayoutEngine::compute_layout(&snap, &config(), None).visible_lines[0]
                    .initial
                    .is_none(),
                "{text}"
            );
        }
        for c in [
            ViewportConfig {
                width_px: 160.,
                ..config()
            },
            ViewportConfig {
                word_wrap: false,
                ..config()
            },
        ] {
            let snap = TextBuffer::from_string("Їжак".into()).create_snapshot();
            assert!(
                LayoutEngine::compute_layout(&snap, &c, None).visible_lines[0]
                    .initial
                    .is_none()
            );
        }
        let snap = TextBuffer::from_string("Їжак\n\nЄдність".into()).create_snapshot();
        let c = ViewportConfig {
            initials: Settings {
                every_paragraph: false,
                ..config().initials
            },
            ..config()
        };
        let view = LayoutEngine::compute_layout(&snap, &c, None);
        assert!(view
            .visible_lines
            .iter()
            .find(|r| r.line_index == 2)
            .unwrap()
            .initial
            .is_none());
    }
    #[test]
    fn opening_titles_and_sections_match_first_body_scope_and_seed() {
        use texted_buffer::paragraphs::ParagraphStyle;
        let text = "Заголовок\nдругий рядок назви\n\nЇжак\n\nЄдність\n\nРозділ\n\nҐанок";
        let mut buffer = TextBuffer::from_string(text.into());
        let at = text[..text.find("Розділ").unwrap()].chars().count();
        buffer
            .set_paragraph_style(
                at,
                Some(ParagraphStyle {
                    role: ParagraphRole::Section,
                    new_page: false,
                    seed: Some(72),
                }),
            )
            .unwrap();
        let snap = buffer.create_snapshot();
        let c = ViewportConfig {
            initials: Settings {
                every_paragraph: false,
                opening_line: Some(0),
                ..config().initials
            },
            ..config()
        };
        let view = LayoutEngine::compute_layout(&snap, &c, None);
        let caps: Vec<_> = view
            .visible_lines
            .iter()
            .filter_map(|r| r.initial.map(|i| (r.line_index, i.ch, i.seed)))
            .collect();
        assert!(!caps
            .iter()
            .any(|&(line, _, _)| [0, 1, 5, 7].contains(&line)));
        assert!(caps.contains(&(3, 'Ї', None)));
        assert!(caps.contains(&(9, 'Ґ', Some(72))));
        let c = ViewportConfig {
            initials: Settings {
                supports: Some(|_| false),
                ..config().initials
            },
            ..config()
        };
        assert!(LayoutEngine::compute_layout(&snap, &c, None)
            .visible_lines
            .iter()
            .all(|r| r.initial.is_none()));
    }
}
