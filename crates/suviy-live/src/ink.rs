//! Strokes on a page and their outlines.
use serde::Serialize;
use std::fmt::Write;
use suviy_hand::Paper;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Part {
    Body,
    /// The line towards the next letter.
    Join,
    /// A dot or a breve, written once the word is done.
    Mark,
    /// A line, a ring or a scribble over finished words, at their first letter.
    Over,
}
/// One movement of the pen without lifting it.
#[derive(Clone, Debug, Serialize)]
pub struct Stroke {
    /// The place of its character in the text.
    pub letter: usize,
    pub part: Part,
    /// When the pen begins it and how long it takes, in seconds from the start of the page.
    pub start: f64,
    pub seconds: f64,
    /// `x`, `y` and the width of the ink there.
    pub points: Vec<[f32; 3]>,
    /// It was rubbed out: only a trace is left. The paths of a page leave it out.
    pub erased: bool,
    /// It was written where the rubber had been.
    #[serde(skip)]
    pub(crate) again: bool,
    /// The same for the same stroke of the same letter after any change of the text.
    #[serde(skip)]
    pub(crate) key: (u32, Part, usize),
}
#[derive(Clone, Debug, Serialize)]
pub struct Row {
    /// The characters it holds.
    pub from: usize,
    pub to: usize,
    pub x: f32,
    pub baseline: f32,
    pub width: f32,
}
#[derive(Clone, Default, Debug, Serialize)]
pub struct Page {
    pub width: f32,
    pub height: f32,
    /// The size of the letters, smaller than the wished one if the text had to fit.
    pub size: f32,
    pub rows: Vec<Row>,
    pub strokes: Vec<Stroke>,
    /// The lines printed under the text: from `x`, `y` to `x`, `y`.
    pub ruling: Vec<[f32; 4]>,
    /// How long the pen writes the page.
    pub seconds: f64,
    /// Characters no hand has; each left a gap.
    pub missing: String,
    /// The first character that did not fit the height.
    pub rest: Option<usize>,
}
/// A piece of ink. All turn the same way, so together they fill as one path.
#[derive(Clone, Debug)]
pub enum Shape {
    Ribbon(Vec<[f32; 2]>),
    Dot([f32; 2], f32),
}

