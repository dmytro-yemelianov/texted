//! Takes sheets out: PDF, SVG and pictures.
use crate::{
    files,
    press::{Jpeg, Laid, Layout, Press, RULE, RULING},
};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, TextStr};
use rukopys_kernel::{arguments, Command, Effect, Module, Outcome, State};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{fmt::Write, path::PathBuf, sync::Arc};
use suviy_live::Shape;

pub struct Export {
    pub press: Arc<Press>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wish {
    path: PathBuf,
    page: Option<usize>,
    /// Its default depends on the kind of file.
    real: Option<bool>,
    #[serde(default = "print")]
    dpi: f32,
    #[serde(default)]
    replace: bool,
}
fn print() -> f32 {
    300.
}
impl Module for Export {
    fn name(&self) -> &'static str {
        "export"
    }
    fn commands(&self) -> Vec<Command> {
        let path = |end: &str| json!({"type": "string", "description": format!("A full path that ends in {end}")});
        let replace = json!({"type": "boolean", "default": false, "description": "Write over a file that is there"});
        let dpi = json!({"type": "number", "minimum": 200, "maximum": 600, "default": 300});
        vec![
            Command {
                name: "export_pdf",
                about: "All sheets, or one, as a PDF in true size. Plain ink is sharp vector lines; real = true puts pictures of real ink and paper there, some seconds for each sheet.",
                input: json!({"type": "object", "additionalProperties": false, "required": ["path"], "properties": {
                    "path": path(".pdf"), "replace": replace, "dpi": dpi,
                    "page": {"type": "integer", "minimum": 1, "description": "Only this sheet"},
                    "real": {"type": "boolean", "default": false}}}),
                effect: Effect::Outside,
            },
            Command {
                name: "export_svg",
                about: "One sheet as vector lines in an SVG file.",
                input: json!({"type": "object", "additionalProperties": false, "required": ["path"], "properties": {
                    "path": path(".svg"), "replace": replace,
                    "page": {"type": "integer", "minimum": 1, "default": 1}}}),
                effect: Effect::Outside,
            },
            Command {
                name: "export_picture",
                about: "One sheet as a JPEG, on real paper unless real = false.",
                input: json!({"type": "object", "additionalProperties": false, "required": ["path"], "properties": {
                    "path": path(".jpg"), "replace": replace, "dpi": dpi,
                    "page": {"type": "integer", "minimum": 1, "default": 1},
                    "real": {"type": "boolean", "default": true}}}),
                effect: Effect::Outside,
            },
        ]
    }
    fn call(&mut self, command: &str, args: Value, state: &mut State) -> Result<Outcome, String> {
        let wish: Wish = arguments(args)?;
        if !(200. ..=600.).contains(&wish.dpi) {
            return Err("dpi goes from 200 to 600".into());
        }
        let (press, state) = (self.press.clone(), state.clone());
        let kind = match command {
            "export_pdf" => "pdf",
            "export_svg" => "svg",
            _ => "jpg",
        };
        let endings: &[&str] = if kind == "jpg" {
            &["jpg", "jpeg"]
        } else {
            &[kind]
        };
        files::ends(&wish.path, endings)?;
        // Said now, not after a minute of drawing.
        if !wish.replace && wish.path.symlink_metadata().is_ok() {
            files::write(&wish.path, &[], false)?;
        }
        Ok(Outcome::Later(Box::new(move || {
            let layout = press.lay(&state)?;
            let first = layout.sheet(wish.page.unwrap_or(1))?;
            let (data, count) = match kind {
                "pdf" => {
                    let sheets: Vec<&Laid> = match wish.page {
                        Some(_) => vec![first],
                        None => layout.sheets.iter().map(|s| &**s).collect(),
                    };
                    let real = wish.real.unwrap_or(false).then_some(wish.dpi);
                    (pdf(&layout, &sheets, real)?, sheets.len())
                }
                "svg" => (svg(&layout, first).into_bytes(), 1),
                _ if wish.real == Some(false) => {
                    let (points, width, height) = layout.points(first, wish.dpi)?;
                    (
                        crate::press::jpeg(&points, width, height, wish.dpi)?.data,
                        1,
                    )
                }
                _ => (layout.real(first, wish.dpi)?.data, 1),
            };
            files::write(&wish.path, &data, wish.replace)?;
            Ok(json!({"path": wish.path, "pages": count, "bytes": data.len()}).into())
        })))
    }
}
fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}
fn svg(layout: &Layout, sheet: &Laid) -> String {
    let [width, height] = layout.size;
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}mm\" height=\"{height}mm\" viewBox=\"0 0 {width} {height}\">"
    );
    if !layout.ruling.is_empty() {
        let _ = write!(
            out,
            "<path fill=\"none\" stroke=\"{}\" stroke-width=\"{RULE}\" d=\"",
            hex(RULING)
        );
        for [x, y, to_x, to_y] in &layout.ruling {
            let _ = write!(out, "M{x:.2} {y:.2}L{to_x:.2} {to_y:.2}");
        }
        out.push_str("\"/>");
    }
    for (shapes, cover) in [
        (layout.trace(sheet), 0.13),
        (layout.ink(sheet, f64::INFINITY), layout.cover()),
    ] {
        if shapes.is_empty() {
            continue;
        }
        let _ = write!(
            out,
            "<path fill=\"{}\" fill-opacity=\"{cover}\" d=\"",
            hex(layout.color())
        );
        for shape in shapes {
            match shape {
                Shape::Ribbon(points) => {
                    for (i, [x, y]) in points.iter().enumerate() {
                        let _ = write!(out, "{}{x:.3} {y:.3}", if i == 0 { 'M' } else { 'L' });
                    }
                    out.push('z');
                }
                Shape::Dot([x, y], r) => {
                    let (left, wide) = (x - r, 2. * r);
                    let _ = write!(
                        out,
                        "M{left:.3} {y:.3}a{r:.3} {r:.3} 0 1 0 {wide:.3} 0a{r:.3} {r:.3} 0 1 0 -{wide:.3} 0z"
                    );
                }
            }
        }
        out.push_str("\"/>");
    }
    out.push_str("</svg>\n");
    out
}
fn fill(content: &mut Content, shapes: &[Shape]) {
    if shapes.is_empty() {
        return;
    }
    for shape in shapes {
        match shape {
            Shape::Ribbon(points) => {
                content.move_to(points[0][0], points[0][1]);
                for p in &points[1..] {
                    content.line_to(p[0], p[1]);
                }
                content.close_path();
            }
            Shape::Dot([x, y], r) => {
                // The same way round as the ribbons, or they would cut holes in each other.
                let (x, y, r, k) = (*x, *y, *r, 0.5523 * r);
                content.move_to(x - r, y);
                content.cubic_to(x - r, y + k, x - k, y + r, x, y + r);
                content.cubic_to(x + k, y + r, x + r, y + k, x + r, y);
                content.cubic_to(x + r, y - k, x + k, y - r, x, y - r);
                content.cubic_to(x - k, y - r, x - r, y - k, x - r, y);
                content.close_path();
            }
        }
    }
    content.fill_nonzero();
}
/// With `real`, pictures of real paper at so many dpi.
fn pdf(layout: &Layout, sheets: &[&Laid], real: Option<f32>) -> Result<Vec<u8>, String> {
    const POINT: f32 = 72. / 25.4;
    let mut pdf = Pdf::new();
    let (catalog, tree, info) = (Ref::new(1), Ref::new(2), Ref::new(3));
    let of = |i: usize, part: i32| Ref::new(4 + 4 * i as i32 + part);
    pdf.catalog(catalog).pages(tree);
    let kids = (0..sheets.len()).map(|i| of(i, 0));
    pdf.pages(tree).kids(kids).count(sheets.len() as i32);
    pdf.document_info(info).creator(TextStr("Rukopys"));
    let [width, height] = layout.size.map(|v| v * POINT);
    let tint = |c: [u8; 3]| c.map(|v| f32::from(v) / 255.);
    for (i, sheet) in sheets.iter().enumerate() {
        let mut page = pdf.page(of(i, 0));
        page.parent(tree)
            .media_box(Rect::new(0., 0., width, height))
            .contents(of(i, 1));
        let mut resources = page.resources();
        if real.is_some() {
            resources.x_objects().pair(Name(b"P"), of(i, 2));
        } else {
            let mut states = resources.ext_g_states();
            states.pair(Name(b"I"), of(i, 2));
            states.pair(Name(b"T"), of(i, 3));
            states.finish();
        }
        resources.finish();
        page.finish();
        let mut content = Content::new();
        if let Some(dpi) = real {
            let Jpeg {
                data,
                width: across,
                height: down,
            } = layout.real(sheet, dpi)?;
            let mut picture = pdf.image_xobject(of(i, 2), &data);
            picture.filter(Filter::DctDecode);
            picture.width(across as i32).height(down as i32);
            picture.color_space().device_rgb();
            picture.bits_per_component(8);
            picture.finish();
            content.transform([width, 0., 0., height, 0., 0.]);
            content.x_object(Name(b"P"));
        } else {
            for (part, cover) in [(2, layout.cover()), (3, 0.13)] {
                pdf.ext_graphics(of(i, part)).non_stroking_alpha(cover);
            }
            // Millimetres from the top, as everywhere else.
            content.transform([POINT, 0., 0., -POINT, 0., height]);
            if !layout.ruling.is_empty() {
                let [r, g, b] = tint(RULING);
                content.set_stroke_rgb(r, g, b).set_line_width(RULE);
                for &[x, y, to_x, to_y] in &layout.ruling {
                    content.move_to(x, y).line_to(to_x, to_y);
                }
                content.stroke();
            }
            let [r, g, b] = tint(layout.color());
            content.set_fill_rgb(r, g, b);
            content.set_parameters(Name(b"T"));
            fill(&mut content, &layout.trace(sheet));
            content.set_parameters(Name(b"I"));
            fill(&mut content, &layout.ink(sheet, f64::INFINITY));
        }
        let mut packed =
            flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        std::io::Write::write_all(&mut packed, &content.finish()).map_err(|e| e.to_string())?;
        let packed = packed.finish().map_err(|e| e.to_string())?;
        pdf.stream(of(i, 1), &packed).filter(Filter::FlateDecode);
    }
    Ok(pdf.finish())
}
