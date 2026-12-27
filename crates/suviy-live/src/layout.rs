//! From characters to strokes on a page.
use crate::{ink::*, Align, Letter, Options};
use std::ops::Range;
use suviy_hand::small;
use suviy_hand::{noise, paper::float, Context, Face, Flourishes, Over, Paper, Style, Writing};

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

struct Writer<'a> {
    face: &'a Face,
    options: &'a Options,
    size: f32,
    /// How big the letters are against those of the line; under 1 they are a small word.
    share: f32,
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
/// The id with which `seed(…, id, 0)` gives `own`.
pub(crate) fn id_of(options_seed: u32, own: u32) -> u32 {
    // 1 / 0x85eb_ca6b among numbers of 32 bits.
    own.wrapping_sub(options_seed).wrapping_mul(INVERSE)
}
const INVERSE: u32 = 0xa5cb_9243;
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
        if self.share < 1. {
            advance *= small::WIDE;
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

/// Words put in above the line, before the letter `at` of the others.
struct Insertion {
    at: usize,
    /// The place of its first character in the whole text.
    from: usize,
    letters: Vec<Letter>,
}
/// Takes the words above the line out of the text. Gives the rest, with the places its
/// letters had, and the insertions.
fn lift(letters: &[Letter]) -> (Vec<Letter>, Vec<usize>, Vec<Insertion>) {
    let bit = crate::Style::Insert.bit();
    let (mut rest, mut places, mut insertions) = (Vec::new(), Vec::new(), Vec::new());
    let mut from = 0;
    for run in letters.chunk_by(|a, b| (a.styles ^ b.styles) & bit == 0) {
        let (above, open) = (run[0].styles & bit != 0, |l: &Letter| l.ch == ' ');
        if above && run.iter().any(|l| !l.ch.is_whitespace()) {
            let plain = |l: &Letter| Letter {
                styles: l.styles & !bit,
                ch: if l.ch == '\n' { ' ' } else { l.ch },
                ..*l
            };
            insertions.push(Insertion {
                at: rest.len(),
                from,
                letters: run.iter().map(plain).collect(),
            });
        } else {
            // The gaps on both sides of an insertion are one gap in the line.
            let double = from > 0 && rest.last().is_none_or(open) && open(&run[0]);
            let skip = usize::from(double && !above);
            // Nor is there one before a comma that follows an insertion.
            let closes = run[0].ch.is_ascii_punctuation() || run[0].ch == '…';
            let inserted = insertions
                .last_mut()
                .filter(|i: &&mut Insertion| i.at == rest.len());
            if let (true, true, Some(insertion)) = (closes, rest.last().is_some_and(open), inserted)
            {
                rest.pop();
                places.pop();
                insertion.at = rest.len();
            }
            rest.extend_from_slice(&run[skip..]);
            places.extend(from + skip..from + run.len());
        }
        from += run.len();
    }
    places.push(letters.len());
    (rest, places, insertions)
}

/// The bit of letters that were rubbed out before the word after them was written in their
/// place. No sign stands for it: only slips make them.
pub(crate) const ERASED: u16 = 1 << 15;
/// Seconds the rubber takes for a word.
const RUB: f64 = 1.4;

pub(crate) fn write(face: &Face, options: &Options, letters: &[Letter]) -> Page {
    let mut page = with_ghosts(face, options, letters);
    let bit = crate::Style::Erase.bit();
    for stroke in &mut page.strokes {
        stroke.erased |= letters[stroke.letter].styles & bit != 0;
    }
    page
}
fn with_ghosts(face: &Face, options: &Options, letters: &[Letter]) -> Page {
    if letters.iter().all(|l| l.styles & ERASED == 0) {
        return written(face, options, letters);
    }
    let (mut rest, mut places, mut gone) = (Vec::new(), Vec::new(), Vec::new());
    let mut from = 0;
    for run in letters.chunk_by(|a, b| (a.styles ^ b.styles) & ERASED == 0) {
        if run[0].styles & ERASED != 0 {
            gone.push((rest.len(), from, run));
        } else {
            rest.extend_from_slice(run);
            places.extend(from..from + run.len());
        }
        from += run.len();
    }
    places.push(letters.len());
    let mut page = written(face, options, &rest);
    for (at, from, word) in gone {
        put_under(&mut page, face, options, &rest, at, ABOVE + from, word);
    }
    count(&mut page, &places);
    page
}
/// Puts a word that was rubbed out under the one from `at` on, which begins with the same
/// letter.
fn put_under(
    page: &mut Page,
    face: &Face,
    options: &Options,
    line: &[Letter],
    at: usize,
    from: usize,
    word: &[Letter],
) {
    let end = line[at..].iter().position(|l| l.ch.is_whitespace());
    let end = end.map_or(line.len(), |long| at + long);
    let left = |strokes: &[Stroke], letter: usize| {
        let own = strokes.iter().filter(|s| s.letter == letter);
        let own = own.filter(|s| s.part == Part::Body).flat_map(|s| &s.points);
        own.map(|p| p[0]).reduce(f32::min)
    };
    let row = page.rows.iter().find(|r| r.from <= at && end <= r.to);
    let (Some(row), Some(x)) = (row, left(&page.strokes, at)) else {
        return;
    };
    let plain = Options {
        size: page.size,
        line: None,
        width: None,
        height: None,
        align: Align::Start,
        fit: false,
        paper: Paper::Plain,
        ..options.clone()
    };
    let letters: Vec<_> = word.iter().map(|l| Letter { styles: 0, ..*l }).collect();
    let words = lines(face, &plain, &letters, 1.);
    let (Some(own), Some(foot)) = (left(&words.strokes, 0), words.rows.first()) else {
        return;
    };
    // Nobody hits the same place twice.
    let sway = |salt| 0.04 * page.size * noise(seed(options, word[0].id, salt));
    let (right, down) = (x - own + sway(9), row.baseline - foot.baseline + sway(10));
    let new = |s: &Stroke| (at..end).contains(&s.letter);
    let Some(first) = page.strokes.iter().position(new) else {
        return;
    };
    let start = page.strokes[first].start;
    let long = words.seconds + RUB;
    for stroke in &mut page.strokes {
        stroke.again |= new(stroke);
        if stroke.start >= start {
            stroke.start += long;
        }
    }
    let words = words.strokes.into_iter().map(|mut stroke| {
        for p in &mut stroke.points {
            (p[0], p[1]) = (p[0] + right, p[1] + down);
        }
        stroke.start += start;
        stroke.letter += from;
        stroke.erased = true;
        stroke
    });
    page.strokes.splice(first..first, words);
}
/// Makes a page count letters by `places`, all but those that know theirs already.
fn count(page: &mut Page, places: &[usize]) {
    for row in &mut page.rows {
        (row.from, row.to) = (places[row.from], places[row.to]);
    }
    for stroke in &mut page.strokes {
        stroke.letter = match stroke.letter.checked_sub(ABOVE) {
            Some(place) => place,
            None => places[stroke.letter],
        };
    }
    page.rest = page.rest.map(|at| places[at]);
    let ends = page.strokes.iter().map(|s| s.start + s.seconds);
    page.seconds = ends.fold(0., f64::max);
}
fn written(face: &Face, options: &Options, letters: &[Letter]) -> Page {
    // A box holds one letter, whatever its style.
    if options.cell.is_none()
        && letters
            .iter()
            .any(|l| l.styles & crate::Style::Insert.bit() != 0)
    {
        let (rest, places, insertions) = lift(letters);
        let mut page = lines(face, options, &rest, 1.);
        for insertion in &insertions {
            put_above(&mut page, face, options, &rest, insertion);
        }
        // Everything so far counts the letters of the line only.
        count(&mut page, &places);
        return page;
    }
    lines(face, options, letters, 1.)
}
/// Added to the places of letters above the line until all are counted alike.
const ABOVE: usize = 1 << 30;

fn put_above(
    page: &mut Page,
    face: &Face,
    options: &Options,
    line: &[Letter],
    insertion: &Insertion,
) {
    let mut at = insertion.at;
    // What replaces the last word of a row stays with it, though the gap is the row's end.
    let words = line[..at].iter().rposition(|l| !l.ch.is_whitespace());
    let struck = [Over::Strike, Over::Scribble, Over::Crosses]
        .iter()
        .fold(crate::Style::Erase.bit(), |bits, &over| {
            bits | crate::Style::Over(over).bit()
        });
    if let Some(last) = words.filter(|&last| line[last].styles & struck != 0) {
        at = last + 1;
    }
    // After the letter before it, or at the very beginning of a row.
    let row = page.rows.iter().position(|r| r.from < at && at <= r.to);
    let row = row.or_else(|| page.rows.iter().position(|r| r.from <= at && at <= r.to));
    let Some(row) = row.map(|i| page.rows[i].clone()) else {
        return;
    };
    // The first row has no other above it.
    let before = page.rows.iter().rfind(|r| r.baseline < row.baseline);
    let pitch = before.map(|before| (row.baseline - before.baseline) / page.size);
    let covered = |page: &Page, own: Range<usize>| {
        let strokes = page.strokes.iter();
        let cover = strokes.filter(|s| s.part == Part::Over && own.contains(&s.letter));
        let points = cover.flat_map(|s| &s.points);
        let top = points.fold(row.baseline, |top, p| top.min(p[1] - p[2] / 2.));
        (row.baseline - top) / page.size
    };
    let own = &line[row.from..row.to];
    let here = at - row.from;
    // Words struck or rubbed out are replaced by those above them.
    let blank = |l: &Letter| l.ch.is_whitespace();
    let rubbed = own[..here]
        .iter()
        .rposition(|l| !blank(l))
        .and_then(|last| {
            let on = |l: &Letter| l.styles & crate::Style::Erase.bit() != 0;
            let long = own[..=last].iter().rev().take_while(|l| on(l)).count();
            (long > 0).then_some(last + 1 - long..last + 1)
        });
    let gone = stretches(own).into_iter().rev().find(|(over, range)| {
        matches!(over, Over::Strike | Over::Scribble | Over::Crosses)
            && range.end <= here
            && own[range.end..here].iter().all(blank)
    });
    let gone = gone.map(|(_, range)| range).or(rubbed);
    // Clear of whatever covers the old words.
    let cover = gone.as_ref().map_or(0., |range| {
        covered(page, row.from + range.start..row.from + range.end) + 0.04
    });
    let (high, share) = small::above(face.x_height(), pitch, cover);
    let small = Options {
        size: page.size * share,
        line: None,
        width: None,
        height: None,
        align: Align::Start,
        fit: false,
        // It lies under the line already.
        paper: Paper::Plain,
        ..options.clone()
    };
    let words = lines(face, &small, &insertion.letters, share);
    let writer = Writer {
        face,
        options,
        size: page.size,
        share: 1.,
    };
    let chars: Vec<_> = own.iter().map(|l| l.ch).collect();
    let mut places = vec![row.x];
    for i in 0..own.len() {
        places.push(places[i] + writer.cell(own, &chars, i).advance);
    }
    let middle = match &gone {
        Some(range) => (places[range.start] + places[range.end]) / 2.,
        // In the gap before it, if there is one.
        None if here > 0 && chars[here - 1].is_whitespace() => {
            (places[here - 1] + places[here]) / 2.
        }
        None => places[here],
    };
    let right = options.width.unwrap_or(f32::MAX) - words.width;
    let left = (middle - words.width / 2.).min(right).max(0.);
    let foot = row.baseline - high * page.size;
    let down = foot - words.rows.first().map_or(0., |r| r.baseline);
    let id = insertion.letters[0].id;
    let mut clock = page
        .strokes
        .iter()
        .map(|s| s.start + s.seconds)
        .fold(0., f64::max)
        + WORD;
    if gone.is_none() {
        let seed = seed(options, id, 8);
        let high = (high - 0.07) * page.size;
        let strokes = face.over(Over::Caret, 0., high / page.size, seed);
        let place = |p: [f32; 3]| {
            let unit = face.x_height();
            let wide = 2. * options.tool.half(p[2] / unit / 2.) * unit;
            let [x, y, w] = [p[0], p[1], wide].map(|v| v * page.size);
            [middle + x, row.baseline + y, w]
        };
        let layer = Layer {
            seconds: strokes.iter().map(|s| s.1).sum(),
            strokes: strokes
                .into_iter()
                .map(|(points, _)| points.into_iter().map(place).collect())
                .collect(),
            letter: ABOVE + insertion.from,
            part: Part::Over,
            id: id ^ 0xf << 28,
        };
        clock = layer.lay(page, clock) + WORD;
    }
    for mut stroke in words.strokes {
        for p in &mut stroke.points {
            (p[0], p[1]) = (p[0] + left, p[1] + down);
        }
        stroke.start += clock;
        stroke.letter += ABOVE + insertion.from;
        page.strokes.push(stroke);
    }
    for ch in words.missing.chars() {
        if !page.missing.contains(ch) {
            page.missing.push(ch);
        }
    }
}

fn lines(face: &Face, options: &Options, letters: &[Letter], small: f32) -> Page {
    let mut share = 1.;
    loop {
        let size = options.size * share;
        let writer = Writer {
            face,
            options,
            size,
            share: small,
        };
        let rows = writer.rows(letters);
        let last = share <= SMALLEST;
        // The lines are printed before anyone writes smaller.
        let printed = options.paper.pitch(face.x_height());
        let printed = printed.map(|pitch| pitch * face.x_height() * options.size);
        let pitch = options.line.or(printed).unwrap_or(size * 1.35);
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
    /// Gives a letter the shape it has in small words, if this is one.
    fn shrink(&self, letter: Writing, cell: &Cell) -> Writing {
        if self.share >= 1. {
            return letter;
        }
        let [unit, foot] = [cell.face.x_height(), cell.face.baseline()].map(|v| v * EM);
        letter.small(self.share, unit, foot)
    }
    fn page(
        &self,
        letters: &[Letter],
        mut rows: Vec<Range<usize>>,
        room: usize,
        pitch: f32,
    ) -> Page {
        let options = self.options;
        let nib = small::pen(self.share);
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
            // Where the word began and what decides how it keeps to the line.
            let mut word = None;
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
                        let unit = self.face.x_height();
                        let wide = 2. * options.tool.half(p[2] / unit / 2.) * unit * nib;
                        [x, baseline + p[1] * self.size + stray(x), wide * self.size]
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
                    word = None;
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
                let style = |letter: &Letter| {
                    let plain = Style {
                        nib: options.nib,
                        speed: options.speed,
                    };
                    plain.hurried(letter.hurry)
                };
                let own = seed(options, letter.id, 0);
                let (start, first) = *word.get_or_insert((pen, own));
                let loose = if options.cell.is_some() {
                    0.
                } else {
                    (2. * options.life).min(1.) * self.face.x_height() * self.size
                };
                let rise = |x: f32| loose * float(first, (x - start).max(0.) / self.size);
                let unit = cell.face.x_height() * EM;
                let scale = cell.size / EM;
                let heavy = letter.styles & crate::Style::Press.bit() != 0;
                let press = if heavy { suviy_hand::HEAVY } else { 1. };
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
                                [
                                    x,
                                    y + stray(x) - rise(x),
                                    2. * w * layer.radius * scale * press,
                                ]
                            };
                            stroke.iter().map(place).collect()
                        })
                        .collect(),
                    seconds: layer.seconds,
                    letter: row.start + at,
                    part,
                    id,
                };
                let written = cell
                    .face
                    .render(letter.ch, cell.context, own, EM, style(letter));
                for layer in written {
                    let layer = &self.shrink(layer.with(options.tool, unit, own), &cell);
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
                            (own, style(letter)),
                            (other, style(next)),
                            EM,
                        );
                        // A join belongs to the letter that made it necessary.
                        if let Some(join) = join {
                            let join = self.shrink(join.with(options.tool, unit, own), &cell);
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
        page.rule(options.paper, self.face.baseline() * self.size, pitch);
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
                erased: false,
                again: false,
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
