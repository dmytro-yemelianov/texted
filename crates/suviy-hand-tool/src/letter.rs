//! A writing as a picture of real paper.
use crate::Said;
use suviy_ink::{Ballpoint, Ink, Nib, Pencil, Point, Refill, Sheet, Stock};
use suviy_live::{Live, Options, Paper, Tool};

#[derive(Clone, Copy)]
pub enum File {
    Png,
    Jpeg,
}
/// What a picture needs besides the options of a writing.
pub struct Real {
    file: File,
    dpi: f32,
    stock: Stock,
    ink: Ink,
    refill: Refill,
    point: Point,
    /// How much sand is in the lead of a pencil of the same quality.
    grit: f32,
    /// None if the author has not said, for graphite is not blue.
    colour: Option<String>,
}
impl Real {
    /// Takes its own options out of those that were said.
    pub fn take(said: &mut Said, file: File) -> Result<Self, String> {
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
        let ink = word("ink", "school")?;
        let ink = Ink::named(&ink).ok_or(format!("there is no ink \"{ink}\""))?;
        let (refill, point, grit) = match word("quality", "plain")?.as_str() {
            "good" => (Refill::GOOD, Point::GOOD, 0.),
            "plain" => (Refill::PLAIN, Point::PLAIN, 0.15),
            "cheap" => (Refill::CHEAP, Point::CHEAP, 0.6),
            "dying" => (Refill::DYING, Point::DYING, 1.),
            other => return Err(format!("there is no quality \"{other}\"")),
        };
        let colour = said.get("color").and_then(|c| c.as_str());
        Ok(Self {
            file,
            dpi,
            stock,
            ink,
            refill,
            point,
            grit,
            colour: colour.map(str::to_owned),
        })
    }
    /// The file. Lengths are in millimetres; unless the letters are `sized`, they are as high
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
        let said = self.colour.as_deref().map(rgb).transpose()?;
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
        let mut graphite = |soft| {
            let colour = said.unwrap_or(Pencil::GRAPHITE);
            Pencil::new(soft, self.grit, colour).write(&mut sheet, strokes.clone());
        };
        let flowing = |ink: Ink| Ink {
            colour: said.unwrap_or(ink.colour),
            ..ink
        };
        let seed = options.seed;
        match options.tool {
            Tool::Pencil2H => graphite(0.),
            Tool::PencilHB => graphite(0.3),
            Tool::Pencil2B => graphite(0.6),
            Tool::Pencil6B => graphite(1.),
            Tool::Ballpoint => {
                let colour = said.unwrap_or([38, 58, 150]);
                Ballpoint::new(colour, self.refill, seed).write(&mut sheet, strokes);
            }
            Tool::Pen => {
                Nib::new(flowing(self.ink), self.point, seed).write(&mut sheet, strokes);
            }
            Tool::Gel => {
                Nib::new(flowing(Ink::GEL), Point::GEL, seed).write(&mut sheet, strokes);
            }
        }
        // Either prints in its true size.
        match self.file {
            File::Png => png(&sheet, self.dpi),
            File::Jpeg => jpeg(&sheet, self.dpi),
        }
    }
}
fn rgb(colour: &str) -> Result<[u8; 3], String> {
    let part = |i: usize| u8::from_str_radix(colour.get(i..i + 2)?, 16).ok();
    match (part(1), part(3), part(5)) {
        (Some(r), Some(g), Some(b)) => Ok([r, g, b]),
        _ => Err("color must look like #1f2a5a".into()),
    }
}
/// Photographs of paper are what JPEG was made for: a tenth of a PNG file, and sooner done.
fn jpeg(sheet: &Sheet, dpi: f32) -> Result<Vec<u8>, String> {
    use jpeg_encoder::{ColorType, Encoder, PixelDensity, SamplingFactor};
    let side = |v: usize| {
        u16::try_from(v).map_err(|_| "too large for a .jpg: take a .png or fewer dpi".to_owned())
    };
    let [width, height] = sheet.size();
    let (width, height) = (side(width)?, side(height)?);
    let mut file = Vec::new();
    let mut encoder = Encoder::new(&mut file, 90);
    encoder.set_density(PixelDensity::dpi(dpi.round() as u16));
    // Paper has hardly any colour of its own, and lines are too fine at 1200 dpi to lose any.
    encoder.set_sampling_factor(SamplingFactor::F_2_2);
    encoder
        .encode(&sheet.picture(), width, height, ColorType::Rgb)
        .map_err(|e| e.to_string())?;
    Ok(file)
}
/// Prints in its true size, for the file says how many points there are to a metre.
fn png(sheet: &Sheet, dpi: f32) -> Result<Vec<u8>, String> {
    let [width, height] = sheet.size().map(|v| v as u32);
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    // Packing harder saves a quarter of the file and takes four times as long as the rest.
    encoder.set_compression(png::Compression::Fast);
    let metre = (dpi / 0.0254).round() as u32;
    encoder.set_pixel_dims(Some(png::PixelDimensions {
        xppu: metre,
        yppu: metre,
        unit: png::Unit::Meter,
    }));
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer
        .write_image_data(&sheet.picture())
        .and_then(|()| writer.finish())
        .map_err(|e| e.to_string())?;
    Ok(file)
}
