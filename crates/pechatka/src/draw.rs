//! Turns a design into outlines, and outlines into the face of a stamp.
use crate::{
    design::{Align, Design, Kind, Part, Shape, Style},
    font, wheels,
};
use serde_json::{json, Value};
use std::f32::consts::{PI, TAU};
use tiny_skia::{
    FillRule, LineCap, LineJoin, Mask, Path, PathBuilder, PathSegment, Rect, Stroke, StrokeDash,
    Transform,
};

/// Ornaments: the id and the title.
pub const SIGNS: [(&str, &str); 9] = [
    ("star", "Зірка"),
    ("dot", "Крапка"),
    ("diamond", "Ромб"),
    ("cross", "Хрестик"),
    ("heart", "Серце"),
    ("leaf", "Листок"),
    ("flower", "Квітка"),
    ("sun", "Сонце"),
    ("arrow", "Стрілка"),
];
/// Curves are drawn as if they were so many times larger.
const FINE: f32 = 40.;

/// One part as an outline around the middle of the stamp.
pub struct Piece {
    pub id: String,
    pub path: Path,
    pub rule: FillRule,
    pub cut: bool,
}
/// What of a part is one body: all of it, or a single letter that was set by hand.
struct Mark {
    path: Path,
    /// How much higher than the rest its middle stands, in millimetres.
    lift: f32,
    /// How much higher yet for each millimetre to the right and down.
    lean: [f32; 2],
    /// It is not meant to print, but may touch under a heavy hand.
    low: bool,
    /// What lies lower is hidden: a wheel shows little of the digits beside the one in use.
    hidden: f32,
}
impl Mark {
    fn level(path: Path) -> Self {
        Self {
            path,
            lift: 0.,
            lean: [0.; 2],
            low: false,
            hidden: f32::MIN,
        }
    }
}
fn rule(p: &Part) -> FillRule {
    match p.kind {
        Kind::Picture => FillRule::EvenOdd,
        _ => FillRule::Winding,
    }
}
/// The drawing: each part that has anything to show, as it is meant to print.
pub fn pieces(design: &Design) -> Vec<Piece> {
    let parts = design.parts.iter();
    parts
        .filter_map(|p| {
            let marks = marks(design, p).into_iter();
            Some(Piece {
                id: p.id.clone(),
                path: join(marks.filter(|m| !m.low).map(|m| Some(m.path)))?,
                rule: rule(p),
                cut: p.cut,
            })
        })
        .collect()
}
/// The edge of the stamp, `inset` millimetres inside it.
pub fn edge(design: &Design, inset: f32) -> Option<Path> {
    let (w, h) = (design.width / 2. - inset, design.height / 2. - inset);
    if w < 0.2 || h < 0.2 {
        return None;
    }
    let mut path = PathBuilder::new();
    match design.shape {
        Shape::Round => path.push_oval(Rect::from_ltrb(-w, -h, w, h)?),
        Shape::Rect => {
            let r = (design.corner - inset).clamp(0., w.min(h));
            let k = 0.4477 * r;
            path.move_to(-w + r, -h);
            path.line_to(w - r, -h);
            path.cubic_to(w - k, -h, w, -h + k, w, -h + r);
            path.line_to(w, h - r);
            path.cubic_to(w, h - k, w - k, h, w - r, h);
            path.line_to(-w + r, h);
            path.cubic_to(-w + k, h, -w, h - k, -w, h - r);
            path.line_to(-w, -h + r);
            path.cubic_to(-w, -h + k, -w + k, -h, -w + r, -h);
            path.close();
        }
        Shape::Triangle => {
            let (w, h) = (design.width / 2., design.height / 2.);
            let side = w.hypot(2. * h);
            // Around the middle of the circle inside, a smaller triangle keeps its distance.
            let inner = 2. * w * h / (w + side);
            let share = 1. - inset / inner;
            if share < 0.03 {
                return None;
            }
            let middle = h - inner;
            let corner = |x: f32, y: f32| (x * share, middle + (y - middle) * share);
            let (top, right, left) = (corner(0., -h), corner(w, h), corner(-w, h));
            path.move_to(top.0, top.1);
            path.line_to(right.0, right.1);
            path.line_to(left.0, left.1);
            path.close();
        }
    }
    path.finish()
}
fn pen(width: f32) -> Stroke {
    Stroke {
        width,
        line_cap: LineCap::Butt,
        line_join: LineJoin::Miter,
        ..Stroke::default()
    }
}
fn long(path: &Path) -> f32 {
    let (mut sum, mut from, mut start) = (0., [0f32; 2], [0f32; 2]);
    let line = |a: [f32; 2], b: [f32; 2]| (b[0] - a[0]).hypot(b[1] - a[1]);
    for segment in path.segments() {
        let (to, by): ([f32; 2], Vec<[f32; 2]>) = match segment {
            PathSegment::MoveTo(p) => {
                (from, start) = ([p.x, p.y], [p.x, p.y]);
                continue;
            }
            PathSegment::LineTo(p) => ([p.x, p.y], vec![]),
            PathSegment::QuadTo(a, p) => ([p.x, p.y], vec![[a.x, a.y]]),
            PathSegment::CubicTo(a, b, p) => ([p.x, p.y], vec![[a.x, a.y], [b.x, b.y]]),
            PathSegment::Close => (start, vec![]),
        };
        // Between the chord and the way around over the handles.
        let mut around = 0.;
        let mut last = from;
        for p in by.iter().chain([&to]) {
            around += line(last, *p);
            last = *p;
        }
        sum += 0.5 * (line(from, to) + around);
        from = to;
    }
    sum
}
/// A line of some style along a path. `closed` ones get a whole number of dashes.
fn along(path: &Path, style: Style, width: f32, closed: bool) -> Option<Path> {
    let dashed = |path: &Path, on: f32, off: f32, cap: LineCap| {
        let count = (long(path) / (on + off)).round().max(1.);
        let fit = if closed {
            long(path) / count / (on + off)
        } else {
            1.
        };
        // A dash of no length at all would be left out.
        let dash = StrokeDash::new(vec![(on * fit).max(0.01), off * fit], 0.)?;
        let pen = Stroke {
            line_cap: cap,
            ..pen(width)
        };
        path.dash(&dash, FINE)?.stroke(&pen, FINE)
    };
    match style {
        Style::Dashed => dashed(path, 4. * width, 2.5 * width, LineCap::Butt),
        Style::Dotted => dashed(path, 0., 2.2 * width, LineCap::Round),
        Style::Toothed => dashed(path, 0.45 * width, 0.55 * width, LineCap::Butt),
        _ => path.stroke(&pen(width), FINE),
    }
}
fn join(paths: impl IntoIterator<Item = Option<Path>>) -> Option<Path> {
    let mut all = PathBuilder::new();
    for path in paths.into_iter().flatten() {
        all.push_path(&path);
    }
    all.finish()
}
fn place(p: &Part) -> Transform {
    Transform::from_rotate(p.angle).post_translate(p.x, p.y)
}
fn marks(design: &Design, p: &Part) -> Vec<Mark> {
    match p.kind {
        Kind::Date | Kind::Number => letters(p),
        Kind::Text if p.typeset => letters(p),
        _ => part(design, p).map(Mark::level).into_iter().collect(),
    }
}
fn part(design: &Design, p: &Part) -> Option<Path> {
    let place = place(p);
    match p.kind {
        Kind::Plate => edge(design, p.inset),
        Kind::Ring => {
            let ring = |inset: f32, width: f32, style| {
                along(&edge(design, inset + width / 2.)?, style, width, true)
            };
            match p.style {
                Style::Double => {
                    let thin = (0.4 * p.width).max(0.12);
                    join([
                        ring(p.inset, p.width, Style::Solid),
                        ring(p.inset + p.width + thin.max(0.35), thin, Style::Solid),
                    ])
                }
                style => ring(p.inset, p.width, style),
            }
        }
        Kind::Arc => arc(design, p),
        Kind::Text | Kind::Date | Kind::Number => text(p)?.transform(place),
        Kind::Line => lines(p)?.transform(place),
        Kind::Sign => {
            sign(&p.sign)?.transform(Transform::from_scale(p.size, p.size).post_concat(place))
        }
        Kind::Picture => {
            let mut path = PathBuilder::new();
            for line in &p.outline {
                for (i, [x, y]) in line.iter().enumerate() {
                    if i == 0 {
                        path.move_to(*x, *y);
                    } else {
                        path.line_to(*x, *y);
                    }
                }
                path.close();
            }
            path.finish()?
                .transform(Transform::from_scale(p.size, p.size).post_concat(place))
        }
    }
}
/// Where each letter of a part goes: the letter, its row, its place in the row, and how it is
/// pressed together and moved. Before it is turned and moved with its part.
fn rows(p: &Part) -> Option<Vec<(char, usize, usize, Transform)>> {
    let font = font::named(&p.font)?;
    let words = wheels::words(p);
    let rows: Vec<&str> = words.lines().collect();
    let first = (p.size - (rows.len() as f32 - 1.) * p.leading) / 2.;
    let mut all = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let wide = font.width(row, p.size, p.spacing);
        let squeeze = if p.room > 0. && wide > p.room {
            p.room / wide
        } else {
            1.
        };
        let wide = wide * squeeze;
        let mut x = match p.align {
            Align::Start => 0.,
            Align::Center => -wide / 2.,
            Align::End => -wide,
        };
        let y = first + i as f32 * p.leading;
        for (j, ch) in row.chars().enumerate() {
            all.push((
                ch,
                i,
                j,
                Transform::from_scale(squeeze, 1.).post_translate(x, y),
            ));
            x += (font.advance(ch, p.size) + p.spacing) * squeeze;
        }
    }
    Some(all)
}
fn text(p: &Part) -> Option<Path> {
    let font = font::named(&p.font)?;
    join(
        rows(p)?
            .into_iter()
            .map(|(ch, _, _, at)| font.letter(ch, p.size, at)),
    )
}
/// Letters set one by one, and the digits on the wheels of a date or a number. Each stands a
/// little as it likes, and the same each time: it is the stamp that is uneven, not the hand.
fn letters(p: &Part) -> Vec<Mark> {
    let (Some(font), Some(rows)) = (font::named(&p.font), rows(p)) else {
        return Vec::new();
    };
    let place = place(p);
    let own = p.id.bytes().fold(0x811c_9dc5u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    let wheel = p.kind != Kind::Text;
    let (mut all, mut lowered) = (Vec::new(), Vec::new());
    let mut ends: Vec<[f32; 3]> = Vec::new();
    for (count, (ch, row, column, at)) in rows.into_iter().enumerate() {
        let chance = |salt: u32| {
            let mixed = own ^ (ch as u32).wrapping_mul(0x9e37_79b1);
            let mixed = mixed ^ ((row * 64 + column) as u32 * 16 + salt).wrapping_mul(0x85eb_ca77);
            let mixed = (mixed ^ (mixed >> 15)).wrapping_mul(0x2c1b_3c6d);
            ((mixed >> 11) & 1023) as f32 / 511.5 - 1.
        };
        let wide = font.advance(ch, p.size) * at.sx;
        let middle = [at.tx + wide / 2., at.ty - p.size / 2.];
        let much = p.play * (p.size / 3.).clamp(0.6, 1.6);
        // Wheels only turn, so their digits go up and down; single letters do what they like.
        let moved = [
            if wheel { 0.02 } else { 0.07 } * chance(1) * much,
            0.13 * chance(2) * much,
        ];
        let turned = if wheel { 0. } else { 2.6 * chance(3) * p.play };
        let over = if !wheel && usize::from(p.flip) == count + 1 {
            180.
        } else {
            0.
        };
        let put = |at: Transform, [x, y]: [f32; 2]| {
            at.post_concat(Transform::from_rotate_at(
                turned + over,
                middle[0],
                middle[1],
            ))
            .post_translate(moved[0] + x, moved[1] + y)
            .post_concat(place)
        };
        let lift = -0.09 * p.play * chance(4).abs();
        let lean = match wheel {
            true => [0.; 2],
            false => [5, 6].map(|i| 0.03 * p.play * chance(i)),
        };
        if let Some(path) = font.letter(ch, p.size, put(at, [0.; 2])) {
            all.push(Mark {
                lift,
                lean,
                ..Mark::level(path)
            });
        }
        if let (true, true, Some(digit)) = (p.edges, wheel, ch.to_digit(10)) {
            // The digits before and after it go down around the wheel.
            for (next, way) in [((digit + 9) % 10, -1f32), ((digit + 1) % 10, 1.)] {
                let next = char::from_digit(next, 10).unwrap_or('0');
                let far = way * 1.4 * p.size;
                if let Some(path) = font.letter(next, p.size, put(at, [0., far])) {
                    let (sin, cos) = p.angle.to_radians().sin_cos();
                    // Its near side is a sixth of a millimetre lower, its middle far more.
                    let steep = -0.3 * way;
                    lowered.push(Mark {
                        path,
                        lift: -0.17 - 0.15 * p.size,
                        lean: [-steep * sin, steep * cos],
                        low: true,
                        hidden: -0.17 - 0.09 * p.size,
                    });
                }
            }
        }
        match ends.get_mut(row) {
            Some(end) => end[1] = at.tx + wide,
            None => ends.push([at.tx, at.tx + wide, at.ty]),
        }
    }
    if p.edges && !wheel {
        // The rails that hold a row of letters.
        for [left, right, foot] in ends {
            for y in [foot + 0.42 * p.size, foot - 1.42 * p.size] {
                let bar = Rect::from_ltrb(left - 1., y - 0.14, right + 1., y + 0.14);
                let bar = bar
                    .map(PathBuilder::from_rect)
                    .and_then(|b| b.transform(place));
                lowered.extend(bar.map(|path| Mark {
                    lift: -0.19,
                    low: true,
                    ..Mark::level(path)
                }));
            }
        }
    }
    lowered.append(&mut all);
    lowered
}
fn lines(p: &Part) -> Option<Path> {
    let (half, top) = (p.length / 2., -(f32::from(p.rows) - 1.) * p.leading / 2.);
    let rows = (0..p.rows).map(|i| {
        let y = top + f32::from(i) * p.leading;
        let line = |y: f32| {
            let mut path = PathBuilder::new();
            path.move_to(-half, y);
            path.line_to(half, y);
            path.finish()
        };
        match p.style {
            Style::Double => {
                let thin = (0.4 * p.width).max(0.12);
                let off = (p.width + thin) / 2. + 0.35;
                join([
                    along(&line(y - off / 2.)?, Style::Solid, p.width, false),
                    along(&line(y + off / 2.)?, Style::Solid, thin, false),
                ])
            }
            Style::Wave => {
                let count = (p.length / 5.).round().max(1.);
                let (step, high) = (p.length / count / 2., 0.22 * p.length / count);
                let mut path = PathBuilder::new();
                path.move_to(-half, y);
                for i in 0..2 * count as usize {
                    let x = -half + i as f32 * step;
                    let high = if i % 2 == 0 { -high } else { high };
                    path.cubic_to(
                        x + 0.36 * step,
                        y + high,
                        x + 0.64 * step,
                        y + high,
                        x + step,
                        y,
                    );
                }
                along(&path.finish()?, Style::Solid, p.width, false)
            }
            style => along(&line(y)?, style, p.width, false),
        }
    });
    join(rows)
}
/// Letters along an ellipse inside the edge.
fn arc(design: &Design, p: &Part) -> Option<Path> {
    /// Places around it that are measured.
    const PLACES: usize = 720;
    let font = font::named(&p.font)?;
    // The letters fill the same band whichever way their feet are.
    let deep = p.inset + if p.foot { 0. } else { p.size };
    let (a, b) = (design.width / 2. - deep, design.height / 2. - deep);
    if a < 0.5 || b < 0.5 {
        return None;
    }
    let way = if p.foot { -1. } else { 1. };
    let start = p.at.to_radians();
    let place = |t: f32| [a * t.sin(), -b * t.cos()];
    // How far it is from the middle of the words to each place, going as the words go.
    let mut far = vec![0f32];
    for i in 1..=PLACES {
        let t = |i: usize| start + way * TAU * (i as f32 / PLACES as f32);
        let (from, to) = (place(t(i - 1)), place(t(i)));
        far.push(far[i - 1] + (to[0] - from[0]).hypot(to[1] - from[1]));
    }
    let around = far[PLACES];
    let turn = |s: f32| {
        let s = s.rem_euclid(around);
        let i = far.partition_point(|v| *v <= s).clamp(1, PLACES);
        let part = (s - far[i - 1]) / (far[i] - far[i - 1]).max(1e-6);
        start + way * TAU * (i as f32 - 1. + part) / PLACES as f32
    };
    let text = p.label.replace('\n', " ");
    let count = text.chars().count() as f32;
    let wide = font.width(&text, p.size, p.spacing);
    let room = around * p.spread / 360.;
    let most = around * 350. / 360.;
    let mut spacing = p.spacing;
    let mut squeeze = 1.;
    if room > 0. && wide < room && count > 1. {
        spacing += (room - wide) / (count - 1.);
    } else if room > 0. && wide > room {
        squeeze = room / wide;
    } else if wide > most {
        squeeze = most / wide;
    }
    let mut s = -font.width(&text, p.size, spacing) * squeeze / 2.;
    let letters = text.chars().map(|ch| {
        let own = font.advance(ch, p.size) * squeeze;
        let t = turn(s + own / 2.);
        s += own + spacing * squeeze;
        let [x, y] = place(t);
        // Square to the ellipse, not to the line to its middle.
        let lean = (t.sin() / a).atan2(t.cos() / b) + if p.foot { PI } else { 0. };
        let at = Transform::from_translate(-own / squeeze / 2., 0.)
            .post_scale(squeeze, 1.)
            .post_rotate(lean.to_degrees())
            .post_translate(x, y);
        font.letter(ch, p.size, at)
    });
    join(letters.collect::<Vec<_>>())
}
/// An ornament, one unit high around its middle.
fn sign(id: &str) -> Option<Path> {
    let mut path = PathBuilder::new();
    let round = |count: usize, far: &dyn Fn(usize) -> f32, path: &mut PathBuilder| {
        for i in 0..count {
            let t = TAU * i as f32 / count as f32;
            let (x, y) = (far(i) * t.sin(), -far(i) * t.cos());
            if i == 0 {
                path.move_to(x, y);
            } else {
                path.line_to(x, y);
            }
        }
        path.close();
    };
    match id {
        "star" => round(10, &|i| if i % 2 == 0 { 0.5 } else { 0.2 }, &mut path),
        "dot" => path.push_circle(0., 0., 0.5),
        "diamond" => round(4, &|i| if i % 2 == 0 { 0.5 } else { 0.3 }, &mut path),
        "cross" => {
            let (far, half) = (0.5, 0.16);
            for (i, [x, y]) in [
                [-half, -far],
                [half, -far],
                [half, -half],
                [far, -half],
                [far, half],
                [half, half],
                [half, far],
                [-half, far],
                [-half, half],
                [-far, half],
                [-far, -half],
                [-half, -half],
            ]
            .into_iter()
            .enumerate()
            {
                if i == 0 {
                    path.move_to(x, y);
                } else {
                    path.line_to(x, y);
                }
            }
            path.close();
        }
        "heart" => {
            path.move_to(0., 0.48);
            path.cubic_to(-0.2, 0.3, -0.55, 0.05, -0.55, -0.2);
            path.cubic_to(-0.55, -0.52, -0.12, -0.58, 0., -0.24);
            path.cubic_to(0.12, -0.58, 0.55, -0.52, 0.55, -0.2);
            path.cubic_to(0.55, 0.05, 0.2, 0.3, 0., 0.48);
            path.close();
        }
        "leaf" => {
            path.move_to(0., -0.5);
            path.cubic_to(0.42, -0.2, 0.36, 0.22, 0.035, 0.32);
            path.line_to(0.035, 0.5);
            path.line_to(-0.035, 0.5);
            path.line_to(-0.035, 0.32);
            path.cubic_to(-0.36, 0.22, -0.42, -0.2, 0., -0.5);
            path.close();
        }
        "flower" => {
            for i in 0..6 {
                let t = TAU * i as f32 / 6.;
                path.push_circle(0.31 * t.sin(), -0.31 * t.cos(), 0.17);
            }
            path.push_circle(0., 0., 0.1);
        }
        "sun" => {
            path.push_circle(0., 0., 0.22);
            for i in 0..12 {
                let t = TAU * i as f32 / 12.;
                let at = |far: f32, side: f32| {
                    (
                        far * t.sin() + side * t.cos(),
                        -far * t.cos() + side * t.sin(),
                    )
                };
                let (a, b, c) = (at(0.28, -0.05), at(0.28, 0.05), at(0.5, 0.));
                path.move_to(a.0, a.1);
                path.line_to(b.0, b.1);
                path.line_to(c.0, c.1);
                path.close();
            }
        }
        _ => {
            for (i, [x, y]) in [
                [-0.6, -0.12],
                [0.15, -0.12],
                [0.15, -0.4],
                [0.7, 0.],
                [0.15, 0.4],
                [0.15, 0.12],
                [-0.6, 0.12],
            ]
            .into_iter()
            .enumerate()
            {
                if i == 0 {
                    path.move_to(x, y);
                } else {
                    path.line_to(x, y);
                }
            }
            path.close();
        }
    }
    path.finish()
}
/// Gives `each` the points that a path covers and how much of them.
fn cover(
    path: &Path,
    rule: FillRule,
    [width, height]: [u32; 2],
    at: Transform,
    mut each: impl FnMut(usize, [f32; 2], f32),
) -> Result<(), String> {
    let Some(b) = path.bounds().transform(at) else {
        return Ok(());
    };
    // Only where it is: a stamp may have hundreds of letters.
    let from = |v: f32, most: u32| (v.floor() - 1.).clamp(0., most as f32) as u32;
    let to = |v: f32, most: u32| (v.ceil() + 1.).clamp(0., most as f32) as u32;
    let (left, top) = (from(b.left(), width), from(b.top(), height));
    let (right, foot) = (to(b.right(), width), to(b.bottom(), height));
    if left >= right || top >= foot {
        return Ok(());
    }
    let (wide, high) = (right - left, foot - top);
    let mut mask = Mask::new(wide, high).ok_or("the picture is too large")?;
    let moved = at.post_translate(-(left as f32), -(top as f32));
    mask.fill_path(path, rule, true, moved);
    for (i, m) in mask.data().iter().enumerate().filter(|(_, m)| **m > 0) {
        let (x, y) = (left + i as u32 % wide, top + i as u32 / wide);
        let place = [x as f32 + 0.5, y as f32 + 0.5];
        each((y * width + x) as usize, place, f32::from(*m) / 255.);
    }
    Ok(())
}
/// What of the drawing is inked, from 0 to 1 by rows of points. `at` puts the middle of the
/// stamp somewhere on them, with its turn and scale.
pub fn face(pieces: &[Piece], width: u32, height: u32, at: Transform) -> Result<Vec<f32>, String> {
    let mut all = vec![0f32; width as usize * height as usize];
    for piece in pieces {
        cover(&piece.path, piece.rule, [width, height], at, |i, _, m| {
            all[i] = if piece.cut {
                all[i] * (1. - m)
            } else {
                all[i].max(m)
            };
        })?;
    }
    Ok(all)
}
/// The stamp as a body, as `suviy_ink::Face` has it.
pub struct Solid {
    pub stands: Vec<f32>,
    pub lift: Vec<f32>,
    pub ground: Vec<f32>,
}
/// With `rim` millimetres of rubber around the stamp.
pub fn solid(
    design: &Design,
    rim: f32,
    width: u32,
    height: u32,
    at: Transform,
) -> Result<Solid, String> {
    let count = width as usize * height as usize;
    let size = [width, height];
    let (mut stands, mut lift, mut ground) =
        (vec![0f32; count], vec![0f32; count], vec![0f32; count]);
    let back = at.invert().ok_or("the stamp has no size")?;
    let larger = Design {
        shape: design.shape,
        width: design.width + 2. * rim,
        height: design.height + 2. * rim,
        corner: design.corner + rim,
        ..Design::default()
    };
    if let Some(path) = edge(&larger, 0.) {
        cover(&path, FillRule::Winding, size, at, |i, _, m| ground[i] = m)?;
    }
    for p in &design.parts {
        for mark in marks(design, p) {
            let b = mark.path.bounds();
            let middle = [(b.left() + b.right()) / 2., (b.top() + b.bottom()) / 2.];
            cover(&mark.path, rule(p), size, at, |i, [x, y], m| {
                if p.cut {
                    stands[i] *= 1. - m;
                    return;
                }
                let (x, y) = (
                    back.sx * x + back.kx * y + back.tx - middle[0],
                    back.ky * x + back.sy * y + back.ty - middle[1],
                );
                let own = mark.lift + mark.lean[0] * x + mark.lean[1] * y;
                if mark.low && (own < mark.hidden || ground[i] < 0.5) {
                    return;
                }
                // Of two bodies in one place the higher is met first.
                if stands[i] < 0.5 && m > stands[i] || m >= 0.5 && own > lift[i] {
                    lift[i] = own;
                }
                stands[i] = stands[i].max(m);
            })?;
        }
    }
    Ok(Solid {
        stands,
        lift,
        ground,
    })
}
pub fn info(design: &Design) -> Result<Value, String> {
    let (w, h) = (design.width / 2. + 0.05, design.height / 2. + 0.05);
    let round = |v: f32| (f64::from(v) * 100.).round() / 100.;
    let (mut parts, mut outside) = (Vec::new(), Vec::new());
    for piece in pieces(design) {
        let b = piece.path.bounds();
        let corners = [
            (b.left(), b.top()),
            (b.right(), b.top()),
            (b.right(), b.bottom()),
            (b.left(), b.bottom()),
        ];
        let over = match design.shape {
            // Corners of a box may leave a circle although what is in it does not.
            Shape::Round => piece.path.segments().any(|s| match s {
                PathSegment::MoveTo(p)
                | PathSegment::LineTo(p)
                | PathSegment::QuadTo(_, p)
                | PathSegment::CubicTo(_, _, p) => (p.x / w).hypot(p.y / h) > 1.,
                PathSegment::Close => false,
            }),
            _ => corners.iter().any(|(x, y)| x.abs() > w || y.abs() > h),
        };
        if over {
            outside.push(piece.id.clone());
        }
        parts.push(json!({"id": piece.id, "rect": [round(b.left()), round(b.top()), round(b.width()), round(b.height())]}));
    }
    Ok(
        json!({"size": [round(design.width), round(design.height)], "parts": parts, "outside": outside}),
    )
}
/// The part that is nearest to a place, if it is near at all.
pub fn at(design: &Design, x: f32, y: f32) -> Option<String> {
    /// As near as a hand points, in millimetres.
    const NEAR: f32 = 1.2;
    let away = |path: &Path| {
        let (mut least, mut from, mut start) = (f32::MAX, [0f32; 2], [0f32; 2]);
        let mut line = |a: [f32; 2], b: [f32; 2]| {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let along = ((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy).max(1e-9);
            let along = along.clamp(0., 1.);
            least = least.min((a[0] + along * dx - x).hypot(a[1] + along * dy - y));
        };
        for segment in path.segments() {
            let by: Vec<[f32; 2]> = match segment {
                PathSegment::MoveTo(p) => {
                    (from, start) = ([p.x, p.y], [p.x, p.y]);
                    continue;
                }
                PathSegment::LineTo(p) => vec![[p.x, p.y]],
                PathSegment::QuadTo(a, p) => curve(from, [a.x, a.y], [a.x, a.y], [p.x, p.y]),
                PathSegment::CubicTo(a, b, p) => curve(from, [a.x, a.y], [b.x, b.y], [p.x, p.y]),
                PathSegment::Close => vec![start],
            };
            for to in by {
                line(from, to);
                from = to;
            }
        }
        least
    };
    let mut best: Option<(f32, String)> = None;
    for piece in pieces(design) {
        let Some(part) = design.parts.iter().find(|p| p.id == piece.id) else {
            continue;
        };
        let b = piece.path.bounds();
        let inside = (b.left()..=b.right()).contains(&x) && (b.top()..=b.bottom()).contains(&y);
        // Between the letters of a word it is the word still, and a plate is under everything.
        let most = match part.kind {
            Kind::Text | Kind::Date | Kind::Number | Kind::Sign | Kind::Picture if inside => 0.3,
            Kind::Plate if inside => NEAR,
            _ => f32::MAX,
        };
        let far = away(&piece.path).min(most);
        if far <= NEAR && best.as_ref().is_none_or(|b| far <= b.0) {
            best = Some((far, piece.id.clone()));
        }
    }
    best.map(|b| b.1)
}
/// A few points along a curve.
fn curve(a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2]) -> Vec<[f32; 2]> {
    let point = |i: u8| {
        let t = f32::from(i) / 8.;
        let u = 1. - t;
        [0, 1].map(|k| {
            u * u * u * a[k] + 3. * u * u * t * b[k] + 3. * u * t * t * c[k] + t * t * t * d[k]
        })
    };
    (1..=8).map(point).collect()
}
/// An outline as SVG has it.
pub fn svg(path: &Path) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for segment in path.segments() {
        let _ = match segment {
            PathSegment::MoveTo(p) => write!(out, "M{:.3} {:.3}", p.x, p.y),
            PathSegment::LineTo(p) => write!(out, "L{:.3} {:.3}", p.x, p.y),
            PathSegment::QuadTo(a, p) => {
                write!(out, "Q{:.3} {:.3} {:.3} {:.3}", a.x, a.y, p.x, p.y)
            }
            PathSegment::CubicTo(a, b, p) => write!(
                out,
                "C{:.3} {:.3} {:.3} {:.3} {:.3} {:.3}",
                a.x, a.y, b.x, b.y, p.x, p.y
            ),
            PathSegment::Close => write!(out, "Z"),
        };
    }
    out
}
