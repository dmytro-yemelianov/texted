//! From characters to strokes on a page.
use crate::{ink::*, Align, Letter, Options};
use std::ops::Range;
use suviy_hand::{noise, Context, Face, Flourishes, Over, Style, Writing};

/// Letters are written at this size and then scaled, for the engine rounds thin ink up to
/// whole pixels.
const EM: f32 = 96.;
/// The smallest share of the wished size that `fit` may choose.
const SMALLEST: f32 = 0.6;
/// The gap a character leaves that no hand has.
const GAP: f32 = 0.3;
/// Seconds between strokes, words and lines.
const LIFT: f64 = 0.04;
const WORD: f64 = 0.12;
const LINE: f64 = 0.3;
/// How much wider the ink of a heavy hand is.
const HEAVY: f32 = 1.75;

struct Writer<'a> {
    face: &'a Face,
    options: &'a Options,
    size: f32,
}
/// One character where it stands in its row.
struct Cell<'a> {
    face: &'a Face,
    context: Context,
    /// The size of this face's letters, which differs when another face helps out.
    size: f32,
    drop: f32,
    advance: f32,
}
fn seed(options: &Options, id: u32, salt: u32) -> u32 {
    (options.seed ^ salt.wrapping_mul(0x9e37_79b9)).wrapping_add(id.wrapping_mul(0x85eb_ca6b))
}
impl<'a> Writer<'a> {
    fn cell(&self, letters: &[Letter], chars: &[char], at: usize) -> Cell<'a> {
        let ch = chars[at];
        let plain = suviy_hand::hands::cursive();
        let own = self.face.has(ch) || ch.is_whitespace() || self.face.divides(chars);
        let face = if own || !plain.has(ch) {
            self.face
        } else {
            plain
        };
        let scale = self.face.x_height() / face.x_height();
        let mut context = if self.options.cell.is_some() {
            face.context(&[ch], 0)
        } else {
            face.context(chars, at)
        };
        let flourishes = match self.options.flourishes {
            crate::Flourishes::Off => Flourishes::Off,
            crate::Flourishes::Modest => Flourishes::Modest,
            crate::Flourishes::Rich => Flourishes::Rich,
            crate::Flourishes::Grand => Flourishes::Grand,
        };
        if face.flourishes() && self.options.cell.is_none() {
            context = context.flourished(chars, at, flourishes);
        }
        let mut advance = face.advance(ch, context).unwrap_or(GAP) * scale;
        if ch.is_whitespace() {
            let sway = noise(seed(self.options, letters[at].id, 1));
            advance *= 1. + 0.3 * self.options.life * sway;
        }
        Cell {
            face,
            context,
            size: self.size * scale,
            drop: (self.face.baseline() - face.baseline() * scale) * self.size,
            advance: self.options.cell.unwrap_or(advance * self.size),
        }
    }
    fn width(&self, letters: &[Letter]) -> f32 {
        let chars: Vec<_> = letters.iter().map(|l| l.ch).collect();
        let end = chars.iter().rposition(|c| !c.is_whitespace());
        let end = end.map_or(0, |at| at + 1);
        (0..end)
            .map(|at| self.cell(letters, &chars, at).advance)
            .sum()
    }
    /// Rows of at most the page's width, broken between words where possible.
    fn rows(&self, letters: &[Letter]) -> Vec<Range<usize>> {
        let mut rows = Vec::new();
        let mut start = 0;
        for line in letters.split(|l| l.ch == '\n') {
            let end = start + line.len();
            let Some(width) = self.options.width else {
                rows.push(start..end);
                start = end + 1;
                continue;
            };
            let mut from = start;
            loop {
                let fits = |to: usize| self.width(&letters[from..to]) <= width;
                // Ends of words, then of letters, that still fit; at least one letter does.
                let mut to = from;
                let gaps = (from + 1..end).filter(|&at| letters[at].ch.is_whitespace());
                for at in gaps.chain([end]) {
                    if !fits(at) {
                        break;
                    }
                    to = at;
                }
                if to == from && from < end {
                    to = from + 1;
                    while to < end && fits(to + 1) {
                        to += 1;
                    }
                }
                rows.push(from..to);
                // The gap at a wrap is not carried to the next row.
                from = to;
                while from < end && letters[from].ch == ' ' {
                    from += 1;
                }
                if from >= end {
                    break;
                }
            }
            start = end + 1;
        }
        rows
    }
}