pub(crate) fn length(points: &[[f32; 3]]) -> f32 {
    let step = |p: &[[f32; 3]]| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]);
    points.windows(2).map(step).sum()
}
/// The first `share` of a stroke.
fn cut(points: &[[f32; 3]], share: f64) -> Vec<[f32; 3]> {
    if share >= 1. {
        return points.to_vec();
    }
    let mut left = length(points) * share.max(0.) as f32;
    let mut done = vec![points[0]];
    for pair in points.windows(2) {
        let step = length(pair);
        if step >= left {
            let t = if step > 0. { left / step } else { 0. };
            done.push(std::array::from_fn(|i| {
                pair[0][i] + (pair[1][i] - pair[0][i]) * t
            }));
            break;
        }
        left -= step;
        done.push(pair[1]);
    }
    done
}
/// The stroke without the points that a straight line between others passes within `fine`,
/// in its place and in half its width.
fn simple(points: &[[f32; 3]], fine: f32) -> Vec<[f32; 3]> {
    let mut path = Vec::new();
    let Some(&first) = points.first() else {
        return path;
    };
    path.push(first);
    let mut open = vec![(0, points.len() - 1)];
    while let Some((from, to)) = open.pop() {
        let (a, b) = (points[from], points[to]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let long = (dx * dx + dy * dy).max(1e-12);
        let stray = |p: [f32; 3]| {
            let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / long).clamp(0., 1.);
            let far = (p[0] - a[0] - dx * t).hypot(p[1] - a[1] - dy * t);
            far.max((p[2] - a[2] - (b[2] - a[2]) * t).abs() / 2.)
        };
        let worst = (from + 1..to)
            .map(|i| (i, stray(points[i])))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        match worst {
            Some((at, far)) if far > fine => {
                open.push((at, to));
                open.push((from, at));
            }
            _ if to > from => path.push(b),
            _ => {}
        }
    }
    path
}
/// The outline of a stroke with round ends.
pub(crate) fn outline(points: &[[f32; 3]], fine: f32, out: &mut Vec<Shape>) {
    let path = simple(points, fine);
    let dot = |p: [f32; 3]| Shape::Dot([p[0], p[1]], p[2] / 2.);
    let Some(&first) = path.first() else { return };
    out.push(dot(first));
    if path.len() < 2 {
        return;
    }
    let steps: Vec<([f32; 2], f32)> = path
        .windows(2)
        .map(|p| {
            let long = length(p).max(1e-9);
            let to = [(p[1][0] - p[0][0]) / long, (p[1][1] - p[0][1]) / long];
            (to, long)
        })
        .collect();
    let side = |p: [f32; 3], to: [f32; 2], sign: f32| {
        let half = sign * p[2] / 2.;
        [p[0] - to[1] * half, p[1] + to[0] * half]
    };
    let (mut left, mut right) = (Vec::new(), Vec::new());
    left.push(side(first, steps[0].0, 1.));
    right.push(side(first, steps[0].0, -1.));
    for i in 1..path.len() {
        let p = path[i];
        let (before, long) = steps[i - 1];
        let after = steps.get(i);
        let turn = after.map_or(0., |(after, _)| {
            let cross = before[0] * after[1] - before[1] * after[0];
            let dot = before[0] * after[0] + before[1] * after[1];
            cross.atan2(dot).abs()
        });
        // Where the inner side would fold over itself, one ribbon ends in a round joint and
        // another begins.
        let room = after.map_or(long, |(_, next)| long.min(*next));
        let ends = after.is_none() || turn > 0.9 || p[2] / 2. * turn > 0.7 * room;
        let to = match after {
            Some((after, _)) if !ends => {
                let sum = [before[0] + after[0], before[1] + after[1]];
                let long = sum[0].hypot(sum[1]).max(1e-9);
                [sum[0] / long, sum[1] / long]
            }
            _ => before,
        };
        left.push(side(p, to, 1.));
        right.push(side(p, to, -1.));
        // Where the ink swells faster than the pen moves, it is rounder than its ribbon.
        let swells = |other: [f32; 3], long: f32| (other[2] - p[2]).abs() / 2. > 0.2 * long;
        let next = after.zip(path.get(i + 1));
        if !ends && (swells(path[i - 1], long) || next.is_some_and(|(s, &n)| swells(n, s.1))) {
            out.push(dot(p));
        }
        if ends {
            let mut ribbon = std::mem::take(&mut left);
            ribbon.extend(right.drain(..).rev());
            out.push(Shape::Ribbon(ribbon));
            out.push(dot(p));
            if let Some((after, _)) = after {
                left.push(side(p, *after, 1.));
                right.push(side(p, *after, -1.));
            }
        }
    }
}
fn number(out: &mut String, value: f32, digits: usize) {
    let start = out.len();
    let _ = write!(out, "{value:.digits$}");
    if out[start..].contains('.') {
        while out.ends_with('0') {
            out.pop();
        }
        if out.ends_with('.') {
            out.pop();
        }
    }
    if &out[start..] == "-0" {
        out.replace_range(start.., "0");
    }
}
/// Writes a path in steps from point to point, which are shorter than places.
struct Route {
    out: String,
    /// Digits after the point.
    digits: usize,
    /// Where the pen is after all the rounding.
    at: [f32; 2],
}
impl Route {
    fn step(&mut self, letter: char, to: [f32; 2]) {
        self.out.push(letter);
        let unit = 10f32.powi(self.digits as i32);
        let [x, y] = [0, 1].map(|i| ((to[i] - self.at[i]) * unit).round() / unit);
        self.at = [self.at[0] + x, self.at[1] + y];
        number(&mut self.out, x, self.digits);
        self.out.push(' ');
        number(&mut self.out, y, self.digits);
    }
    fn dot(&mut self, [x, y]: [f32; 2], r: f32) {
        self.step('m', [x - r, y]);
        for way in [2. * r, -2. * r] {
            self.out.push('a');
            number(&mut self.out, r, self.digits);
            self.out.push(' ');
            number(&mut self.out, r, self.digits);
            self.out.push_str(" 0 1 0 ");
            number(&mut self.out, way, self.digits);
            self.out.push_str(" 0");
        }
        self.out.push('z');
    }
}
/// `size` is that of the letters: a two-thousandth of it is finer than any printer.
fn draw(shapes: &[Shape], size: f32) -> String {
    let mut route = Route {
        out: String::new(),
        digits: (2000. / size).log10().ceil().clamp(0., 6.) as usize,
        at: [0.; 2],
    };
    for shape in shapes {
        match shape {
            Shape::Ribbon(points) => {
                route.step('m', points[0]);
                let start = route.at;
                points[1..].iter().for_each(|&p| route.step('l', p));
                // Closing takes the pen back to where the ribbon began.
                route.out.push('z');
                route.at = start;
            }
            Shape::Dot(at, r) => route.dot(*at, *r),
        }
    }
    route.out
}
impl Page {
    pub(crate) fn finish(&mut self, width: Option<f32>, height: Option<f32>, pitch: f32) {
        self.seconds = self
            .strokes
            .iter()
            .map(|s| s.start + s.seconds)
            .fold(0., f64::max);
        let right = self.rows.iter().map(|r| r.x + r.width).fold(0., f32::max);
        self.width = width.unwrap_or(right);
        let lines = self.rows.len().saturating_sub(1) as f32;
        self.height = height.unwrap_or(lines * pitch + self.size);
    }
    /// The outlines of the ink; `share` says how much of each stroke is written.
    pub fn shapes(&self, share: impl Fn(&Stroke) -> f64) -> Vec<Shape> {
        self.outlines(false, share)
    }
    fn outlines(&self, erased: bool, share: impl Fn(&Stroke) -> f64) -> Vec<Shape> {
        let mut shapes = Vec::new();
        for stroke in self.strokes.iter().filter(|s| s.erased == erased) {
            let share = share(stroke);
            if share > 0. {
                outline(&cut(&stroke.points, share), self.size * 0.003, &mut shapes);
            }
        }
        shapes
    }
    pub(crate) fn drawn(&self, share: impl Fn(&Stroke) -> f64) -> String {
        draw(&self.shapes(share), self.size)
    }
    /// An SVG path to be filled, as far as the pen comes in `seconds`.
    pub fn path(&self, seconds: f64) -> String {
        self.drawn(|s| (seconds - s.start) / s.seconds)
    }
    /// Prints the lines of `paper` where the rows stand, `pitch` apart.
    pub(crate) fn rule(&mut self, paper: Paper, foot: f32, pitch: f32) {
        const MOST: f32 = 2000.;
        let step = pitch / paper.rules().max(1) as f32;
        let (width, height) = (self.width, self.height);
        if !paper.sets_rows() || width.max(height) / step > MOST {
            return;
        }
        let places = |from: f32, to: f32| {
            let count = ((to - from) / step + 1e-3).floor().max(0.) as usize;
            (0..=count).map(move |i| from + i as f32 * step)
        };
        self.ruling = places(foot.rem_euclid(step), height)
            .map(|y| [0., y, width, y])
            .collect();
        if paper == Paper::Grid {
            self.ruling
                .extend(places(0., width).map(|x| [x, 0., x, height]));
        }
    }
    /// `fill` is a colour or `url(#…)`, `defs` what it refers to; both must be checked by the
    /// caller.
    pub(crate) fn svg(&self, fill: &str, defs: &str) -> String {
        // Tails and sweeps may leave the field.
        let edge = self.size / 2.;
        let mut size = String::new();
        for (i, v) in [
            -edge,
            -edge,
            self.width + 2. * edge,
            self.height + 2. * edge,
        ]
        .into_iter()
        .enumerate()
        {
            if i > 0 {
                size.push(' ');
            }
            number(&mut size, v, 3);
        }
        let path = self.path(f64::INFINITY);
        let mut under = String::new();
        if !self.ruling.is_empty() {
            under.push_str("<path fill=\"none\" stroke=\"#a9bddd\" stroke-width=\"");
            number(&mut under, self.size / 90., 4);
            under.push_str("\" d=\"");
            for [x, y, to_x, to_y] in &self.ruling {
                for (letter, at) in [('M', [x, y]), ('L', [to_x, to_y])] {
                    under.push(letter);
                    number(&mut under, *at[0], 3);
                    under.push(' ');
                    number(&mut under, *at[1], 3);
                }
            }
            under.push_str("\"/>");
        }
        let trace = self.outlines(true, |_| 1.);
        if !trace.is_empty() {
            let trace = draw(&trace, self.size);
            let _ = write!(
                under,
                "<path fill=\"{fill}\" opacity=\".13\" d=\"{trace}\"/>"
            );
        }
        let defs = if defs.is_empty() {
            String::new()
        } else {
            format!("<defs>{defs}</defs>")
        };
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{size}\">\
             {defs}{under}<path fill=\"{fill}\" d=\"{path}\"/></svg>\n"
        )
    }
}
