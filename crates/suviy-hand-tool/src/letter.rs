//! A writing as a picture of real paper.
use crate::Said;
use suviy_ink::{Ballpoint, Pencil, Refill, Sheet, Stock};
use suviy_live::{Live, Options, Paper, Tool};

/// What a picture needs besides the options of a writing.
pub struct Real {
    dpi: f32,
    stock: Stock,
    refill: Refill,
    /// How much sand is in the lead of a pencil of the same quality.
    grit: f32,
    /// None if the author has not said, for graphite is not blue.
    colour: Option<String>,
}
impl Real {
    /// Takes its own options out of those that were said.
    pub fn take(said: &mut Said) -> Result<Self, String> {
        let dpi = match said.remove("dpi") {
            None => 1200.,
            Some(value) => value.as_f64().ok_or("dpi must be a number")? as f32,
        };
        let mut word = |name: &str, usual: &str| match said.remove(name) {
            None => Ok(usual.to_owned()),
            Some(value) => value.as_str().map(str::to_owned).ok_or("expected a name"),
        };
        let stock = word("stock", "notebook")?;
        let stock = Stock::named(&stock).ok_or(format!("there is no paper \"{stock}\""))?;
        let (refill, grit) = match word("quality", "plain")?.as_str() {
            "good" => (Refill::GOOD, 0.),
            "plain" => (Refill::PLAIN, 0.15),
            "cheap" => (Refill::CHEAP, 0.6),
            "dying" => (Refill::DYING, 1.),
            other => return Err(format!("there is no quality \"{other}\"")),
        };
        let colour = said.get("color").and_then(|c| c.as_str());
        Ok(Self {
            dpi,
            stock,
            refill,
            grit,
            colour: colour.map(str::to_owned),
        })
    }
    /// A PNG file. Lengths are in millimetres; unless the letters are `sized`, they are as high
    /// as people write them.
    pub fn draw(&self, live: &mut Live, sized: bool) -> Result<Vec<u8>, String> {
        let mut options: Options = live.options().clone();
        if !sized {
            // Notebooks have squares of 5 mm, and a letter fills one.
            let small = if options.paper == Paper::Plain {
                3.
            } else {
                5.
            };
            options.size = small / live.x_height();
            live.set(options.clone())?;
        }
        let soft = match options.tool {
            Tool::Ballpoint => None,
            Tool::Pencil2H => Some(0.),
            Tool::PencilHB => Some(0.3),
            Tool::Pencil2B => Some(0.6),
            Tool::Pencil6B => Some(1.),
            Tool::Pen | Tool::Gel => {
                return Err("a .png takes --tool ballpoint or a pencil so far".into())
            }
        };
        let colour = match (&self.colour, soft) {
            (None, Some(_)) => Pencil::GRAPHITE,
            _ => rgb(&options.color)?,
        };
        let page = live.page();
        // Tails and sweeps may leave the field.
        let edge = page.size / 2.;
        let mut sheet = Sheet::new(
            page.width + 2. * edge,
            page.height + 2. * edge,
            self.dpi,
            self.stock,
            options.seed,
        )?;
        let ruling: Vec<_> = page.ruling.iter().map(|l| l.map(|v| v + edge)).collect();
        if !ruling.is_empty() {
            sheet.print(&ruling, 0.15, [169, 189, 221]);
        }
        // The page lists letter by letter; a hand puts dots and lines over words later.
        let mut strokes: Vec<_> = page.strokes.iter().collect();
        strokes.sort_by(|a, b| a.start.total_cmp(&b.start));
        let strokes: Vec<Vec<_>> = strokes
            .iter()
            .map(|s| s.points.iter().map(|&[x, y, w]| [x + edge, y + edge, w]))
            .map(Iterator::collect)
            .collect();
        let strokes = strokes.iter().map(Vec::as_slice);
        match soft {
            Some(soft) => Pencil::new(soft, self.grit, colour).write(&mut sheet, strokes),
            None => Ballpoint::new(colour, self.refill, options.seed).write(&mut sheet, strokes),
        }
        png(&sheet)
    }
}
fn rgb(colour: &str) -> Result<[u8; 3], String> {
    let part = |i: usize| u8::from_str_radix(colour.get(i..i + 2)?, 16).ok();
    match (part(1), part(3), part(5)) {
        (Some(r), Some(g), Some(b)) => Ok([r, g, b]),
        _ => Err("color must look like #1f2a5a".into()),
    }
}
fn png(sheet: &Sheet) -> Result<Vec<u8>, String> {
    let [width, height] = sheet.size().map(|v| v as u32);
    let size = tiny_skia::IntSize::from_wh(width, height).ok_or("an empty sheet")?;
    let picture = sheet.picture();
    let points = picture
        .chunks_exact(3)
        .flat_map(|p| [p[0], p[1], p[2], 255]);
    let map = tiny_skia::Pixmap::from_vec(points.collect(), size).ok_or("an empty sheet")?;
    map.encode_png().map_err(|e| e.to_string())
}
