//! What a real pen does to a line: it presses on the way down, thins out at its ends, shakes
//! a little, leaves an uneven edge and lets the ink pool or run dry.
use super::read::within;
use crate::{hash, noise};
use serde::Deserialize;

/// All zero, a line is clean and even.
#[derive(Deserialize, Default, Clone, Copy, Debug)]
#[serde(deny_unknown_fields, default)]
pub(super) struct Ink {
    /// How much wider the way down is than the way up, as a share of the width.
    contrast: f32,
    /// How far a stroke thins out towards a free end, in x-heights.
    taper: f32,
    /// How far the hand shakes, in x-heights.
    tremor: f32,
    /// How uneven the edge is, as a share of the width.
    rough: f32,
    /// How much paler the ink may get, from 0 to 1.
    pub pale: f32,
}
impl Ink {
    pub fn check(&self) -> Result<(), String> {
        within(self.contrast, 0. ..=0.9, "ink.contrast")?;
        within(self.taper, 0. ..=2., "ink.taper")?;
        within(self.tremor, 0. ..=0.1, "ink.tremor")?;
        within(self.rough, 0. ..=0.5, "ink.rough")?;
        within(self.pale, 0. ..=0.9, "ink.pale")
    }
    fn clean(&self) -> bool {
        [self.contrast, self.taper, self.tremor, self.rough] == [0.; 4]
    }
    /// Draws a traced stroke as this pen would, in x-heights. `free` tells which ends no
    /// other stroke continues.
    pub fn wear(&self, stroke: &mut [[f32; 3]], seed: u32, free: [bool; 2]) {
        if self.clean() || stroke.len() < 3 {
            return;
        }
        let mut far = 0.;
        let mut lengths = vec![0.];
        for p in stroke.windows(2) {
            far += (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]);
            lengths.push(far);
        }
        let clean = stroke.to_vec();
        for (i, point) in stroke.iter_mut().enumerate() {
            let (a, b) = (
                clean[i.saturating_sub(3)],
                clean[(i + 3).min(clean.len() - 1)],
            );
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let step = dx.hypot(dy).max(1e-6);
            let along = lengths[i];
            let press = 1. - self.contrast * dy / step;
            let thin = |left: f32| {
                if self.taper > 0. {
                    0.4 + 0.6 * (left / self.taper).min(1.).sqrt()
                } else {
                    1.
                }
            };
            let start = if free[0] { thin(along) } else { 1. };
            let end = if free[1] { thin(far - along) } else { 1. };
            // Slow swelling and a fine edge.
            let rough = 0.6 * drift(seed ^ 0x51, along * 5.) + drift(seed ^ 0x52, along * 22.);
            point[2] *= (press * start.min(end) * (1. + self.rough * rough)).max(0.2);
            // Ends stay where other strokes look for them.
            let hold = (along.min(far - along) * 4.).min(1.);
            let shake =
                0.7 * drift(seed ^ 0x53, along * 2.5) + 0.3 * drift(seed ^ 0x54, along * 9.);
            let shake = self.tremor * hold * shake;
            point[0] -= shake * dy / step;
            point[1] += shake * dx / step;
        }
    }
}
fn ease(t: f32) -> f32 {
    t * t * (3. - 2. * t)
}
/// Smooth noise from −1 to 1 along a line.
fn drift(seed: u32, at: f32) -> f32 {
    let cell = at.floor();
    let value = |c: f32| noise(seed ^ hash(c as i32 as u32));
    value(cell) + (value(cell + 1.) - value(cell)) * ease(at - cell)
}

/// How dense the ink lies on the paper.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tone {
    pub(crate) seed: u32,
    /// The height of small letters in pixels.
    pub(crate) unit: f32,
    pub(crate) coat: Coat,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Coat {
    /// Ink from a nib, which pools and runs dry; `pale` tells how pale it may get.
    Fluid { pale: f32 },
    /// The thick paste of a ballpoint, which skips here and there.
    Paste,
    /// Graphite, which stays on the top of the paper's tooth.
    Graphite { dark: f32, tooth: f32 },
}
impl Tone {
    /// Smooth spots from −1 to 1, `scale` pixels large.
    fn spot(&self, [x, y]: [f32; 2], scale: f32, seed: u32) -> f32 {
        let (x, y) = (x / scale, y / scale);
        let (column, row) = (x.floor(), y.floor());
        let value = |dx: f32, dy: f32| {
            let cell = hash((column + dx) as i32 as u32).wrapping_add((row + dy) as i32 as u32);
            noise(self.seed ^ seed ^ hash(cell))
        };
        let (tx, ty) = (ease(x - column), ease(y - row));
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        mix(
            mix(value(0., 0.), value(1., 0.), tx),
            mix(value(0., 1.), value(1., 1.), tx),
            ty,
        )
    }
    /// The share of full ink at a pixel of the writing.
    pub fn at(&self, x: f32, y: f32) -> f32 {
        // Pools as large as a letter's bowl, and the grain of the paper.
        let pools = self.spot([x, y], 0.6 * self.unit, 0x61);
        let grain = self.spot([x, y], (0.05 * self.unit).max(1.), 0x62);
        match self.coat {
            Coat::Fluid { pale } => 1. - pale * (0.5 + 0.5 * (0.65 * pools + 0.35 * grain)),
            Coat::Paste => {
                let skip = self.spot([x, y], (0.11 * self.unit).max(1.), 0x63);
                let skip = ease(((skip - 0.45) / 0.4).clamp(0., 1.));
                (0.95 - 0.07 * pools - 0.05 * grain - 0.3 * skip).min(1.)
            }
            Coat::Graphite { dark, tooth } => {
                let coarse = self.spot([x, y], (0.09 * self.unit).max(1.3), 0x64);
                let hollow = ease((0.5 + 0.9 * (0.6 * grain + 0.4 * coarse)).clamp(0., 1.));
                dark * (0.95 + 0.05 * pools) * (1. - tooth * hollow)
            }
        }
    }
}
