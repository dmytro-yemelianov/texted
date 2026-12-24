//! Lace styles: a connection's path dressed as a vine, leaves, thorns or lightning,
//! in font pixels so it keeps the bitmap faces' look.
//!
//! Decorations stay clear of a path's two ends, where it joins its letters, and a
//! path too short to carry one stays a plain line. A style is a pure function of
//! the path and a variant, so a connection looks the same on every frame.

use super::sprite::Sprite;
use super::table::Shape;
use crate::visuals::LaceStyle;

#[path = "botanical.rs"]
mod botanical;
#[path = "flourish.rs"]
mod flourishes;
#[path = "tesla.rs"]
mod tesla;

/// A small test/review sample, not a limit on procedural seeds.
#[cfg(test)]
const REVIEW_SEEDS: u32 = 4;

/// A point in font pixels: x right and y down from the left or upper cell's top-left.
pub type P = [f32; 2];

/// How well a style suits a connection between letters shaped `a` and `b`: a factor on
/// its mix, higher for vines and roots on round letters and tails, thorns and wire on
/// sharp ones, circuits on straight ones, and flames on tall ones; Lines suit all.
pub fn affinity(style: LaceStyle, a: Shape, b: Shape) -> f32 {
    let round = (a.round + b.round) / 2.0;
    let sharp = (a.sharp + b.sharp) / 2.0;
    let straight = (a.straight + b.straight) / 2.0;
    let tail = if a.descender || b.descender { 1.0 } else { 0.0 };
    let tall = if a.ascender || b.ascender { 1.0 } else { 0.0 };
    let f = match style {
        LaceStyle::Lines => return 1.0,
        LaceStyle::Vine | LaceStyle::Leaves => 0.3 + 1.7 * round + 0.6 * tail,
        LaceStyle::Roots => 0.4 + 1.2 * round + 1.0 * tail,
        LaceStyle::Thorns | LaceStyle::Barbed => 0.3 + 2.0 * sharp,
        LaceStyle::Lightning | LaceStyle::Sparks | LaceStyle::Tesla => {
            0.3 + 1.2 * sharp + 0.6 * straight
        }
        LaceStyle::Circuit => 0.2 + 2.0 * straight,
        LaceStyle::Stitch | LaceStyle::Beads | LaceStyle::Rope => 0.5 + 1.0 * straight,
        LaceStyle::Flame => 0.4 + 1.4 * tall + 0.4 * straight,
    };
    f.clamp(0.1, 2.5)
}

/// A balanced rule with mirrored wings and a small, open centre ornament.
pub fn divider(width: f32, height: f32, style: LaceStyle, variant: u32, shape: [f32; 3]) -> Sprite {
    divider_paths(width, height, style, variant, shape).paint()
}
/// Continuous geometry shared by Pixel and Vector renderers.
pub fn divider_paths(
    width: f32,
    height: f32,
    style: LaceStyle,
    variant: u32,
    shape: [f32; 3],
) -> Drawing {
    let y = (height / 2.0).floor() + 0.5;
    if width < 24.0 {
        return styled_paths(&[[0.5, y], [width - 0.5, y]], style, variant, shape);
    }
    let cx = (width / 2.0).floor();
    let mut rng = Rng::new(variant, &[[0.5, y], [width - 0.5, y]]);
    let gap = 6.5 + rng.unit() * 1.5 + ((width - 48.0) * 0.025).clamp(0.0, 4.0);
    let wing_end = cx - gap;
    let botanical = matches!(
        style,
        LaceStyle::Vine | LaceStyle::Leaves | LaceStyle::Roots | LaceStyle::Flame
    );
    let bend = (height * 0.15).min(2.6) * (if rng.unit() < 0.5 { -1.0 } else { 1.0 });
    let arch = (variant.wrapping_mul(0x9e3779b9).rotate_left(13) % 5) as usize;
    let wing = match arch {
        0 => cubic(
            [0.5, y],
            [wing_end * 0.25, y + bend],
            [wing_end * 0.72, y - bend],
            [wing_end, y],
            32,
        ),
        1 => cubic(
            [0.5, y],
            [wing_end * 0.32, y - bend],
            [wing_end * 0.75, y - bend],
            [wing_end, y],
            32,
        ),
        2 => vec![
            [0.5, y],
            [wing_end * 0.25, y],
            [wing_end * 0.4, y + bend],
            [wing_end * 0.7, y + bend],
            [wing_end * 0.85, y],
            [wing_end, y],
        ],
        3 => (0..=40)
            .map(|i| {
                let t = i as f32 / 40.0;
                [
                    0.5 + (wing_end - 0.5) * t,
                    y + (t * std::f32::consts::TAU).sin() * bend * (std::f32::consts::PI * t).sin(),
                ]
            })
            .collect(),
        _ => vec![[0.5, y], [wing_end, y]],
    };
    let mut wing_shape = shape;
    if botanical {
        wing_shape[1] *= 1.35;
        if matches!(style, LaceStyle::Leaves | LaceStyle::Roots) {
            wing_shape[0] = (shape[0] * 1.5).min(height * 0.29);
        }
    }
    let mut art = drawing(&wing, style, variant, wing_shape);
    art.lines.extend(
        art.lines
            .clone()
            .into_iter()
            .map(|line| line.into_iter().map(|[x, y]| [width - x, y]).collect()),
    );
    art.fills.extend(
        art.fills
            .clone()
            .into_iter()
            .map(|fill| fill.into_iter().map(|[x, y]| [width - x, y]).collect()),
    );
    let c = [cx + 0.5, y];
    let radius = (gap - 3.0)
        .min(height * 0.3)
        .clamp(2.5, 3.0 + ((width - 48.0) * 0.02).clamp(0.0, 2.0));
    match arch {
        0 => {
            for side in [-1.0, 1.0] {
                art.lines.push(cubic(
                    [c[0] - radius, c[1]],
                    [c[0] - radius * 0.35, c[1] + side * radius],
                    [c[0] + radius * 0.35, c[1] + side * radius],
                    [c[0] + radius, c[1]],
                    16,
                ));
            }
        }
        1 => {
            art.lines.push(vec![
                [c[0] - radius, c[1]],
                [c[0], c[1] - radius],
                [c[0] + radius, c[1]],
                [c[0], c[1] + radius],
                [c[0] - radius, c[1]],
            ]);
            art.lines.push(vec![[c[0] - 1.0, c[1]], [c[0] + 1.0, c[1]]]);
        }
        2 => {
            for side in [-1.0, 1.0] {
                art.lines.push(vec![
                    [c[0] + side * radius, c[1] - radius * 0.65],
                    [c[0], c[1]],
                    [c[0] + side * radius, c[1] + radius * 0.65],
                ]);
            }
        }
        3 => {
            art.lines.push(circle(c, radius));
            art.lines.push(vec![c]);
        }
        _ => {
            for side in [-1.0, 1.0] {
                art.lines.push(cubic(
                    [c[0], c[1]],
                    [c[0] + side * radius, c[1] - radius],
                    [c[0] + side * radius, c[1] + radius],
                    [c[0], c[1]],
                    16,
                ));
            }
        }
    }
    art
}

/// A seeded growth curve with continuous bend, tip turn and branching traits.
pub fn flourish(
    cell: [f32; 2],
    x_top: f32,
    style: LaceStyle,
    variant: u32,
    shape: [f32; 3],
    recipe: crate::visuals::FlourishSettings,
) -> Sprite {
    flourish_paths(cell, x_top, style, variant, shape, recipe).paint()
}

