//! Pictures of the drawing, of the print on paper and of the rubber itself.
use crate::{
    design::{self, Design},
    draw::{face, pieces, solid},
    print::{self, Print},
    solid::{self, Side},
    tiles::{self, Of},
};
use rukopys_kernel::{arguments, Command, Effect, Module, Outcome, Picture, Reply, State};
use serde::Deserialize;
use serde_json::{json, Value};
use suviy_ink::{Face, Sheet};
use tiny_skia::Transform;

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
    let body = solid(design, 0., across as u32, down as u32, at)?;
    let face = Face {
        stands: &body.stands,
        lift: Some(&body.lift),
        ground: Some(&body.ground),
    };
    set.stamp.press_body(&mut sheet, face)?;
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
    tilt: f32,
    turn: f32,
    pressed: bool,
}
impl Default for Look {
    fn default() -> Self {
        Self {
            dpi: 500.,
            side: 1100.,
            zoom: 1.,
            x: 0.,
            y: 0.,
            tilt: 38.,
            turn: -18.,
            pressed: false,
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
fn relief(design: &Design, print: &Print, pressed: bool) -> Result<Reply, String> {
    // A wall takes two or three points, and a window draws it all at once.
    let scale = (680. / (design.width.max(design.height) + 2. * solid::RIM)).min(20.);
    let body = solid::body(design, print, scale, pressed)?;
    let (low, high) = (body.relief.floor, 0.1);
    let mut heights = Vec::with_capacity(body.relief.high.len() * 2);
    for (v, there) in body.relief.high.iter().zip(&body.relief.there) {
        let share = ((v - low) / (high - low)).clamp(0., 1.);
        let grey = if *there {
            (share * 65534.) as u16 + 1
        } else {
            0
        };
        heights.extend(grey.to_be_bytes());
    }
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, body.width as u32, body.height as u32);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Sixteen);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer
        .write_image_data(&heights)
        .and_then(|()| writer.finish())
        .map_err(|e| e.to_string())?;
    let colours = Points {
        data: body.colour.concat(),
        width: body.width,
        height: body.height,
        clear: false,
    };
    let data = [file, png(&colours, scale)?];
    Ok(Reply {
        value: json!({"step": 1. / scale, "low": low, "high": high, "columns": body.width, "rows": body.height}),
        pictures: data
            .map(|data| Picture {
                mime: "image/png",
                data,
            })
            .into(),
    })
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
                input: nothing,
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
                about: "A picture of the stamp itself as a body of rubber: mirrored, its letters as high as they are cut. tilt is from straight above, 0, to along the ground; turn turns it. With pressed = true it is as the paper squeezes it, and colours show what each place carries: blue hardly touches, green is ordinary, red is most.",
                input: json!({"type": "object", "additionalProperties": false, "properties": {
                    "side": {"type": "number", "minimum": 200, "maximum": 3000, "default": 1100, "description": "How many points the longer side has"},
                    "tilt": {"type": "number", "minimum": 0, "maximum": 80, "default": 38},
                    "turn": {"type": "number", "minimum": -360, "maximum": 360, "default": -18},
                    "pressed": {"type": "boolean", "default": false}}}),
                effect: Effect::Read,
            },
            Command {
                name: "look_relief",
                about: "The same body as numbers, to be built in space: a picture with 16 bits of grey from low to high millimetres, 0 where there is nothing, and one with colours. step is how many millimetres a point takes.",
                input: json!({"type": "object", "additionalProperties": false, "properties": {
                    "pressed": {"type": "boolean", "default": false}}}),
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
        if !(0. ..=80.).contains(&look.tilt) || !(-360. ..=360.).contains(&look.turn) {
            return Err("tilt goes from 0 to 80 and turn from -360 to 360".into());
        }
        let command = command.to_owned();
        Ok(Outcome::Later(Box::new(move || {
            if command == "look_relief" {
                return relief(&design, &print, look.pressed);
            }
            let scale = look.side / (design.width.max(design.height) + 2. * AROUND);
            let (points, scale) = match command.as_str() {
                "look_design" => (drawn(&design, &print, scale)?, scale),
                "look_rubber" => {
                    let side = Side {
                        tilt: look.tilt,
                        turn: look.turn,
                    };
                    // As fine as it is seen.
                    let fine = scale.clamp(8., 32.);
                    solid::body(&design, &print, fine, look.pressed)?.seen(side, look.side)
                }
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
