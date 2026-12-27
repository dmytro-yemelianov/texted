//! A rubber: it takes graphite off the tops of the relief, and reaches little of what lies in
//! hollows and grooves.
use crate::{
    paper::Sheet,
    plane::{rows, Plane},
    random::hills,
    Stroke,
};

/// Cells to a millimetre in which the way of the rubber is remembered.
const FINE: f32 = 8.;

/// A soft rubber for pencils.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Eraser {
    /// How well it takes off what it touches: 1 is a good clean one.
    pub grip: f32,
    /// How much of what it took it leaves behind as a grey haze, from 0 to 1.
    pub dirt: f32,
    /// How much of the paper itself it grinds off, and any ink with it, from 0 to 1.
    pub grit: f32,
}
impl Eraser {
    pub const CLEAN: Self = Self {
        grip: 1.,
        dirt: 0.12,
        grit: 0.,
    };
    /// The hard end of an old pencil.
    pub const OLD: Self = Self {
        grip: 0.55,
        dirt: 0.45,
        grit: 0.,
    };
    /// The hard grey end with sand in it, for ink: it takes the top of the paper too.
    pub const INK: Self = Self {
        grip: 1.,
        dirt: 0.05,
        grit: 0.9,
    };
    /// Rubs over the sheet along strokes as wide as its edge. The dents of the pencil stay, and
    /// the paper is a little rougher after it.
    pub fn rub<'a>(&self, sheet: &mut Sheet, strokes: impl IntoIterator<Item = &'a Stroke>) {
        let ([width, height], scale) = (sheet.size(), sheet.scale);
        let cells = [width, height].map(|v| (v as f32 / scale * FINE).ceil() as usize + 1);
        // How often the rubber passed over each cell.
        let mut passes = Plane::new(cells[0], cells[1]);
        for stroke in strokes {
            for pair in stroke.windows(2) {
                pass(&mut passes, pair[0], pair[1]);
            }
        }
        if passes.at.iter().all(|v| *v <= 0.) {
            return;
        }
        let (relief, pressed, seed) = (&sheet.relief, &sheet.pressed, sheet.seed);
        let much = |x: usize, y: usize| {
            let [i, j] = [x, y].map(|v| v as f32 / scale * FINE);
            passes.between(i, j)
        };
        let grit = self.grit.clamp(0., 1.);
        for layer in sheet.layers.iter_mut().filter(|l| l.comes_off > 0.) {
            let rate = 0.8 * self.grip.max(0.) * layer.comes_off.max(grit);
            let before = share(&layer.plane, scale, cells);
            rows(&mut layer.plane.at, width, |y, row| {
                for (x, ink) in row.iter_mut().enumerate() {
                    if *ink <= 0. {
                        continue;
                    }
                    let much = much(x, y);
                    if much <= 0. {
                        continue;
                    }
                    let at = y * width + x;
                    let high = relief.at[at].clamp(0., 1.);
                    let groove = 1. - 0.6 * pressed.at[at].clamp(0., 1.);
                    // Dust that has gone in between the fibres stays there.
                    let stays = 0.05 * *ink;
                    let left = (-rate * much * (0.25 + high) * groove).exp();
                    *ink = stays + (*ink - stays) * left;
                }
            });
            // What it took is spread thin where it went.
            let mut dust = share(&layer.plane, scale, cells);
            dust.at
                .iter_mut()
                .zip(&before.at)
                .for_each(|(after, before)| *after = (before - *after).max(0.));
            dust.blur(1.3 * FINE);
            let dirt = self.dirt.clamp(0., 1.) * layer.comes_off.max(grit).min(1.);
            rows(&mut layer.plane.at, width, |y, row| {
                for (x, ink) in row.iter_mut().enumerate() {
                    let much = much(x, y);
                    if much > 0. {
                        let [i, j] = [x, y].map(|v| v as f32 / scale * FINE);
                        let high = relief.at[y * width + x].clamp(0., 1.);
                        *ink += dirt * dust.between(i, j) * much.min(1.) * high;
                    }
                }
            });
        }
        // Fibres stand up where it went.
        rows(&mut sheet.relief.at, width, |y, row| {
            for (x, high) in row.iter_mut().enumerate() {
                let worn = 1. - (-much(x, y) / 4.).exp();
                if worn > 0. {
                    let [x, y] = [x, y].map(|v| v as f32 / scale);
                    *high +=
                        worn * 0.09 * (1. + 2. * grit) * hills(seed ^ 0xe7, x / 0.12, y / 0.035);
                }
            }
        });
    }
}
/// How much lies on each cell of a coarse sheet, on the whole.
fn share(plane: &Plane, scale: f32, cells: [usize; 2]) -> Plane {
    let mut all = Plane::new(cells[0], cells[1]);
    let step = scale / FINE;
    rows(&mut all.at, cells[0], |j, row| {
        let range = |i: usize, most: usize| {
            let [from, to] = [i, i + 1].map(|i| (i as f32 * step) as usize);
            from.min(most)..to.max(from + 1).min(most)
        };
        for (i, out) in row.iter_mut().enumerate() {
            let (down, along) = (range(j, plane.height), range(i, plane.width));
            let count = (down.len() * along.len()).max(1);
            let lines = down.map(|y| y * plane.width);
            let sum: f32 = lines
                .map(|y| plane.at[y + along.start..y + along.end].iter().sum::<f32>())
                .sum();
            *out = sum / count as f32;
        }
    });
    all
}
/// One straight pull of the rubber from `a` to `b`: 1 in its middle, less at its sides.
fn pass(passes: &mut Plane, a: [f32; 3], b: [f32; 3]) {
    if !a.iter().chain(&b).all(|v| v.is_finite()) {
        return;
    }
    let half = a[2].max(b[2]) / 2. * FINE;
    let ([x, y], [to_x, to_y]) = (
        [a[0], a[1]].map(|v| v * FINE),
        [b[0], b[1]].map(|v| v * FINE),
    );
    let (dx, dy) = (to_x - x, to_y - y);
    let long = dx * dx + dy * dy;
    let range = |a: f32, b: f32, most: usize| {
        let from = (a.min(b) - half).max(0.) as usize;
        let to = (a.max(b) + half + 1.).max(0.) as usize;
        from.min(most)..to.min(most)
    };
    for j in range(y, to_y, passes.height) {
        for i in range(x, to_x, passes.width) {
            let (px, py) = (i as f32 - x, j as f32 - y);
            let t = if long > 0. {
                ((px * dx + py * dy) / long).clamp(0., 1.)
            } else {
                0.
            };
            let off = (px - t * dx).hypot(py - t * dy) / half.max(1e-3);
            // The edge of the rubber is round and bears less.
            passes.at[j * passes.width + i] += (2.5 * (1. - off)).clamp(0., 1.);
        }
    }
}