/// Continuous parameterized flourish, attached at its first stem point.
pub fn flourish_paths(
    cell: [f32; 2],
    x_top: f32,
    style: LaceStyle,
    variant: u32,
    shape: [f32; 3],
    recipe: crate::visuals::FlourishSettings,
) -> Drawing {
    let recipe = recipe.normalized();
    let seed = if recipe.variation == 0.0 { 0 } else { variant };
    let paths = flourishes::grow(cell, x_top, seed, recipe);
    let mut stem_shape = shape;
    if style != LaceStyle::Circuit {
        stem_shape[1] *= 1.6;
    }
    if style == LaceStyle::Vine {
        stem_shape[0] *= 0.45;
        stem_shape[2] = 0.0;
    } else if style == LaceStyle::Leaves {
        stem_shape[2] *= 0.45;
    }
    let mut art = Drawing::default();
    for path in paths {
        let mut branch = drawing(&path, style, seed, stem_shape);
        art.lines.append(&mut branch.lines);
        art.fills.append(&mut branch.fills);
    }
    art
}

/// The first `fraction` of a path's length.
pub fn truncate(path: &[P], fraction: f32) -> Vec<P> {
    if fraction >= 1.0 || path.len() < 2 {
        return path.to_vec();
    }
    let walk = Walk::new(path);
    let target = walk.len() * fraction.max(0.0);
    let mut out = vec![walk.points[0]];
    for i in 1..walk.points.len() {
        if walk.at[i] < target {
            out.push(walk.points[i]);
        } else {
            out.push(walk.at(target).0);
            break;
        }
    }
    out
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    pub lines: Vec<Vec<P>>,
    pub fills: Vec<Vec<P>>,
}

impl Drawing {
    pub fn translate(&mut self, offset: P) {
        for p in self.lines.iter_mut().chain(&mut self.fills).flatten() {
            p[0] += offset[0];
            p[1] += offset[1];
        }
    }
    /// Coverage-preserving raster for thin fading electrical channels.
    pub(crate) fn paint_smooth(self) -> Sprite {
        let points: Vec<_> = self.lines.iter().chain(&self.fills).flatten().collect();
        if points.is_empty() {
            return self.paint();
        }
        let x = points
            .iter()
            .map(|p| p[0])
            .fold(f32::INFINITY, f32::min)
            .floor()
            - 1.;
        let y = points
            .iter()
            .map(|p| p[1])
            .fold(f32::INFINITY, f32::min)
            .floor()
            - 1.;
        let w = (points
            .iter()
            .map(|p| p[0])
            .fold(f32::NEG_INFINITY, f32::max)
            - x
            + 2.)
            .ceil() as u32;
        let h = (points
            .iter()
            .map(|p| p[1])
            .fold(f32::NEG_INFINITY, f32::max)
            - y
            + 2.)
            .ceil() as u32;
        if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 2_097_152 {
            return Sprite {
                origin: [0, 0],
                width: 0,
                height: 0,
                coverage: Vec::new(),
            };
        }
        let mut pix = tiny_skia::Pixmap::new(w, h).unwrap();
        let mut paint = tiny_skia::Paint::default();
        paint.set_color_rgba8(255, 255, 255, 255);
        paint.anti_alias = true;
        let transform = tiny_skia::Transform::from_translate(-x, -y);
        for (paths, fill) in [(&self.lines, false), (&self.fills, true)] {
            for path in paths {
                let Some(first) = path.first() else {
                    continue;
                };
                let mut b = tiny_skia::PathBuilder::new();
                b.move_to(first[0], first[1]);
                for p in &path[1..] {
                    b.line_to(p[0], p[1]);
                }
                if fill {
                    b.close();
                }
                if let Some(p) = b.finish() {
                    if fill {
                        pix.fill_path(&p, &paint, tiny_skia::FillRule::Winding, transform, None);
                    } else {
                        pix.stroke_path(&p, &paint, &tiny_skia::Stroke::default(), transform, None);
                    }
                }
            }
        }
        Sprite {
            origin: [x as i32, y as i32],
            width: w,
            height: h,
            coverage: pix.pixels().iter().map(|p| p.alpha()).collect(),
        }
    }
    pub(crate) fn paint(self) -> Sprite {
        super::sprite::paint(&self.lines, &self.fills)
    }
}

/// Decorations keep this far, in pixels, from a path's ends.
const END: f32 = 2.0;

/// `path` drawn in `style`, its look picked by `variant`. `shape` is the style's size,
/// spacing and detail, in the ranges `LaceStyle::params` gives.
pub fn styled(path: &[P], style: LaceStyle, variant: u32, shape: [f32; 3]) -> Sprite {
    // Generate in a local pixel frame. Besides a stable seed, this prevents
    // floating-point rounding at large coordinates from changing pixel contours.
    let origin = path.first().copied().unwrap_or([0.0, 0.0]).map(f32::floor);
    let local: Vec<_> = path
        .iter()
        .map(|p| [p[0] - origin[0], p[1] - origin[1]])
        .collect();
    let mut sprite = drawing(&local, style, variant, shape).paint();
    sprite.origin[0] += origin[0] as i32;
    sprite.origin[1] += origin[1] as i32;
    sprite
}

/// The same seeded style before binary pixel sampling.
pub fn styled_paths(path: &[P], style: LaceStyle, variant: u32, shape: [f32; 3]) -> Drawing {
    let origin = path.first().copied().unwrap_or([0.0, 0.0]).map(f32::floor);
    let local: Vec<_> = path
        .iter()
        .map(|p| [p[0] - origin[0], p[1] - origin[1]])
        .collect();
    let mut art = drawing(&local, style, variant, shape);
    art.translate(origin);
    art
}

/// Tesla uses a slow continuous clock; other styles keep their existing stable recipe.
pub fn animated_paths(
    path: &[P],
    style: LaceStyle,
    variant: u32,
    shape: [f32; 3],
    clock: f64,
) -> Drawing {
    if style == LaceStyle::Tesla {
        tesla::draw(path, variant, shape, clock)
    } else {
        styled_paths(path, style, variant, shape)
    }
}

