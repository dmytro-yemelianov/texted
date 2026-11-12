//! Lace styles: a connection's path dressed as a vine, leaves, thorns or lightning,
//! in font pixels so it keeps the bitmap faces' look.
//!
//! Decorations stay clear of a path's two ends, where it joins its letters, and a
//! path too short to carry one stays a plain line. A style is a pure function of
//! the path and a variant, so a connection looks the same on every frame.

use super::sprite::Sprite;
use super::table::Shape;
use crate::visuals::LaceStyle;

/// How many looks each style has for one path; a connection's place picks one.
pub const VARIANTS: u8 = 4;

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
        LaceStyle::Lightning | LaceStyle::Sparks => 0.3 + 1.2 * sharp + 0.6 * straight,
        LaceStyle::Circuit => 0.2 + 2.0 * straight,
        LaceStyle::Stitch | LaceStyle::Beads | LaceStyle::Rope => 0.5 + 1.0 * straight,
        LaceStyle::Flame => 0.4 + 1.4 * tall + 0.4 * straight,
    };
    f.clamp(0.1, 2.5)
}

/// A divider rule `width` pixels long across the middle of a `height`-pixel row, dressed
/// in `style`, with a small diamond at its centre.
pub fn divider(width: f32, height: f32, style: LaceStyle, variant: u8, shape: [f32; 3]) -> Sprite {
    let y = (height / 2.0).floor() + 0.5;
    let rule = [[0.5, y], [width - 0.5, y]];
    let mut s = styled(&rule, style, variant, shape);
    let c = [width / 2.0, y];
    let diamond = vec![
        [c[0] - 3.0, c[1]],
        [c[0], c[1] - 3.0],
        [c[0] + 3.0, c[1]],
        [c[0], c[1] + 3.0],
    ];
    let motif = super::sprite::paint(&[], &[diamond]);
    merge(&mut s, &motif);
    s
}

