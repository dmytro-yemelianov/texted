//! Cached outline text for editing. Source scalar boundaries survive shaping;
//! the same runs supply painting, wrapping, hit testing and selection geometry.
use crate::{
    appearance::VectorTypography,
    bounded_cache::BoundedCache,
    graphics::{CachedGlyph, DrawList, GlyphKey},
    hands::{self, Look},
    publication_vector,
};
use std::{cell::RefCell, sync::Arc};
use suviy_hand::{
    signs::{self, Marked, Style},
    small, Over,
};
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
/// A written letter: character, what it sees on the left, seed, typing pace and look.
type WrittenKey = (char, hands::Context, u32, u8, Look);
/// A stroke over words: its kind, width, height, owner and seed, in tenths of a pixel.
type CrossKey = (Over, [i32; 3], u32);
/// A text and which of its characters are hidden.
type ShapeKey = (String, Vec<bool>);
/// What the signs of a line do to its characters, and the stretches they stand around.
type Signs = (Vec<Marked>, Vec<(Style, std::ops::Range<usize>)>);
/// Longer words above the line stay in it, for no gap has room for them.
const ABOVE: usize = 60;
/// Longer lines are not searched for signs.
const LONGEST: usize = 20_000;
pub(crate) struct VectorFont {
    pub settings: VectorTypography,
    face: Option<hands::Held>,
    pub(crate) source: Option<texted_buffer::BufferSnapshot>,
    /// Whether the signs around the caret are shown, to be edited. Others are always hidden.
    pub(crate) editing: bool,
    shapes: RefCell<BoundedCache<ShapeKey, Arc<ShapedText>>>,
    ink: BoundedCache<Vec<u32>, Option<Ink>>,
    cursive: BoundedCache<WrittenKey, Vec<Arc<CachedGlyph>>>,
    /// By the letter a join leaves and the one it reaches.
    connections: BoundedCache<(WrittenKey, WrittenKey), Arc<CachedGlyph>>,
    /// The signs in a line, by its text.
    signs: RefCell<BoundedCache<String, Arc<Signs>>>,
    crosses: BoundedCache<CrossKey, Option<Arc<CachedGlyph>>>,
    /// The same hand for words above the line, by its zoom.
    small: Vec<VectorFont>,
    /// The size of its letters against those of the line. Under 1 it writes such words, so
    /// they are its line.
    share: f32,
    /// How far apart the rows are, in pixels.
    rows: Option<f32>,
    /// Where those words were drawn since the document was bound, and where their end is in it.
    pub(crate) lifted: Vec<([f32; 4], (usize, usize))>,
    /// Whether rows are kept as they are drawn, for real ink to take their place.
    pub(crate) keeps: bool,
    pub(crate) kept: Vec<crate::row_ink::Drawn>,
    /// The top of the page, over which no words above a line may go.
    ceiling: f32,
}
fn writer<'a>(
    face: &'a Option<hands::Held>,
    settings: &VectorTypography,
    chars: &'a [char],
    at: usize,
) -> Option<hands::Writer<'a>> {
    hands::Writer::new(face.as_ref()?, settings.flourishes, chars, at)
}
/// What gives a character its shape: its id, or its place if it has none.
pub(crate) fn seed_of(id: Option<u64>, line: usize, column: usize, ch: char) -> u32 {
    id.map_or_else(
        || (line as u32).wrapping_mul(0x9e3779b9) ^ (column as u32).wrapping_mul(0x85ebca6b),
        |id| (id as u32).wrapping_mul(0x85ebca6b) ^ ((id >> 32) as u32).wrapping_mul(0x9e3779b9),
    ) ^ ch as u32
}
/// A share of the fastest pace.
pub(crate) fn hurry(pace: u8) -> f32 {
    f32::from(pace) / f32::from(texted_buffer::character_ids::MAX_PACE)
}
impl VectorFont {
    /// The side of a square that holds a small letter, in whole pixels, for a hand.
    pub(crate) fn cell(&self) -> Option<f32> {
        let face = self.face.as_ref()?;
        Some((face.x_height() * self.settings.pixels()).round().max(1.))
    }
    /// How far apart this paper sets the rows of a hand, in whole pixels.
    pub(crate) fn row(&self, paper: crate::appearance::Paper) -> Option<f32> {
        let pitch = paper.pitch(self.face.as_ref()?.x_height())?;
        Some((pitch * self.cell()?).round())
    }
    /// The foot of the letters under the top of their line, in pixels, for a hand.
    pub(crate) fn baseline(&self) -> Option<f32> {
        let face = self.face.as_ref()?;
        Some(face.baseline() * self.settings.pixels())
    }
    pub fn new(mut settings: VectorTypography) -> Self {
        settings.normalize();
        Self {
            settings,
            face: hands::face(settings.family),
            small: Vec::new(),
            share: 1.,
            rows: None,
            lifted: Vec::new(),
            keeps: false,
            kept: Vec::new(),
            ceiling: 0.,
            source: None,
            editing: true,
            shapes: RefCell::new(BoundedCache::new(256, 8 * 1024 * 1024)),
            ink: BoundedCache::new(2048, 8 * 1024 * 1024),
            cursive: BoundedCache::new(2048, 16 * 1024 * 1024),
            connections: BoundedCache::new(1024, 8 * 1024 * 1024),
            signs: RefCell::new(BoundedCache::new(256, 1024 * 1024)),
            crosses: BoundedCache::new(256, 16 * 1024 * 1024),
        }
    }
    /// Tells how far apart its rows are, in pixels.
    pub(crate) fn with_rows(mut self, rows: f32) -> Self {
        self.rows = Some(rows);
        self
    }
    fn above(&self) -> bool {
        self.share < 1.
    }
    /// The width in ems of a letter the pen writes, or `None` for one set from the font.
    fn written_advance(&self, chars: &[char], at: usize) -> Option<f32> {
        match writer(&self.face, &self.settings, chars, at) {
            Some(w) => {
                let wide = if self.above() {
                    suviy_hand::small::WIDE
                } else {
                    1.
                };
                Some(w.face.advance(chars[at], w.context)? * w.size * wide)
            }
            // A face may set its own space.
            None => self.face.as_ref()?.advance(chars[at], Default::default()),
        }
    }
    pub(crate) fn shape(&self, text: &str) -> Arc<ShapedText> {
        self.shape_hiding(text, Vec::new())
    }
    /// Shapes a part of a line of the document, without the signs that are hidden there.
    pub(crate) fn shape_at(&self, text: &str, place: (usize, usize)) -> Arc<ShapedText> {
        self.shape_hiding(text, self.hidden(text, place))
    }
    fn shape_hiding(&self, text: &str, hidden: Vec<bool>) -> Arc<ShapedText> {
        let key = (text.to_owned(), hidden);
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
                let gone = |at: usize| key.1.get(at) == Some(&true);
                if run.source.clone().all(gone) {
                    run.cluster.glyphs.clear();
                    run.cluster.advance = 0.;
                } else if run.source.len() == 1 {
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
        // What is hidden goes with the text before it.
        for (at, pair) in key.1.windows(2).enumerate() {
            breaks[at + 1] &= pair != [true, true];
        }
        let cost = text.len() * 2
            + key.1.capacity() * 2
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
        let seed = seed_of(identity.map(|(id, _)| id), line, column, ch);
        let pace = identity
            .filter(|_| self.settings.typing_pace)
            .map_or(0, |(_, pace)| pace);
        (seed, pace)
    }
    /// The signs of the line a row belongs to, since they may stand in its other rows, and
    /// where the row starts in it. Without a document the row is all there is.
    fn signs(&self, text: &str, (line, col): (usize, usize)) -> (Arc<Signs>, Option<usize>) {
        let chars = text.chars().count();
        let whole = self.source.as_ref().and_then(|snap| {
            let whole = (line < snap.total_lines).then(|| snap.content.line(line))?;
            let end = col + chars;
            // A caller may draw a text of its own.
            (whole.len_chars() <= LONGEST
                && end <= whole.len_chars()
                && whole.slice(col..end) == *text)
                .then(|| whole.to_string())
        });
        let col = whole.as_ref().map(|_| col);
        let whole = whole.unwrap_or_else(|| text.to_owned());
        if let Some(signs) = self.signs.borrow().get(&whole) {
            return (signs.clone(), col);
        }
        let chars: Vec<_> = whole.chars().collect();
        let mut marked = signs::read(&chars);
        // Signs with nothing between them yet wait for words.
        for at in 0..chars.len().saturating_sub(3) {
            if chars[at..at + 4] == ['{', '{', '}', '}'] {
                marked[at..at + 4].iter_mut().for_each(|m| m.sign = true);
            }
        }
        let signs = Arc::new((marked, signs::pairs(&chars)));
        let cost = whole.len() * 2
            + std::mem::size_of_val(&signs.0[..])
            + signs.1.capacity() * std::mem::size_of::<(Style, std::ops::Range<usize>)>();
        self.signs.borrow_mut().insert(whole, signs.clone(), cost);
        (signs, col)
    }
    /// The styles of a row's characters.
    fn marked(&self, text: &str, chars: usize, place: (usize, usize)) -> Vec<Marked> {
        let (signs, col) = self.signs(text, place);
        let col = col.unwrap_or(0);
        signs.0[col..col + chars].to_vec()
    }
    /// Which characters of a row are signs nobody edits now: they take no room and no ink.
    /// Empty if there are none.
    fn hidden(&self, text: &str, place: (usize, usize)) -> Vec<bool> {
        let (Some(_), Some(snap)) = (&self.face, &self.source) else {
            return Vec::new();
        };
        let (signs, Some(col)) = self.signs(text, place) else {
            return Vec::new();
        };
        let caret = snap.offset_to_line_col(snap.cursor_offset);
        let edited = |range: &std::ops::Range<usize>| {
            self.editing
                && !self.above()
                && caret.0 == place.0
                && (range.start..=range.end).contains(&caret.1)
        };
        let mut hidden = Vec::new();
        if signs.1.is_empty() {
            return hidden;
        }
        let chars: Vec<char> = text.chars().collect();
        let mut hide = |range: std::ops::Range<usize>| {
            let end = range.end.saturating_sub(col).min(chars.len());
            let start = range.start.saturating_sub(col).min(end);
            if start < end {
                hidden.resize(chars.len(), false);
                hidden[start..end].fill(true);
            }
        };
        for (style, range) in &signs.1 {
            let above = *style == Style::Insert;
            if edited(range) || above && (self.above() || range.len() - 4 > ABOVE) {
                continue;
            }
            if !above {
                hide(range.start..range.start + 2);
                hide(range.end - 2..range.end);
                continue;
            }
            hide(range.clone());
            // The gaps on both sides are one gap in the line, and a comma has none before it.
            let at = |at: usize| at.checked_sub(col).and_then(|at| chars.get(at));
            let before = range.start.checked_sub(1).and_then(at);
            let gap = |c: Option<&char>| c.is_some_and(|c| c.is_whitespace());
            if gap(at(range.end)) && (gap(before) || range.start == 0) {
                hide(range.end..range.end + 1);
            } else if gap(before) && at(range.end).is_some_and(|c| ".,;:!?…)»".contains(*c)) {
                hide(range.start - 1..range.start);
            }
        }
        hidden
    }
    /// Draws lines, rings and scribbles over the words of a row. `tops` tells how far each
    /// letter reaches above the baseline.
    #[allow(clippy::too_many_arguments)]
    fn cross(
        &mut self,
        target: &mut DrawList,
        chars: &[char],
        marked: &[Marked],
        carets: &[f32],
        tops: &[f32],
        origin: [f32; 2],
        area: [f32; 4],
        color: u32,
        place: (usize, usize),
    ) {
        let em = self.settings.pixels();
        for (style, ..) in Style::ALL {
            let Style::Over(over) = style else { continue };
            let on = |at: usize| marked[at].styles & style.bit() != 0 && !marked[at].sign;
            let mut at = 0;
            while at < chars.len() {
                if !on(at) || chars[at].is_whitespace() {
                    at += 1;
                    continue;
                }
                let start = at;
                // Up to the last letter, and no wider than one stroke can be.
                let mut end = at + 1;
                while at < chars.len() && (on(at) || marked[at].sign && at > start) {
                    if carets[at + 1] - carets[start] > suviy_hand::LARGEST * 0.9 {
                        break;
                    }
                    at += 1;
                    if on(at - 1) && !chars[at - 1].is_whitespace() {
                        end = at;
                    }
                }
                at = at.max(end);
                // The second character of the sign behind it, if that is in this row.
                let owner = if marked.get(end + 1).is_some_and(|m| m.sign) {
                    end + 1
                } else {
                    end - 1
                };
                let top = tops[start..end].iter().fold(0., |a: f32, &b| a.max(b));
                let sizes = [
                    carets[end] - carets[start],
                    top,
                    carets[owner] - carets[start],
                ];
                let tenths = sizes.map(|v| (v * 10.).round() as i32);
                let (seed, _) = self.writing(place.0, place.1, start, chars[start]);
                let key = (over, tenths, seed);
                let Some(face) = &self.face else { return };
                if self.crosses.get(&key).is_none() {
                    let [width, top, owner] = sizes;
                    let mask = hands::cross(
                        face,
                        over,
                        [width, top],
                        seed,
                        em,
                        owner,
                        self.settings.tool,
                        self.share,
                    );
                    let cost = mask.as_ref().map_or(0, |mask| {
                        mask.coverage.capacity() + mask.pen.as_ref().map_or(0, |p| p.plan.bytes())
                    });
                    self.crosses.insert(key, mask, cost);
                }
                if let Some(Some(mask)) = self.crosses.get(&key) {
                    let cell = [origin[0] + carets[owner], origin[1]];
                    let rect = mask.pen.as_ref().unwrap().rect(cell, mask);
                    // Rings may reach into the margin.
                    let mut room = area;
                    room[0] = (area[0] - em).max(0.);
                    target.push_within(rect, room, color, Some(mask.clone()));
                }
            }
        }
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
        self.ceiling = area[1];
        let Some(small) = self.face.as_ref().filter(|_| self.keeps) else {
            self.draw_row(target, text, origin, area, color, line, source_col);
            return;
        };
        let small = small.x_height() * self.settings.pixels();
        // The whole row, though only a part of it may be on the page.
        let mut row = DrawList::default();
        let all = [area[0], f32::MIN / 4., area[2], f32::MAX / 4.];
        self.draw_row(&mut row, text, origin, all, color, line, source_col);
        let from = target.draws.len();
        for draw in &row.draws {
            target.push_again(draw, area);
        }
        let chars = text.chars().count();
        let hidden = self.hidden(text, (line, source_col));
        let marked = self.marked(text, chars, (line, source_col));
        // Signs that are shown are being edited.
        let edited = (0..chars).any(|at| marked[at].sign && hidden.get(at) != Some(&true));
        if !edited && target.draws.len() > from {
            self.kept.push(crate::row_ink::Drawn {
                row: row.draws,
                range: from..target.draws.len(),
                area,
                origin,
                small,
                tool: self.settings.tool,
                place: (line, source_col..source_col + chars),
            });
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn draw_row(
        &mut self,
        target: &mut DrawList,
        text: &str,
        origin: [f32; 2],
        area: [f32; 4],
        color: u32,
        line: usize,
        source_col: usize,
    ) {
        let hidden = self.hidden(text, (line, source_col));
        let shaped = self.shape_hiding(text, hidden.clone());
        let em = self.settings.pixels();
        let plain_style = crate::cursive::style(&self.settings);
        let tool = self.settings.tool;
        let chars: Vec<_> = text.chars().collect();
        let mut marked = if self.face.is_some() {
            self.marked(text, chars.len(), (line, source_col))
        } else {
            Vec::new()
        };
        // Nothing is drawn for what is hidden, not even lines over it.
        for (m, _) in marked.iter_mut().zip(&hidden).filter(|(_, &gone)| gone) {
            *m = Marked {
                styles: 0,
                sign: true,
            };
        }
        let look = |at: usize| match marked[at] {
            Marked { sign: true, .. } => Look::Sign,
            Marked { styles, .. } if styles & Style::Erase.bit() != 0 => Look::Gone,
            Marked { styles, .. } if styles & Style::Press.bit() != 0 => Look::Heavy,
            _ => Look::Plain,
        };
        let mut tops = vec![0.; marked.len()];
        // Where the word began and the seed of its first letter.
        let mut word: Option<(usize, u32)> = None;
        for run in &shaped.runs {
            if hidden.get(run.source.start) == Some(&true) {
                continue;
            }
            if chars[run.source.start].is_whitespace() {
                word = None;
            }
            if run.source.len() == 1 && self.written_advance(&chars, run.source.start).is_some() {
                let at = run.source.start;
                let Some(writer) = writer(&self.face, &self.settings, &chars, at) else {
                    continue;
                };
                let ch = chars[at];
                let (seed, pace) = self.writing(line, source_col, at, ch);
                let style = |pace| plain_style.hurried(hurry(pace));
                let size = em * writer.size;
                if word.is_none() && !marked[at].sign {
                    word = Some((at, seed));
                }
                let left = shaped.metrics.carets[at];
                let above = word.map_or(0., |(start, seed)| {
                    suviy_hand::paper::float(seed, (left - shaped.metrics.carets[start]) / em)
                });
                let own = self.face.as_ref().map_or(0., |face| face.x_height());
                let cell = [
                    origin[0] + left,
                    origin[1] + em * (writer.drop - above * own),
                ];
                let key = (ch, writer.context, seed, pace, look(at));
                if self.cursive.get(&key).is_none() {
                    let layers = hands::render(
                        writer.face,
                        ch,
                        writer.context,
                        seed,
                        size,
                        style(pace),
                        look(at),
                        tool,
                        self.share,
                    );
                    let cost = layers
                        .iter()
                        .map(|g| {
                            g.coverage.capacity() + g.pen.as_ref().map_or(0, |p| p.plan.bytes())
                        })
                        .sum();
                    self.cursive.insert(key, layers, cost);
                }
                // The first letter of a row may run out into the margin.
                let mut room = area;
                if at == 0 && cell[0] >= area[0] {
                    room[0] = (area[0] - em).max(0.);
                }
                for mask in self.cursive.get(&key).into_iter().flatten() {
                    let rect = mask.pen.as_ref().unwrap().rect(cell, mask);
                    let own = self.face.as_ref().map_or(0., |face| face.baseline());
                    tops[at] = f32::max(tops[at], origin[1] + own * em - rect[1] - 1.);
                    target.push_within(rect, room, color, Some(mask.clone()));
                }
                let joins = |at: usize| marked.get(at).is_some_and(|m| !m.sign);
                if let Some((next, after)) = writer.next().filter(|_| joins(at) && joins(at + 1)) {
                    // The next letter may have been written at another pace.
                    let other = if writer.face.reaches_for_ink() {
                        self.writing(line, source_col, at + 1, next)
                    } else {
                        (0, 0)
                    };
                    let key = (key, (next, after, other.0, other.1, look(at + 1)));
                    if self.connections.get(&key).is_none() {
                        let this = (seed, style(pace));
                        let next = (other.0, style(other.1));
                        if let Some(mask) =
                            hands::connection(&writer, this, next, size, look(at), tool, self.share)
                        {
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
        if marked.iter().any(|m| m.sign || m.styles != 0) {
            let carets = &shaped.metrics.carets;
            let place = (line, source_col);
            self.cross(
                target, &chars, &marked, carets, &tops, origin, area, color, place,
            );
            self.lift(
                target, text, &hidden, carets, &tops, origin, area, color, place,
            );
        }
    }
    /// Writes hidden words above the line, over the gap they stand in or over the words struck
    /// out before them.
    #[allow(clippy::too_many_arguments)]
    fn lift(
        &mut self,
        target: &mut DrawList,
        text: &str,
        hidden: &[bool],
        carets: &[f32],
        tops: &[f32],
        origin: [f32; 2],
        area: [f32; 4],
        color: u32,
        place: (usize, usize),
    ) {
        if self.above() || hidden.is_empty() {
            return;
        }
        let (signs, Some(col)) = self.signs(text, place) else {
            return;
        };
        let (Some(snap), Some(face)) = (self.source.clone(), &self.face) else {
            return;
        };
        let (em, own, x_height) = (self.settings.pixels(), face.baseline(), face.x_height());
        let line: Vec<char> = snap.content.line(place.0).chars().collect();
        let mut free = f32::MIN;
        for (_, range) in signs.1.iter().filter(|p| p.0 == Style::Insert) {
            let Some(at) = range.start.checked_sub(col) else {
                continue;
            };
            if hidden.get(at) != Some(&true) {
                continue;
            }
            let end = (range.end - col).min(hidden.len());
            let gap = |at: usize| line[at].is_whitespace();
            // Struck out words are replaced by those above them.
            let replaced = signs.1.iter().filter(|(style, old)| {
                let struck = [Over::Strike, Over::Scribble, Over::Crosses];
                (*style == Style::Erase || struck.iter().any(|&over| *style == Style::Over(over)))
                    && old.start >= col
                    && old.end <= range.start
                    && (old.end..range.start).all(|at| gap(at) || signs.0[at].sign)
            });
            let old = replaced.max_by_key(|p| p.1.end);
            let old = old.map(|(style, old)| (*style, old.start - col..old.end - col));
            let middle = match &old {
                Some((_, old)) => (carets[old.start] + carets[old.end]) / 2.,
                None if at > 0 && gap(range.start - 1) && !hidden[at - 1] => {
                    (carets[at - 1] + carets[at]) / 2.
                }
                None if end < hidden.len() && gap(col + end) && !hidden[end] => {
                    (carets[end] + carets[end + 1]) / 2.
                }
                None => carets[at],
            };
            let mut words = range.start + 2..range.end - 2;
            while words.start + 1 < words.end && gap(words.start) {
                words.start += 1;
            }
            let written: String = line[words.clone()].iter().collect();
            let there = (place.0, words.start);
            let room = area[2] - area[0];
            let first = place.0 == 0 && col == 0;
            let rows = self.rows.filter(|_| !first).map(|rows| rows / em);
            let ragged = old
                .as_ref()
                .is_some_and(|o| ![Style::Over(Over::Strike), Style::Erase].contains(&o.0));
            let [clear, most] = if ragged { [0.34, 0.92] } else { [0.05, 0.8] };
            // Tall letters under it, or all it stands over, once its place is known.
            let tallest = |from: f32, to: f32| {
                let under = |at: &usize| carets[*at] < to && carets[*at + 1] > from;
                let tall = (0..tops.len()).filter(under).map(|at| tops[at]);
                (tall.fold(0., f32::max) / em + clear).min(most)
            };
            let set = |cover: f32| {
                // Between close rows words may touch tall letters, but not what covers them.
                let close = rows.is_some_and(|rows| rows < 2.4 * x_height);
                let cover = if close && !ragged { 0. } else { cover };
                small::above(x_height, rows, cover)
            };
            // Never wider than the page.
            let (_, mut share) = set(0.);
            let mut small = self.small(share);
            let width = |small: &Self| {
                let shaped = small.shape_at(&written, there);
                *shaped.metrics.carets.last().unwrap()
            };
            let mut wide = width(&small);
            if wide > room {
                share *= (room / wide * 20.).floor().max(1.) / 20.;
                self.small.push(small);
                small = self.small(share);
                wide = width(&small);
            }
            let left = (origin[0] + middle - wide / 2.)
                .min(area[2] - wide)
                .max(area[0])
                .max(free);
            let from = left - origin[0];
            let high = set(tallest(from, from + wide)).0 * em;
            let size = small.settings.pixels();
            free = left + wide + 0.25 * em;
            let mut y = origin[1] + own * em - high - own * size;
            if place.0 == 0 && col == 0 {
                // Nothing is above the first row, so tall letters would be cut off there.
                y = y.max(self.ceiling - (own - 0.78) * size);
            }
            small.source = Some(snap.clone());
            small.ceiling = self.ceiling;
            small.draw_row(target, &written, [left, y], area, color, there.0, there.1);
            small.source = None;
            self.small.push(small);
            self.lifted
                .push(([left, y, wide, size], (place.0, range.end - 2)));
            if old.is_none() {
                let (seed, _) = self.writing(place.0, range.start, 0, '{');
                let top = high - 0.07 * em;
                let key = (Over::Caret, [0, (top * 10.) as i32, 0], seed);
                if self.crosses.get(&key).is_none() {
                    let Some(face) = &self.face else { return };
                    let mask = hands::cross(
                        face,
                        Over::Caret,
                        [0., top],
                        seed,
                        em,
                        0.,
                        self.settings.tool,
                        1.,
                    );
                    let cost = mask.as_ref().map_or(0, |mask| {
                        mask.coverage.capacity() + mask.pen.as_ref().map_or(0, |p| p.plan.bytes())
                    });
                    self.crosses.insert(key, mask, cost);
                }
                if let Some(Some(mask)) = self.crosses.get(&key) {
                    let cell = [origin[0] + middle, origin[1]];
                    let rect = mask.pen.as_ref().unwrap().rect(cell, mask);
                    target.push_within(rect, area, color, Some(mask.clone()));
                }
            }
        }
    }
    /// The same hand at a share of its size, taken out of `self` while it writes.
    fn small(&mut self, share: f32) -> Self {
        // Rounded up, words that must fit the page might not.
        let zoom = (f32::from(self.settings.zoom_percent) * share + 0.01) as u16;
        let settings = VectorTypography {
            zoom_percent: zoom.max(10),
            ..self.settings
        };
        if let Some(at) = self.small.iter().position(|f| f.settings == settings) {
            return self.small.swap_remove(at);
        }
        // Words too long for the page are rare, so few sizes are kept.
        self.small.truncate(2);
        Self {
            share: share.min(0.99),
            ..Self::new(settings)
        }
    }
}
impl TextMeasurer for VectorFont {
    fn measure(&self, text: &str) -> Measurement {
        self.shape(text).metrics.clone()
    }
    fn measure_at(&self, text: &str, place: (usize, usize)) -> Measurement {
        self.shape_at(text, place).metrics.clone()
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
        self.font.source = Some(snap.clone());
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
            font.bind_snapshot(&snap, true);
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
            font.bind_snapshot(&snap, true);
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
                .filter(|&i| suviy_hand::hands::cursive().has(snap.content.char(i)))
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
    #[test]
    fn words_put_in_later_stand_above_their_gap_or_the_words_they_replace() {
        use crate::appearance::VectorFontFamily::{Bastarda, Chancery, Cursive};
        for family in [Cursive, Chancery, Bastarda] {
            let mut font = FontEngine::with_editor_settings(&Appearance {
                editor_render: EditorRender::Vector,
                vector_typography: VectorTypography {
                    family,
                    ..Default::default()
                },
                ..Default::default()
            });
            let mut show = |text: &str, caret: usize, width: f32| {
                let mut snap = TextBuffer::from_string(text.into()).create_snapshot();
                snap.cursor_offset = snap.line_col_to_offset(0, caret);
                font.bind_snapshot(&snap, true);
                let c = config(&font, width);
                let layout = LayoutEngine::compute_layout_with(&snap, &c, None, font.measurer());
                let mut draws = DrawList::default();
                for row in &layout.visible_lines {
                    font.draw_document_row(&mut draws, row, &c, 2000, 0xffffff);
                }
                (layout, font.lifted(), draws.draws.len(), c)
            };
            let carets = |text: &str, shown: &texted_layout::ViewportLayout| {
                let row = &shown.visible_lines[0];
                assert_eq!(row.text.trim_end(), text);
                row.carets.clone().unwrap()
            };
            let text = "тут {{дуже}} синє";
            let (layout, lifted, ink, c) = show(text, 0, 900.);
            let x = carets(text, &layout);
            // The line is as long as without them.
            let plain = carets("тут синє", &show("тут синє", 0, 900.).0);
            assert_eq!(x.last(), plain.last(), "{family:?}");
            let [([left, top, wide, high], place)] = lifted[..] else {
                panic!("{lifted:?}")
            };
            let gap = c.text_x() + (x[3] + x[4]) / 2.;
            assert!((left + wide / 2. - gap).abs() < 1., "{family:?}");
            assert_eq!(place, (0, 10));
            assert!(top + high < layout.visible_lines[0].y_px + c.line_height_px);
            // One mark in the gap is the only other ink.
            assert!(ink > show("тут синє", 0, 900.).2 + 1);
            // At the caret they come down to be edited.
            let (layout, lifted, ..) = show(text, 7, 900.);
            assert!(lifted.is_empty());
            assert!(carets(text, &layout)[10] > x[10]);
            // Over struck out words, without a mark.
            let text = "а ~~синє~~ {{тепле}} море";
            let (layout, lifted, _, c) = show(text, 0, 900.);
            let x = carets(text, &layout);
            let ([left, _, wide, _], _) = lifted[0];
            assert!((left + wide / 2. - c.text_x() - (x[4] + x[8]) / 2.).abs() < 1.);
            // Neighbours do not lie on one another, and none leaves the page.
            let (_, lifted, _, c) = show("а {{довге слово}} б {{довге слово}} в", 0, 400.);
            assert!(lifted[0].0[0] + lifted[0].0[2] < lifted[1].0[0]);
            assert!(lifted[0].0[0] >= c.text_x());
            let long = "{{слово і ще одне слово і ще одне слово}} далі";
            let (layout, lifted, _, c) = show(long, long.chars().count(), 260.);
            assert_eq!(
                layout.visible_lines.len(),
                1,
                "a row is not cut inside them"
            );
            assert!(lifted[0].0[2] <= c.width_px - 8. - c.text_x());
        }
    }
    #[test]
    fn signs_take_no_room_until_the_caret_comes_to_them() {
        use crate::appearance::VectorFontFamily::{Bastarda, Chancery, Cursive};
        for family in [Cursive, Chancery, Bastarda] {
            let settings = VectorTypography {
                family,
                ..Default::default()
            };
            let mut font = FontEngine::with_editor_settings(&Appearance {
                editor_render: EditorRender::Vector,
                vector_typography: settings,
                ..Default::default()
            });
            let mut show = |text: &str, caret: usize, editing: bool, width: f32| {
                let mut snap = TextBuffer::from_string(text.into()).create_snapshot();
                snap.cursor_offset = snap.line_col_to_offset(0, caret);
                font.bind_snapshot(&snap, editing);
                let c = config(&font, width);
                let layout = LayoutEngine::compute_layout_with(&snap, &c, None, font.measurer());
                let mut draws = DrawList::default();
                for row in &layout.visible_lines {
                    font.draw_document_row(&mut draws, row, &c, 2000, 0xffffff);
                }
                (layout, draws.draws.len(), c)
            };
            let text = "тут ~~синє~~ море {{а}}";
            let xs = |shown: &(texted_layout::ViewportLayout, usize, ViewportConfig)| {
                shown.0.visible_lines[0].carets.clone().unwrap()
            };
            let away = show(text, 0, true, 900.);
            let x = xs(&away);
            assert_eq!([x[4], x[10]], [x[6], x[12]], "{family:?}");
            assert!(x[6] < x[7] && x[12] < x[13]);
            // Words above the line take no room in it either, and leave one gap.
            assert_eq!(x[18], x[23]);
            // At either end of the stretch or in it, they can be edited.
            for caret in [4, 5, 8, 12] {
                let near = show(text, caret, true, 900.);
                assert!(xs(&near)[6] > x[6], "{family:?} {caret}");
                assert_eq!(near.1, away.1 + 4, "the ink of four signs");
                assert_eq!(xs(&show(text, caret, false, 900.)), x, "only read");
            }
            for caret in [3, 13] {
                assert_eq!(xs(&show(text, caret, true, 900.)), x);
            }
            // A click finds the word, and the caret stands where it is drawn.
            let row = &away.0.visible_lines[0];
            let middle = (x[7] + x[8]) / 2. + away.2.text_x();
            assert!((7..=8).contains(&row.col_at(&away.2, middle)));
            // Rows break as if the signs were not there.
            let long = "думка про море і про вітер";
            let plain = show(long, 0, false, 200.).0.visible_lines;
            let marked = show(&format!("__{long}__"), 0, false, 200.).0.visible_lines;
            let words = |rows: &[texted_layout::VisibleLine]| -> Vec<String> {
                rows.iter().map(|r| r.text.replace('_', "")).collect()
            };
            assert!(plain.len() > 1);
            assert_eq!(words(&plain), words(&marked), "{family:?}");
            // Up and down go straight past hidden signs.
            let mut snap =
                TextBuffer::from_string("море море\n~~море~~ море".into()).create_snapshot();
            snap.cursor_offset = snap.line_col_to_offset(0, 6);
            let c = config(&font, 900.);
            let target = VisualNavigation::new(Some(settings)).target(
                &snap,
                c,
                Some(settings),
                Motion::Down,
            );
            assert_eq!(target, (1, 10));
        }
    }
    #[test]
    fn signs_put_strokes_over_words_in_every_row_and_the_pen_makes_them_last() {
        use crate::appearance::VectorFontFamily::{Bastarda, Chancery, Cursive};
        for family in [Cursive, Chancery, Bastarda] {
            let mut font = FontEngine::with_editor_settings(&Appearance {
                editor_render: EditorRender::Vector,
                vector_typography: VectorTypography {
                    family,
                    ..Default::default()
                },
                ..Default::default()
            });
            let mut paint = |text: &str, width: f32| {
                let snap = TextBuffer::from_string(text.into()).create_snapshot();
                font.bind_snapshot(&snap, true);
                let c = config(&font, width);
                let layout = LayoutEngine::compute_layout_with(&snap, &c, None, font.measurer());
                let mut draws = DrawList::default();
                for row in &layout.visible_lines {
                    font.draw_document_row(&mut draws, row, &c, 2000, 0xffffff);
                }
                (draws.draws, layout.visible_lines.len())
            };
            let width = |d: &crate::graphics::Draw| d.rect[2];
            let widest =
                |draws: &[crate::graphics::Draw]| draws.iter().map(width).fold(0., f32::max);
            let ink = |draws: &[crate::graphics::Draw]| {
                let glyphs = draws.iter().filter_map(|d| d.glyph.as_ref());
                let sums = glyphs.map(|g| g.coverage.iter().map(|&a| u64::from(a)).sum::<u64>());
                sums.sum::<u64>()
            };
            let (plain, _) = paint("тут синє море є", 900.);
            for (style, name, [open, close]) in Style::ALL {
                let (draws, _) = paint(&format!("тут {open}синє море{close} є"), 900.);
                if style == Style::Insert {
                    // Written small; another test looks at where.
                    assert!(widest(&draws) <= widest(&plain));
                    continue;
                }
                if style == Style::Press {
                    assert!(ink(&draws) > ink(&plain) * 5 / 4);
                } else if style == Style::Erase {
                    assert!(ink(&draws) < ink(&plain));
                } else if name == "crosses" {
                    assert!(ink(&draws) > ink(&plain));
                } else {
                    assert!(widest(&draws) > 2. * widest(&plain), "{family:?} {name}");
                }
                // Without a pair they are only characters.
                let (alone, _) = paint(&format!("тут {open}синє море є"), 900.);
                assert!(widest(&alone) < 2. * widest(&plain), "{family:?} {name}");
            }
            // A stretch that wraps has a line in each row.
            let (draws, rows) = paint("__довга думка про море і про вітер над ним__", 260.);
            assert!(rows > 1);
            let lines = draws
                .iter()
                .filter(|d| d.rect[2] > 2. * widest(&plain) * 0.8);
            assert!(lines.count() >= rows - 1, "{family:?}");
        }
        // Another font shows the signs as they are.
        let mut font = VectorFont::new(VectorTypography::default());
        let mut draws = DrawList::default();
        font.draw(&mut draws, "~~а~~", [9.; 2], [0., 0., 900., 90.], 0xffffff);
        assert!(draws
            .draws
            .iter()
            .all(|d| d.glyph.as_ref().unwrap().pen.is_none()));
    }
}