/// The stretches of a row that share a stroke over them, without the gaps at their ends, in
/// the order a hand reaches their ends.
fn stretches(letters: &[Letter]) -> Vec<(Over, Range<usize>)> {
    let mut all = Vec::new();
    for (style, ..) in crate::Style::ALL {
        let crate::Style::Over(over) = style else {
            continue;
        };
        let mut at = 0;
        for run in letters.chunk_by(|a, b| (a.styles ^ b.styles) & style.bit() == 0) {
            let ink = |l: &Letter| !l.ch.is_whitespace();
            let ends = run.iter().position(ink).zip(run.iter().rposition(ink));
            if let (true, Some((a, b))) = (run[0].styles & style.bit() != 0, ends) {
                all.push((over, at + a..at + b + 1));
            }
            at += run.len();
        }
    }
    all.sort_by_key(|(_, range)| range.end);
    all
}

/// Smooth noise along a line, from −1 to 1.
fn wave(seed: u32, x: f32) -> f32 {
    let at = x.floor();
    let t = x - at;
    let t = t * t * (3. - 2. * t);
    let value = |i: f32| noise(seed ^ (i as i32 as u32).wrapping_mul(0x9e37_79b9));
    value(at) * (1. - t) + value(at + 1.) * t
}

pub(crate) fn write(face: &Face, options: &Options, letters: &[Letter]) -> Page {
    let mut share = 1.;
    loop {
        let size = options.size * share;
        let writer = Writer {
            face,
            options,
            size,
        };
        let rows = writer.rows(letters);
        let last = share <= SMALLEST;
        let pitch = options.line.unwrap_or(size * 1.35);
        let room = options.height.map_or(usize::MAX, |height| {
            // A hair of tolerance, for a field exactly as high as its lines.
            (((height - size) / pitch + 1.001).floor().max(0.)) as usize
        });
        // A lone word broken in two is no fit either.
        let split = rows
            .windows(2)
            .any(|w| w[0].end == w[1].start && w[0].end > w[0].start && !w[1].is_empty());
        if !options.fit || last || (rows.len() <= room && !split) {
            return writer.page(letters, rows, room, pitch);
        }
        share = (share - 0.04).max(SMALLEST);
    }
}
impl Writer<'_> {
    fn page(
        &self,
        letters: &[Letter],
        mut rows: Vec<Range<usize>>,
        room: usize,
        pitch: f32,
    ) -> Page {
        let options = self.options;
        let rest = rows.get(room).map(|row| row.start);
        rows.truncate(room);
        let mut page = Page {
            size: self.size,
            rest,
            ..Page::default()
        };
        let mut clock = 0.;
        for (number, row) in rows.into_iter().enumerate() {
            let letters = &letters[row.clone()];
            let chars: Vec<_> = letters.iter().map(|l| l.ch).collect();
            let width = self.width(letters);
            let free = options.width.map_or(0., |w| w - width).max(0.);
            let left = match options.align {
                Align::Start => 0.,
                Align::Center => free / 2.,
                Align::End => free,
            };
            let top = number as f32 * pitch;
            let sway = options.life * self.size;
            let line = seed(options, number as u32, 2);
            // A line climbs or sinks a little and is never quite straight.
            let slope = noise(line) * 0.006 * options.life;
            let stray = |x: f32| {
                let x = x - left;
                slope * x + 0.035 * sway * wave(line ^ 3, x / (3.5 * self.size))
            };
            page.rows.push(Row {
                from: row.start,
                to: row.end,
                x: left,
                baseline: top + self.face.baseline() * self.size,
                width,
            });
            let mut pen = left;
            // Dots and breves wait until the word is done.
            let mut marks = Vec::new();
            let mut overs = stretches(letters).into_iter().peekable();
            let baseline = top + self.face.baseline() * self.size;
            // Where each letter begins, and the end.
            let mut places = vec![left];
            // Lines over the words that are done.
            let mut cross = |page: &mut Page, mut clock: f64, places: &[f32]| {
                while let Some((over, range)) = overs.next_if(|(_, r)| r.end < places.len()) {
                    let (from, to) = (places[range.start], places[range.end]);
                    let own = row.start + range.start..row.start + range.end;
                    let ink = page.strokes.iter();
                    let high = ink
                        .filter(|s| s.part != Part::Over && own.contains(&s.letter))
                        .flat_map(|s| &s.points)
                        .fold(baseline, |high, p| high.min(p[1]));
                    let id = letters[range.start].id;
                    let share = |v: f32| v / self.size;
                    let seed = seed(options, id, 7);
                    let strokes =
                        self.face
                            .over(over, share(to - from), share(baseline - high), seed);
                    let seconds = strokes.iter().map(|s| s.1).sum();
                    let place = |p: [f32; 3]| {
                        let x = from + p[0] * self.size;
                        [x, baseline + p[1] * self.size + stray(x), p[2] * self.size]
                    };
                    let strokes = strokes
                        .into_iter()
                        .map(|(points, _)| points.into_iter().map(place).collect());
                    let layer = Layer {
                        strokes: strokes.collect(),
                        seconds,
                        letter: own.start,
                        part: Part::Over,
                        // Several kinds may begin at one letter.
                        id: id ^ (over as u32 + 1) << 28,
                    };
                    clock = layer.lay(page, clock);
                }
                clock
            };
            for (at, letter) in letters.iter().enumerate() {
                let cell = self.cell(letters, &chars, at);
                if letter.ch.is_whitespace() {
                    clock = flush(&mut page, &mut marks, clock);
                    clock = cross(&mut page, clock, &places) + WORD;
                    pen += cell.advance;
                    places.push(pen);
                    continue;
                }
                if !cell.face.has(letter.ch) && !self.face.divides(&chars) {
                    if !page.missing.contains(letter.ch) {
                        page.missing.push(letter.ch);
                    }
                    pen += cell.advance;
                    places.push(pen);
                    continue;
                }
                let style = Style {
                    nib: options.nib,
                    speed: options.speed,
                };
                let own = seed(options, letter.id, 0);
                let scale = cell.size / EM;
                let heavy = letter.styles & crate::Style::Press.bit() != 0;
                let press = if heavy { HEAVY } else { 1. };
                let mut origin = [pen, top + cell.drop];
                if options.cell.is_some() {
                    // In the middle of its box, more or less.
                    let wide = cell.face.advance(letter.ch, cell.context).unwrap_or(0.);
                    let sway = 0.05 * sway;
                    origin[0] += (cell.advance - wide * cell.size) / 2. + sway * noise(own ^ 5);
                    origin[1] += sway * noise(own ^ 6);
                }
                let put = |layer: &Writing, part: Part, id: u32| Layer {
                    strokes: layer
                        .strokes
                        .iter()
                        .map(|stroke| {
                            let place = |&(p, w): &([f32; 2], f32)| {
                                let x = origin[0] + (p[0] - layer.origin[0]) * scale;
                                let y = origin[1] + (p[1] - layer.origin[1]) * scale;
                                [x, y + stray(x), 2. * w * layer.radius * scale * press]
                            };
                            stroke.iter().map(place).collect()
                        })
                        .collect(),
                    seconds: layer.seconds,
                    letter: row.start + at,
                    part,
                    id,
                };
                let written = cell.face.render(letter.ch, cell.context, own, EM, style);
                for layer in &written {
                    if layer.mark {
                        marks.push(put(layer, Part::Mark, letter.id));
                    } else {
                        clock = put(layer, Part::Body, letter.id).lay(&mut page, clock);
                    }
                }
                if let (None, Some(next)) = (options.cell, letters.get(at + 1)) {
                    if cell.face.has(next.ch) || next.ch.is_whitespace() {
                        let other = seed(options, next.id, 0);
                        let join = cell.face.connection(
                            &chars,
                            at,
                            cell.context,
                            (own, style),
                            (other, style),
                            EM,
                        );
                        // A join belongs to the letter that made it necessary.
                        if let Some(join) = join {
                            clock = put(&join, Part::Join, next.id).lay(&mut page, clock);
                        }
                    }
                }
                pen += cell.advance;
                places.push(pen);
            }
            clock = flush(&mut page, &mut marks, clock);
            clock = cross(&mut page, clock, &places) + LINE;
        }
        page.finish(options.width, options.height, pitch);
        page
    }
}
/// One layer of a letter on its way to the page.
struct Layer {
    strokes: Vec<Vec<[f32; 3]>>,
    seconds: f64,
    letter: usize,
    part: Part,
    id: u32,
}
impl Layer {
    /// Shares the layer's time among its strokes by their length.
    fn lay(self, page: &mut Page, mut clock: f64) -> f64 {
        let lengths: Vec<f32> = self.strokes.iter().map(|s| length(s)).collect();
        let all: f32 = lengths.iter().sum::<f32>().max(1e-6);
        for (number, (points, length)) in self.strokes.into_iter().zip(lengths).enumerate() {
            if points.is_empty() {
                continue;
            }
            let seconds = (self.seconds * f64::from(length / all)).max(0.02);
            page.strokes.push(Stroke {
                letter: self.letter,
                part: self.part,
                start: clock,
                seconds,
                points,
                key: (self.id, self.part, number),
            });
            clock += seconds + if self.part == Part::Join { 0. } else { LIFT };
        }
        clock
    }
}
fn flush(page: &mut Page, marks: &mut Vec<Layer>, clock: f64) -> f64 {
    marks
        .drain(..)
        .fold(clock, |clock, mark| mark.lay(page, clock))
}
