//! Takes out prints as pictures, and the drawing for whoever cuts the rubber.
use crate::{
    design::{self, Design},
    draw,
    look::{jpeg, png, printed},
    print,
};
use rukopys_kernel::{arguments, files, Command, Effect, Module, Outcome, State};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{fmt::Write, path::PathBuf};
use tiny_skia::FillRule;

const MOST: usize = 50;

pub struct Export;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wish {
    path: PathBuf,
    #[serde(default)]
    replace: bool,
    /// Without the paper.
    #[serde(default)]
    clear: bool,
    #[serde(default = "fine")]
    dpi: f32,
    #[serde(default = "one")]
    count: usize,
    #[serde(default)]
    mirror: bool,
}
fn fine() -> f32 {
    600.
}
fn one() -> usize {
    1
}
impl Module for Export {
    fn name(&self) -> &'static str {
        "export"
    }
    fn commands(&self) -> Vec<Command> {
        let replace = json!({"type": "boolean", "default": false, "description": "Write over files that are there"});
        vec![
            Command {
                name: "export_picture",
                about: "The print as a picture in true size: on its paper, or with clear = true the ink alone on nothing. With count there are several files, name-01 and on, each pressed a little differently, and numbers go on from one to the next. The stamp itself stays at its number: call design_advance with the count when they are kept.",
                input: json!({"type": "object", "additionalProperties": false, "required": ["path"], "properties": {
                    "path": {"type": "string", "description": "A full path that ends in .png or .jpg; clear needs .png"},
                    "replace": replace,
                    "clear": {"type": "boolean", "default": false},
                    "dpi": {"type": "number", "minimum": 200, "maximum": 1200, "default": 600},
                    "count": {"type": "integer", "minimum": 1, "maximum": MOST, "default": 1}}}),
                effect: Effect::Outside,
            },
            Command {
                name: "export_svg",
                about: "The drawing as outlines in an SVG file in true size. With mirror = true as the rubber is to be cut: black stands up.",
                input: json!({"type": "object", "additionalProperties": false, "required": ["path"], "properties": {
                    "path": {"type": "string", "description": "A full path that ends in .svg"},
                    "replace": replace,
                    "mirror": {"type": "boolean", "default": false}}}),
                effect: Effect::Outside,
            },
        ]
    }
    fn call(&mut self, command: &str, args: Value, state: &mut State) -> Result<Outcome, String> {
        let wish: Wish = arguments(args)?;
        let (design, print) = (design::read(state)?, print::read(state)?);
        if design.parts.is_empty() {
            return Err("there is nothing on the stamp yet".into());
        }
        let vector = command == "export_svg";
        let endings: &[&str] = match (vector, wish.clear) {
            (true, _) => &["svg"],
            (_, true) => &["png"],
            _ => &["png", "jpg", "jpeg"],
        };
        files::ends(&wish.path, endings)?;
        if !(200. ..=1200.).contains(&wish.dpi) || !(1..=MOST).contains(&wish.count) {
            return Err(format!(
                "dpi goes from 200 to 1200 and count from 1 to {MOST}"
            ));
        }
        let paths: Vec<PathBuf> = match wish.count {
            1 => vec![wish.path.clone()],
            count => {
                let name = |part: Option<&std::ffi::OsStr>| {
                    part.unwrap_or_default().to_string_lossy().into_owned()
                };
                let (stem, end) = (name(wish.path.file_stem()), name(wish.path.extension()));
                (1..=count)
                    .map(|i| wish.path.with_file_name(format!("{stem}-{i:02}.{end}")))
                    .collect()
            }
        };
        // Said now, not after a minute of work.
        if !wish.replace {
            if let Some(there) = paths.iter().find(|p| p.symlink_metadata().is_ok()) {
                files::write(there, &[], false)?;
            }
        }
        Ok(Outcome::Later(Box::new(move || {
            if vector {
                let colour = (!wish.mirror).then_some(print.set()?.stamp.ink.colour);
                files::write(&wish.path, svg(&design, colour).as_bytes(), wish.replace)?;
                return Ok(json!({"paths": [wish.path]}).into());
            }
            let png_wanted = wish
                .path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("png"));
            for (i, path) in paths.iter().enumerate() {
                let points = printed(&design.after(i), &print.after(i), wish.dpi, wish.clear)?;
                let data = match png_wanted {
                    true => png(&points, wish.dpi / 25.4)?,
                    false => jpeg(&points, wish.dpi)?,
                };
                files::write(path, &data, wish.replace)?;
            }
            Ok(json!({ "paths": paths }).into())
        })))
    }
}
/// Without a colour it is mirrored and black, for an engraver.
fn svg(design: &Design, colour: Option<[u8; 3]>) -> String {
    let [r, g, b] = colour.unwrap_or([0; 3]);
    let (w, h) = (design.width, design.height);
    let (left, top) = (-w / 2., -h / 2.);
    let mut out = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"{left} {top} {w} {h}\">");
    let pieces = draw::pieces(design);
    let turned = if colour.is_none() {
        " transform=\"scale(-1 1)\""
    } else {
        ""
    };
    let cuts = pieces.iter().any(|p| p.cut);
    let ink = format!("#{r:02x}{g:02x}{b:02x}");
    if cuts {
        // What is cut must be a hole, whatever lies under the picture.
        let _ = write!(out, "<mask id=\"face\" maskUnits=\"userSpaceOnUse\" x=\"{left}\" y=\"{top}\" width=\"{w}\" height=\"{h}\">");
    }
    let _ = write!(
        out,
        "<g{turned} fill=\"{}\">",
        if cuts { "#fff" } else { &ink }
    );
    for piece in &pieces {
        let rule = match piece.rule {
            FillRule::EvenOdd => " fill-rule=\"evenodd\"",
            FillRule::Winding => "",
        };
        let fill = if piece.cut { " fill=\"#000\"" } else { "" };
        let _ = write!(out, "<path{fill}{rule} d=\"{}\"/>", draw::svg(&piece.path));
    }
    out.push_str("</g>");
    if cuts {
        let _ = write!(out, "</mask><rect x=\"{left}\" y=\"{top}\" width=\"{w}\" height=\"{h}\" fill=\"{ink}\" mask=\"url(#face)\"/>");
    }
    out.push_str("</svg>\n");
    out
}