fn drawing(path: &[P], style: LaceStyle, variant: u32, shape: [f32; 3]) -> Drawing {
    let [size, spacing, detail] = shape;
    let walk = Walk::new(path);
    let len = walk.len();
    let mut rng = Rng::new(variant, path);
    let chance = Rng::new(variant ^ 0x80, path).unit();
    let side = if variant & 1 == 0 { 1.0 } else { -1.0 };
    let mut art = Drawing::default();
    let Drawing { lines, fills } = &mut art;
    if len < 2.0 * END {
        lines.push(path.to_vec());
        return art;
    }
    match style {
        LaceStyle::Lines => lines.push(path.to_vec()),
        LaceStyle::Vine | LaceStyle::Leaves | LaceStyle::Roots => {
            return botanical::draw(path, style, variant, shape);
        }
        LaceStyle::Thorns => {
            lines.push(path.to_vec());
            for (i, at) in placements(len, size * 0.6 + spacing, size * 0.6 + 1.0, 0.12, &mut rng)
                .into_iter()
                .enumerate()
            {
                let out = if i % 2 == 0 { side } else { -side };
                let (base, t) = walk.frame(at);
                let n = normal(t);
                let reach = size * (0.85 + rng.unit() * 0.25);
                let tip = place(base, t, n, -detail * 1.6, out * reach);
                let shoulder = place(base, t, n, 0.65, out * reach * 0.3);
                fills.push(vec![
                    place(base, t, n, -0.6, 0.0),
                    tip,
                    shoulder,
                    place(base, t, n, 1.0, 0.0),
                ]);
                lines.push(vec![base, tip]);
            }
        }
        LaceStyle::Tesla => return tesla::draw(path, variant, shape, 0.),
        LaceStyle::Lightning => {
            lines.extend(bolt(&walk, side, size, spacing, chance < detail, &mut rng))
        }
        LaceStyle::Stitch => {
            let step = size * 1.4 + spacing + rng.unit() * 1.2;
            if detail >= 0.99 {
                lines.push(path.to_vec());
            }
            lines.extend(clasps(&walk));
            for at in placements(len, step, size + 1.0, 0.0, &mut rng) {
                let (p, t) = walk.frame(at);
                let p = [p[0].floor() + 0.5, p[1].floor() + 0.5];
                let n = normal(t);
                let h = (size * 0.7).round().max(0.5);
                let arm = |a, b| place(p, t, n, a * h, b * h);
                if (0.15..0.99).contains(&detail) {
                    let half = (step * detail - 1.0).max(0.0) * 0.5;
                    lines.push(vec![walk.at(at - half).0, walk.at(at + half).0]);
                }
                lines.push(vec![arm(-1.0, -1.0), arm(1.0, 1.0)]);
                lines.push(vec![arm(-1.0, 1.0), arm(1.0, -1.0)]);
            }
        }
        LaceStyle::Circuit => {
            let (route, corners) = trace(&walk, side, spacing, chance < detail, &mut rng);
            lines.push(route);
            if size > 0.0 {
                let h = size * 0.5 + 0.5;
                for [x, y] in corners {
                    lines.push(vec![
                        [x - h, y - h],
                        [x + h, y - h],
                        [x + h, y + h],
                        [x - h, y + h],
                        [x - h, y - h],
                    ]);
                }
            }
        }
        LaceStyle::Beads => {
            if chance < detail {
                lines.push(path.to_vec());
            }
            lines.extend(clasps(&walk));
            let radius = size + 1.1;
            for at in placements(
                len,
                2.0 * radius + spacing * 0.8 + 0.2 + (variant % 4) as f32 * 0.4 + rng.unit() * 0.2,
                radius + 1.0,
                0.0,
                &mut rng,
            ) {
                let (p, _) = walk.at(at);
                let centre = [p[0].floor() + 0.5, p[1].floor() + 0.5];
                if size >= 0.9 {
                    lines.push(circle(centre, radius));
                } else {
                    fills.push(circle(centre, radius));
                }
            }
        }
        LaceStyle::Rope => {
            lines.extend(weave(&walk, side * size, spacing, chance < detail, variant));
        }
        LaceStyle::Barbed => {
            lines.push(path.to_vec());
            if detail > 0.0 {
                let wave = Wave::new(len, -side * detail, 5.0);
                lines.push(walk.samples().map(|s| wave.at(&walk, s)).collect());
            }
            for at in placements(
                len,
                size * 1.2 + spacing * 0.85 + rng.unit() * 1.25,
                size + 1.0,
                0.0,
                &mut rng,
            ) {
                let (p, t) = walk.frame(at);
                let n = normal(t);
                for out in [-1.0, 1.0] {
                    lines.push(vec![
                        place(p, t, n, -0.7 * out, 0.0),
                        place(p, t, n, 0.4 * out, out * size),
                        place(p, t, n, 1.2 * out, out * size * 0.65),
                    ]);
                }
            }
        }
        LaceStyle::Sparks => {
            if chance < detail {
                lines.extend(dashes(&walk, 3.0, 0.25));
            } else {
                lines.push(path.to_vec());
            }
            for (i, at) in placements(len, size * 2.0 + spacing * 0.75, size + 1.0, 0.0, &mut rng)
                .into_iter()
                .enumerate()
            {
                let (p, _) = walk.at(at);
                let p = [p[0].floor() + 0.5, p[1].floor() + 0.5];
                let arm = size.max(1.0)
                    * if (i + variant as usize) % 3 == 1 {
                        0.6
                    } else {
                        1.0
                    };
                lines.push(vec![[p[0] - arm, p[1]], [p[0] + arm, p[1]]]);
                lines.push(vec![[p[0], p[1] - arm], [p[0], p[1] + arm]]);
                if arm > 1.4 {
                    fills.push(vec![
                        [p[0] - arm, p[1]],
                        [p[0] - 0.4, p[1] - 0.4],
                        [p[0], p[1] - arm],
                        [p[0] + 0.4, p[1] - 0.4],
                        [p[0] + arm, p[1]],
                        [p[0] + 0.4, p[1] + 0.4],
                        [p[0], p[1] + arm],
                        [p[0] - 0.4, p[1] + 0.4],
                    ]);
                }
            }
        }
        LaceStyle::Flame => {
            lines.push(path.to_vec());
            for (i, at) in placements(len, size * 0.8 + spacing * 1.2, 2.0, 0.15, &mut rng)
                .into_iter()
                .enumerate()
            {
                let (p, _) = walk.at(at);
                let flow = (i as f32 * 1.2 + (variant % 628) as f32 * 0.01).sin();
                let h = size * (1.0 + flow * detail * 0.5);
                let lean = side * (0.8 + detail * 1.2 * flow);
                let tip = [p[0] + lean, p[1] - h];
                let mut flame = cubic(
                    [p[0] - 0.65, p[1]],
                    [p[0] - 1.0, p[1] - h * 0.5],
                    [tip[0] - 0.8, tip[1] + 0.8],
                    tip,
                    8,
                );
                flame.extend(cubic(
                    tip,
                    [tip[0] + 0.3, tip[1] + h * 0.55],
                    [p[0] + 1.2, p[1] - h * 0.3],
                    [p[0] + 0.65, p[1]],
                    8,
                ));
                fills.push(flame);
                lines.push(vec![p, tip]);
            }
        }
    }
    art
}

/// A local frame keeps every botanical mark oriented along its parent stem.
fn place(p: P, t: P, n: P, along: f32, out: f32) -> P {
    [
        p[0] + t[0] * along + n[0] * out,
        p[1] + t[1] * along + n[1] * out,
    ]
}

fn cubic(a: P, b: P, c: P, d: P, steps: usize) -> Vec<P> {
    (0..=steps)
        .map(|i| {
            let u = i as f32 / steps as f32;
            let v = 1.0 - u;
            [
                a[0] * v * v * v
                    + 3.0 * b[0] * v * v * u
                    + 3.0 * c[0] * v * u * u
                    + d[0] * u * u * u,
                a[1] * v * v * v
                    + 3.0 * b[1] * v * v * u
                    + 3.0 * c[1] * v * u * u
                    + d[1] * u * u * u,
            ]
        })
        .collect()
}

fn circle(c: P, r: f32) -> Vec<P> {
    (0..=16)
        .map(|i| {
            let a = i as f32 * std::f32::consts::TAU / 16.0;
            [c[0] + r * a.cos(), c[1] + r * a.sin()]
        })
        .collect()
}

/// Even visual margins and size-aware spacing. Variation moves a mark inside its
/// own slot; it never accumulates into a crowded cluster at the far end.
fn placements(len: f32, gap: f32, margin: f32, variation: f32, rng: &mut Rng) -> Vec<f32> {
    let margin = margin.max(END);
    if len < margin * 2.0 {
        return Vec::new();
    }
    let available = len - margin * 2.0;
    let count = (available / gap.max(1.0)).floor() as usize + 1;
    let start = (len - (count - 1) as f32 * gap) * 0.5;
    (0..count)
        .map(|i| {
            let jitter = if i == 0 || i + 1 == count {
                0.0
            } else {
                (rng.unit() - 0.5) * gap * variation
            };
            start + i as f32 * gap + jitter
        })
        .collect()
}

