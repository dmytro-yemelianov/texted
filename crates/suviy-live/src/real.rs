//! A writing as a pen leaves it on paper, point by point: see the crate `suviy-ink`.
use crate::{arm, Live, Tool};
use serde::Deserialize;
use suviy_arm::Hold;
use suviy_ink::{
    Backing, Ballpoint, Eraser, Grip, Ink, Loose, Nib, Palm, Pencil, Point, Refill, Sheet, Stock,
    Timed,
};

/// What real paper and a real pen need besides [`crate::Options`].
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Real {
    /// Points to an inch, from 200 to 2400.
    pub dpi: f32,
    /// How many millimetres the unit of the options is.
    pub unit: f32,
    /// notebook, office, glossy, drawing, newsprint or kraft.
    pub stock: String,
    /// What the sheet lies on: sheets, pad, table, glass or cloth.
    pub under: String,
    /// How hard the hand presses: from 0.5, light, to 2; 1 is ordinary.
    pub press: f32,
    /// How much its pressure wavers, from 0 to 1.
    pub uneven: f32,
    /// How fast the hand writes, from 0.3 to 3; 1 is ordinary. Letters lose their shape when it
    /// hurries.
    pub pace: f32,
    /// right, left, left_side or left_hook: which hand, and how it is held. It smears what it
    /// slides over before that is dry.
    pub hand: String,
    /// good, plain, cheap or dying: of the pen or the pencil.
    pub quality: String,
    /// school, india, gall or watery, for a pen.
    pub ink: String,
    /// `#rrggbb` instead of the ink's own colour or that of graphite.
    pub color: Option<String>,
}
impl Default for Real {
    fn default() -> Self {
        Self {
            dpi: 1200.,
            unit: 1.,
            stock: "notebook".into(),
            under: "sheets".into(),
            press: 1.,
            uneven: 0.5,
            pace: 1.,
            hand: "right".into(),
            quality: "plain".into(),
            ink: "school".into(),
            color: None,
        }
    }
}
/// A sheet with a writing on it.
pub struct Written {
    pub sheet: Sheet,
    /// Where the sheet lies around the field, in the unit of the options: its left and top
    /// corner, width and height. Tails and sweeps may leave the field.
    pub place: [f32; 4],
}
fn rgb(colour: &str) -> Result<[u8; 3], String> {
    let part = |i: usize| u8::from_str_radix(colour.get(i..i + 2)?, 16).ok();
    match (colour.len(), part(1), part(3), part(5)) {
        (7, Some(r), Some(g), Some(b)) => Ok([r, g, b]),
        _ => Err("color must look like #1f2a5a".into()),
    }
}
impl Real {
    /// Whether an arm can do what is asked.
    pub(crate) fn check(&self) -> Result<(), String> {
        if !(0.3..=2.5).contains(&self.press) || !(0. ..=1.).contains(&self.uneven) {
            return Err("press goes from 0.3 to 2.5 and uneven from 0 to 1".into());
        }
        if !(0.3..=3.).contains(&self.pace) {
            return Err("pace goes from 0.3 to 3".into());
        }
        Ok(())
    }
}
/// Writes strokes on a clean sheet of `size` with a hand and a tool. Strokes are lists of
/// `[x, y, width]` in the order they are made; all is in millimetres. `life` from 0 to 1 is how
/// freely the hand moves. What lies in the boxes `erased`, each with its left, top, right and
/// foot, is rubbed out in the end.
#[allow(clippy::too_many_arguments)]
pub fn trace(
    size: [f32; 2],
    ruling: &[[f32; 4]],
    strokes: Vec<Vec<[f32; 3]>>,
    erased: &[[f32; 4]],
    tool: Tool,
    life: f32,
    seed: u32,
    real: &Real,
) -> Result<Sheet, String> {
    let once = Turns {
        first: strokes,
        rubbed: erased.iter().copied().map(over).collect(),
        then: Vec::new(),
    };
    lay(size, ruling, once, tool, life, seed, real)
}
/// What is written, what is then rubbed out, and what is written after that.
#[derive(Default)]
struct Turns {
    first: Vec<Vec<[f32; 3]>>,
    /// Ways of the rubber.
    rubbed: Vec<Vec<[f32; 3]>>,
    then: Vec<Vec<[f32; 3]>>,
}
/// The way of a rubber over a word between two corners: short pulls back and forth.
fn over([left, top, right, foot]: [f32; 4]) -> Vec<[f32; 3]> {
    /// The edge of the rubber, and how far apart the pulls are.
    const EDGE: f32 = 3.;
    const STEP: f32 = 0.55;
    /// Pulls that stay at each end, or its letters would be rubbed less than the others.
    const ENDS: usize = 3;
    let inside = 0.5 * EDGE - 0.7;
    let (from, to) = (left + inside, (right - inside).max(left + inside));
    let (top, foot) = (top + inside, (foot - inside).max(top + inside));
    let count = ((to - from) / STEP).ceil().max(3.) as usize;
    let pull = |i: usize| {
        let along = i.saturating_sub(ENDS).min(count);
        let x = from + (to - from) * along as f32 / count as f32;
        let stray = 0.35 * (i as f32 * 2.3 + left).sin();
        // Down it leans to the left, as a hand does.
        let (x, y) = match i % 2 {
            0 => (x + 0.8, top + stray),
            _ => (x - 0.8, foot + stray),
        };
        [x.clamp(from - 0.4, to + 0.4), y, EDGE]
    };
    (0..=count + 2 * ENDS).map(pull).collect()
}
fn lay(
    size: [f32; 2],
    ruling: &[[f32; 4]],
    turns: Turns,
    tool: Tool,
    life: f32,
    seed: u32,
    real: &Real,
) -> Result<Sheet, String> {
    let stock =
        Stock::named(&real.stock).ok_or_else(|| format!("there is no paper \"{}\"", real.stock))?;
    let (grip, hold) = Grip::named(&real.hand)
        .zip(Hold::named(&real.hand))
        .ok_or_else(|| format!("no hand is held \"{}\"", real.hand))?;
    let backing = Backing::named(&real.under)
        .ok_or_else(|| format!("nothing called \"{}\" can lie under a sheet", real.under))?;
    real.check()?;
    let ink = Ink::named(&real.ink).ok_or_else(|| format!("there is no ink \"{}\"", real.ink))?;
    let (refill, point, grit) = match real.quality.as_str() {
        "good" => (Refill::GOOD, Point::GOOD, 0.),
        "plain" => (Refill::PLAIN, Point::PLAIN, 0.15),
        "cheap" => (Refill::CHEAP, Point::CHEAP, 0.6),
        "dying" => (Refill::DYING, Point::DYING, 1.),
        other => return Err(format!("there is no quality \"{other}\"")),
    };
    let said = real.color.as_deref().map(rgb).transpose()?;
    let mut sheet = Sheet::new(size[0], size[1], real.dpi, stock, seed)?;
    sheet.lay_on(backing)?;
    if !ruling.is_empty() {
        sheet.print(ruling, 0.15, [169, 189, 221]);
    }
    let writer = arm::writer(hold, real.press, real.uneven, real.pace, life, seed);
    let arm::Made {
        strokes: mut timed,
        mut felt,
        mut places,
    } = arm::made(&writer, turns.first);
    let before = timed.len();
    if !turns.then.is_empty() {
        // The hand takes the rubber, and then the pencil again.
        const REST: f32 = 5.;
        let end = timed.last().map_or(0., |s| s.start + s.seconds) + REST;
        let then = arm::made(&writer, turns.then);
        timed.extend(then.strokes.into_iter().map(|s| Timed {
            start: s.start + end,
            ..s
        }));
        felt.extend(then.felt);
        let later = then.places.into_iter();
        places.extend(later.map(|(at, place, lifted)| (at + end, place, lifted)));
    }
    let palm = Palm::new(grip, places);
    let strokes = timed.iter().map(|s| s.points.as_slice());
    let mut graphite = |soft| {
        let colour = said.unwrap_or(Pencil::GRAPHITE);
        let mut pencil = Pencil::new(soft, grit, colour);
        let later = felt.split_off(before.min(felt.len()));
        pencil.felt = std::mem::take(&mut felt);
        pencil.write(&mut sheet, strokes.clone().take(before));
        if !turns.rubbed.is_empty() {
            Eraser::CLEAN.rub(&mut sheet, turns.rubbed.iter().map(Vec::as_slice));
            pencil.felt = later;
            pencil.write(&mut sheet, strokes.clone().skip(before));
        }
    };
    let flowing = |ink: Ink| Ink {
        colour: said.unwrap_or(ink.colour),
        ..ink
    };
    match tool {
        Tool::Pencil2H => graphite(0.),
        Tool::PencilHB => graphite(0.3),
        Tool::Pencil2B => graphite(0.6),
        Tool::Pencil6B => graphite(1.),
        Tool::Ballpoint => {
            let colour = said.unwrap_or([38, 58, 150]);
            let mut pen = Ballpoint::new(colour, refill, seed);
            pen.felt = felt;
            pen.write(&mut sheet, strokes);
        }
        Tool::Pen => {
            let mut nib = Nib::new(flowing(ink), point, seed);
            nib.felt = felt;
            nib.write(&mut sheet, strokes);
        }
        Tool::Gel => {
            let mut pen = Nib::new(flowing(Ink::GEL), Point::GEL, seed);
            pen.felt = felt;
            pen.write(&mut sheet, strokes);
        }
    }
    let pencil = matches!(
        tool,
        Tool::Pencil2H | Tool::PencilHB | Tool::Pencil2B | Tool::Pencil6B
    );
    if !pencil && !turns.rubbed.is_empty() {
        Eraser::INK.rub(&mut sheet, turns.rubbed.iter().map(Vec::as_slice));
    }
    palm.smear(
        &mut sheet,
        &timed,
        match tool {
            Tool::Pencil2H => Loose::graphite(0.),
            Tool::PencilHB => Loose::graphite(0.3),
            Tool::Pencil2B => Loose::graphite(0.6),
            Tool::Pencil6B => Loose::graphite(1.),
            Tool::Ballpoint => Loose::PASTE,
            Tool::Pen => Loose::INK,
            Tool::Gel => Loose::GEL,
        },
    );
    Ok(sheet)
}
impl Live {
    /// Writes the whole text on real paper, cut a little way around the field.
    pub fn on_paper(&mut self, real: &Real) -> Result<Written, String> {
        let page = self.page();
        let edge = page.size / 2.;
        let place = [
            -edge,
            -edge,
            page.width + 2. * edge,
            page.height + 2. * edge,
        ];
        let ruling = page.ruling.clone();
        self.on_sheet(real, place, &ruling)
    }
    /// Writes the whole text on a sheet that lies at `place` around the field: its left and top
    /// corner, width and height. `ruling` are the lines printed on it. All is in the unit of the
    /// options and counts from the corner of the field.
    pub fn on_sheet(
        &mut self,
        real: &Real,
        place: [f32; 4],
        ruling: &[[f32; 4]],
    ) -> Result<Written, String> {
        real.check()?;
        if !(real.unit > 0. && real.unit.is_finite()) {
            return Err("unit must be more than 0".into());
        }
        let (tool, seed) = (self.options().tool, self.options().seed);
        let (life, boxes) = (self.options().life, self.options().cell.is_some());
        let gaps: Vec<bool> = self.letters.iter().map(|l| l.ch.is_whitespace()).collect();
        let page = self.page();
        let [width, height] = [place[2], place[3]].map(|v| v * real.unit);
        let [left, top] = [place[0], place[1]];
        let ruling: Vec<_> = ruling
            .iter()
            .map(|&[x, y, to_x, to_y]| [x - left, y - top, to_x - left, to_y - top])
            .map(|l| l.map(|v| v * real.unit))
            .collect();
        // The page lists letter by letter; a hand puts dots and lines over words later.
        let mut strokes: Vec<_> = page.strokes.iter().collect();
        strokes.sort_by(|a, b| a.start.total_cmp(&b.start));
        let mut turns = Turns::default();
        // Strokes of one word that is rubbed out follow one another.
        let mut word: Option<[f32; 4]> = None;
        let mut last = 0;
        for stroke in strokes {
            let points = stroke.points.iter();
            let points: Vec<_> = points
                .map(|&[x, y, w]| [x - left, y - top, w].map(|v| v * real.unit))
                .collect();
            if stroke.erased {
                let between = last.min(stroke.letter)..last.max(stroke.letter);
                if gaps[between].iter().any(|gap| *gap) {
                    turns.rubbed.extend(word.take().map(over));
                }
                last = stroke.letter;
                let none = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                word = Some(points.iter().fold(word.unwrap_or(none), |b, p| {
                    [
                        b[0].min(p[0]),
                        b[1].min(p[1]),
                        b[2].max(p[0]),
                        b[3].max(p[1]),
                    ]
                }));
            } else {
                turns.rubbed.extend(word.take().map(over));
            }
            if stroke.again {
                turns.then.push(points);
            } else {
                turns.first.push(points);
            }
        }
        turns.rubbed.extend(word.map(over));
        // One letter to a box is written with care.
        let life = if boxes { 0. } else { life };
        let sheet = lay([width, height], &ruling, turns, tool, life, seed, real)?;
        Ok(Written { sheet, place })
    }
}
