//! Pictures of the drawing, of the print on paper and of the rubber itself.
use crate::{
    design::{self, Design},
    draw::{edge, face, pieces},
    print::{self, Print},
    tiles::{self, Of},
};
use rukopys_kernel::{arguments, Command, Effect, Module, Outcome, Picture, Reply, State};
use serde::Deserialize;
use serde_json::{json, Value};
use suviy_ink::Sheet;
use tiny_skia::{FillRule, Mask, Transform};

/// Paper around the print, in millimetres.
const AROUND: f32 = 5.;

/// Points by rows.
pub struct Points {
    pub data: Vec<u8>,
    pub width: usize,
    pub height: usize,
    /// Whether how much each covers comes after its red, green and blue.
    pub clear: bool,
}
/// Presses the stamp on a clean sheet that is a little larger.
pub fn press(design: &Design, print: &Print, dpi: f32) -> Result<Sheet, String> {
    let set = print.set()?;
    let (sin, cos) = print.turn.to_radians().sin_cos();
    let (w, h) = (design.width, design.height);
    let more = 2. * (AROUND + print.slip + print.bounce);
    let [width, height] = [
        w * cos.abs() + h * sin.abs() + more,
        w * sin.abs() + h * cos.abs() + more,
    ];
    let mut sheet = Sheet::new(width, height, dpi, set.stock, print.seed.into())?;
    sheet.lay_on(set.backing)?;
    let scale = dpi / 25.4;
    let [across, down] = sheet.size();
    let at = Transform::from_rotate(print.turn)
        .post_scale(scale, scale)
        .post_translate(across as f32 / 2., down as f32 / 2.);
    let face = face(&pieces(design), across as u32, down as u32, at)?;
    set.stamp.press(&mut sheet, &face)?;
    Ok(sheet)
}
/// The print on its paper, or the ink alone.
pub fn printed(design: &Design, print: &Print, dpi: f32, clear: bool) -> Result<Points, String> {
    let sheet = press(design, print, dpi)?;
    let [width, height] = sheet.size();
    let data = if clear { sheet.ink() } else { sheet.picture() };
    Ok(Points {
        data,
        width,
        height,
        clear,
    })
}
/// The drawing in the colour of the ink, `scale` points to a millimetre.
pub fn drawn(design: &Design, print: &Print, scale: f32) -> Result<Points, String> {
    let colour = print.set()?.stamp.ink.colour;
    let [width, height] =
        [design.width, design.height].map(|v| ((v + 2. * AROUND) * scale).ceil() as u32);
    let at =
        Transform::from_scale(scale, scale).post_translate(width as f32 / 2., height as f32 / 2.);
    let face = face(&pieces(design), width, height, at)?;
    let tint = |v: f32| colour.map(|c| (255. - v * (255. - f32::from(c))).round() as u8);
    Ok(Points {
        data: face.iter().flat_map(|v| tint(*v)).collect(),
        width: width as usize,
        height: height as usize,
        clear: false,
    })
}
/// The face of the stamp as it looks at you: mirrored, in the light of a lamp at the top left.
pub fn rubber(design: &Design, print: &Print, scale: f32) -> Result<Points, String> {
    let stamp = print.set()?.stamp;
    let [wide, high] =
        [design.width, design.height].map(|v| ((v + 2. * AROUND) * scale).ceil() as u32);
    let at =
        Transform::from_scale(-scale, scale).post_translate(wide as f32 / 2., high as f32 / 2.);
    let (width, height) = (wide as usize, high as usize);
    let stands = face(&pieces(design), wide, high, at)?;
    // The sheet of rubber under the letters is a little larger than the stamp.
    let mut base = Mask::new(wide, high).ok_or("the picture is too large")?;
    let larger = Design {
        width: design.width + 2.4,
        height: design.height + 2.4,
        corner: design.corner + 1.2,
        ..Design::default()
    };
    let larger = Design {
        shape: design.shape,
        ..larger
    };
    if let Some(path) = edge(&larger, 0.) {
        base.fill_path(&path, FillRule::Winding, true, at);
    }
    let base: Vec<f32> = base.data().iter().map(|v| f32::from(*v) / 255.).collect();
    let round = ((stamp.rubber.round + 0.05 * stamp.wear + 0.03) * scale).max(0.7);
    let letters = smooth(&stands, width, round);
    let plate = smooth(&base, width, 0.12 * scale);
    let near = smooth(&stands, width, 0.45 * scale);
    let read = |all: &[f32], x: isize, y: isize| {
        let x = x.clamp(0, width as isize - 1) as usize;
        let y = y.clamp(0, height as isize - 1) as usize;
        all[y * width + x]
    };
    // A cheap chance for each place, the same each time.
    let chance = |x: usize, y: usize| {
        let mixed = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77);
        let mixed = (mixed ^ (mixed >> 15)).wrapping_mul(0x2c1b_3c6d);
        ((mixed >> 12) & 1023) as f32 / 1023. - 0.5
    };
    let body = stamp.rubber.colour.map(f32::from);
    let ink = stamp.ink.colour.map(f32::from);
    let wet = (0.45 + 0.45 * stamp.film).min(0.95);
    let shade = (0.55 * scale) as isize;
    let mut data = Vec::with_capacity(width * height * 3);
    for y in 0..height {
        for x in 0..width {
            let i = y * width + x;
            let (px, py) = (x as isize, y as isize);
            let step = 1;
            let slope = |all: &[f32]| {
                read(all, px + step, py) - read(all, px - step, py) + read(all, px, py + step)
                    - read(all, px, py - step)
            };
            // What stands up throws a shadow to the right and down.
            let under = (0..=4).map(|k| read(&letters, px - shade * k / 4, py - shade * k / 4));
            let shadow = (under.sum::<f32>() / 5. - letters[i]).max(0.);
            let lamp = -(slope(&letters) * 0.8 + slope(&plate) * 0.7) * scale / 24.;
            // A laser leaves its lines on the ground.
            let lines = if stamp.rubber.grain > 0.4 && letters[i] < 0.5 {
                0.018 * ((y as f32) / scale * 31.).sin()
            } else {
                0.
            };
            let light = 0.9 + 0.1 * letters[i] - 0.5 * shadow - 0.1 * near[i] * (1. - letters[i])
                + lamp
                + lines
                + 0.06 * stamp.rubber.grain * chance(x, y);
            let mut colour = [0f32; 3];
            let table = 232. - 70. * (read(&plate, px - shade, py - shade) - base[i]).max(0.);
            let covered = letters[i] * wet * (0.94 + 0.12 * chance(x / 2, y / 2));
            for k in 0..3 {
                let own = body[k] * (1. - covered) + ink[k] * covered;
                let shine = 38. * (lamp * 3. - 0.25).clamp(0., 1.) * letters[i];
                let rubber = own * light.clamp(0.25, 1.35) + shine;
                colour[k] = rubber * base[i] + table * (1. - base[i]);
            }
            data.extend(colour.map(|v| v.clamp(0., 255.) as u8));
        }
    }
    Ok(Points {
        data,
        width,
        height,
        clear: false,
    })
}
/// Spreads each number over its neighbours, near to a normal spread.
fn smooth(all: &[f32], width: usize, sigma: f32) -> Vec<f32> {
    // Three passes of a plain mean.
    let half = ((sigma * sigma * 4. + 1.).sqrt() / 2.).round().max(1.) as usize;
    let height = all.len() / width;
    let mean = |from: &[f32], count: usize, each: usize, next: usize, out: &mut [f32]| {
        for line in 0..from.len() / count {
            let start = line * next;
            let read = |i: isize| from[start + i.clamp(0, count as isize - 1) as usize * each];
            let reach = half as isize;
            let mut sum: f32 = (-reach..=reach).map(read).sum();
            for i in 0..count as isize {
                out[start + i as usize * each] = sum / (2 * half + 1) as f32;
                sum += read(i + reach + 1) - read(i - reach);
            }
        }
    };
    let (mut a, mut b) = (all.to_vec(), vec![0.; all.len()]);
    for _ in 0..3 {
        mean(&a, width, 1, width, &mut b);
        mean(&b, height, width, 1, &mut a);
    }
    a
}
pub fn png(points: &Points, scale: f32) -> Result<Vec<u8>, String> {
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, points.width as u32, points.height as u32);
    encoder.set_color(match points.clear {
        true => png::ColorType::Rgba,
        false => png::ColorType::Rgb,
    });
    encoder.set_depth(png::BitDepth::Eight);
    let metre = (scale * 1000.).round() as u32;
    encoder.set_pixel_dims(Some(png::PixelDimensions {
        xppu: metre,
        yppu: metre,
        unit: png::Unit::Meter,
    }));
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer
        .write_image_data(&points.data)
        .and_then(|()| writer.finish())
        .map_err(|e| e.to_string())?;
    Ok(file)
}
pub fn jpeg(points: &Points, dpi: f32) -> Result<Vec<u8>, String> {
    use jpeg_encoder::{ColorType, Encoder, PixelDensity};
    let side = |v: usize| u16::try_from(v).map_err(|_| "too many points: take fewer dpi");
    let mut data = Vec::new();
    let mut encoder = Encoder::new(&mut data, 93);
    encoder.set_density(PixelDensity::dpi(dpi.round() as u16));
    encoder
        .encode(
            &points.data,
            side(points.width)?,
            side(points.height)?,
            ColorType::Rgb,
        )
        .map_err(|e| e.to_string())?;
    Ok(data)
}
#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Look {
    dpi: f32,
    /// How many points the longer side has.
    side: f32,
    /// How many times closer, and around what place.
    zoom: f32,
    x: f32,
    y: f32,
}
impl Default for Look {
    fn default() -> Self {
        Self {
            dpi: 500.,
            side: 1100.,
            zoom: 1.,
            x: 0.,
            y: 0.,
        }
    }
}
/// The part of a picture around a place, `zoom` times smaller than the whole.
fn close(points: Points, zoom: f32, [x, y]: [f32; 2]) -> Points {
    if zoom <= 1. {
        return points;
    }
    let part = |long: usize, middle: f32| {
        let room = ((long as f32 / zoom) as usize).max(1);
        let from = (long as f32 / 2. + middle - room as f32 / 2.).clamp(0., (long - room) as f32);
        from as usize..from as usize + room
    };
    let (columns, rows) = (part(points.width, x), part(points.height, y));
    let row =
        |y: usize| &points.data[(y * points.width + columns.start) * 3..][..columns.len() * 3];
    Points {
        data: rows.clone().flat_map(row).copied().collect(),
        width: columns.len(),
        height: rows.len(),
        clear: false,
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Choices {
    of: Of,
}
pub struct Looks;
impl Module for Looks {
    fn name(&self) -> &'static str {
        "look"
    }
    fn commands(&self) -> Vec<Command> {
        let nothing = json!({"type": "object", "additionalProperties": false, "properties": {
            "side": {"type": "number", "minimum": 200, "maximum": 3000, "default": 1100, "description": "How many points the longer side has"}}});
        vec![
            Command {
                name: "look_design",
                about: "A picture of the drawing, sharp and even, as the designer sees it.",
                input: nothing.clone(),
                effect: Effect::Read,
            },
            Command {
                name: "look_print",
                about: "A picture of the print on its paper, with everything that rubber, ink, hand and fibres do to it. With zoom it is a part of the print, close up, around x and y.",
                input: json!({"type": "object", "additionalProperties": false, "properties": {
                    "dpi": {"type": "number", "minimum": 200, "maximum": 1200, "default": 500},
                    "zoom": {"type": "number", "minimum": 1, "maximum": 12, "default": 1},
                    "x": {"type": "number", "default": 0, "description": "Millimetres to the right of the middle"},
                    "y": {"type": "number", "default": 0, "description": "Millimetres below the middle"}}}),
                effect: Effect::Read,
            },
            Command {
                name: "look_rubber",
                about: "A picture of the face of the stamp itself: mirrored, standing up from its ground, with ink on it.",
                input: nothing,
                effect: Effect::Read,
            },
            Command {
                name: "look_choices",
                about: "Small pictures of all there is to choose from, in the order of the ids it gives: for a person to choose by eye, or to compare them. part shows each part of the stamp that is open.",
                input: json!({"type": "object", "additionalProperties": false, "required": ["of"], "properties": {
                    "of": {"type": "string", "enum": Of::ALL}}}),
                effect: Effect::Read,
            },
        ]
    }
    fn call(&mut self, command: &str, args: Value, state: &mut State) -> Result<Outcome, String> {
        let (design, print) = (design::read(state)?, print::read(state)?);
        if command == "look_choices" {
            let Choices { of } = arguments(args)?;
            return Ok(Outcome::Later(Box::new(move || {
                let (ids, pictures) = tiles::all(of, &design, &print)?;
                let value = json!({ "ids": ids });
                Ok(Reply { value, pictures })
            })));
        }
        let look: Look = arguments(args)?;
        if !(200. ..=1200.).contains(&look.dpi) || !(1. ..=12.).contains(&look.zoom) {
            return Err("dpi goes from 200 to 1200 and zoom from 1 to 12".into());
        }
        if !(200. ..=3000.).contains(&look.side) {
            return Err("side goes from 200 to 3000".into());
        }
        let command = command.to_owned();
        Ok(Outcome::Later(Box::new(move || {
            let scale = look.side / (design.width.max(design.height) + 2. * AROUND);
            let (points, scale) = match command.as_str() {
                "look_design" => (drawn(&design, &print, scale)?, scale),
                "look_rubber" => (rubber(&design, &print, scale)?, scale),
                _ => {
                    let scale = look.dpi / 25.4;
                    let whole = printed(&design, &print, look.dpi, false)?;
                    (
                        close(whole, look.zoom, [look.x * scale, look.y * scale]),
                        scale,
                    )
                }
            };
            let size = [points.width, points.height].map(|v| v as f32 / scale);
            Ok(Reply {
                value: json!({"size": size}),
                pictures: vec![Picture {
                    mime: "image/png",
                    data: png(&points, scale)?,
                }],
            })
        })))
    }
}
