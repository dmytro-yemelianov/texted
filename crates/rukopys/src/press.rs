//! Lays the text out on sheets and draws them: as outlines, as points or on real paper.
//! Lengths are in millimetres from the corner of a sheet.
use crate::{
    look::{self, rgb, Look},
    text::{self, Text},
};
use rukopys_kernel::State;
use serde_json::json;
use std::sync::{Arc, Mutex, PoisonError};
use suviy_live::hands::Hands;
use suviy_live::{Known, Options, Page, Real, Shape};

/// Far more letters than a sheet holds; longer texts go on with the next one.
const MOST_ON_SHEET: usize = 12_000;
/// What follows a sheet decides where its last words go, but only this far.
const AHEAD: usize = 300;
const MOST_SHEETS: usize = 400;
/// The colour of printed lines.
pub const RULING: [u8; 3] = [169, 189, 221];
/// How wide they are.
pub const RULE: f32 = 0.15;

pub struct Laid {
    pub page: Page,
    /// Only what was rubbed out.
    trace: Page,
    /// The letters on it and some of those that follow.
    seen: Vec<Known>,
    /// How many of them are on it.
    used: usize,
    /// Nothing follows `seen`.
    ends: bool,
}
pub struct Layout {
    pub look: Look,
    /// The width and height of a sheet.
    pub size: [f32; 2],
    pub ruling: Vec<[f32; 4]>,
    pub sheets: Vec<Arc<Laid>>,
    options: Options,
    hands: Arc<Hands>,
}
#[derive(Default)]
struct Kept {
    how: Option<(String, Options)>,
    sheets: Vec<Arc<Laid>>,
}
pub struct Press {
    hands: Arc<Hands>,
    kept: Mutex<Kept>,
}
fn format(look: &Look) -> [f32; 2] {
    let [width, height] = match look.format.as_str() {
        "a5" => [148., 210.],
        "a6" => [105., 148.],
        "letter" => [215.9, 279.4],
        _ => [210., 297.],
    };
    match look.landscape {
        true => [height, width],
        false => [width, height],
    }
}
/// From one printed line to the next, and how many squares there are to one.
fn step(look: &Look) -> Option<f32> {
    match look.paper.as_str() {
        "lines" => Some(8.),
        "grid" => Some(5.),
        _ => None,
    }
}
impl Press {
    pub fn new(hands: Arc<Hands>) -> Self {
        Self {
            hands,
            kept: Mutex::default(),
        }
    }
    /// The whole document on sheets. Those that did not change are not written again.
    pub fn lay(&self, state: &State) -> Result<Layout, String> {
        let look = look::read(state, &self.hands)?;
        let text: Text = state.read(text::SLICE)?;
        let letters = text.letters(look.seed);
        let size = format(&look);
        let [width, height] = size.map(|v| v - 2. * look.margin);
        let x_height = self.hands.x_height(&look.hand);
        let em = look.letter / x_height;
        let loose = 1.35 * em * look.spacing;
        let pitch = match step(&look) {
            // Tails may reach into the next row, as they do in any notebook.
            Some(step) => (look.letter * 2.2 * look.spacing / step).ceil().max(1.) * step,
            None => loose,
        };
        if width < 4. * em || height < em {
            return Err("the letters are too large for this sheet and its margins".into());
        }
        let options: Options = serde_json::from_value(json!({
            "size": em, "line": pitch, "width": width, "height": height,
            "align": look.align, "life": look.life, "speed": look.speed, "nib": look.nib,
            "flourishes": look.flourishes, "tool": look.tool, "seed": look.seed,
            "typos": look.typos, "mistakes": look.mistakes, "doubts": look.doubts,
            "mended": look.mended, "mend": look.mend,
        }))
        .map_err(|e| e.to_string())?;
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        let how = Some((look.hand.clone(), options.clone()));
        if kept.how != how {
            *kept = Kept {
                how,
                sheets: Vec::new(),
            };
        }
        let (mut sheets, mut at) = (Vec::new(), 0);
        loop {
            let rest = &letters[at..];
            let old = kept.sheets.get(sheets.len()).filter(|old| {
                let more = rest.len() > old.seen.len();
                rest.starts_with(&old.seen) && old.ends != more
            });
            let sheet = match old {
                Some(old) => old.clone(),
                None => Arc::new(self.write(&look.hand, &options, rest)?),
            };
            at += sheet.used;
            let stuck = sheet.used == 0;
            sheets.push(sheet);
            if at >= letters.len() {
                break;
            }
            if stuck || sheets.len() == MOST_SHEETS {
                return Err("the text does not fit on its sheets".into());
            }
        }
        kept.sheets.clone_from(&sheets);
        drop(kept);
        let base = look.margin + self.hands.baseline(&look.hand) * em;
        let ruling = rule(&look, size, base);
        Ok(Layout {
            look,
            size,
            ruling,
            sheets,
            options,
            hands: self.hands.clone(),
        })
    }
    fn write(&self, hand: &str, options: &Options, rest: &[Known]) -> Result<Laid, String> {
        let some = &rest[..rest.len().min(MOST_ON_SHEET)];
        let mut live = self.hands.writer(hand, options.clone())?;
        live.set_written(some.iter().copied());
        let page = live.page().clone();
        let used = page.rest.unwrap_or(some.len());
        let seen = &rest[..rest.len().min(used + AHEAD)];
        let mut trace = Page {
            strokes: page.strokes.iter().filter(|s| s.erased).cloned().collect(),
            ..page.clone()
        };
        trace.strokes.iter_mut().for_each(|s| s.erased = false);
        Ok(Laid {
            page,
            trace,
            seen: seen.to_vec(),
            used,
            ends: seen.len() == rest.len(),
        })
    }
}
/// Lines across the whole sheet, one of them under the first row.
fn rule(look: &Look, [width, height]: [f32; 2], base: f32) -> Vec<[f32; 4]> {
    let Some(step) = step(look) else {
        return Vec::new();
    };
    let places = |from: f32, to: f32| {
        let first = from.rem_euclid(step);
        let count = ((to - first) / step) as usize;
        (0..=count).map(move |i| first + i as f32 * step)
    };
    let mut lines: Vec<_> = places(base, height).map(|y| [0., y, width, y]).collect();
    if look.paper == "grid" {
        lines.extend(places(look.margin, width).map(|x| [x, 0., x, height]));
    }
    lines
}
impl Laid {
    /// The text on this sheet, row by row.
    pub fn rows(&self) -> Vec<String> {
        let row = |r: &suviy_live::Row| {
            let letters = self.seen.get(r.from..r.to).unwrap_or_default();
            letters.iter().map(|l| l.ch).collect::<String>()
        };
        let rows = self.page.rows.iter().map(row);
        rows.map(|r| r.trim_end().to_owned()).collect()
    }
}
impl Layout {
    pub fn sheet(&self, number: usize) -> Result<&Laid, String> {
        let at = number.checked_sub(1);
        let sheet = at.and_then(|at| self.sheets.get(at));
        sheet.map(|s| &**s).ok_or_else(|| {
            let count = self.sheets.len();
            format!("there is no sheet {number}: they go from 1 to {count}")
        })
    }
    /// The same for two sheets that look the same, so that a window draws only what is new.
    pub fn key(&self, sheet: &Laid) -> String {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        format!("{:?}", self.look).hash(&mut hasher);
        for l in &sheet.seen[..sheet.used] {
            (l.ch, l.seed, l.styles).hash(&mut hasher);
        }
        format!("{:016x}", hasher.finish())
    }
    /// The colour of the ink when it is drawn plainly.
    pub fn color(&self) -> [u8; 3] {
        let own = match (self.look.tool.as_str(), self.look.ink.as_str()) {
            ("pen", "india") => [22, 21, 23],
            ("pen", "gall") => [70, 48, 36],
            ("pen", "watery") => [98, 120, 180],
            ("pen", _) => [40, 58, 150],
            ("gel", _) => [26, 30, 78],
            ("ballpoint", _) => [38, 58, 150],
            _ => [54, 54, 60],
        };
        rgb(&self.look.color).unwrap_or(own)
    }
    /// How much of the paper the ink covers when it is drawn plainly.
    pub fn cover(&self) -> f32 {
        match self.look.tool.as_str() {
            "pencil_2h" => 0.55,
            "pencil_hb" => 0.68,
            "pencil_2b" => 0.8,
            "pencil_6b" => 0.9,
            _ => 1.,
        }
    }
    /// The colour of the paper, as it is on a picture of a real one.
    pub fn paper(&self) -> [u8; 3] {
        match self.look.stock.as_str() {
            "office" => [250, 250, 249],
            "glossy" => [251, 251, 250],
            "drawing" => [247, 245, 233],
            "newsprint" => [222, 218, 207],
            "kraft" => [194, 159, 117],
            _ => [249, 246, 240],
        }
    }
    /// The outlines of the ink, as far as the pen comes in `seconds`, in their place on the
    /// sheet.
    pub fn ink(&self, sheet: &Laid, seconds: f64) -> Vec<Shape> {
        self.place(
            sheet
                .page
                .shapes(|s| (seconds - s.start) / s.seconds.max(1e-6)),
        )
    }
    /// The outlines of what was rubbed out.
    pub fn trace(&self, sheet: &Laid) -> Vec<Shape> {
        self.place(sheet.trace.shapes(|_| 1.))
    }
    fn place(&self, mut shapes: Vec<Shape>) -> Vec<Shape> {
        let margin = self.look.margin;
        for shape in &mut shapes {
            match shape {
                Shape::Ribbon(points) => points.iter_mut().flatten().for_each(|v| *v += margin),
                Shape::Dot(at, _) => at.iter_mut().for_each(|v| *v += margin),
            }
        }
        shapes
    }
    /// A JPEG of the sheet as a real pen leaves it. Takes seconds.
    pub fn real(&self, sheet: &Laid, dpi: f32) -> Result<Jpeg, String> {
        let Look {
            stock,
            under,
            press,
            uneven,
            side,
            quality,
            ink,
            color,
            speed,
            margin,
            ..
        } = self.look.clone();
        let real = Real {
            dpi,
            unit: 1.,
            stock,
            under,
            press,
            uneven,
            // 0.2 is how anyone writes.
            pace: 0.6 + 2. * speed,
            hand: side,
            quality,
            ink,
            color: (!color.is_empty()).then_some(color),
        };
        let mut live = self.hands.writer(&self.look.hand, self.options.clone())?;
        live.set_written(sheet.seen.iter().copied());
        let place = [-margin, -margin, self.size[0], self.size[1]];
        let ruling: Vec<_> = self.ruling.iter().map(|l| l.map(|v| v - margin)).collect();
        let paper = live.on_sheet(&real, place, &ruling)?.sheet;
        let [width, height] = paper.size();
        jpeg(&paper.picture(), width, height, dpi)
    }
    /// The plain drawing as rows of red, green and blue.
    pub fn points(&self, sheet: &Laid, dpi: f32) -> Result<(Vec<u8>, usize, usize), String> {
        use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};
        let scale = dpi / 25.4;
        let [width, height] = self.size.map(|v| (v * scale).round() as u32);
        let mut map = Pixmap::new(width, height).ok_or("the picture is too large")?;
        let [r, g, b] = self.paper();
        map.fill(Color::from_rgba8(r, g, b, 255));
        let paint = |[r, g, b]: [u8; 3], cover: f32| {
            let mut paint = Paint::default();
            paint.set_color_rgba8(r, g, b, (255. * cover) as u8);
            paint
        };
        let at = Transform::from_scale(scale, scale);
        let mut lines = PathBuilder::new();
        for &[x, y, to_x, to_y] in &self.ruling {
            lines.move_to(x, y);
            lines.line_to(to_x, to_y);
        }
        if let Some(lines) = lines.finish() {
            let pen = Stroke {
                width: RULE,
                ..Stroke::default()
            };
            map.stroke_path(&lines, &paint(RULING, 1.), &pen, at, None);
        }
        let ink = [
            (self.trace(sheet), 0.13),
            (self.ink(sheet, f64::INFINITY), self.cover()),
        ];
        for (shapes, cover) in ink {
            let mut path = PathBuilder::new();
            for shape in &shapes {
                match shape {
                    Shape::Ribbon(points) => {
                        path.move_to(points[0][0], points[0][1]);
                        points[1..].iter().for_each(|p| path.line_to(p[0], p[1]));
                        path.close();
                    }
                    Shape::Dot([x, y], r) => {
                        // The same way round as the ribbons, or they would cut holes in each
                        // other. The library draws circles the other way.
                        let (x, y, r, k) = (*x, *y, *r, 0.5523 * r);
                        path.move_to(x - r, y);
                        path.cubic_to(x - r, y + k, x - k, y + r, x, y + r);
                        path.cubic_to(x + k, y + r, x + r, y + k, x + r, y);
                        path.cubic_to(x + r, y - k, x + k, y - r, x, y - r);
                        path.cubic_to(x - k, y - r, x - r, y - k, x - r, y);
                        path.close();
                    }
                }
            }
            if let Some(path) = path.finish() {
                let paint = paint(self.color(), cover);
                map.fill_path(&path, &paint, FillRule::Winding, at, None);
            }
        }
        let points = map.data().chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]);
        Ok((points.collect(), width as usize, height as usize))
    }
}
pub struct Jpeg {
    pub data: Vec<u8>,
    pub width: usize,
    pub height: usize,
}
pub fn jpeg(points: &[u8], width: usize, height: usize, dpi: f32) -> Result<Jpeg, String> {
    use jpeg_encoder::{ColorType, Encoder, PixelDensity, SamplingFactor};
    let side = |v: usize| u16::try_from(v).map_err(|_| "too many points: take fewer dpi");
    let mut data = Vec::new();
    let mut encoder = Encoder::new(&mut data, 90);
    encoder.set_density(PixelDensity::dpi(dpi.round() as u16));
    encoder.set_sampling_factor(SamplingFactor::F_2_2);
    encoder
        .encode(points, side(width)?, side(height)?, ColorType::Rgb)
        .map_err(|e| e.to_string())?;
    Ok(Jpeg {
        data,
        width,
        height,
    })
}
pub fn png(points: &[u8], width: usize, height: usize, dpi: f32) -> Result<Vec<u8>, String> {
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let metre = (dpi / 0.0254).round() as u32;
    encoder.set_pixel_dims(Some(png::PixelDimensions {
        xppu: metre,
        yppu: metre,
        unit: png::Unit::Meter,
    }));
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer
        .write_image_data(points)
        .and_then(|()| writer.finish())
        .map_err(|e| e.to_string())?;
    Ok(file)
}
