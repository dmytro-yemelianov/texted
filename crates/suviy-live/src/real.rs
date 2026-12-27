//! A writing as a pen leaves it on paper, point by point: see the crate `suviy-ink`.
use crate::{Live, Tool};
use serde::Deserialize;
use suviy_ink::{Backing, Ballpoint, Hand, Ink, Nib, Pencil, Point, Refill, Sheet, Stock};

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
            press: Hand::default().press,
            uneven: Hand::default().uneven,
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
impl Live {
    /// Writes the whole text on real paper.
    pub fn on_paper(&mut self, real: &Real) -> Result<Written, String> {
        let stock = Stock::named(&real.stock)
            .ok_or_else(|| format!("there is no paper \"{}\"", real.stock))?;
        let backing = Backing::named(&real.under)
            .ok_or_else(|| format!("nothing called \"{}\" can lie under a sheet", real.under))?;
        if !(0.3..=2.5).contains(&real.press) || !(0. ..=1.).contains(&real.uneven) {
            return Err("press goes from 0.3 to 2.5 and uneven from 0 to 1".into());
        }
        let hand = Hand {
            press: real.press,
            uneven: real.uneven,
        };
        let ink =
            Ink::named(&real.ink).ok_or_else(|| format!("there is no ink \"{}\"", real.ink))?;
        let (refill, point, grit) = match real.quality.as_str() {
            "good" => (Refill::GOOD, Point::GOOD, 0.),
            "plain" => (Refill::PLAIN, Point::PLAIN, 0.15),
            "cheap" => (Refill::CHEAP, Point::CHEAP, 0.6),
            "dying" => (Refill::DYING, Point::DYING, 1.),
            other => return Err(format!("there is no quality \"{other}\"")),
        };
        if !(real.unit > 0. && real.unit.is_finite()) {
            return Err("unit must be more than 0".into());
        }
        let said = real.color.as_deref().map(rgb).transpose()?;
        let (tool, seed) = (self.options().tool, self.options().seed);
        let page = self.page();
        let edge = page.size / 2.;
        let place = [
            -edge,
            -edge,
            page.width + 2. * edge,
            page.height + 2. * edge,
        ];
        let [width, height] = [place[2], place[3]].map(|v| v * real.unit);
        let mut sheet = Sheet::new(width, height, real.dpi, stock, seed)?;
        sheet.lay_on(backing)?;
        let ruling: Vec<_> = page
            .ruling
            .iter()
            .map(|l| l.map(|v| (v + edge) * real.unit))
            .collect();
        if !ruling.is_empty() {
            sheet.print(&ruling, 0.15, [169, 189, 221]);
        }
        // The page lists letter by letter; a hand puts dots and lines over words later.
        let mut strokes: Vec<_> = page.strokes.iter().collect();
        strokes.sort_by(|a, b| a.start.total_cmp(&b.start));
        let strokes: Vec<Vec<_>> = strokes
            .iter()
            .map(|s| {
                s.points
                    .iter()
                    .map(|&[x, y, w]| [x + edge, y + edge, w].map(|v| v * real.unit))
            })
            .map(Iterator::collect)
            .collect();
        let strokes = strokes.iter().map(Vec::as_slice);
        let mut graphite = |soft| {
            let colour = said.unwrap_or(Pencil::GRAPHITE);
            let mut pencil = Pencil::new(soft, grit, colour);
            pencil.hand = hand;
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
                pen.hand = hand;
                pen.write(&mut sheet, strokes);
            }
            Tool::Pen => {
                let mut nib = Nib::new(flowing(ink), point, seed);
                nib.hand = hand;
                nib.write(&mut sheet, strokes);
            }
            Tool::Gel => {
                let mut pen = Nib::new(flowing(Ink::GEL), Point::GEL, seed);
                pen.hand = hand;
                pen.write(&mut sheet, strokes);
            }
        }
        Ok(Written { sheet, place })
    }
}
