//! Small pictures of what there is to choose from: each shows what its choice would do.
use crate::{
    design::{self, Align, Design, Kind, Part, Shape, Style},
    draw::{self, face, pieces, Piece},
    font,
    look::{png, press, Points},
    print::{self, Print},
    solid::{self, Side},
    templates, wheels,
};
use rukopys_kernel::Picture;
use serde::{Deserialize, Serialize};
use tiny_skia::Transform;

/// Points of a tile, for 92 by 64 on a fine screen.
const SIZE: [usize; 2] = [184, 128];
const DPI: f32 = 290.;

/// What the tiles are of.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Of {
    Template,
    Kind,
    /// The parts of the stamp that is open, each among the others.
    Part,
    Shape,
    Font,
    Format,
    Align,
    Sign,
    Style,
    Preset,
    Rubber,
    Ink,
    Stock,
    Under,
}
impl Of {
    pub const ALL: [&'static str; 14] = [
        "template", "kind", "part", "shape", "font", "format", "align", "sign", "style", "preset",
        "rubber", "ink", "stock", "under",
    ];
}
/// A tile drawn in one colour, with what is pale beside it.
fn drawn(design: &Design, [x, y, w, h]: [f32; 4], ink: [u8; 3], bold: Option<&str>) -> Points {
    let [width, height] = SIZE.map(|v| v as f32);
    let scale = (width / w).min(height / h);
    let at = Transform::from_translate(-x, -y)
        .post_scale(scale, scale)
        .post_translate(width / 2., height / 2.);
    let all = pieces(design);
    let (one, rest): (Vec<Piece>, Vec<Piece>) = all
        .into_iter()
        .partition(|p| bold.is_none_or(|b| p.id == b));
    let layer = |mut pieces: Vec<Piece>| {
        if bold.is_some() {
            // Alone, what is cut out would not be seen.
            pieces.iter_mut().for_each(|p| p.cut = false);
        }
        face(&pieces, SIZE[0] as u32, SIZE[1] as u32, at).unwrap_or_default()
    };
    let (one, rest) = (layer(one), layer(rest));
    let tint = |(own, pale): (&f32, &f32)| {
        ink.map(|c| {
            let paper = 255. - 34. * pale;
            (paper + own * (f32::from(c) - paper)).round() as u8
        })
    };
    Points {
        data: one.iter().zip(&rest).flat_map(tint).collect(),
        width: SIZE[0],
        height: SIZE[1],
        clear: false,
    }
}
fn whole(design: &Design, ink: [u8; 3]) -> Points {
    drawn(
        design,
        [0., 0., design.width * 1.14, design.height * 1.14],
        ink,
        None,
    )
}
/// The middle of a larger picture.
fn middle(points: &Points) -> Points {
    let [width, height] = SIZE;
    let (left, top) = (
        points.width.saturating_sub(width) / 2,
        points.height.saturating_sub(height) / 2,
    );
    let (width, height) = (width.min(points.width), height.min(points.height));
    let row = |y: usize| &points.data[((top + y) * points.width + left) * 3..][..width * 3];
    Points {
        data: (0..height).flat_map(row).copied().collect(),
        width,
        height,
        clear: false,
    }
}
/// Broad letters and a thin line, which show best what a face does.
fn sample() -> Design {
    let parts = vec![
        Part {
            id: "word".into(),
            label: "Аб".into(),
            size: 5.6,
            y: -0.9,
            ..Part::default()
        },
        Part {
            id: "line".into(),
            kind: Kind::Line,
            length: 12.,
            width: 0.3,
            y: 3.6,
            ..Part::default()
        },
    ];
    Design {
        shape: Shape::Rect,
        width: 13.,
        height: 9.,
        parts,
        ..Design::default()
    }
}
fn printed(print: &Print) -> Result<Points, String> {
    let sheet = press(&sample(), print, DPI)?;
    let [width, height] = sheet.size();
    Ok(middle(&Points {
        data: sheet.picture(),
        width,
        height,
        clear: false,
    }))
}
fn alone(part: Part) -> Design {
    Design {
        shape: Shape::Rect,
        width: 16.,
        height: 11.,
        parts: vec![part],
        ..Design::default()
    }
}
/// One part of each kind, as it looks on a stamp.
fn kind(id: &str) -> Option<Design> {
    let kind = serde_json::from_value(id.into()).ok()?;
    let part = Part {
        kind,
        ..Part::default()
    };
    Some(match kind {
        Kind::Ring | Kind::Plate => Design {
            width: 10.,
            height: 10.,
            parts: vec![Part { width: 0.9, ..part }],
            ..Design::default()
        },
        Kind::Arc => Design {
            width: 13.,
            height: 13.,
            parts: vec![Part {
                label: "ПО КОЛУ".into(),
                size: 2.3,
                spread: 190.,
                ..part
            }],
            ..Design::default()
        },
        Kind::Text => alone(Part {
            label: "АБВ".into(),
            size: 3.8,
            ..part
        }),
        Kind::Date | Kind::Number => alone(Part {
            date: "2027-01-02".into(),
            format: "short".into(),
            label: if kind == Kind::Number { "№" } else { "" }.into(),
            font: "mono".into(),
            next: 128,
            digits: 5,
            size: 3.1,
            room: 14.,
            ..part
        }),
        Kind::Line => alone(Part {
            length: 13.,
            rows: 2,
            leading: 3.,
            ..part
        }),
        Kind::Sign => alone(Part { size: 7., ..part }),
        // It is whatever the person brings.
        Kind::Picture => return None,
    })
}
/// A corner of the sheet on what lies under it. In the print itself this hardly shows.
fn surface(id: &str) -> Points {
    let [width, height] = SIZE;
    let mut data = Vec::with_capacity(width * height * 3);
    for i in 0..width * height {
        let (x, y) = ((i % width) as f32, (i / width) as f32);
        // How far the place is outside the sheet, which covers the left top.
        let out = (x - 0.62 * width as f32).max(y - 0.6 * height as f32);
        let shade = 1. - 0.35 * (1. - out / 9.).clamp(0., 1.);
        let colour = match id {
            _ if out < 0. => [252., 252., 250.],
            // Edges of more sheets, a few or many.
            "sheets" | "pad" => {
                let [step, count] = if id == "pad" { [3.5, 9.] } else { [7., 3.] };
                let at = out / step;
                match at < count {
                    true if at.fract() < 1.3 / step => [168., 170., 176.],
                    true => [246. - 2. * at; 3],
                    false => [126., 134., 146.],
                }
            }
            "table" => {
                let vein = (0.34 * y + 3. * (0.035 * x + 0.05 * y).sin()).sin();
                let fine = (1.9 * y + 2. * (0.06 * x).sin()).sin();
                [168., 118., 72.].map(|c| (c + 15. * vein + 5. * fine) * shade)
            }
            "glass" => {
                let gleam = ((x + y) * 0.045).sin().max(0.).powi(6);
                [176., 208., 212.].map(|c: f32| (c + 46. * gleam) * (0.5 + 0.5 * shade))
            }
            _ => {
                let (over, along) = ((x * 0.9).sin(), (y * 0.9).sin());
                let thread = if ((x / 7.) as i32 + (y / 7.) as i32) % 2 == 0 {
                    over
                } else {
                    along
                };
                [92., 122., 104.].map(|c| (c + 16. * thread) * shade)
            }
        };
        data.extend(colour.map(|v| v.clamp(0., 255.) as u8));
    }
    Points {
        data,
        width,
        height,
        clear: false,
    }
}
/// The ids of the choices that have a picture, and the pictures in the same order.
pub fn all(of: Of, design: &Design, print: &Print) -> Result<(Vec<String>, Vec<Picture>), String> {
    let own = print.set()?.stamp.ink.colour;
    let usual = [44, 62, 148];
    let text = |id: &str| id.to_owned();
    let print_with = |change: &dyn Fn(&mut Print)| {
        let mut print = Print {
            turn: 0.,
            ..Print::default()
        };
        change(&mut print);
        print
    };
    let mut tiles: Vec<(String, Points)> = Vec::new();
    match of {
        Of::Template => {
            for (id, ..) in templates::ALL {
                tiles.push((text(id), whole(&templates::get(id)?, usual)));
            }
        }
        Of::Kind => {
            for id in design::kinds() {
                if let Some(design) = kind(id) {
                    tiles.push((text(id), whole(&design, usual)));
                }
            }
        }
        Of::Part => {
            for piece in pieces(design) {
                let b = piece.path.bounds();
                // Near enough to see it, with some of what is around.
                let side = |long: f32, most: f32| (long * 1.25).max(most * 0.3);
                let rect = [
                    (b.left() + b.right()) / 2.,
                    (b.top() + b.bottom()) / 2.,
                    side(b.width(), design.width),
                    side(b.height(), design.height),
                ];
                tiles.push((piece.id.clone(), drawn(design, rect, own, Some(&piece.id))));
            }
        }
        Of::Shape => {
            for (id, shape, width) in [
                ("round", Shape::Round, 11.),
                ("rect", Shape::Rect, 15.),
                ("triangle", Shape::Triangle, 12.5),
            ] {
                let design = Design {
                    shape,
                    width,
                    height: 11.,
                    parts: vec![Part {
                        kind: Kind::Ring,
                        width: 0.7,
                        ..Part::default()
                    }],
                    ..Design::default()
                };
                tiles.push((text(id), whole(&design, usual)));
            }
        }
        Of::Font => {
            for (id, _) in font::list() {
                let part = Part {
                    label: "Абв".into(),
                    font: text(id),
                    size: 4.6,
                    ..Part::default()
                };
                tiles.push((text(id), whole(&alone(part), usual)));
            }
        }
        Of::Format => {
            for (id, _) in wheels::FORMATS {
                let part = Part {
                    kind: Kind::Date,
                    date: "2027-01-02".into(),
                    format: text(id),
                    font: "mono".into(),
                    size: 2.2,
                    room: 14.5,
                    ..Part::default()
                };
                tiles.push((text(id), whole(&alone(part), usual)));
            }
        }
        Of::Align => {
            for (id, align, x) in [
                ("start", Align::Start, -6.),
                ("center", Align::Center, 0.),
                ("end", Align::End, 6.),
            ] {
                let part = Part {
                    label: "НАПИС\nУ ДВА\nРЯДКИ І ТРИ".into(),
                    size: 1.5,
                    leading: 2.8,
                    align,
                    x,
                    ..Part::default()
                };
                tiles.push((text(id), whole(&alone(part), usual)));
            }
        }
        Of::Sign => {
            for (id, _) in draw::SIGNS {
                let part = Part {
                    kind: Kind::Sign,
                    sign: text(id),
                    size: 7.5,
                    ..Part::default()
                };
                tiles.push((text(id), whole(&alone(part), usual)));
            }
        }
        Of::Style => {
            for (id, style) in [
                ("solid", Style::Solid),
                ("double", Style::Double),
                ("dashed", Style::Dashed),
                ("dotted", Style::Dotted),
                ("toothed", Style::Toothed),
                ("wave", Style::Wave),
            ] {
                let part = Part {
                    kind: Kind::Line,
                    style,
                    width: 0.9,
                    length: 14.,
                    ..Part::default()
                };
                tiles.push((text(id), whole(&alone(part), usual)));
            }
        }
        Of::Preset => {
            for (id, ..) in print::presets() {
                tiles.push((text(id), printed(&print::preset(id, &Print::default())?)?));
            }
        }
        Of::Rubber => {
            for (id, _) in suviy_ink::Rubber::ALL {
                let with = print_with(&|p| p.rubber = text(id));
                let body = solid::body(&sample(), &with, 20., false)?;
                let side = Side {
                    tilt: 32.,
                    turn: -14.,
                };
                tiles.push((text(id), middle(&body.seen(side, 215.).0)));
            }
        }
        Of::Ink => {
            for (id, _) in suviy_ink::Ink::PADS {
                tiles.push((text(id), printed(&print_with(&|p| p.ink = text(id)))?));
            }
        }
        Of::Stock => {
            for id in [
                "office",
                "notebook",
                "glossy",
                "drawing",
                "newsprint",
                "kraft",
            ] {
                tiles.push((text(id), printed(&print_with(&|p| p.stock = text(id)))?));
            }
        }
        Of::Under => {
            for id in ["sheets", "pad", "table", "glass", "cloth"] {
                tiles.push((text(id), surface(id)));
            }
        }
    }
    let (mut ids, mut pictures) = (Vec::new(), Vec::new());
    for (id, points) in tiles {
        ids.push(id);
        pictures.push(Picture {
            mime: "image/png",
            data: png(&points, DPI / 25.4)?,
        });
    }
    Ok((ids, pictures))
}
