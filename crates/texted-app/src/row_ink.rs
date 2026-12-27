//! A finished row of handwriting as real ink leaves it on paper: the strokes that painted its
//! letters are made again by a hand with a tool, on a sheet of the chosen paper. Only how much
//! ink lies at each point is kept, so the row has the colour of the theme.
use crate::{
    bounded_cache::BoundedCache,
    graphics::{next_font_id, CachedGlyph, Draw, DrawList, GlyphKey},
    writing::Writing,
};
use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    ops::Range,
    sync::{mpsc, Arc, Condvar, Mutex},
};
use suviy_hand::Tool;
use suviy_live::{trace, Real};

/// Small letters are so high on paper, in millimetres.
const SMALL: f32 = 3.;
/// Paper is seen at so many points to an inch at least.
const FINE: f32 = 300.;
/// Wider pictures do not fit the memory of the screen.
const WIDEST: usize = 1000;

/// What to write. All is in pixels of the screen.
pub(crate) struct Row {
    /// Left, top, width and height of the paper it takes.
    pub place: [f32; 4],
    strokes: Vec<Vec<[f32; 3]>>,
    /// Around what was rubbed out: left, top, right and foot.
    erased: Vec<[f32; 4]>,
    /// The height of a small letter.
    small: f32,
    tool: Tool,
    writing: Writing,
}
impl Row {
    /// The writing in `draws`, if there is any. Other things there are passed over.
    pub fn of(draws: &[Draw], small: f32, tool: Tool, writing: Writing) -> Option<Self> {
        let mut strokes: Vec<Vec<[f32; 3]>> = Vec::new();
        // Dots and lines are put over a word when it is finished.
        let mut later = Vec::new();
        let mut erased: Vec<[f32; 4]> = Vec::new();
        let mut rubbing = false;
        let mut end = f32::NEG_INFINITY;
        for draw in draws {
            let Some((mask, pen)) = draw.glyph.as_ref().and_then(|g| Some((g, g.pen.as_ref()?)))
            else {
                continue;
            };
            let [w, h] = [mask.width as f32, mask.height as f32];
            let corner = [
                draw.rect[0] - draw.crop[0] * w,
                draw.rect[1] - draw.crop[1] * h,
            ];
            let cell = corner[0] + pen.origin[0];
            if !pen.connection && cell > end + 0.2 * small {
                strokes.append(&mut later);
            }
            end = end.max(cell + pen.advance);
            if pen.gone {
                if !std::mem::replace(&mut rubbing, true) {
                    erased.push([f32::MAX, f32::MAX, f32::MIN, f32::MIN]);
                }
                let around = erased.last_mut().unwrap();
                for &[x, y, _] in pen.strokes.iter().flatten() {
                    let [x, y] = [x + corner[0], y + corner[1]];
                    let [a, b, c, d] = *around;
                    *around = [a.min(x), b.min(y), c.max(x), d.max(y)];
                }
            } else {
                rubbing = false;
            }
            let to = if pen.mark { &mut later } else { &mut strokes };
            to.extend(pen.strokes.iter().filter(|s| !s.is_empty()).map(|s| {
                s.iter()
                    .map(|&[x, y, wide]| [x + corner[0], y + corner[1], wide])
                    .collect()
            }));
        }
        strokes.append(&mut later);
        let edge = small * 0.6;
        let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for &[x, y, _] in strokes.iter().flatten() {
            bounds = [
                bounds[0].min(x),
                bounds[1].min(y),
                bounds[2].max(x),
                bounds[3].max(y),
            ];
        }
        let [left, top] = [bounds[0], bounds[1]].map(|v| (v - edge).floor());
        let [right, bottom] = [bounds[2], bounds[3]].map(|v| (v + edge).ceil());
        (!strokes.is_empty()).then_some(Self {
            place: [left, top, right - left, bottom - top],
            strokes,
            erased,
            small,
            tool,
            writing,
        })
    }
    /// Pictures side by side from the left edge of its place.
    pub fn write(self) -> Result<Vec<Arc<CachedGlyph>>, String> {
        let unit = SMALL / self.small;
        // Graphite is all grains, which must be finer than what the screen shows. Thin parts of
        // letters are lost there where paper would still show them, so it needs a harder hand.
        let (fine, harder) = match self.tool {
            Tool::Pencil2H => (2. * FINE, 2.2),
            Tool::PencilHB => (2. * FINE, 1.8),
            Tool::Pencil2B => (2. * FINE, 1.45),
            Tool::Pencil6B => (2. * FINE, 1.2),
            Tool::Pen | Tool::Gel | Tool::Ballpoint => (FINE, 1.),
        };
        let times = (fine * unit / 25.4).ceil().max(2.);
        let [left, top, width, height] = self.place;
        let strokes = self.strokes.into_iter();
        let strokes = strokes
            .map(|s| {
                let point = |[x, y, w]: [f32; 3]| [(x - left) * unit, (y - top) * unit, w * unit];
                s.into_iter().map(point).collect()
            })
            .collect::<Vec<Vec<[f32; 3]>>>();
        let real = self.writing.real();
        let real = Real {
            dpi: times * 25.4 / unit,
            press: (real.press * harder).min(2.5),
            ..real
        };
        // Every row has blots of its own, and the same ones each time it is written.
        let mut seed = DefaultHasher::new();
        for &[x, y, _] in strokes.iter().flatten() {
            [x, y].map(|v| ((v * 50.) as i32).hash(&mut seed));
        }
        let seed = seed.finish() as u32;
        let size = [width, height].map(|v| v * unit);
        let erased: Vec<_> = self
            .erased
            .iter()
            .map(|&[a, b, c, d]| [a - left, b - top, c - left, d - top].map(|v| v * unit))
            .collect();
        let sheet = trace(size, &[], strokes, &erased, self.tool, 0.5, seed, &real)?;
        let [fine, _] = sheet.size();
        let depth = sheet.depth();
        let times = times as usize;
        let [width, height] = [width, height].map(|v| v as usize);
        let share = 1. / (times * times) as f32;
        // Lines thinner than a point of the screen would hardly be seen.
        let bold = (self.small / 24.).clamp(0.6, 1.);
        let tiles = (0..width).step_by(WIDEST).map(|from| {
            let wide = WIDEST.min(width - from);
            let mut coverage = Vec::with_capacity(wide * height);
            for y in 0..height {
                for x in from..from + wide {
                    let mut sum = 0.;
                    for row in y * times..(y + 1) * times {
                        let at = row * fine + x * times;
                        sum += depth[at..at + times].iter().sum::<f32>();
                    }
                    coverage.push((255. * (sum * share).powf(bold)).round() as u8);
                }
            }
            Arc::new(CachedGlyph {
                pen: None,
                smooth: true,
                key: GlyphKey(next_font_id(), 0),
                width: wide as u32,
                height: height as u32,
                coverage,
            })
        });
        Ok(tiles.collect())
    }
}
/// A row as the editor drew it, before anything else touched it.
pub(crate) struct Drawn {
    /// All of it, even what lies outside the page.
    pub row: Vec<Draw>,
    /// Its part on the page.
    pub range: Range<usize>,
    pub area: [f32; 4],
    pub origin: [f32; 2],
    pub small: f32,
    pub tool: Tool,
    /// Its line in the document and its characters there.
    pub place: (usize, Range<usize>),
}
impl Drawn {
    /// The same for the same writing, wherever the row stands. None if a part of the row was
    /// cut off at a side or something in it is not written by hand.
    fn key(&self, writing: Writing) -> Option<u64> {
        let mut hash = DefaultHasher::new();
        // Slips are only made in a saved letter.
        let plain = Writing::default();
        Writing {
            typos: plain.typos,
            mistakes: plain.mistakes,
            doubts: plain.doubts,
            mended: plain.mended,
            mend: plain.mend,
            ..writing
        }
        .hash(&mut hash);
        (self.tool as u8, self.small.to_bits()).hash(&mut hash);
        for draw in &self.row {
            let glyph = draw.glyph.as_ref().filter(|g| g.pen.is_some())?;
            if draw.crop[0] > 1e-3 || draw.crop[2] < 0.999 {
                return None;
            }
            glyph.key.hash(&mut hash);
            let at = |i: usize| ((draw.rect[i] - self.origin[i]) * 8.).round() as i32;
            [at(0), at(1)].hash(&mut hash);
        }
        Some(hash.finish())
    }
    /// Whether its letters on the page are still those it was drawn with: the pen may be
    /// writing some of them just now.
    fn whole(&self, draws: &[Draw]) -> bool {
        let mut row = self.row.iter().filter_map(|d| Some(d.glyph.as_ref()?.key));
        let mut shown = draws[self.range.clone()].iter();
        shown.all(|d| {
            d.glyph
                .as_ref()
                .is_some_and(|g| row.any(|key| key == g.key))
        })
    }
}
/// Pictures of a row, side by side, and where the first begins from the row's origin.
type Inked = ([f32; 2], Vec<Arc<CachedGlyph>>);
#[derive(Default)]
struct Wanted {
    /// From the bottom of the page to its top.
    rows: Vec<(u64, [f32; 2], Row)>,
    stop: bool,
}
type Shared = Arc<(Mutex<Wanted>, Condvar)>;
/// Writes rows with ink on a thread of its own, those on the page first.
pub(crate) struct Service {
    wanted: Shared,
    done: mpsc::Receiver<(u64, Inked)>,
    /// The row the thread may be writing now, and rows it could not write.
    known: BoundedCache<u64, Option<Inked>>,
}
impl Service {
    pub fn new(wake: crate::Wake) -> Self {
        let wanted = Shared::default();
        let (send, done) = mpsc::channel();
        let theirs = wanted.clone();
        // Without the thread rows simply stay as they are.
        let _ = std::thread::Builder::new()
            .name("row-ink".into())
            .spawn(move || loop {
                let (key, origin, row) = {
                    let (wanted, ready) = &*theirs;
                    let mut wanted = wanted.lock().unwrap();
                    loop {
                        if wanted.stop {
                            return;
                        }
                        if let Some(next) = wanted.rows.pop() {
                            break next;
                        }
                        wanted = ready.wait(wanted).unwrap();
                    }
                };
                let at = [row.place[0] - origin[0], row.place[1] - origin[1]];
                let tiles = row.write().unwrap_or_default();
                if send.send((key, (at, tiles))).is_err() {
                    return;
                }
                wake();
            });
        Self {
            wanted,
            done,
            known: BoundedCache::new(512, 48 * 1024 * 1024),
        }
    }
    /// Puts ink in the place of finished rows, as far as it is dry, and asks for the rest.
    /// `caret` is where someone is typing. Returns how many draws there are fewer.
    pub fn paint(
        &mut self,
        draws: &mut Vec<Draw>,
        rows: Vec<Drawn>,
        writing: Writing,
        caret: Option<(usize, usize)>,
    ) -> usize {
        for (key, inked) in self.done.try_iter() {
            let bytes = inked.1.iter().map(|g| g.coverage.capacity()).sum();
            self.known
                .insert(key, Some(inked).filter(|i| !i.1.is_empty()), bytes);
        }
        let before = draws.len();
        let mut asked = Vec::new();
        for drawn in rows.into_iter().rev() {
            let typing = caret.is_some_and(|(line, column)| {
                line == drawn.place.0 && (drawn.place.1.start..=drawn.place.1.end).contains(&column)
            });
            if typing || !drawn.whole(draws) {
                continue;
            }
            let Some(key) = drawn.key(writing) else {
                continue;
            };
            match self.known.get(&key) {
                Some(Some(([x, y], tiles))) => {
                    let color = draws[drawn.range.start].color;
                    let mut ink = DrawList::default();
                    let [mut x, y] = [drawn.origin[0] + x, drawn.origin[1] + y];
                    let mut room = drawn.area;
                    // Sweeps run out into the margin.
                    room[0] = 0.;
                    for tile in tiles {
                        let [w, h] = [tile.width as f32, tile.height as f32];
                        ink.push_within([x, y, w, h], room, color, Some(tile.clone()));
                        x += w;
                    }
                    draws.splice(drawn.range, ink.draws);
                }
                Some(None) => {}
                None => {
                    if let Some(row) = Row::of(&drawn.row, drawn.small, drawn.tool, writing) {
                        asked.push((key, drawn.origin, row));
                    }
                }
            }
        }
        let (wanted, ready) = &*self.wanted;
        // Rows that left the page are forgotten.
        wanted.lock().unwrap().rows = asked;
        ready.notify_one();
        before - draws.len()
    }
}
impl Drop for Service {
    fn drop(&mut self) {
        self.wanted.0.lock().unwrap().stop = true;
        self.wanted.1.notify_one();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{appearance::*, editor_typography::VectorFont};

    const PAGE: [f32; 4] = [20., 0., 900., 400.];
    /// Draws rows as the editor does, scrolled by `down`, and lets the ink in.
    fn frame(
        font: &mut VectorFont,
        ink: &mut Service,
        rows: &[&str],
        down: f32,
        caret: Option<(usize, usize)>,
    ) -> Vec<Draw> {
        let mut draws = DrawList::default();
        font.kept.clear();
        for (i, text) in rows.iter().enumerate() {
            let at = [40., 10. + i as f32 * 60. - down];
            font.draw_at(&mut draws, text, at, PAGE, 0x102030, i, 0);
        }
        let kept = std::mem::take(&mut font.kept);
        ink.paint(&mut draws.draws, kept, Writing::default(), caret);
        draws.draws
    }
    fn inked(draws: &[Draw]) -> Vec<&Draw> {
        let ink = |d: &&Draw| d.glyph.as_ref().is_some_and(|g| g.pen.is_none());
        draws.iter().filter(ink).collect()
    }
    #[test]
    fn finished_rows_become_ink_and_the_row_being_typed_waits() {
        let (woken, dry) = mpsc::channel();
        let woken = Mutex::new(woken);
        let mut ink = Service::new(Arc::new(move || {
            let _ = woken.lock().unwrap().send(());
        }));
        let mut font = VectorFont::new(VectorTypography {
            family: VectorFontFamily::Cursive,
            size_px: 40,
            ..Default::default()
        });
        font.keeps = true;
        let wait = || {
            dry.recv_timeout(std::time::Duration::from_secs(60))
                .unwrap()
        };
        let rows = ["мама", "тато пише"];
        let typing = Some((1, 9));
        assert!(inked(&frame(&mut font, &mut ink, &rows, 0., typing)).is_empty());
        wait();
        let shown = frame(&mut font, &mut ink, &rows, 0., typing);
        assert_eq!(inked(&shown).len(), 1);
        let first = inked(&shown)[0].rect;
        assert!(first[1] < 40. && first[2] > 40.);
        assert!(shown.len() > 5, "the row with the caret is drawn as before");
        // Its ink is asked for when the caret leaves.
        frame(&mut font, &mut ink, &rows, 0., None);
        wait();
        assert_eq!(frame(&mut font, &mut ink, &rows, 0., None).len(), 2);
        // A row that moves, even half off the page, keeps its ink.
        let moved = frame(&mut font, &mut ink, &rows, 22., None);
        assert_eq!((inked(&moved).len(), moved.len()), (2, 2));
        assert_eq!(moved[0].rect[1], 0.);
        assert!(moved[0].crop[1] > 0.);
        // Letters the pen is writing are never covered.
        let mut draws = DrawList::default();
        font.draw_at(&mut draws, "мама", [40., 10.], PAGE, 0, 0, 0);
        let glyph = draws.draws[1].glyph.take().unwrap();
        draws.draws[1].glyph = Some(Arc::new(CachedGlyph {
            key: GlyphKey(next_font_id(), 0),
            pen: None,
            smooth: true,
            width: glyph.width,
            height: glyph.height,
            coverage: vec![0; glyph.coverage.len()],
        }));
        let (kept, count) = (std::mem::take(&mut font.kept), draws.draws.len());
        ink.paint(&mut draws.draws, kept, Writing::default(), None);
        assert_eq!(draws.draws.len(), count);
    }
    #[test]
    fn what_was_rubbed_out_leaves_a_trace() {
        let ink = |text: &str, tool| {
            let settings = Appearance {
                editor_render: EditorRender::Vector,
                vector_typography: VectorTypography {
                    family: VectorFontFamily::Cursive,
                    size_px: 40,
                    tool,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut font = crate::graphics::FontEngine::with_editor_settings(&settings);
            let snap = texted_buffer::TextBuffer::from_string(text.into()).create_snapshot();
            font.bind_snapshot(&snap, true);
            let config = texted_layout::ViewportConfig {
                width_px: 900.,
                height_px: 400.,
                line_height_px: font.line_height_px,
                char_width_px: font.char_width_px,
                show_line_numbers: false,
                ..Default::default()
            };
            let engine = texted_layout::LayoutEngine::compute_layout_with;
            let layout = engine(&snap, &config, None, font.measurer());
            let mut draws = DrawList::default();
            font.draw_document_row(&mut draws, &layout.visible_lines[0], &config, 2000, 0);
            let row = font.kept().pop().unwrap();
            let row = Row::of(&row.row, row.small, tool, Writing::default()).unwrap();
            let tiles = row.write().unwrap();
            let ink = tiles.iter().flat_map(|t| &t.coverage);
            // Plain ink only: a rubber leaves a haze around the words too.
            ink.filter(|v| **v > 90).map(|&v| f32::from(v)).sum::<f32>()
        };
        for tool in [Tool::Pencil2B, Tool::Pen, Tool::Ballpoint] {
            // The caret is at the start, and signs it touches are shown.
            let [whole, gone] = ["а мама тато", "а ||мама тато||"].map(|text| ink(text, tool));
            assert!(gone > 0. && gone < 0.65 * whole, "{tool:?} {gone} {whole}");
        }
    }
    /// A page before and after its ink is dry, for the eye.
    #[test]
    fn page_review() {
        let Some(dir) = std::env::var_os("SUVIY_CURSIVE_REVIEW") else {
            return;
        };
        let text = [
            "Люба Маріє!",
            "Осінь прийшла раптово, з дощем і вітром.",
            "Сиджу біля вікна, п’ю чай із м’ятою,",
            "а за склом летить жовте листя.",
            "Приїзди у п’ятницю, буде пиріг!",
        ];
        for (name, tool, paper, colour) in [
            ("light-pen", Tool::Pen, 0xfaf7ee, 0x1d3c8f),
            ("light-pencil", Tool::Pencil2B, 0xfaf7ee, 0x303034),
            ("light-2h", Tool::Pencil2H, 0xfaf7ee, 0x303034),
            ("light-hb", Tool::PencilHB, 0xfaf7ee, 0x303034),
            ("light-6b", Tool::Pencil6B, 0xfaf7ee, 0x303034),
            ("dark-pen", Tool::Pen, 0x1c1f26, 0xe8e2d0),
        ] {
            for real in [false, true] {
                let mut font = VectorFont::new(VectorTypography {
                    family: VectorFontFamily::Cursive,
                    size_px: 64,
                    tool,
                    ..Default::default()
                });
                font.keeps = true;
                let mut draws = DrawList::default();
                draws.reset(paper);
                for (i, row) in text.iter().enumerate() {
                    let at = [40., 30. + i as f32 * 120.];
                    font.draw_at(&mut draws, row, at, [0., 0., 1200., 660.], colour, i, 0);
                }
                if real {
                    draws.draws.clear();
                    for row in std::mem::take(&mut font.kept) {
                        let ink = Row::of(&row.row, row.small, tool, Writing::default()).unwrap();
                        let [mut x, y, ..] = ink.place;
                        let clock = std::time::Instant::now();
                        let tiles = ink.write().unwrap();
                        println!("{name}: {:?}", clock.elapsed());
                        for tile in tiles {
                            let [w, h] = [tile.width as f32, tile.height as f32];
                            let page = [0., 0., 1200., 660.];
                            draws.push_within([x, y, w, h], page, colour, Some(tile));
                            x += w;
                        }
                    }
                }
                let name = format!("page-{name}-{}", if real { "ink" } else { "plain" });
                crate::cursive::tests::save_review(&dir, &name, &draws);
            }
        }
    }
    #[test]
    fn rows_review() {
        let Some(dir) = std::env::var_os("SUVIY_CURSIVE_REVIEW") else {
            return;
        };
        for size_px in [28, 40, 56, 72] {
            let mut all = DrawList::default();
            all.reset(0xfafafa);
            for (row, tool) in [Tool::Pen, Tool::Ballpoint, Tool::Pencil2B]
                .into_iter()
                .enumerate()
            {
                let set = VectorTypography {
                    family: VectorFontFamily::Cursive,
                    size_px,
                    tool,
                    ..Default::default()
                };
                let mut font = VectorFont::new(set);
                let step = f32::from(size_px) * 1.45;
                for real in [false, true] {
                    let mut draws = DrawList::default();
                    let at = [40., 8. + (row * 2 + usize::from(real)) as f32 * step];
                    font.draw_at(
                        &mut draws,
                        "Осінь прийшла ~~раптово~~, з дощем",
                        at,
                        [0., 0., 1200., 660.],
                        0x1d3c8f,
                        0,
                        0,
                    );
                    if real {
                        let clock = std::time::Instant::now();
                        let small =
                            crate::hands::face(set.family).unwrap().x_height() * f32::from(size_px);
                        let ink = Row::of(&draws.draws, small, tool, Writing::default()).unwrap();
                        let [mut x, y, ..] = ink.place;
                        let tiles = ink.write().unwrap();
                        println!("{size_px} px {tool:?}: {:?}", clock.elapsed());
                        draws.draws.clear();
                        for tile in tiles {
                            let [w, h] = [tile.width as f32, tile.height as f32];
                            draws.push_within(
                                [x, y, w, h],
                                [0., 0., 1200., 660.],
                                0x1d3c8f,
                                Some(tile),
                            );
                            x += w;
                        }
                    }
                    all.draws.append(&mut draws.draws);
                }
            }
            crate::cursive::tests::save_review(&dir, &format!("rows-{size_px}"), &all);
        }
    }
}
