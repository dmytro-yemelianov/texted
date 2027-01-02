//! Shows sheets, and says where everything on them is.
use crate::{
    font,
    form::{self, Form},
    layout::{lay, Sheet, Way},
};
use rukopys_kernel::{arguments, Command, Effect, Module, Outcome, Picture, Reply, State};
use serde::Deserialize;
use serde_json::{json, Value};

/// How wide printed lines are.
pub const RULE: f32 = 0.18;
/// The colours of printed words and lines.
pub const INK: [f32; 3] = [0.1, 0.1, 0.12];
pub const LINES: [f32; 3] = [0.45, 0.47, 0.52];

pub struct Pages;
#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Look {
    page: usize,
    zones: bool,
}
impl Default for Look {
    fn default() -> Self {
        Self {
            page: 1,
            zones: true,
        }
    }
}
impl Module for Pages {
    fn name(&self) -> &'static str {
        "pages"
    }
    fn commands(&self) -> Vec<Command> {
        vec![
            Command {
                name: "pages_info",
                about: "The sheets of the blank: their size, where each block stands, and every zone to write in with how to write there. Lengths are in millimetres from the left top corner: left, top, width, height.",
                input: json!({"type": "object", "properties": {}, "additionalProperties": false}),
                effect: Effect::Read,
            },
            Command {
                name: "pages_look",
                about: "A picture of one sheet. Zones are tinted unless zones = false: blue to write, yellow to sign, grey for a stamp.",
                input: json!({"type": "object", "additionalProperties": false, "properties": {
                    "page": {"type": "integer", "minimum": 1, "default": 1},
                    "zones": {"type": "boolean", "default": true}}}),
                effect: Effect::Read,
            },
        ]
    }
    fn call(&mut self, command: &str, args: Value, state: &mut State) -> Result<Outcome, String> {
        let form: Form = form::read(state)?;
        let layout = lay(&form)?;
        if command == "pages_info" {
            let pages = layout.sheets.iter().map(|s| {
                let blocks: Vec<_> = s
                    .blocks
                    .iter()
                    .map(|(id, rect)| json!({"id": id, "rect": rect}))
                    .collect();
                json!({"blocks": blocks, "zones": s.zones})
            });
            let pages = pages.collect::<Vec<_>>();
            return Ok(json!({"size": layout.size, "pages": pages}).into());
        }
        let Look { page, zones } = arguments(args)?;
        let count = layout.sheets.len();
        if !(1..=count).contains(&page) {
            return Err(format!(
                "there is no sheet {page}: they go from 1 to {count}"
            ));
        }
        Ok(Outcome::Later(Box::new(move || {
            let data = picture(&layout.sheets[page - 1], layout.size, zones)?;
            Ok(Reply {
                value: json!({"page": page, "pages": count}),
                pictures: vec![Picture {
                    mime: "image/png",
                    data,
                }],
            })
        })))
    }
}
fn picture(sheet: &Sheet, size: [f32; 2], zones: bool) -> Result<Vec<u8>, String> {
    use tiny_skia::{
        Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Stroke, StrokeDash, Transform,
    };
    // Large enough to read, small enough for an agent.
    let scale = 1400. / size[0].max(size[1]);
    let [width, height] = size.map(|v| (v * scale).round() as u32);
    let mut map = Pixmap::new(width, height).ok_or("the picture is too large")?;
    map.fill(Color::WHITE);
    let at = Transform::from_scale(scale, scale);
    let paint = |[r, g, b]: [f32; 3], a: f32| {
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba(r, g, b, a).unwrap_or(Color::BLACK));
        paint
    };
    for zone in sheet.zones.iter().filter(|_| zones) {
        let [x, y, w, h] = zone.rect;
        let tint = match zone.way {
            Way::Sign => [1., 0.8, 0.2],
            Way::Stamp => [0.6, 0.6, 0.6],
            _ => [0.3, 0.55, 1.],
        };
        if let Some(rect) = Rect::from_xywh(x, y, w, h) {
            map.fill_rect(rect, &paint(tint, 0.16), at, None);
        }
    }
    let mut stroke = |boxes: &[[f32; 4]], lines: &[[f32; 4]], dash: Option<StrokeDash>| {
        let mut path = PathBuilder::new();
        for &[x, y, w, h] in boxes {
            path.extend_from_rect(x, y, w, h);
        }
        for &[x, y, to_x, to_y] in lines {
            path.move_to(x, y);
            path.line_to(to_x, to_y);
        }
        if let Some(path) = path.finish() {
            let pen = Stroke {
                width: RULE,
                dash,
                ..Stroke::default()
            };
            map.stroke_path(&path, &paint(LINES, 1.), &pen, at, None);
        }
    };
    stroke(&sheet.boxes, &sheet.lines, None);
    stroke(&sheet.broken, &[], StrokeDash::new(vec![1.5, 1.2], 0.));
    let mut path = PathBuilder::new();
    for w in &sheet.words {
        font::draw(&mut path, &w.text, w.at, w.size, w.bold);
    }
    if let Some(path) = path.finish() {
        map.fill_path(&path, &paint(INK, 1.), FillRule::Winding, at, None);
    }
    let points = map.data().chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]);
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer
        .write_image_data(&points.collect::<Vec<_>>())
        .and_then(|()| writer.finish())
        .map_err(|e| e.to_string())?;
    Ok(file)
}
trait Framed {
    fn extend_from_rect(&mut self, x: f32, y: f32, w: f32, h: f32);
}
impl Framed for tiny_skia::PathBuilder {
    fn extend_from_rect(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.move_to(x, y);
        self.line_to(x + w, y);
        self.line_to(x + w, y + h);
        self.line_to(x, y + h);
        self.close();
    }
}
