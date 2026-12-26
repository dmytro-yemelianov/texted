//! Cached outline text for editing. Source scalar boundaries survive shaping;
//! the same runs supply painting, wrapping, hit testing and selection geometry.
use crate::{
    appearance::VectorTypography,
    bounded_cache::BoundedCache,
    graphics::{CachedGlyph, DrawList, GlyphKey},
    hands, publication_vector,
};
use std::{cell::RefCell, sync::Arc};
use texted_layout::{
    measured::{Measurement, TextMeasurer},
    page::{self, ShapedRun},
};

/// Keep outline ink centered in the visible row when the line box exceeds the window.
pub(crate) fn row_origin_y(row_y: f32, config: &texted_layout::ViewportConfig, em: f32) -> f32 {
    row_y + 2.0 + (config.line_height_px.min(config.height_px) - em) * 0.5
}

pub(crate) struct ShapedText {
    pub runs: Vec<ShapedRun>,
    pub metrics: Measurement,
}
struct Ink {
    mask: Arc<CachedGlyph>,
    rect: page::Rect,
}
/// A written letter: character, how it joins, seed, typing pace and whether a digit follows
/// a digit.
type WrittenKey = (char, Joining, u32, u8, bool);
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Joining {
    Plain(Option<crate::cursive::Join>),
    Face(hands::Context),
    /// The stroke of a face towards the next character, with that character's own context,
    /// seed and pace.
    Towards(hands::Context, char, hands::Context, u32, u8),
}
pub(crate) struct VectorFont {
    pub settings: VectorTypography,
    pub(crate) source: Option<texted_buffer::BufferSnapshot>,
    shapes: RefCell<BoundedCache<String, Arc<ShapedText>>>,
    ink: BoundedCache<Vec<u32>, Option<Ink>>,
    cursive: BoundedCache<WrittenKey, Vec<Arc<CachedGlyph>>>,
    connections: BoundedCache<WrittenKey, Arc<CachedGlyph>>,
}
/// A share of the fastest pace.
fn hurry(pace: u8) -> f32 {
    f32::from(pace) / f32::from(texted_buffer::character_ids::MAX_PACE)
}
impl VectorFont {
    pub fn new(mut settings: VectorTypography) -> Self {
        settings.normalize();
        Self {
            settings,
            source: None,
            shapes: RefCell::new(BoundedCache::new(256, 8 * 1024 * 1024)),
            ink: BoundedCache::new(2048, 8 * 1024 * 1024),
            cursive: BoundedCache::new(2048, 16 * 1024 * 1024),
            connections: BoundedCache::new(1024, 8 * 1024 * 1024),
        }
    }
    /// The width in ems of a letter the pen writes, or `None` for one set from the font.
    fn written_advance(&self, chars: &[char], at: usize) -> Option<f32> {
        if self.settings.family == crate::appearance::VectorFontFamily::Cursive {
            return crate::cursive::advance(chars[at]);
        }
        let face = hands::face(self.settings.family)?;
        let context =
            face.context(chars, at)
                .flourished(chars, at, self.settings.flourishes.into());
        face.advance(chars[at], context)
            .or_else(|| crate::cursive::advance(chars[at]).map(|a| a * hands::plain_size(face)))
    }
    pub(crate) fn shape(&self, text: &str) -> Arc<ShapedText> {
        let key = text.to_owned();
        if let Some(shape) = self.shapes.borrow().get(&key) {
            return shape.clone();
        }
        let chars: Vec<char> = text.chars().collect();
        let mut runs = Vec::new();
        let mut at = 0;
        while at < chars.len() {
            let mut end = (at + 1024).min(chars.len());
            // Prefer a word boundary for bounded shaping. Never cut a normal word's ligature.
            if end < chars.len() {
                if let Some(space) = chars[at..end].iter().rposition(|c| c.is_whitespace()) {
                    end = at + space + 1;
                }
            }
            let chunk: String = chars[at..end].iter().collect();
            for mut run in crate::publication_shaping::shape_with(
                self.settings.family,
                &chunk,
                self.settings.kerning,
                // Handwriting joins letters itself; a ligature would hide them from it.
                self.settings.ligatures && !self.settings.family.handwritten(),
            ) {
                run.source = run.source.start + at..run.source.end + at;
                if chars[run.source.clone()].iter().all(|c| c.is_control()) {
                    run.cluster.glyphs.clear();
                    run.cluster.advance = if chars[run.source.start] == '\t' {
                        crate::outline_font::advance(self.settings.family, ' ') * 4.0
                    } else {
                        0.0
                    };
                }
                if run.source.len() == 1 {
                    if let Some(advance) = self.written_advance(&chars, run.source.start) {
                        run.cluster.advance = advance;
                    }
                }
                runs.push(run);
            }
            at = end;
        }
        let em = self.settings.pixels();
        let mut carets = vec![0.0; chars.len() + 1];
        let mut breaks = vec![true; chars.len() + 1];
        let mut pen = 0.0;
        for run in &runs {
            let range = run.source.clone();
            let widths: Vec<_> = chars[range.clone()]
                .iter()
                .map(|&c| crate::outline_font::advance(self.settings.family, c).max(0.0))
                .collect();
            let total: f32 = widths.iter().sum();
            let mut within = 0.0;
            carets[range.start] = pen;
            for (i, width) in widths.iter().enumerate() {
                within += if total > 0.0 {
                    width / total
                } else {
                    1.0 / range.len() as f32
                };
                carets[range.start + i + 1] = pen + run.cluster.advance * em * within;
                if range.start + i + 1 < range.end {
                    breaks[range.start + i + 1] = false;
                }
            }
            pen += run.cluster.advance * em;
            carets[range.end] = pen;
        }
        let cost = text.len() * 2
            + carets.capacity() * 4
            + breaks.capacity()
            + runs.capacity() * std::mem::size_of::<ShapedRun>()
            + runs
                .iter()
                .map(|r| r.cluster.glyphs.capacity() * std::mem::size_of::<page::OutlineGlyph>())
                .sum::<usize>();
        let shaped = Arc::new(ShapedText {
            runs,
            metrics: Measurement {
                carets: carets.into(),
                breaks: breaks.into(),
            },
        });
        self.shapes.borrow_mut().insert(key, shaped.clone(), cost);
        shaped
    }
    /// What makes the writing of `text[at]` its own: its seed and the pace it was typed at.
    fn writing(&self, line: usize, source_col: usize, at: usize, ch: char) -> (u32, u8) {
        let column = source_col + at;
        let identity = self.source.as_ref().and_then(|snap| {
            (line < snap.total_lines)
                .then(|| snap.content.line_to_char(line) + column)
                .and_then(|at| snap.character_ids.written(at))
        });
        let seed = identity.map_or_else(
            || (line as u32).wrapping_mul(0x9e3779b9) ^ (column as u32).wrapping_mul(0x85ebca6b),
            |(id, _)| {
                (id as u32).wrapping_mul(0x85ebca6b) ^ ((id >> 32) as u32).wrapping_mul(0x9e3779b9)
            },
        ) ^ ch as u32;
        let pace = identity
            .filter(|_| self.settings.typing_pace)
            .map_or(0, |(_, pace)| pace);
        (seed, pace)
    }
    pub fn draw(
        &mut self,
        target: &mut DrawList,
        text: &str,
        origin: [f32; 2],
        area: [f32; 4],
        color: u32,
    ) {
        self.draw_at(target, text, origin, area, color, 0, 0);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn draw_at(
        &mut self,
        target: &mut DrawList,
        text: &str,
        origin: [f32; 2],
        area: [f32; 4],
        color: u32,
        line: usize,
        source_col: usize,
    ) {
        let shaped = self.shape(text);
        let em = self.settings.pixels();
        let plain_style = crate::cursive::style(&self.settings);
        let chars: Vec<_> = text.chars().collect();
        for run in &shaped.runs {
            if run.source.len() == 1 && self.written_advance(&chars, run.source.start).is_some() {
                let at = run.source.start;
                let ch = chars[at];
                let face = hands::face(self.settings.family);
                // The face that writes this character, and what it sees on the left.
                let own = face.filter(|f| f.has(ch)).map(|f| {
                    let context = f.context(&chars, at);
                    let style = self.settings.flourishes.into();
                    (f, context.flourished(&chars, at, style))
                });
                // Two hands never join each other.
                let plain = |c: &char| !face.is_some_and(|f| f.has(*c));
                let previous = at.checked_sub(1).map(|i| chars[i]);
                let (seed, pace) = self.writing(line, source_col, at, ch);
                let mut style = plain_style.hurried(hurry(pace));
                style.among = ch.is_ascii_digit() && previous.is_some_and(|p| p.is_ascii_digit());
                let (size, drop) = match face {
                    Some(f) if own.is_none() => {
                        (em * hands::plain_size(f), em * hands::plain_drop(f))
                    }
                    _ => (em, 0.),
                };
                let cell = [origin[0] + shaped.metrics.carets[at], origin[1] + drop];
                let entry = previous
                    .filter(plain)
                    .and_then(|p| crate::cursive::join(p, ch));
                let joining = own.map_or(Joining::Plain(entry), |(_, c)| Joining::Face(c));
                let key = (ch, joining, seed, pace, style.among);
                if self.cursive.get(&key).is_none() {
                    let layers = match own {
                        Some((face, context)) => {
                            hands::render(face, ch, context, seed, em, style.speed)
                        }
                        None => crate::cursive::render(ch, entry, seed, size, style),
                    };
                    let cost = layers
                        .iter()
                        .map(|g| {
                            g.coverage.capacity() + g.pen.as_ref().map_or(0, |p| p.plan.bytes())
                        })
                        .sum();
                    self.cursive.insert(key, layers, cost);
                }
                // The sweep of a row's first capital may run out into the margin.
                let mut room = area;
                if at == 0 && own.is_some() && cell[0] >= area[0] {
                    room[0] = (area[0] - em).max(0.);
                }
                for mask in self.cursive.get(&key).into_iter().flatten() {
                    let rect = mask.pen.as_ref().unwrap().rect(cell, mask);
                    target.push_within(rect, room, color, Some(mask.clone()));
                }
                let next = chars.get(run.source.end);
                let join = next
                    .filter(|c| plain(c))
                    .and_then(|&next| crate::cursive::join(ch, next));
                let towards = match (next, own) {
                    (Some(&next), Some((face, context))) => {
                        let (seed, pace) = self.writing(line, source_col, at + 1, next);
                        let after = face.context(&chars, at + 1);
                        Some(Joining::Towards(context, next, after, seed, pace))
                    }
                    _ => join.map(|join| Joining::Plain(Some(join))),
                };
                if let Some(towards) = towards {
                    let key = (ch, towards, seed, pace, style.among);
                    if self.connections.get(&key).is_none() {
                        let mask = match (own, join) {
                            (Some((face, context)), _) => {
                                let Joining::Towards(_, _, _, other, pace) = towards else {
                                    unreachable!("a face joins by its own rules")
                                };
                                // The next letter may have been written at another pace.
                                let next = (other, plain_style.hurried(hurry(pace)).speed);
                                let this = (seed, style.speed);
                                hands::connection(face, &chars, at, context, this, next, em)
                            }
                            (None, Some(join)) => {
                                crate::cursive::connection(ch, join, seed, size, style)
                            }
                            _ => None,
                        };
                        if let Some(mask) = mask {
                            let cost =
                                mask.coverage.capacity() + mask.pen.as_ref().unwrap().plan.bytes();
                            self.connections.insert(key, mask, cost);
                        }
                    }
                    if let Some(mask) = self.connections.get(&key) {
                        let rect = mask.pen.as_ref().unwrap().rect(cell, mask);
                        target.push_within(rect, area, color, Some(mask.clone()));
                    }
                }
                continue;
            }
            if run.cluster.glyphs.is_empty() {
                continue;
            }
            let glyph = page::Glyph {
                shaped: Some(run.cluster.clone()),
                role: page::GlyphRole::Body,
                ch: '\0',
                source: run.source.clone(),
                rect: page::Rect {
                    x: 0.,
                    y: 0.,
                    w: run.cluster.advance * em,
                    h: em,
                },
                hit: page::Rect {
                    x: 0.,
                    y: 0.,
                    w: 0.,
                    h: 0.,
                },
                initial: false,
            };
            let key = publication_vector::glyph_key(&glyph);
            if self.ink.get(&key).is_none() {
                let (scene, bounds) =
                    publication_vector::body_preview_with(self.settings.family, &glyph);
                if scene.paths.iter().all(|p| p.commands.is_empty()) {
                    self.ink.insert(key, None, 0);
                    continue;
                }
                let w = (bounds.w * glyph.rect.w).ceil().max(1.0) as u32;
                let h = (bounds.h * em).ceil().max(1.0) as u32;
                let Some((_, sprite)) = publication_vector::raster(&scene, w, h, [0; 4])
                    .into_iter()
                    .next()
                else {
                    continue;
                };
                let mask = Arc::new(CachedGlyph {
                    pen: None,
                    smooth: true,
                    key: GlyphKey(crate::graphics::next_font_id(), 0),
                    width: w,
                    height: h,
                    coverage: sprite.coverage.clone(),
                });
                let cost = mask.coverage.capacity() + key.capacity() * 4;
                self.ink.insert(
                    key.clone(),
                    Some(Ink {
                        mask,
                        rect: page::Rect {
                            x: bounds.x * glyph.rect.w,
                            y: bounds.y * em,
                            w: bounds.w * glyph.rect.w,
                            h: bounds.h * em,
                        },
                    }),
                    cost,
                );
            }
            if let Some(Some(ink)) = self.ink.get(&key) {
                let x = origin[0] + shaped.metrics.carets[run.source.start];
                target.push_within(
                    [
                        x + ink.rect.x,
                        origin[1] + ink.rect.y,
                        ink.rect.w,
                        ink.rect.h,
                    ],
                    area,
                    color,
                    Some(ink.mask.clone()),
                );
            }
        }
    }
}
impl TextMeasurer for VectorFont {
    fn measure(&self, text: &str) -> Measurement {
        self.shape(text).metrics.clone()
    }
    fn maximum_advance(&self) -> f32 {
        self.settings.pixels() * 2.0
    }
}

pub(crate) struct VisualNavigation {
    font: VectorFont,
    goal: Option<f32>,
    width: f32,
    proportional: bool,
}
impl VisualNavigation {
    pub fn new(settings: Option<VectorTypography>) -> Self {
        Self {
            proportional: settings.is_some(),
            font: VectorFont::new(settings.unwrap_or_default()),
            goal: None,
            width: 0.0,
        }
    }
    pub fn reset_goal(&mut self) {
        self.goal = None;
    }
    pub fn target(
        &mut self,
        snap: &texted_buffer::BufferSnapshot,
        mut config: texted_layout::ViewportConfig,
        settings: Option<VectorTypography>,
        motion: crate::commands::Motion,
    ) -> (usize, usize) {
        use crate::commands::Motion;
        if self.font.settings != settings.unwrap_or_default()
            || self.proportional != settings.is_some()
            || self.width != config.width_px - config.text_x()
        {
            self.font = VectorFont::new(settings.unwrap_or_default());
            self.proportional = settings.is_some();
            self.goal = None;
            self.width = config.width_px - config.text_x();
        }
        let metrics = settings.map(|_| &self.font as &dyn TextMeasurer);
        let (line, col) = snap.offset_to_line_col(snap.cursor_offset);
        let rows = config.wrap_rows_with(snap, line, metrics);
        let row = rows.row_of(col);
        if matches!(motion, Motion::LineStart | Motion::LineEnd) {
            self.goal = None;
            return (
                line,
                if motion == Motion::LineStart {
                    rows.start(row)
                } else {
                    rows.end(row).saturating_sub(usize::from(
                        row + 1 < rows.count() && !rows.is_padding(row + 1),
                    ))
                },
            );
        }
        config.top_line = line;
        config.top_wrap_row = row;
        config.height_px = config.line_height_px;
        config.text_top_px = 0.0;
        let layout = texted_layout::LayoutEngine::compute_layout_with(snap, &config, None, metrics);
        let x = layout.visible_lines[0].x_for_col(&config, col);
        let goal = *self.goal.get_or_insert(x);
        let delta = match motion {
            Motion::Up => -1,
            Motion::Down => 1,
            Motion::Rows(n) => n,
            _ => 0,
        };
        config.top_line = line;
        config.top_wrap_row = row;
        config.scroll_rows_counted_with(snap, delta, metrics);
        // Reserved blank rows belong to the initial, not additional source lines.
        for _ in 0..4 {
            let rows = config.wrap_rows_with(snap, config.top_line, metrics);
            if !rows.is_padding(config.top_wrap_row) {
                break;
            }
            let before = (config.top_line, config.top_wrap_row);
            config.scroll_rows_counted_with(snap, delta.signum(), metrics);
            if before == (config.top_line, config.top_wrap_row) {
                config.top_wrap_row = rows.row_of(rows.end(config.top_wrap_row));
                break;
            }
        }
        let layout = texted_layout::LayoutEngine::compute_layout_with(snap, &config, None, metrics);
        let row = &layout.visible_lines[0];
        (row.line_index, row.col_at(&config, goal).min(row.end_col))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        appearance::{Appearance, EditorRender},
        commands::{EditorCommand, Motion},
        graphics::FontEngine,
    };
    use texted_buffer::TextBuffer;
    use texted_layout::{LayoutEngine, ViewportConfig};
    fn font() -> FontEngine {
        FontEngine::with_editor_settings(&Appearance {
            editor_render: EditorRender::Vector,
            ..Default::default()
        })
    }
    fn config(font: &FontEngine, width: f32) -> ViewportConfig {
        ViewportConfig {
            width_px: width,
            height_px: 2000.0,
            line_height_px: font.line_height_px,
            char_width_px: font.char_width_px,
            word_wrap: true,
            show_line_numbers: false,
            ..Default::default()
        }
    }
    #[test]
    fn a_sweep_reaches_into_the_margin_only_at_the_start_of_a_row() {
        let mut font = VectorFont::new(VectorTypography {
            family: crate::appearance::VectorFontFamily::Chancery,
            size_px: 48,
            flourishes: crate::appearance::Flourishes::Grand,
            ..Default::default()
        });
        let mut leftmost = |text: &str, x: f32| {
            let mut draws = DrawList::default();
            font.draw(&mut draws, text, [x, 100.], [80., 0., 900., 400.], 0xffffff);
            draws
                .draws
                .iter()
                .map(|d| d.rect[0])
                .fold(f32::MAX, f32::min)
        };
        assert!(leftmost("Лев", 80.) < 75.);
        assert!(leftmost("лев", 80.) >= 32.);
        assert!(
            leftmost("Лев", 40.) >= 80.,
            "a row scrolled aside stays inside"
        );
    }
    #[test]
    fn letters_typed_faster_are_written_faster_without_touching_their_neighbours() {
        let paint = |paces: [u8; 4], typing_pace: bool| {
            let mut font = FontEngine::with_editor_settings(&Appearance {
                editor_render: EditorRender::Vector,
                vector_typography: VectorTypography {
                    family: crate::appearance::VectorFontFamily::Cursive,
                    typing_pace,
                    ..Default::default()
                },
                ..Default::default()
            });
            let mut b = TextBuffer::new();
            for (ch, pace) in "нами".chars().zip(paces) {
                b.insert_at_pace(b.cursor_offset(), &ch.to_string(), pace);
            }
            let snap = b.create_snapshot();
            font.bind_snapshot(&snap);
            let c = config(&font, 600.);
            let layout = LayoutEngine::compute_layout_with(&snap, &c, None, font.measurer());
            let mut draws = DrawList::default();
            font.draw_document_row(&mut draws, &layout.visible_lines[0], &c, 2000, 0xffffff);
            draws
                .draws
                .iter()
                .filter_map(|d| d.glyph.as_ref())
                .filter(|g| g.pen.as_ref().is_some_and(|p| !p.mark && !p.connection))
                .map(|g| g.coverage.clone())
                .collect::<Vec<_>>()
        };
        let calm = paint([0; 4], true);
        let hurried = paint([0, 0, 10, 0], true);
        assert_eq!(calm.len(), 4);
        for i in 0..4 {
            assert_eq!(calm[i] == hurried[i], i != 2, "letter {i}");
        }
        assert_eq!(paint([0, 0, 10, 0], false), calm, "switched off");
    }
    #[test]
    fn cursive_existing_ink_survives_insert_delete_newlines_and_undo() {
        use std::collections::HashMap;
        let mut font = FontEngine::with_editor_settings(&Appearance {
            editor_render: EditorRender::Vector,
            vector_typography: VectorTypography {
                family: crate::appearance::VectorFontFamily::Cursive,
                ..Default::default()
            },
            ..Default::default()
        });
        let paint = |font: &mut FontEngine, b: &TextBuffer| {
            let snap = b.create_snapshot();
            font.bind_snapshot(&snap);
            let c = config(font, 600.);
            let layout = LayoutEngine::compute_layout_with(&snap, &c, None, font.measurer());
            let mut draws = DrawList::default();
            for row in &layout.visible_lines {
                font.draw_document_row(&mut draws, row, &c, 2000, 0xffffff);
            }
            let bodies = draws
                .draws
                .iter()
                .filter_map(|d| d.glyph.as_ref())
                .filter(|g| g.pen.as_ref().is_some_and(|p| !p.mark && !p.connection));
            let ids = (0..snap.content.len_chars())
                .filter(|&i| crate::cursive::advance(snap.content.char(i)).is_some())
                .map(|i| snap.character_ids.get(i).unwrap());
            ids.zip(bodies.map(|g| g.coverage.clone()))
                .collect::<HashMap<_, _>>()
        };
        let mut b = TextBuffer::from_string("мама".into());
        let original = paint(&mut font, &b);
        b.insert(0, "Ї\n");
        let next = paint(&mut font, &b);
        for (id, ink) in &original {
            assert_eq!(&next[id], ink);
        }
        let snap = b.create_snapshot();
        let at = snap.content.char_to_byte(4);
        b.insert(at, "ї");
        let next = paint(&mut font, &b);
        for (id, ink) in &original {
            assert_eq!(&next[id], ink, "middle insertion changed existing ink");
        }
        // Simulate a cold process: fresh buffer, JSON round trip, fresh font cache.
        let snap = b.create_snapshot();
        let json = serde_json::to_vec(&snap.character_ids.archive(&snap.content)).unwrap();
        let saved = serde_json::from_slice(&json).unwrap();
        let mut reopened = TextBuffer::from_rope(snap.content.clone());
        reopened.restore_character_ids(&saved).unwrap();
        let mut cold_font = FontEngine::with_editor_settings(&Appearance {
            editor_render: EditorRender::Vector,
            vector_typography: VectorTypography {
                family: crate::appearance::VectorFontFamily::Cursive,
                ..Default::default()
            },
            ..Default::default()
        });
        assert_eq!(paint(&mut cold_font, &reopened), next);
        b.undo();
        b.undo();
        assert_eq!(paint(&mut font, &b), original);
        b.redo();
        b.redo();
        b.delete(0, "Ї\n".len());
        let next = paint(&mut font, &b);
        for (id, ink) in &original {
            assert_eq!(&next[id], ink, "prefix deletion changed existing ink");
        }
    }
    #[test]
    fn cursive_wrap_selection_hits_and_variants_follow_logical_positions() {
        let mut font = FontEngine::with_editor_settings(&Appearance {
            editor_render: EditorRender::Vector,
            vector_typography: VectorTypography {
                family: crate::appearance::VectorFontFamily::Cursive,
                ..Default::default()
            },
            ..Default::default()
        });
        let text = "мама пишу Україна щастя мама пишу office Їжак\nїй мама";
        let snap = TextBuffer::from_string(text.into()).create_snapshot();
        for width in [90., 200., 500.] {
            let c = config(&font, width);
            let layout = LayoutEngine::compute_layout_with(&snap, &c, None, font.measurer());
            let mut draws = DrawList::default();
            for row in &layout.visible_lines {
                font.draw_document_row(&mut draws, row, &c, 2000, 0xffffff);
                let metrics = font.measurer().unwrap().measure(&row.text);
                assert_eq!(row.carets.as_deref(), Some(metrics.carets.as_ref()));
                for col in row.body_start()..row.end_col {
                    let x = row.x_for_col(&c, col);
                    assert_eq!(
                        layout.screen_to_line_col(&c, x, row.y_px + 1.),
                        (row.line_index, col)
                    );
                }
                if row.end_col > row.start_col {
                    let selected = layout
                        .highlight(&c, row, row.start_col, row.end_col)
                        .unwrap();
                    assert!(selected.width > 0.);
                }
            }
            let before: Vec<_> = draws
                .draws
                .iter()
                .map(|d| d.glyph.as_ref().unwrap().key)
                .collect();
            let mut repeat = DrawList::default();
            for row in &layout.visible_lines {
                font.draw_document_row(&mut repeat, row, &c, 2000, 0xffffff);
            }
            assert_eq!(
                before,
                repeat
                    .draws
                    .iter()
                    .map(|d| d.glyph.as_ref().unwrap().key)
                    .collect::<Vec<_>>()
            );
            assert!(!layout
                .search_highlights(
                    &snap,
                    &c,
                    snap.revision,
                    &snap.find_matches("Україна"),
                    None
                )
                .highlights
                .is_empty());
        }
        // Rendering a wrapped substring at the same source position uses exactly
        // the same internal variant for every letter after the row entrance.
        let mut f = VectorFont::new(VectorTypography {
            family: crate::appearance::VectorFontFamily::Cursive,
            ..Default::default()
        });
        let mut full = DrawList::default();
        let mut part = DrawList::default();
        f.draw_at(
            &mut full,
            "мама пишу",
            [0., 0.],
            [0., 0., 500., 200.],
            0xffffff,
            3,
            0,
        );
        f.draw_at(
            &mut part,
            "пишу",
            [0., 0.],
            [0., 0., 500., 200.],
            0xffffff,
            3,
            5,
        );
        for (a, b) in full
            .draws
            .iter()
            .rev()
            .take(3)
            .zip(part.draws.iter().rev().take(3))
        {
            assert_eq!(
                a.glyph.as_ref().unwrap().coverage,
                b.glyph.as_ref().unwrap().coverage
            );
        }
    }
    #[test]
    fn caveat_wraps_hits_and_renders_the_same_ukrainian_runs() {
        let appearance = crate::appearance::Appearance {
            editor_render: crate::appearance::EditorRender::Vector,
            vector_typography: VectorTypography {
                family: crate::appearance::VectorFontFamily::Caveat,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut font = FontEngine::with_editor_settings(&appearance);
        let text = "Їжак щойно з’їв яблуко. Єдність, ґанок, історія. Hello World ddd.";
        let mut snap = TextBuffer::from_string(text.into()).create_snapshot();
        for width in [100., 220., 600.] {
            let c = config(&font, width);
            let layout = LayoutEngine::compute_layout_with(&snap, &c, None, font.measurer());
            assert_eq!(
                layout
                    .visible_lines
                    .iter()
                    .map(|l| l.text.as_str())
                    .collect::<String>(),
                text
            );
            for row in &layout.visible_lines {
                for col in row.start_col..row.end_col {
                    let x = row.x_for_col(&c, col);
                    assert_eq!(layout.screen_to_line_col(&c, x, row.y_px + 1.), (0, col));
                    snap.cursor_offset = snap.line_col_to_offset(0, col);
                    let caret = LayoutEngine::compute_layout_with(&snap, &c, None, font.measurer());
                    assert_eq!((caret.caret_rect.x, caret.caret_rect.y), (x, row.y_px));
                }
            }
            let mut draws = DrawList::default();
            draws.reset(0x202020);
            for row in &layout.visible_lines {
                font.draw_document_row(&mut draws, row, &c, 600, 0xe9dfc8);
            }
            assert!(!draws.draws.is_empty());
            assert!(draws
                .draws
                .iter()
                .all(|d| d.rect[0] >= c.text_x() && d.rect[0] + d.rect[2] <= c.width_px - 8.));
            let keys: Vec<_> = draws
                .draws
                .iter()
                .filter_map(|d| d.glyph.as_ref().map(|g| g.key))
                .collect();
            let mut again = DrawList::default();
            for row in &layout.visible_lines {
                font.draw_document_row(&mut again, row, &c, 600, 0xe9dfc8);
            }
            assert_eq!(
                keys,
                again
                    .draws
                    .iter()
                    .filter_map(|d| d.glyph.as_ref().map(|g| g.key))
                    .collect::<Vec<_>>()
            );
        }
        if let Some(dir) = std::env::var_os("SUVIY_CAVEAT_REVIEW") {
            std::fs::create_dir_all(&dir).unwrap();
            let mut draws = DrawList::default();
            draws.reset(0x202020);
            for (i, family) in crate::appearance::VectorFontFamily::ALL
                .into_iter()
                .enumerate()
            {
                let mut face = VectorFont::new(VectorTypography {
                    family,
                    size_px: 48,
                    ..Default::default()
                });
                face.draw(
                    &mut draws,
                    "Їжак щойно з’їв яблуко.",
                    [24., 30. + i as f32 * 150.],
                    [0., 0., 900., 400.],
                    0xf0e6d2,
                );
                face.draw(
                    &mut draws,
                    "Єдність · Ґанок · Історія · Україна",
                    [24., 90. + i as f32 * 150.],
                    [0., 0., 900., 400.],
                    0xe9bd72,
                );
            }
            let mut raster = crate::raster::Rasterizer::default();
            let pixels = raster
                .render(
                    &draws,
                    900,
                    400,
                    crate::framebuffer::ScreenMapping::new((900, 400), None),
                )
                .unwrap();
            let mut image = b"P6\n900 400\n255\n".to_vec();
            image.extend_from_slice(pixels);
            std::fs::write(
                std::path::PathBuf::from(dir).join("cormorant-caveat.ppm"),
                image,
            )
            .unwrap();
        }
    }
    #[test]
    fn shaped_source_geometry_supports_ukrainian_kerning_ligatures_and_marks() {
        let font = VectorFont::new(Default::default());
        let plain = VectorFont::new(VectorTypography {
            ligatures: false,
            kerning: false,
            ..Default::default()
        });
        assert!(font.measure("WWW").carets[3] > 2.0 * font.measure("iii").carets[3]);
        assert!(font.measure("AVATAR").carets[6] < plain.measure("AVATAR").carets[6]);
        assert!(font.shape("office").runs.len() < plain.shape("office").runs.len());
        for text in [
            "office",
            "Їжак, Єдність, Ґанок, Історія",
            "І\u{308}жак cafe\u{301}",
            "a\tb",
        ] {
            let shape = font.shape(text);
            assert_eq!(shape.metrics.carets.len(), text.chars().count() + 1);
            assert_eq!(
                shape
                    .runs
                    .iter()
                    .flat_map(|r| r.source.clone())
                    .collect::<Vec<_>>(),
                (0..text.chars().count()).collect::<Vec<_>>()
            );
            assert!(shape.metrics.carets.windows(2).all(|p| p[1] >= p[0]));
            assert!(
                shape
                    .runs
                    .iter()
                    .flat_map(|r| &r.cluster.glyphs)
                    .all(|g| g.id != 0),
                "{text}"
            );
        }
        let combined = font.measure("І\u{308}");
        assert!((combined.carets[1] - combined.carets[2]).abs() < 0.01);
    }
    #[test]
    fn wrapped_text_caret_clicks_selection_and_search_share_the_painted_runs() {
        let font = font();
        let text="Їжак office AVATAR. WWWiii слова з лігатурами та українськими літерами. supercalifragilistic";
        let mut snap = TextBuffer::from_string(text.into()).create_snapshot();
        for width in [70.0, 100.0, 180.0, 350.0, 800.0] {
            let c = config(&font, width);
            let layout = LayoutEngine::compute_layout_with(&snap, &c, None, font.measurer());
            assert_eq!(
                layout
                    .visible_lines
                    .iter()
                    .map(|l| l.text.as_str())
                    .collect::<String>(),
                text
            );
            for row in &layout.visible_lines {
                let measured = font.measurer().unwrap().measure(&row.text);
                assert_eq!(row.carets.as_deref(), Some(measured.carets.as_ref()));
                for col in row.start_col..=row.end_col {
                    if col == row.end_col && row.continues {
                        continue;
                    }
                    let x = row.x_for_col(&c, col);
                    assert_eq!(layout.screen_to_line_col(&c, x, row.y_px + 1.0), (0, col));
                    snap.cursor_offset = snap.line_col_to_offset(0, col);
                    let cursor =
                        LayoutEngine::compute_layout_with(&snap, &c, None, font.measurer());
                    assert_eq!((cursor.caret_rect.x, cursor.caret_rect.y), (x, row.y_px));
                }
                if row.end_col > row.start_col {
                    let rect = layout
                        .highlight(&c, row, row.start_col, row.end_col)
                        .unwrap();
                    assert_eq!(rect.x, c.text_x());
                    assert!(
                        (rect.width
                            - measured
                                .carets
                                .last()
                                .unwrap()
                                .min(c.width_px - c.text_x() - 8.0))
                        .abs()
                            < 0.01
                    );
                }
            }
            let matches = snap.find_matches("office");
            let search = layout.search_highlights(&snap, &c, snap.revision, &matches, None);
            assert!(!search.highlights.is_empty());
        }
    }
    #[test]
    fn rendering_reuses_smooth_masks_and_clips_ink_at_the_text_column() {
        let mut font = font();
        let c = config(&font, 210.0);
        let snap = TextBuffer::from_string("office Їжак Є Ґ І".into()).create_snapshot();
        let layout = LayoutEngine::compute_layout_with(&snap, &c, None, font.measurer());
        let mut draws = DrawList::default();
        for line in &layout.visible_lines {
            font.draw_document_row(&mut draws, line, &c, 600, 0xffffff);
        }
        assert!(!draws.draws.is_empty());
        assert!(draws
            .draws
            .iter()
            .all(|d| d.rect[0] >= c.text_x() && d.rect[0] + d.rect[2] <= c.width_px - 8.0));
        assert!(draws.draws.iter().all(|d| d.glyph.as_ref().unwrap().smooth));
        assert!(draws.draws.iter().any(|d| d
            .glyph
            .as_ref()
            .unwrap()
            .coverage
            .iter()
            .any(|v| *v > 0 && *v < 255)));
        let ids = draws
            .draws
            .iter()
            .map(|d| d.glyph.as_ref().unwrap().key)
            .collect::<Vec<_>>();
        draws.reset(0);
        for line in &layout.visible_lines {
            font.draw_document_row(&mut draws, line, &c, 600, 0xffffff);
        }
        assert_eq!(
            ids,
            draws
                .draws
                .iter()
                .map(|d| d.glyph.as_ref().unwrap().key)
                .collect::<Vec<_>>()
        );
    }
    #[test]
    fn no_wrap_uses_pixel_scroll_and_preserves_partly_visible_cluster_coordinates() {
        let font = font();
        let snap =
            TextBuffer::from_string("WWW office iii Їжак WWW office".into()).create_snapshot();
        let mut c = config(&font, 120.0);
        c.word_wrap = false;
        c.left_px = 37.5;
        let layout = LayoutEngine::compute_layout_with(&snap, &c, None, font.measurer());
        let row = &layout.visible_lines[0];
        assert!(row.start_col > 0);
        for col in row.start_col + 1..row.end_col {
            let x = row.x_for_col(&c, col);
            assert_eq!(layout.screen_to_line_col(&c, x, 1.0), (0, col));
        }
    }
    #[test]
    fn queued_visual_navigation_uses_fresh_carets_and_keeps_the_selection_anchor() {
        let font = font();
        let c = config(&font, 200.0);
        let text =
            "WWW iii office Україна довгий абзац для навігації між видимими рядками без стрибків.";
        let mut model = crate::editing::EditorModel::new(ropey::Rope::from_str(text));
        let typography = VectorTypography::default();
        let move_to = |motion, extend| EditorCommand::MoveVisual {
            motion,
            extend,
            config: c,
            typography: Some(typography),
        };
        model.apply(move_to(Motion::Down, true)).unwrap();
        let a = model.buffer.create_snapshot();
        assert_eq!(a.offset_to_line_col(a.cursor_offset).0, 0);
        assert!(a.cursor_offset > 0);
        model.apply(move_to(Motion::Down, true)).unwrap();
        let b = model.buffer.create_snapshot();
        assert!(b.cursor_offset > a.cursor_offset);
        assert_eq!(model.selection.anchor_col, 0);
        model.apply(move_to(Motion::Up, false)).unwrap();
        assert_eq!(
            model.buffer.create_snapshot().cursor_offset,
            a.cursor_offset
        );
        model.apply(move_to(Motion::LineStart, false)).unwrap();
        let snap = model.buffer.create_snapshot();
        let (_, col) = snap.offset_to_line_col(snap.cursor_offset);
        let rows = c.wrap_rows_with(&snap, 0, font.measurer());
        assert_eq!(rows.start(1), col);
        model.apply(move_to(Motion::LineEnd, true)).unwrap();
        assert_eq!(model.selection.anchor_col, col);
        assert_eq!(model.selection.active_col, rows.end(1) - 1);
        model.apply(EditorCommand::Insert("нове".into())).unwrap();
        assert!(model
            .buffer
            .create_snapshot()
            .content
            .to_string()
            .contains("нове"));
    }
    #[test]
    fn very_long_lines_have_bounded_visible_shaping_even_at_a_deep_scroll() {
        let font = font();
        let mut c = config(&font, 800.0);
        let mut snap = TextBuffer::from_string("W".repeat(1_000_000)).create_snapshot();
        c.top_wrap_row = 40_000;
        c.height_px = 300.0;
        let layout = LayoutEngine::compute_layout_with(&snap, &c, None, font.measurer());
        assert!(!layout.visible_lines.is_empty());
        assert!(layout.visible_lines.iter().all(|r| r.text.len() < 1024));
        c.word_wrap = false;
        c.top_wrap_row = 0;
        c.left_px = 6_000_000.0;
        snap.cursor_offset = 100_000;
        let layout = LayoutEngine::compute_layout_with(&snap, &c, None, font.measurer());
        assert!(layout.visible_lines[0].start_col > 10_000);
        assert!(layout.visible_lines[0].text.len() < 1024);
    }
    #[test]
    fn drop_cap_navigation_uses_exclusion_and_skips_reserved_padding_in_both_modes() {
        for settings in [None, Some(VectorTypography::default())] {
            let mut snap = TextBuffer::from_string("Їжак\n\nЄдність".into()).create_snapshot();
            let c = ViewportConfig {
                width_px: 600.,
                height_px: 500.,
                word_wrap: true,
                line_height_px: 30.,
                char_width_px: 10.,
                initials: texted_layout::initial::Settings {
                    lines: 3,
                    every_paragraph: true,
                    em_px: 20.,
                    supports: None,
                    opening_line: None,
                },
                ..Default::default()
            };
            let mut nav = VisualNavigation::new(settings);
            let (line, col) = nav.target(&snap, c, settings, Motion::LineEnd);
            assert_eq!((line, col), (0, 4));
            snap.cursor_offset = snap.line_col_to_offset(line, col);
            let (line, col) = nav.target(&snap, c, settings, Motion::Down);
            assert_eq!((line, col), (1, 0));
            snap.cursor_offset = snap.line_col_to_offset(line, col);
            let (line, col) = nav.target(&snap, c, settings, Motion::Up);
            assert_eq!(line, 0);
            assert!(col <= 4);
        }
    }
}