fn envelope(s: f32, len: f32) -> f32 {
    let u = (s.min(len - s) / 2.5).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// Strands alternate over and under. A short break in the rear strand preserves
/// the crossing at bitmap sizes instead of merging both into a solid ladder.
fn weave(walk: &Walk, size: f32, spacing: f32, braid: bool, variant: u32) -> Vec<Vec<P>> {
    let strands = if braid { 3 } else { 2 };
    let period = spacing * 1.5 + size.abs() * 6.0;
    let mut lines = clasps(walk);
    for strand in 0..strands {
        let phase = strand as f32 * std::f32::consts::TAU / strands as f32;
        let mut segment = Vec::new();
        for s in walk.samples() {
            let theta =
                s * std::f32::consts::TAU / period + (variant % 2) as f32 * std::f32::consts::PI;
            let height = (theta + phase).sin();
            let depth = (theta + phase).cos();
            let hidden = (0..strands).filter(|&k| k != strand).any(|k| {
                let other = theta + k as f32 * std::f32::consts::TAU / strands as f32;
                depth < other.cos() && ((height - other.sin()) * size).abs() < 1.1
            });
            if hidden && s > END && s < walk.len() - END {
                if !segment.is_empty() {
                    lines.push(std::mem::take(&mut segment));
                }
            } else {
                let (p, t) = walk.frame(s);
                segment.push(place(
                    p,
                    t,
                    normal(t),
                    0.0,
                    height * size * envelope(s, walk.len()),
                ));
            }
        }
        if !segment.is_empty() {
            lines.push(segment);
        }
    }
    lines
}

/// A dashed copy of the path: `fill` of every `step` pixels drawn, starting at one end
/// and always reaching the other.
fn dashes(walk: &Walk, step: f32, fill: f32) -> Vec<Vec<P>> {
    let len = walk.len();
    // Sampling lights both end pixels, so a dash is a pixel shorter than it looks.
    let on = (step * fill - 1.0).max(0.0);
    let mut out = Vec::new();
    let mut s = 0.0;
    while s < len {
        let end = (s + on).min(len);
        out.push(vec![walk.at(s).0, walk.at(end).0]);
        s += step.max(1.0);
    }
    out.push(vec![walk.at((len - 0.5).max(0.0)).0, walk.at(len).0]);
    out
}

/// A pixel of thread at each end, so a style drawn in pieces still joins its letters.
fn clasps(walk: &Walk) -> Vec<Vec<P>> {
    let len = walk.len();
    vec![
        vec![walk.at(0.0).0, walk.at(1.0_f32.min(len)).0],
        vec![walk.at((len - 1.0).max(0.0)).0, walk.at(len).0],
    ]
}

/// A circuit trace between the path's ends: along the longer axis, a square turn at
/// `turn` of the way, across, and on; a straight run detours two pixels aside instead.
/// Corners are cut at 45 degrees when `chamfer`. Returns the route and its corners.
fn trace(walk: &Walk, side: f32, turn: f32, chamfer: bool, rng: &mut Rng) -> (Vec<P>, Vec<P>) {
    let (a, b) = (walk.at(0.0).0, walk.at(walk.len()).0);
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    // A curved path: square steps through points six pixels apart along it.
    if walk.len() > 1.15 * dx.hypot(dy) + 0.5 {
        let n = (walk.len() / 6.0).round().max(2.0) as usize;
        let points: Vec<P> = (0..=n)
            .map(|i| walk.at(walk.len() * i as f32 / n as f32).0)
            .collect();
        let mut route = vec![a];
        let mut corners = Vec::new();
        for (i, w) in points.windows(2).enumerate() {
            let (p, q) = (w[0], w[1]);
            let corner = if i % 2 == 0 {
                [q[0], p[1]]
            } else {
                [p[0], q[1]]
            };
            route.push(corner);
            route.push(q);
            if i % 2 == 1 {
                corners.push(corner);
            }
        }
        return (route, corners);
    }
    let flat = dx.abs() >= dy.abs();
    let corners: Vec<P> = if (if flat { dy } else { dx }).abs() < 1.0 {
        // Straight: a detour centred on the Turn control, with small variant offsets.
        let centre = (turn + (rng.unit() - 0.5) * 0.1).clamp(0.25, 0.75);
        let (u0, u1) = (centre - 0.15, centre + 0.15);
        let (out, along) = if flat {
            ([0.0, 2.0 * side], dx)
        } else {
            ([2.0 * side, 0.0], dy)
        };
        let at = |u: f32| {
            if flat {
                [a[0] + along * u, a[1]]
            } else {
                [a[0], a[1] + along * u]
            }
        };
        let (p, q) = (at(u0), at(u1));
        vec![
            p,
            [p[0] + out[0], p[1] + out[1]],
            [q[0] + out[0], q[1] + out[1]],
            q,
        ]
    } else {
        let u = (turn + (rng.unit() - 0.5) * 0.2).clamp(0.15, 0.85);
        if flat {
            vec![[a[0] + dx * u, a[1]], [a[0] + dx * u, b[1]]]
        } else {
            vec![[a[0], a[1] + dy * u], [b[0], a[1] + dy * u]]
        }
    };
    let mut route = vec![a];
    let points: Vec<P> = std::iter::once(a)
        .chain(corners.iter().copied())
        .chain([b])
        .collect();
    for i in 1..points.len() - 1 {
        let (p, c, q) = (points[i - 1], points[i], points[i + 1]);
        if chamfer {
            let cut = |from: P, k: f32| {
                let d = ((from[0] - c[0]).powi(2) + (from[1] - c[1]).powi(2))
                    .sqrt()
                    .max(1e-3);
                let k = k.min(d / 2.0);
                [
                    c[0] + (from[0] - c[0]) / d * k,
                    c[1] + (from[1] - c[1]) / d * k,
                ]
            };
            route.push(cut(p, 1.5));
            route.push(cut(q, 1.5));
        } else {
            route.push(c);
        }
    }
    route.push(b);
    (route, corners)
}

/// The left-hand normal of a unit tangent (pixels, y down).
fn normal(t: P) -> P {
    [t[1], -t[0]]
}

/// A polyline measured along its length.
struct Walk {
    points: Vec<P>,
    at: Vec<f32>,
}

impl Walk {
    fn new(path: &[P]) -> Self {
        let mut points: Vec<P> = Vec::new();
        let mut at = Vec::new();
        let mut total = 0.0;
        for &p in path {
            if let Some(&q) = points.last() {
                let d = ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt();
                if d < 1e-4 {
                    continue;
                }
                total += d;
            }
            points.push(p);
            at.push(total);
        }
        Self { points, at }
    }
    fn len(&self) -> f32 {
        self.at.last().copied().unwrap_or(0.0)
    }
    /// The point `s` pixels along, and the unit tangent there.
    fn at(&self, s: f32) -> (P, P) {
        let Some(&first) = self.points.first() else {
            return ([0.0, 0.0], [1.0, 0.0]);
        };
        if self.points.len() == 1 {
            return (first, [1.0, 0.0]);
        }
        let s = s.clamp(0.0, self.len());
        let i = self
            .at
            .partition_point(|&a| a <= s)
            .clamp(1, self.points.len() - 1);
        let (p, q) = (self.points[i - 1], self.points[i]);
        let d = self.at[i] - self.at[i - 1];
        let t = [(q[0] - p[0]) / d, (q[1] - p[1]) / d];
        let u = s - self.at[i - 1];
        ([p[0] + t[0] * u, p[1] + t[1] * u], t)
    }
    /// Average the direction over a small neighbourhood so ornaments do not flip
    /// at the segment boundaries of a sampled curve.
    fn frame(&self, s: f32) -> (P, P) {
        let p = self.at(s).0;
        let a = self.at((s - 0.75).max(0.0)).0;
        let b = self.at((s + 0.75).min(self.len())).0;
        let d = (b[0] - a[0]).hypot(b[1] - a[1]);
        if d < 1e-4 {
            return self.at(s);
        }
        (p, [(b[0] - a[0]) / d, (b[1] - a[1]) / d])
    }
    /// Distances along the path every half pixel, both ends included.
    fn samples(&self) -> impl Iterator<Item = f32> {
        let len = self.len();
        let n = (len * 2.0).ceil().max(1.0) as usize;
        (0..=n).map(move |i| len * i as f32 / n as f32)
    }
}

/// A stem wave with slowly varying phase and quiet endpoints.
struct Wave {
    len: f32,
    half_waves: f32,
    amplitude: f32,
    phase: f32,
    harmonic: f32,
}

impl Wave {
    /// A wave `amplitude` pixels to one side (its sign), in half-waves near `half_wave` long.
    fn new(len: f32, amplitude: f32, half_wave: f32) -> Self {
        Self {
            len,
            half_waves: (len / half_wave.max(1.0)).round().max(1.0),
            amplitude: if len >= 6.0 { amplitude } else { 0.0 },
            phase: 0.0,
            harmonic: 0.0,
        }
    }
    fn seeded(len: f32, amplitude: f32, half_wave: f32, rng: &mut Rng) -> Self {
        let mut wave = Self::new(len, amplitude, half_wave * (0.8 + rng.unit() * 0.45));
        wave.phase = (rng.unit() - 0.5) * 2.4;
        wave.harmonic = 0.08 + rng.unit() * 0.25;
        wave
    }
    fn offset(&self, s: f32) -> f32 {
        if self.len <= 0.0 {
            return 0.0;
        }
        let phase = std::f32::consts::PI * self.half_waves * s / self.len;
        let drift = 0.3 * (s * 0.19).sin() * (std::f32::consts::PI * s / self.len).sin();
        let bend = self.phase * (std::f32::consts::PI * s / self.len).sin();
        let main = (phase + drift + bend).sin();
        let secondary = (phase * 1.7 + bend).sin();
        self.amplitude
            * ((1.0 - self.harmonic) * main + self.harmonic * secondary)
            * envelope(s, self.len)
    }
    fn at(&self, walk: &Walk, s: f32) -> P {
        let ([x, y], t) = walk.frame(s);
        let (n, o) = (normal(t), self.offset(s));
        [x + n[0] * o, y + n[1] * o]
    }
}

fn bolt(walk: &Walk, side: f32, jag: f32, gap: f32, fork: bool, rng: &mut Rng) -> Vec<Vec<P>> {
    let len = walk.len();
    if len < 5.0 {
        return vec![walk.points.clone()];
    }
    let segments = (len / (gap.max(1.0) * 1.35)).round().max(2.0) as usize;
    let mut kinks = Vec::with_capacity(segments + 1);
    for i in 0..=segments {
        let jitter = if i == 0 || i == segments {
            0.0
        } else {
            (rng.unit() - 0.5) * 0.5
        };
        let s = len * (i as f32 + jitter) / segments as f32;
        let ([x, y], t) = walk.at(s);
        if i == 0 || i == segments {
            kinks.push([x, y]);
            continue;
        }
        let out = if i % 2 == 1 { side } else { -side };
        let n = normal(t);
        let reach = out * jag * (0.7 + rng.unit() * 0.6);
        kinks.push([x + n[0] * reach, y + n[1] * reach]);
    }
    let mut out = vec![kinks.clone()];
    if fork && len >= 9.0 && segments >= 3 {
        let k = segments / 2;
        let base = kinks[k];
        let (_, t) = walk.at(len * k as f32 / segments as f32);
        let n = normal(t);
        let away = if k % 2 == 1 { side } else { -side };
        let a = [
            base[0] + t[0] * 1.5 + n[0] * away * 1.3,
            base[1] + t[1] * 1.5 + n[1] * away * 1.3,
        ];
        let b = [
            a[0] + t[0] * 1.2 + n[0] * away * 0.3,
            a[1] + t[1] * 1.2 + n[1] * away * 0.3,
        ];
        out.push(vec![base, a, b]);
    }
    out
}

/// splitmix64 over relative geometry: moving a path must not redesign its marks.
struct Rng(u64);

impl Rng {
    fn new(variant: u32, path: &[P]) -> Self {
        let origin = path.first().copied().unwrap_or([0.0, 0.0]);
        let ends = path
            .iter()
            .flat_map(|p| [p[0] - origin[0], p[1] - origin[1]])
            .fold(u64::from(variant), |h, v| {
                (h ^ u64::from((v * 64.0).round() as i32 as u32)).rotate_left(17)
            });
        Self(ends)
    }
    /// The next number in [0, 1).
    fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visuals::LaceStyles;
    #[test]
    fn procedural_seeds_produce_distinct_geometry_beyond_four_looks() {
        use std::collections::BTreeSet;
        for style in [LaceStyle::Vine, LaceStyle::Leaves, LaceStyle::Roots] {
            let shape = LaceStyles::default_of(style).shape();
            for role in 0..3 {
                let make = |seed| match role {
                    0 => styled(&[[0.5, 6.5], [176.5, 6.5]], style, seed, shape),
                    1 => divider(176.0, 16.0, style, seed, shape),
                    _ => flourish([8.0, 16.0], 5.0, style, seed, shape, Default::default()),
                };
                let mut forms = BTreeSet::new();
                for seed in 1..=64 {
                    let sprite = make(seed);
                    assert_eq!(sprite, make(seed), "stable {style:?} / {role}");
                    forms.insert((sprite.origin, sprite.width, sprite.height, sprite.coverage));
                }
                assert!(
                    forms.len() >= 56,
                    "{style:?} / {role}: {} forms",
                    forms.len()
                );
            }
        }
    }

    #[test]
    fn seeded_dividers_keep_both_endpoints_and_fit_the_blank_row() {
        for style in LaceStyle::ALL {
            let shape = LaceStyles::default_of(style).shape();
            for width in [24.0, 48.0, 176.0] {
                for seed in 1..=64 {
                    let rule = divider(width, 16.0, style, seed, shape);
                    assert!(
                        rule.lit(0, 8) && rule.lit(width as i32 - 1, 8),
                        "{style:?} / {width} / {seed}"
                    );
                    assert!(
                        lit(&rule)
                            .iter()
                            .all(|&(x, y)| x >= -1 && x <= width as i32 && (-1..=16).contains(&y)),
                        "{style:?} / {width} / {seed} escaped its row"
                    );
                }
            }
        }
    }

    #[test]
    #[ignore = "Exports seed variations with the production rasterizer"]
    fn export_seed_review_sheet() {
        use crate::{
            framebuffer::ScreenMapping,
            graphics::{DrawList, FontEngine},
            raster::Rasterizer,
        };
        use std::{io::Write, sync::Arc};
        let (w, h) = (1200, 1000);
        let mut draws = DrawList::default();
        draws.reset(0xfaf8f0);
        let mut font = FontEngine::new(16.0);
        font.draw_string(
            &mut draws,
            w,
            h,
            16,
            12,
            "Same styles and controls; seeds 1-8. Stroke / divider / flourish, 2x",
            0x39342d,
        );
        for (column, style) in [LaceStyle::Vine, LaceStyle::Leaves, LaceStyle::Roots]
            .into_iter()
            .enumerate()
        {
            let x = 16 + column * 396;
            let shape = LaceStyles::default_of(style).shape();
            font.draw_string(&mut draws, w, h, x, 40, style.name(), 0x39342d);
            for seed in 1..=8 {
                let y = 72 + (seed as usize - 1) * 114;
                font.draw_string(&mut draws, w, h, x, y, &format!("{seed:02}"), 0x8b7860);
                for (dx, dy, sprite) in [
                    (
                        0.0,
                        24.0,
                        styled(&[[0.5, 6.5], [148.5, 6.5]], style, seed, shape),
                    ),
                    (0.0, 64.0, divider(148.0, 16.0, style, seed, shape)),
                    (
                        310.0,
                        56.0,
                        flourish([8.0, 16.0], 5.0, style, seed, shape, Default::default()),
                    ),
                ] {
                    let sprite = Arc::new(sprite);
                    let glyph = font.sprite_glyph(&sprite);
                    draws.push(
                        [
                            x as f32 + dx,
                            y as f32 + dy,
                            sprite.width as f32 * 2.0,
                            sprite.height as f32 * 2.0,
                        ],
                        [w as f32, h as f32],
                        0x50613c,
                        Some(glyph),
                    );
                }
            }
        }
        let mut raster = Rasterizer::default();
        let bytes = raster
            .render(
                &draws,
                w as u32,
                h as u32,
                ScreenMapping::new((w as u32, h as u32), None),
            )
            .unwrap();
        let path = std::env::var_os("TEXTED_SEED_SHEET")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join("suviy-seeds.ppm"));
        let mut file = std::fs::File::create(path).unwrap();
        write!(file, "P6\n{w} {h}\n255\n").unwrap();
        file.write_all(bytes).unwrap();
    }
    #[test]
    #[ignore = "Exports a procedural-pattern contact sheet for visual review"]
    fn export_pattern_review_sheet() {
        use crate::{
            framebuffer::ScreenMapping,
            graphics::{DrawList, FontEngine},
            raster::Rasterizer,
        };
        use std::{io::Write, sync::Arc};
        let (w, h) = (1120, 1172);
        let mut draws = DrawList::default();
        draws.reset(0x17191d);
        let mut font = FontEngine::new(16.0);
        let palette = crate::appearance::Theme::ModernDark.palette();
        for (x, text) in [
            (16, "Style"),
            (150, "Stroke / 2x"),
            (532, "Divider / 2x"),
            (930, "Flourish / 3x"),
        ] {
            font.draw_string(&mut draws, w, h, x, 16, text, 0xc5c9cd);
        }
        for (i, style) in LaceStyle::ALL.into_iter().enumerate() {
            let y = 56 + i * 84;
            let look = LaceStyles::default_of(style);
            let color = look.colour.resolve(&palette);
            font.draw_string(&mut draws, w, h, 16, y + 16, style.name(), 0xc5c9cd);
            for (x, sprite, scale) in [
                (
                    150,
                    styled(&[[0.5, 0.5], [176.5, 0.5]], style, 0, look.shape()),
                    2.0,
                ),
                (532, divider(176.0, 16.0, style, 0, look.shape()), 2.0),
                (
                    958,
                    flourish([8.0, 16.0], 5.0, style, 0, look.shape(), Default::default()),
                    3.0,
                ),
            ] {
                let sprite = Arc::new(sprite);
                let glyph = font.sprite_glyph(&sprite);
                let sh = sprite.height as f32 * scale;
                draws.push(
                    [
                        x as f32,
                        y as f32 + 32.0 - sh / 2.0,
                        sprite.width as f32 * scale,
                        sh,
                    ],
                    [w as f32, h as f32],
                    color,
                    Some(glyph),
                );
            }
            for (j, path) in [
                vec![[0.5, 0.5], [16.5, 0.5]],
                vec![[0.5, 0.5], [4.5, -2.5], [10.5, -2.5], [16.5, 2.5]],
                vec![[0.5, 0.5], [2.5, 12.5]],
            ]
            .into_iter()
            .enumerate()
            {
                let sprite = Arc::new(styled(&path, style, 1, look.shape()));
                let glyph = font.sprite_glyph(&sprite);
                draws.push(
                    [
                        150.0 + j as f32 * 50.0,
                        y as f32 + 57.0,
                        sprite.width as f32,
                        sprite.height as f32,
                    ],
                    [w as f32, h as f32],
                    color,
                    Some(glyph),
                );
            }
        }
        let mut raster = Rasterizer::default();
        let bytes = raster
            .render(
                &draws,
                w as u32,
                h as u32,
                ScreenMapping::new((w as u32, h as u32), None),
            )
            .unwrap();
        let path = std::env::var_os("TEXTED_PATTERN_SHEET")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join("texted-pattern-sheet.ppm"));
        let mut file = std::fs::File::create(&path).unwrap();
        write!(file, "P6\n{w} {h}\n255\n").unwrap();
        file.write_all(bytes).unwrap();
        println!("Pattern review: {}", path.display());
    }

    /// `styled` with the style's default shape.
    fn dress(path: &[P], style: LaceStyle, variant: u32) -> Sprite {
        styled(path, style, variant, LaceStyles::default_of(style).shape())
    }

    /// A sixteen-pixel horizontal path through pixel row 6.
    const LONG: [P; 2] = [[0.5, 6.5], [16.5, 6.5]];
    /// Every style but Lines.
    const STYLED: [LaceStyle; 12] = {
        let mut out = [LaceStyle::Vine; 12];
        let mut i = 0;
        while i < 12 {
            out[i] = LaceStyle::ALL[i + 1];
            i += 1;
        }
        out
    };

    fn lit(s: &Sprite) -> Vec<(i32, i32)> {
        let mut out = Vec::new();
        for y in 0..s.height as i32 {
            for x in 0..s.width as i32 {
                if s.coverage[(y as u32 * s.width + x as u32) as usize] != 0 {
                    out.push((x + s.origin[0], y + s.origin[1]));
                }
            }
        }
        out
    }

    #[test]
    fn every_style_still_joins_both_ends() {
        for style in LaceStyle::ALL {
            for variant in 0..REVIEW_SEEDS {
                let s = dress(&LONG, style, variant);
                assert!(s.lit(0, 6) && s.lit(16, 6), "{style:?} {variant}");
            }
        }
    }

    #[test]
    fn short_paths_stay_plain_lines() {
        let short = [[3.5, 6.5], [5.5, 6.5]];
        let plain = dress(&short, LaceStyle::Lines, 0);
        for style in STYLED {
            for variant in 0..REVIEW_SEEDS {
                assert_eq!(dress(&short, style, variant), plain, "{style:?}");
            }
        }
    }

    #[test]
    fn styles_repeat_exactly_and_variants_differ() {
        let plain = dress(&LONG, LaceStyle::Lines, 0);
        for style in STYLED {
            assert_eq!(dress(&LONG, style, 2), dress(&LONG, style, 2));
            let looks: Vec<Sprite> = (0..REVIEW_SEEDS).map(|v| dress(&LONG, style, v)).collect();
            assert!(
                looks.iter().all(|s| *s != plain),
                "{style:?} is a plain line"
            );
            assert!(
                looks.iter().any(|s| *s != looks[0]),
                "{style:?} has one look"
            );
        }
    }

    #[test]
    fn decorations_stay_within_four_pixels_of_the_path() {
        for style in STYLED {
            for variant in 0..REVIEW_SEEDS {
                for (x, y) in lit(&dress(&LONG, style, variant)) {
                    assert!(
                        (-1..=17).contains(&x) && (2..=10).contains(&y),
                        "{style:?} {x},{y}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_vine_waves_and_curls_off_the_straight_line() {
        let off = lit(&dress(&LONG, LaceStyle::Vine, 0))
            .into_iter()
            .filter(|&(x, y)| (3..=13).contains(&x) && y != 6)
            .count();
        assert!(off >= 6, "{off} pixels off the line");
    }

    #[test]
    fn leaves_form_bodies_on_both_sides_of_the_stem() {
        for variant in 0..REVIEW_SEEDS {
            let leaves = off_line(&dress(&LONG, LaceStyle::Leaves, variant));
            assert!(leaves.len() >= 8, "{leaves:?}");
            assert!(leaves.iter().any(|p| p.1 <= 4));
            assert!(leaves.iter().any(|p| p.1 >= 8));
        }
    }

    #[test]
    fn moving_a_pattern_preserves_its_pixel_contours() {
        let paths = [
            LONG.to_vec(),
            vec![[0.5, 1.5], [4.5, -2.5], [11.5, -1.5], [18.5, 4.5]],
        ];
        for style in LaceStyle::ALL {
            for variant in 0..REVIEW_SEEDS {
                for path in &paths {
                    let moved: Vec<_> = path.iter().map(|p| [p[0] + 113.0, p[1] - 57.0]).collect();
                    let original = lit(&dress(path, style, variant));
                    let shifted: Vec<_> = lit(&dress(&moved, style, variant))
                        .into_iter()
                        .map(|(x, y)| (x - 113, y + 57))
                        .collect();
                    assert_eq!(original, shifted, "{style:?} {variant}");
                }
            }
        }
    }

    #[test]
    fn every_shape_control_changes_the_rendered_pattern() {
        let path = [[0.5, 6.5], [64.5, 6.5]];
        for style in STYLED {
            for (i, param) in style.params().into_iter().enumerate() {
                let Some(param) = param else {
                    continue;
                };
                let mut low = LaceStyles::default_of(style).shape();
                let mut high = low;
                low[i] = param.low;
                high[i] = param.high;
                assert_ne!(
                    styled(&path, style, 0, low),
                    styled(&path, style, 0, high),
                    "{style:?}: {}",
                    param.title
                );
            }
        }
    }

    #[test]
    fn shape_extremes_keep_connections_attached_in_every_direction() {
        for style in STYLED {
            for high in [false, true] {
                let shape = style
                    .params()
                    .map(|p| p.map_or(0.0, |p| if high { p.high } else { p.low }));
                for end in [[5.5, 0.5], [24.5, 0.5], [0.5, 24.5], [-16.5, -8.5]] {
                    let path = [[0.5, 0.5], end];
                    for variant in 0..REVIEW_SEEDS {
                        let sprite = styled(&path, style, variant, shape);
                        assert!(sprite.lit(0, 0), "{style:?} start");
                        assert!(
                            sprite.lit(end[0].floor() as i32, end[1].floor() as i32),
                            "{style:?} end"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn unthreaded_beads_have_clear_space_between_them() {
        let path = [[0.5, 6.5], [96.5, 6.5]];
        for size in [0.5, 1.0, 2.0] {
            let sprite = styled(&path, LaceStyle::Beads, 0, [size, 2.0, 0.0]);
            let pixels = lit(&sprite);
            let empty_columns = (3..94)
                .filter(|x| !pixels.iter().any(|p| p.0 == *x))
                .count();
            assert!(
                empty_columns >= 10,
                "size {size}: {empty_columns} empty columns"
            );
        }
    }

    #[test]
    fn thorns_point_out_on_both_sides_of_a_straight_stem() {
        let s = dress(&LONG, LaceStyle::Thorns, 0);
        assert!((0..=16).all(|x| s.lit(x, 6)), "the stem stays straight");
        let pixels = lit(&s);
        assert!(pixels.iter().any(|p| p.1 < 6) && pixels.iter().any(|p| p.1 > 6));
    }

    #[test]
    fn lightning_zigzags_to_both_sides() {
        let pixels = lit(&dress(&LONG, LaceStyle::Lightning, 1));
        assert!(pixels.iter().any(|p| p.1 <= 5) && pixels.iter().any(|p| p.1 >= 7));
        // The straight line's middle is mostly left behind.
        let on_line = (4..=12).filter(|&x| pixels.contains(&(x, 6))).count();
        assert!(on_line <= 6, "{on_line} of 9 middle pixels on the line");
    }

    #[test]
    fn shape_settings_change_the_shapes() {
        let plain = dress(&LONG, LaceStyle::Lines, 0);
        let count = |s: &Sprite| lit(s).len();
        let reach = |s: &Sprite| lit(s).iter().map(|p| (p.1 - 6).abs()).max().unwrap();
        // A vine without a wave or curls is the plain line.
        assert_eq!(styled(&LONG, LaceStyle::Vine, 0, [0.0, 6.0, 0.0]), plain);
        assert!(reach(&styled(&LONG, LaceStyle::Vine, 0, [2.0, 6.0, 0.0])) >= 2);
        // Longer thorns reach farther; a wider gap grows fewer leaves.
        let thorns = |len| styled(&LONG, LaceStyle::Thorns, 0, [len, 3.0, 0.5]);
        assert!(reach(&thorns(3.5)) > reach(&thorns(1.0)));
        // A full branch gives spacing enough room to affect the number of leaves;
        // a short ligature can have equal pixel counts after collision rejection.
        let leaves = |gap| {
            styled(
                &[[0.5, 6.5], [64.5, 6.5]],
                LaceStyle::Leaves,
                0,
                [2.5, gap, 1.0],
            )
        };
        assert!(
            count(&leaves(8.0)) < count(&leaves(3.0)),
            "sparse {} dense {}",
            count(&leaves(8.0)),
            count(&leaves(3.0))
        );
        // A bolt without forks has less ink, and a smaller jag stays closer to the line.
        let bolt = |jag, forks| styled(&LONG, LaceStyle::Lightning, 1, [jag, 3.0, forks]);
        assert!(count(&bolt(1.25, 0.0)) < count(&bolt(1.25, 1.0)));
        assert!(reach(&bolt(0.5, 0.0)) <= reach(&bolt(2.5, 0.0)));
    }

    /// Pixels off the horizontal line `LONG` runs along.
    fn off_line(s: &Sprite) -> Vec<(i32, i32)> {
        lit(s).into_iter().filter(|p| p.1 != 6).collect()
    }

    #[test]
    fn stitches_cross_both_sides_over_a_running_stitch() {
        let s = dress(&LONG, LaceStyle::Stitch, 0);
        let off = off_line(&s);
        assert!(off.iter().any(|p| p.1 < 6) && off.iter().any(|p| p.1 > 6));
        let on_line = (0..=16).filter(|&x| s.lit(x, 6)).count();
        assert!(on_line < 17, "the running stitch leaves gaps");
        let full = styled(&LONG, LaceStyle::Stitch, 0, [1.5, 3.0, 1.0]);
        assert!((0..=16).all(|x| full.lit(x, 6)), "a full thread is solid");
    }

    #[test]
    fn a_circuit_turns_square_and_drops_vias_at_the_corners() {
        let diagonal = [[0.5, 0.5], [14.5, 10.5]];
        let pixels = lit(&styled(&diagonal, LaceStyle::Circuit, 0, [1.0, 0.5, 0.0]));
        // Square turns: along the start's row to the turn, down it, along the end's row.
        let turn = (4..11)
            .find(|&x| (2..9).all(|y| pixels.contains(&(x, y))))
            .expect("a vertical run");
        assert!((0..turn).all(|x| pixels.contains(&(x, 0))), "{pixels:?}");
        assert!((turn..=14).all(|x| pixels.contains(&(x, 10))), "{pixels:?}");
        // A via fills the pixels round a corner.
        let via = (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dy| (turn + dx, dy)))
            .filter(|p| pixels.contains(p))
            .count();
        assert!(via >= 5, "{via} pixels round the corner");
        // A straight trace detours, so its looks differ.
        let straight = dress(&LONG, LaceStyle::Circuit, 0);
        assert!(!off_line(&straight).is_empty());
    }

    #[test]
    fn beads_sit_on_a_thread() {
        let beads = dress(&LONG, LaceStyle::Beads, 0);
        let off = off_line(&beads);
        assert!(
            off.iter().any(|p| p.1 < 6) && off.iter().any(|p| p.1 > 6),
            "round beads"
        );
        assert!((0..=16).all(|x| beads.lit(x, 6)), "the thread");
        let bare = styled(&LONG, LaceStyle::Beads, 0, [1.0, 3.0, 0.0]);
        assert!(
            (0..=16).filter(|&x| bare.lit(x, 6)).count() < 17,
            "no thread between beads"
        );
    }

    #[test]
    fn a_rope_has_two_strands() {
        let pixels = lit(&dress(&LONG, LaceStyle::Rope, 0));
        // Where the strands part, a column has ink above and below the line.
        let parted = (1..16).filter(|&x| pixels.contains(&(x, 5)) && pixels.contains(&(x, 7)));
        assert!(parted.count() >= 4);
    }

    #[test]
    fn barbed_wire_is_a_solid_wire_with_barbs_on_both_sides() {
        let s = dress(&LONG, LaceStyle::Barbed, 0);
        assert!((0..=16).all(|x| s.lit(x, 6)));
        let off = off_line(&s);
        assert!(off.iter().any(|p| p.1 < 6) && off.iter().any(|p| p.1 > 6));
    }

    #[test]
    fn roots_branch_to_both_sides() {
        let off = off_line(&dress(&LONG, LaceStyle::Roots, 0));
        assert!(
            off.iter().any(|p| p.1 <= 4) && off.iter().any(|p| p.1 >= 8),
            "{off:?}"
        );
    }

    #[test]
    fn sparks_are_plus_shaped_stars() {
        let s = dress(&LONG, LaceStyle::Sparks, 0);
        let star = lit(&s)
            .into_iter()
            .any(|(x, y)| s.lit(x - 1, y) && s.lit(x + 1, y) && s.lit(x, y - 1) && s.lit(x, y + 1));
        assert!(star);
    }

    #[test]
    fn flames_rise_above_a_level_stroke() {
        let off = off_line(&dress(&LONG, LaceStyle::Flame, 0));
        assert!(off.len() >= 4);
        assert!(off.iter().all(|p| p.1 < 6), "{off:?}");
    }

    #[test]
    fn dividers_span_their_width_with_an_open_centre_motif() {
        for style in LaceStyle::ALL {
            let shape = LaceStyles::default_of(style).shape();
            let d = divider(48.0, 16.0, style, 1, shape);
            assert!(d.lit(0, 8) && d.lit(47, 8), "{style:?} spans the row");
            let centre: Vec<_> = lit(&d)
                .into_iter()
                .filter(|p| (21..=27).contains(&p.0))
                .collect();
            assert!(
                centre.iter().any(|p| p.1 <= 6) && centre.iter().any(|p| p.1 >= 10),
                "{style:?} has a focal motif"
            );
            // Both sides stop clear of the motif; no busy rule through its counter.
            assert!(
                (4..=12).all(|y| !d.lit(20, y) && !d.lit(28, y)),
                "{style:?} has breathing room"
            );
            assert!(
                (22..=26).any(|x| (7..=9).any(|y| !d.lit(x, y))),
                "{style:?} keeps an open counter"
            );
            assert!(
                lit(&d).iter().all(|p| (2..=14).contains(&p.1)),
                "{style:?} stays in its row"
            );
        }
    }

    #[test]
    fn flourishes_keep_their_attachment_and_bounds_across_seeds_and_traits() {
        for style in LaceStyle::ALL {
            let shape = LaceStyles::default_of(style).shape();
            for seed in 0..64 {
                let art = flourish([8.0, 16.0], 5.0, style, seed, shape, Default::default());
                assert!(art.lit(2, 5), "{style:?} / {seed} detached");
                assert!(
                    lit(&art)
                        .iter()
                        .all(|&(x, y)| (-6..=37).contains(&x) && (-20..=11).contains(&y)),
                    "{style:?} / {seed} outside ornament bounds: {:?}",
                    lit(&art)
                        .into_iter()
                        .filter(|&(x, y)| !(-6..=37).contains(&x) || !(-20..=11).contains(&y))
                        .collect::<Vec<_>>()
                );
            }
        }
    }
    #[test]
    fn a_flourish_rises_into_the_row_above_and_curls_right() {
        for style in LaceStyle::ALL {
            let shape = LaceStyles::default_of(style).shape();
            let f = lit(&flourish(
                [8.0, 16.0],
                5.0,
                style,
                0,
                shape,
                Default::default(),
            ));
            assert!(f.iter().any(|p| p.1 <= -8), "{style:?} reaches up");
            assert!(
                f.iter().any(|p| p.0 >= 16),
                "{style:?} curls over the next letters"
            );
            assert!(
                f.iter().all(|p| p.0 >= -1 && p.1 >= -17),
                "{style:?} stays in view"
            );
            assert!(f.contains(&(2, 5)), "{style:?} starts at the letter's top");
        }
    }

    #[test]
    fn truncating_keeps_the_start_of_a_path() {
        let path = [[0.0, 0.0], [4.0, 0.0], [4.0, 4.0]];
        assert_eq!(truncate(&path, 0.25), [[0.0, 0.0], [2.0, 0.0]]);
        assert_eq!(truncate(&path, 0.75), [[0.0, 0.0], [4.0, 0.0], [4.0, 2.0]]);
        assert_eq!(truncate(&path, 1.0), path);
    }

    #[test]
    fn letters_steer_styles_to_their_shapes() {
        use crate::lace::table::Shape;
        let round = Shape {
            round: 0.9,
            straight: 0.1,
            ..Default::default()
        };
        let sharp = Shape {
            sharp: 0.9,
            straight: 0.1,
            ..Default::default()
        };
        let straight = Shape {
            straight: 1.0,
            ..Default::default()
        };
        let a = affinity;
        assert!(a(LaceStyle::Vine, round, round) > a(LaceStyle::Vine, sharp, sharp));
        assert!(a(LaceStyle::Leaves, round, round) > a(LaceStyle::Leaves, straight, straight));
        assert!(a(LaceStyle::Thorns, sharp, sharp) > a(LaceStyle::Thorns, round, round));
        assert!(a(LaceStyle::Barbed, sharp, sharp) > a(LaceStyle::Barbed, round, round));
        assert!(a(LaceStyle::Circuit, straight, straight) > a(LaceStyle::Circuit, round, round));
        let tall = Shape {
            ascender: true,
            ..straight
        };
        assert!(a(LaceStyle::Flame, tall, straight) > a(LaceStyle::Flame, straight, straight));
        let tail = Shape {
            descender: true,
            ..round
        };
        assert!(a(LaceStyle::Roots, tail, round) > a(LaceStyle::Roots, round, round));
        assert_eq!(a(LaceStyle::Lines, round, sharp), 1.0);
        for style in LaceStyle::ALL {
            for (x, y) in [(round, sharp), (tall, tail), (straight, straight)] {
                assert!(a(style, x, y) > 0.0, "{style:?} never vanishes");
            }
        }
    }

    #[test]
    fn a_vertical_path_decorates_sideways() {
        let down = [[4.5, 0.5], [4.5, 14.5]];
        for style in STYLED {
            let pixels = lit(&dress(&down, style, 0));
            assert!(pixels.iter().any(|p| p.0 != 4), "{style:?}");
            assert!(
                pixels.contains(&(4, 0)) && pixels.contains(&(4, 14)),
                "{style:?}"
            );
        }
    }
}