/// A flourish from a letter's top, `height` pixels into the row above, curling right
/// over about two and a half cells of `cell` pixels; dressed in `style`. Pixels are in
/// the letter's cell, so the rise has negative y.
pub fn flourish(
    cell: [f32; 2],
    x_top: f32,
    style: LaceStyle,
    variant: u8,
    shape: [f32; 3],
) -> Sprite {
    let (w, h) = (cell[0], cell[1]);
    let start = [w * 0.35, x_top + 0.5];
    let up = [w * 0.35, -h * 0.35];
    let top = [w * 1.2, -h * 0.7];
    let reach = [w * 2.4, -h * 0.45];
    // The curl at the end winds inward round a point below the reach.
    let centre = [reach[0] - 1.5, reach[1] + 1.5];
    let mut path = vec![start, up];
    // A smooth bend over the top: a quadratic through `top`.
    for i in 1..=8 {
        let t = i as f32 / 8.0;
        let a = [up[0] + (top[0] - up[0]) * t, up[1] + (top[1] - up[1]) * t];
        let b = [
            top[0] + (reach[0] - top[0]) * t,
            top[1] + (reach[1] - top[1]) * t,
        ];
        path.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
    }
    let turn = (reach[1] - centre[1]).atan2(reach[0] - centre[0]);
    for i in 1..=10 {
        let k = i as f32 / 10.0;
        let angle = turn + k * 1.5 * std::f32::consts::PI;
        let r = 2.1 * (1.0 - 0.5 * k);
        path.push([centre[0] + r * angle.cos(), centre[1] + r * angle.sin()]);
    }
    styled(&path, style, variant, shape)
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

/// `extra`'s pixels added to `into`.
fn merge(into: &mut Sprite, extra: &Sprite) {
    if extra.width == 0 {
        return;
    }
    let mut lines: Vec<Vec<P>> = Vec::new();
    for s in [&*into, extra] {
        for y in 0..s.height as i32 {
            for x in 0..s.width as i32 {
                if s.coverage[(y as u32 * s.width + x as u32) as usize] != 0 {
                    let (px, py) = (
                        (x + s.origin[0]) as f32 + 0.5,
                        (y + s.origin[1]) as f32 + 0.5,
                    );
                    lines.push(vec![[px, py]]);
                }
            }
        }
    }
    *into = super::sprite::paint(&lines, &[]);
}

/// Decorations keep this far, in pixels, from a path's ends.
const END: f32 = 2.0;

/// `path` drawn in `style`, its look picked by `variant`. `shape` is the style's size,
/// spacing and detail, in the ranges `LaceStyle::params` gives.
pub fn styled(path: &[P], style: LaceStyle, variant: u8, shape: [f32; 3]) -> Sprite {
    let [size, spacing, detail] = shape;
    let walk = Walk::new(path);
    let len = walk.len();
    let mut rng = Rng::new(variant, path);
    // A fixed draw for the yes-or-no details (curls, forks), apart from the shapes' draws.
    let chance = Rng::new(variant ^ 0x80, path).unit();
    // Which side the first wave, leaf, thorn or kink goes to.
    let side = if variant & 1 == 0 { 1.0 } else { -1.0 };
    let mut lines = Vec::new();
    let mut fills = Vec::new();
    // Too short to dress: the plain stroke.
    if len < 2.0 * END {
        return super::sprite::paint(&[path.to_vec()], &[]);
    }
    match style {
        LaceStyle::Lines => lines.push(path.to_vec()),
        LaceStyle::Vine | LaceStyle::Leaves => {
            let leaves = style == LaceStyle::Leaves;
            // Vine: size is the wave, spacing a half-wave; leaves: detail is the wave.
            let (height, half_wave) = if leaves {
                (detail, 6.0)
            } else {
                (size, spacing)
            };
            let wave = Wave::new(len, side * height, half_wave);
            lines.push(walk.samples().map(|s| wave.at(&walk, s)).collect());
            let curls = leaves || chance < detail;
            if len >= 10.0 && curls && height > 0.0 {
                lines.push(tendril(&walk, &wave, variant));
            }
            if leaves {
                for (i, at) in spots(len, 7.0, 2.5, spacing).enumerate() {
                    let out = if i % 2 == 0 { side } else { -side };
                    let length = size * (0.9 + rng.unit() * 0.25);
                    let (leaf, rib) = leaf(&walk, &wave, at, out, length);
                    fills.push(leaf);
                    lines.push(rib);
                }
            }
        }
        LaceStyle::Thorns => {
            lines.push(path.to_vec());
            for (i, at) in spots(len, 5.0, END, spacing).enumerate() {
                let out = if i % 2 == 0 { side } else { -side };
                let ([x, y], t) = walk.at(at);
                let n = normal(t);
                let reach = size * (0.8 + rng.unit() * 0.35);
                let back = detail * 1.8;
                let tip = [
                    x + n[0] * out * reach - t[0] * back,
                    y + n[1] * out * reach - t[1] * back,
                ];
                lines.push(vec![[x, y], tip]);
            }
        }
        LaceStyle::Lightning => {
            lines.extend(bolt(&walk, side, size, spacing, chance < detail, &mut rng))
        }
        LaceStyle::Stitch => {
            // A running stitch, `detail` of each stitch length sewn, from end to end.
            if detail >= 0.15 {
                lines.extend(dashes(&walk, spacing, detail));
            } else {
                lines.extend(clasps(&walk));
            }
            // Crosses sit on stitches, every stitch or every other one by the look.
            let on = (spacing * detail - 1.0).max(0.0);
            let first = (1.0 + f32::from(variant % 2)) * spacing + on / 2.0;
            for at in spots(len, 5.0, first, spacing) {
                let ([x, y], t) = walk.at(at);
                let n = normal(t);
                let h = size * 0.7;
                let arm =
                    |a: f32, b: f32| [x + (t[0] * a + n[0] * b) * h, y + (t[1] * a + n[1] * b) * h];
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
                    fills.push(vec![
                        [x - h, y - h],
                        [x + h, y - h],
                        [x + h, y + h],
                        [x - h, y + h],
                    ]);
                }
            }
        }
        LaceStyle::Beads => {
            if chance < detail {
                lines.push(path.to_vec());
            }
            lines.extend(clasps(&walk));
            let first = 1.5 + f32::from(variant % 2) * spacing / 2.0;
            for at in spots(len, 5.0, first, spacing) {
                let ([x, y], _) = walk.at(at);
                // Past the pixel centres a bead's size reaches, so a size-1 bead is a plus.
                let r = size + 0.4;
                fills.push(
                    (0..8)
                        .map(|i| {
                            let a = i as f32 * std::f32::consts::FRAC_PI_4;
                            [x + r * a.cos(), y + r * a.sin()]
                        })
                        .collect(),
                );
                lines.push(vec![[x, y]]);
            }
        }
        LaceStyle::Rope => {
            let strands = if chance < detail { 3 } else { 2 };
            // Whole half-twists, so the strands meet at both ends; looks differ by one.
            let half_waves =
                (2.0 * len / spacing.max(1.0)).round().max(1.0) + f32::from(variant % 2);
            for k in 0..strands {
                let phase = k as f32 * std::f32::consts::TAU / strands as f32;
                lines.push(
                    walk.samples()
                        .map(|s| {
                            let ([x, y], t) = walk.at(s);
                            let n = normal(t);
                            let o = side
                                * size
                                * ((std::f32::consts::PI * half_waves * s / len).sin()
                                    * (phase / 2.0).cos()
                                    + (std::f32::consts::PI * half_waves * s / len).cos()
                                        * (phase / 2.0).sin()
                                        * (std::f32::consts::PI * s / len).sin());
                            [x + n[0] * o, y + n[1] * o]
                        })
                        .collect(),
                );
                if strands == 2 {
                    // The second strand mirrors the first.
                    let first = lines.last().cloned().unwrap_or_default();
                    let mirrored = first
                        .iter()
                        .zip(walk.samples())
                        .map(|(p, s)| {
                            let (c, _) = walk.at(s);
                            [2.0 * c[0] - p[0], 2.0 * c[1] - p[1]]
                        })
                        .collect();
                    lines.push(mirrored);
                    break;
                }
            }
        }
        LaceStyle::Barbed => {
            lines.push(path.to_vec());
            if detail > 0.0 {
                let wave = Wave::new(len, -side * detail, 2.5);
                lines.push(walk.samples().map(|s| wave.at(&walk, s)).collect());
            }
            for at in spots(len, 6.0, END + 0.5, spacing) {
                let ([x, y], t) = walk.at(at);
                let n = normal(t);
                let h = size * 0.75;
                let arm =
                    |a: f32, b: f32| [x + (t[0] * a + n[0] * b) * h, y + (t[1] * a + n[1] * b) * h];
                lines.push(vec![arm(-0.6, -1.0), arm(0.6, 1.0)]);
                lines.push(vec![arm(0.6, -1.0), arm(-0.6, 1.0)]);
            }
        }
        LaceStyle::Roots => {
            lines.push(rough(&walk, &mut rng));
            for (i, at) in spots(len, 6.0, END, spacing).enumerate() {
                let out = if i % 2 == 0 { side } else { -side };
                let ([x, y], t) = walk.at(at);
                let n = normal(t);
                let reach = size * (0.7 + rng.unit() * 0.5);
                let d = [
                    t[0] * 0.55 + n[0] * out * 0.84,
                    t[1] * 0.55 + n[1] * out * 0.84,
                ];
                let mid = [x + d[0] * reach * 0.5, y + d[1] * reach * 0.5];
                let bend = (rng.unit() - 0.5) * 0.8;
                let tip = [
                    x + d[0] * reach + t[0] * bend,
                    y + d[1] * reach + t[1] * bend,
                ];
                lines.push(vec![[x, y], mid, tip]);
                if rng.unit() < detail {
                    let twig = [
                        mid[0] + (t[0] * 0.9 + n[0] * out * 0.45) * reach * 0.5,
                        mid[1] + (t[1] * 0.9 + n[1] * out * 0.45) * reach * 0.5,
                    ];
                    lines.push(vec![mid, twig]);
                }
            }
        }
        LaceStyle::Sparks => {
            if chance < detail {
                lines.extend(dashes(&walk, 2.0, 0.5));
            } else {
                lines.push(path.to_vec());
            }
            let first = 2.0 + f32::from(variant % 2) * spacing / 2.0;
            for at in spots(len, 5.0, first, spacing) {
                let ([x, y], _) = walk.at(at);
                let arm = size.max(1.0);
                lines.push(vec![[x - arm, y], [x + arm, y]]);
                lines.push(vec![[x, y - arm], [x, y + arm]]);
            }
        }
        LaceStyle::Flame => {
            lines.push(path.to_vec());
            for (i, at) in spots(len, 4.0, 1.5, spacing).enumerate() {
                let lean = if i % 2 == 0 { side } else { -side };
                let ([x, y], _) = walk.at(at);
                let wild = rng.unit() - 0.5;
                let h = size * (0.85 + wild * detail * 0.6);
                let sway = lean * (0.8 + detail * wild.abs());
                // Screen up, whatever the stroke's direction; y stays above the base.
                lines.push(vec![
                    [x, y - 0.6],
                    [x + sway * 0.4, y - 0.6 - h * 0.35],
                    [x - sway * 0.2, y - 0.6 - h * 0.7],
                    [x + sway * 0.6, y - 0.6 - h],
                ]);
            }
        }
    }
    super::sprite::paint(&lines, &fills)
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

/// The path roughened: every two pixels a point pushed up to 0.6 pixels aside, ends fixed.
fn rough(walk: &Walk, rng: &mut Rng) -> Vec<P> {
    let len = walk.len();
    let n = (len / 2.0).round().max(1.0) as usize;
    (0..=n)
        .map(|i| {
            let s = len * i as f32 / n as f32;
            let ([x, y], t) = walk.at(s);
            if i == 0 || i == n {
                return [x, y];
            }
            let (nn, o) = (normal(t), (rng.unit() - 0.5) * 1.2);
            [x + nn[0] * o, y + nn[1] * o]
        })
        .collect()
}

/// A circuit trace between the path's ends: along the longer axis, a square turn at
/// `turn` of the way, across, and on; a straight run detours two pixels aside instead.
/// Corners are cut at 45 degrees when `chamfer`. Returns the route and its corners.
fn trace(walk: &Walk, side: f32, turn: f32, chamfer: bool, rng: &mut Rng) -> (Vec<P>, Vec<P>) {
    let (a, b) = (walk.at(0.0).0, walk.at(walk.len()).0);
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    // A curved path: square steps through points three pixels apart along it.
    if walk.len() > 1.15 * dx.hypot(dy) + 0.5 {
        let n = (walk.len() / 3.0).round().max(2.0) as usize;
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
    let mut corners: Vec<P>;
    if (if flat { dy } else { dx }).abs() < 1.0 {
        // Straight: a detour between 30% and 70% of the way.
        let (u0, u1) = (0.3 + rng.unit() * 0.1, 0.6 + rng.unit() * 0.1);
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
        corners = vec![
            p,
            [p[0] + out[0], p[1] + out[1]],
            [q[0] + out[0], q[1] + out[1]],
            q,
        ];
    } else {
        let u = (turn + (rng.unit() - 0.5) * 0.2).clamp(0.15, 0.85);
        corners = if flat {
            vec![[a[0] + dx * u, a[1]], [a[0] + dx * u, b[1]]]
        } else {
            vec![[a[0], a[1] + dy * u], [b[0], a[1] + dy * u]]
        };
    }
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
    corners.retain(|_| true);
    (route, corners)
}

/// Where decorations go: every `step` pixels from `first`, keeping `END` from the far
/// end; one in the middle of a path shorter than `full`, none on a path shorter than
/// twice `END`.
fn spots(len: f32, full: f32, first: f32, step: f32) -> impl Iterator<Item = f32> {
    let (start, step) = if len < 2.0 * END {
        (f32::MAX, step)
    } else if len < full {
        (len / 2.0, f32::MAX)
    } else {
        (first, step)
    };
    (0..)
        .map(move |i| start + i as f32 * step)
        .take_while(move |&at| at <= len - END + 1e-3)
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
    /// Distances along the path every half pixel, both ends included.
    fn samples(&self) -> impl Iterator<Item = f32> {
        let len = self.len();
        let n = (len * 2.0).ceil().max(1.0) as usize;
        (0..=n).map(move |i| len * i as f32 / n as f32)
    }
}

/// A vine stem's sideways wave: whole half-waves, so it meets the path at both ends.
struct Wave {
    len: f32,
    half_waves: f32,
    amplitude: f32,
}

impl Wave {
    /// A wave `amplitude` pixels to one side (its sign), in half-waves near `half_wave` long.
    fn new(len: f32, amplitude: f32, half_wave: f32) -> Self {
        Self {
            len,
            half_waves: (len / half_wave.max(1.0)).round().max(1.0),
            amplitude: if len >= 6.0 { amplitude } else { 0.0 },
        }
    }
    fn offset(&self, s: f32) -> f32 {
        if self.len <= 0.0 {
            return 0.0;
        }
        self.amplitude * (std::f32::consts::PI * self.half_waves * s / self.len).sin()
    }
    fn at(&self, walk: &Walk, s: f32) -> P {
        let ([x, y], t) = walk.at(s);
        let (n, o) = (normal(t), self.offset(s));
        [x + n[0] * o, y + n[1] * o]
    }
}

/// A curl sprouting from one of the stem's crests, on the crest's outer side.
fn tendril(walk: &Walk, wave: &Wave, variant: u8) -> Vec<P> {
    let crest = f32::from(variant) % wave.half_waves;
    let s = wave.len * (crest + 0.5) / wave.half_waves;
    let base = wave.at(walk, s);
    let (_, t) = walk.at(s);
    let out = if wave.offset(s) >= 0.0 { 1.0 } else { -1.0 };
    let n = normal(t);
    let radius = 1.5;
    let centre = [base[0] + n[0] * out * radius, base[1] + n[1] * out * radius];
    // Start at the stem and wind once and a half round the centre, closing in.
    let start = (base[1] - centre[1]).atan2(base[0] - centre[0]);
    let turn = if variant & 2 == 0 { 1.0 } else { -1.0 };
    (0..=14)
        .map(|i| {
            let k = i as f32 / 14.0;
            let angle = start + turn * k * 1.6 * std::f32::consts::PI;
            let r = radius * (1.0 - 0.55 * k);
            [centre[0] + r * angle.cos(), centre[1] + r * angle.sin()]
        })
        .collect()
}

/// A leaf at `s` on the `out` side, pointing forward: its outline and its midrib.
fn leaf(walk: &Walk, wave: &Wave, s: f32, out: f32, length: f32) -> (Vec<P>, Vec<P>) {
    let base = wave.at(walk, s);
    let (_, t) = walk.at(s);
    let n = normal(t);
    let d = [
        t[0] * 0.75 + n[0] * out * 0.66,
        t[1] * 0.75 + n[1] * out * 0.66,
    ];
    let side = normal(d);
    let half = 0.95;
    let rim = |u: f32, w: f32| {
        let c = [base[0] + d[0] * length * u, base[1] + d[1] * length * u];
        [c[0] + side[0] * w, c[1] + side[1] * w]
    };
    let steps = 6;
    let mut outline: Vec<P> = (0..=steps)
        .map(|i| {
            let u = i as f32 / steps as f32;
            rim(u, half * (std::f32::consts::PI * u).sin())
        })
        .collect();
    outline.extend((1..steps).rev().map(|i| {
        let u = i as f32 / steps as f32;
        rim(u, -half * (std::f32::consts::PI * u).sin())
    }));
    (outline, vec![base, rim(1.0, 0.0)])
}

/// A zigzag between the path's ends, kinking `jag` pixels aside every `gap` pixels or so,
/// with a fork from its middle on longer paths when `fork`.
fn bolt(walk: &Walk, side: f32, jag: f32, gap: f32, fork: bool, rng: &mut Rng) -> Vec<Vec<P>> {
    let len = walk.len();
    if len < 5.0 {
        return vec![walk.points.clone()];
    }
    let segments = (len / gap.max(1.0)).round().max(2.0) as usize;
    let mut kinks = Vec::with_capacity(segments + 1);
    for i in 0..=segments {
        let s = len * i as f32 / segments as f32;
        let ([x, y], t) = walk.at(s);
        if i == 0 || i == segments {
            kinks.push([x, y]);
            continue;
        }
        let out = if i % 2 == 1 { side } else { -side };
        let n = normal(t);
        let reach = out * jag * (0.8 + rng.unit() * 0.6);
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

/// splitmix64 over the variant and the path's ends, so pairs differ too.
struct Rng(u64);

impl Rng {
    fn new(variant: u8, path: &[P]) -> Self {
        let ends = [path.first(), path.last()]
            .into_iter()
            .flatten()
            .flat_map(|p| [p[0], p[1]])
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

    /// `styled` with the style's default shape.
    fn dress(path: &[P], style: LaceStyle, variant: u8) -> Sprite {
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
            for variant in 0..VARIANTS {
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
            for variant in 0..VARIANTS {
                assert_eq!(dress(&short, style, variant), plain, "{style:?}");
            }
        }
    }

    #[test]
    fn styles_repeat_exactly_and_variants_differ() {
        let plain = dress(&LONG, LaceStyle::Lines, 0);
        for style in STYLED {
            assert_eq!(dress(&LONG, style, 2), dress(&LONG, style, 2));
            let looks: Vec<Sprite> = (0..VARIANTS).map(|v| dress(&LONG, style, v)).collect();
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
            for variant in 0..VARIANTS {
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
    fn leaves_add_ink_to_the_vine() {
        for variant in 0..VARIANTS {
            let vine = lit(&dress(&LONG, LaceStyle::Vine, variant)).len();
            let leaves = lit(&dress(&LONG, LaceStyle::Leaves, variant)).len();
            assert!(leaves >= vine + 6, "{leaves} vs {vine}");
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
        let leaves = |gap| styled(&LONG, LaceStyle::Leaves, 0, [2.5, gap, 1.0]);
        assert!(count(&leaves(8.0)) < count(&leaves(3.0)));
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
    fn dividers_span_their_width_with_a_diamond_in_the_middle() {
        for style in LaceStyle::ALL {
            let shape = LaceStyles::default_of(style).shape();
            let d = divider(48.0, 16.0, style, 1, shape);
            assert!(d.lit(0, 8) && d.lit(47, 8), "{style:?} spans the row");
            assert!(d.lit(24, 6) && d.lit(24, 10), "{style:?} diamond");
            assert!(
                lit(&d).iter().all(|p| (2..=14).contains(&p.1)),
                "{style:?} stays in its row"
            );
        }
    }

    #[test]
    fn a_flourish_rises_into_the_row_above_and_curls_right() {
        for style in LaceStyle::ALL {
            let shape = LaceStyles::default_of(style).shape();
            let f = lit(&flourish([8.0, 16.0], 5.0, style, 0, shape));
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
