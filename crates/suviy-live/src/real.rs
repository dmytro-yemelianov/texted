//! A writing as a pen leaves it on paper, point by point: see the crate `suviy-ink`.
use crate::{arm, Live, Tool};
use serde::Deserialize;
use suviy_arm::Hold;
use suviy_ink::{
    Backing, Ballpoint, Grip, Ink, Loose, Nib, Palm, Pencil, Point, Refill, Sheet, Stock,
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
/// freely the hand moves.
pub fn trace(
    size: [f32; 2],
    ruling: &[[f32; 4]],
    strokes: Vec<Vec<[f32; 3]>>,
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
        strokes: timed,
        mut felt,
        places,
    } = arm::made(&writer, strokes);
    let palm = Palm::new(grip, places);
    let strokes = timed.iter().map(|s| s.points.as_slice());
    let mut graphite = |soft| {
        let colour = said.unwrap_or(Pencil::GRAPHITE);
        let mut pencil = Pencil::new(soft, grit, colour);
        pencil.felt = std::mem::take(&mut felt);
        pencil.write(&mut sheet, strokes.clone());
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
    /// Writes the whole text on real paper.
    pub fn on_paper(&mut self, real: &Real) -> Result<Written, String> {
        real.check()?;
        if !(real.unit > 0. && real.unit.is_finite()) {
            return Err("unit must be more than 0".into());
        }
        let (tool, seed) = (self.options().tool, self.options().seed);
        let (life, boxes) = (self.options().life, self.options().cell.is_some());
        let page = self.page();
        let edge = page.size / 2.;
        let place = [
            -edge,
            -edge,
            page.width + 2. * edge,
            page.height + 2. * edge,
        ];
        let [width, height] = [place[2], place[3]].map(|v| v * real.unit);
        let ruling: Vec<_> = page
            .ruling
            .iter()
            .map(|l| l.map(|v| (v + edge) * real.unit))
            .collect();
        // The page lists letter by letter; a hand puts dots and lines over words later.
        let mut strokes: Vec<_> = page.strokes.iter().collect();
        strokes.sort_by(|a, b| a.start.total_cmp(&b.start));
        let strokes: Vec<Vec<_>> = strokes
            .iter()
            .map(|s| {
                let points = s.points.iter();
                points
                    .map(|&[x, y, w]| [x + edge, y + edge, w].map(|v| v * real.unit))
                    .collect()
            })
            .collect();
        // One letter to a box is written with care.
        let life = if boxes { 0. } else { life };
        let sheet = trace([width, height], &ruling, strokes, tool, life, seed, real)?;
        Ok(Written { sheet, place })
    }
}
