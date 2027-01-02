//! Looks at the rubber as a body, from any side.
use crate::{design::Design, draw, look::Points, print::Print};
use std::f32::consts::FRAC_PI_2;
use suviy_ink::{Face, Relief, Stamp};
use tiny_skia::Transform;

/// Rubber around the stamp, in millimetres.
pub const RIM: f32 = 1.2;

/// A stamp on its back, its face up and mirrored.
pub struct Body {
    pub relief: Relief,
    /// The colour of each point.
    pub colour: Vec<[u8; 3]>,
    pub width: usize,
    pub height: usize,
    /// Points to a millimetre.
    pub scale: f32,
}
/// How it is looked at.
#[derive(Clone, Copy)]
pub struct Side {
    /// From straight above, 0, to nearly along the ground, 80.
    pub tilt: f32,
    /// How it is turned on the table.
    pub turn: f32,
}
/// From blue, where it hardly touches, to red.
fn heat(load: f32) -> [f32; 3] {
    const STEPS: [[f32; 3]; 5] = [
        [40., 70., 190.],
        [30., 170., 200.],
        [90., 190., 70.],
        [245., 205., 50.],
        [215., 45., 35.],
    ];
    let at = (load / 2.2).clamp(0., 1.) * 4.;
    let i = (at as usize).min(3);
    [0, 1, 2].map(|k| STEPS[i][k] + (STEPS[i + 1][k] - STEPS[i][k]) * (at - i as f32))
}
pub fn body(design: &Design, print: &Print, scale: f32, pressed: bool) -> Result<Body, String> {
    let stamp: Stamp = print.set()?.stamp;
    let [width, height] =
        [design.width, design.height].map(|v| ((v + 2. * (RIM + 0.4)) * scale).ceil() as usize);
    let at =
        Transform::from_scale(-scale, scale).post_translate(width as f32 / 2., height as f32 / 2.);
    let solid = draw::solid(design, RIM, width as u32, height as u32, at)?;
    let face = Face {
        stands: &solid.stands,
        lift: Some(&solid.lift),
        ground: Some(&solid.ground),
    };
    let relief = stamp.relief(face, width, scale, pressed)?;
    let (rubber, ink) = (
        stamp.rubber.colour.map(f32::from),
        stamp.ink.colour.map(f32::from),
    );
    let wet = (0.5 + 0.42 * stamp.film).min(0.95);
    let colour = (0..width * height).map(|i| {
        let load = relief.load[i];
        let top = solid.stands[i].max(0.);
        let share = match pressed {
            true => (load * 6.).min(1.),
            // Only what stands up has met the pad, and its walls a little.
            false => wet * top,
        };
        let over = if pressed { heat(load) } else { ink };
        [0, 1, 2].map(|k| (rubber[k] + (over[k] - rubber[k]) * share).round() as u8)
    });
    Ok(Body {
        colour: colour.collect(),
        relief,
        width,
        height,
        scale,
    })
}
impl Body {
    fn high(&self, x: f32, y: f32) -> f32 {
        let (x, y) = (x * self.scale - 0.5, y * self.scale - 0.5);
        if x < 0. || y < 0. || x >= (self.width - 1) as f32 || y >= (self.height - 1) as f32 {
            return self.relief.floor;
        }
        let (at, u, v) = (y as usize * self.width + x as usize, x.fract(), y.fract());
        let row = |at: usize| self.relief.high[at] * (1. - u) + self.relief.high[at + 1] * u;
        row(at) * (1. - v) + row(at + self.width) * v
    }
    /// A picture whose longer side has `long` points, and how many go to a millimetre.
    pub fn seen(&self, side: Side, long: f32) -> (Points, f32) {
        let floor = self.relief.floor;
        let [w, h] = [self.width, self.height].map(|v| v as f32 / self.scale);
        let (sin, cos) = side.tilt.clamp(0., 80.).to_radians().sin_cos();
        let (turned, straight) = side.turn.to_radians().sin_cos();
        // Room for the stamp whichever way it lies, and for its shadow.
        let (wide, deep) = (
            w * straight.abs() + h * turned.abs() + 4.,
            (w * turned.abs() + h * straight.abs()) * cos - floor * sin + 4.,
        );
        let scale = long / wide.max(deep);
        let (width, height) = (
            (wide * scale).ceil() as usize,
            (deep * scale).ceil() as usize,
        );
        let around = |x: f32, y: f32| [x * straight - y * turned, x * turned + y * straight];
        // From the stamp to the eye, and to the lamp, which stays at the left of the eye.
        let eye = around(0., sin);
        let lamp = {
            let [x, y] = around(-0.52, -0.42);
            [x, y, 0.74]
        };
        let step = 0.6 / self.scale;
        let steps = ((-floor + 0.3) * sin / cos / step).ceil().clamp(1., 900.) as usize;
        let point = |px: usize, py: usize| -> [u8; 3] {
            let (sx, sy) = (
                (px as f32 + 0.5) / scale - wide / 2.,
                (py as f32 + 0.5) / scale - deep / 2.,
            );
            // The middle of the picture is the middle of the stamp, half way down.
            let sy = sy - floor * sin / 2.;
            let [ox, oy] = around(sx, sy * cos);
            let oz = -sy * sin;
            let along = |z: f32| {
                let t = (z - oz) / cos;
                [w / 2. + ox + eye[0] * t, h / 2. + oy + eye[1] * t]
            };
            let (top, drop) = (0.3, (floor - 0.3) / steps as f32);
            let (mut above, mut z) = (top, top);
            for i in 1..=steps {
                z = top + drop * i as f32;
                let [x, y] = along(z);
                if self.high(x, y) >= z {
                    break;
                }
                above = z;
            }
            for _ in 0..5 {
                let half = (above + z) / 2.;
                let [x, y] = along(half);
                if self.high(x, y) >= half {
                    z = half;
                } else {
                    above = half;
                }
            }
            let [x, y] = along(z);
            let near = 0.9 / self.scale;
            let slope = [
                (self.high(x - near, y) - self.high(x + near, y)) / (2. * near),
                (self.high(x, y - near) - self.high(x, y + near)) / (2. * near),
            ];
            let long = (slope[0] * slope[0] + slope[1] * slope[1] + 1.).sqrt();
            let normal = [slope[0] / long, slope[1] / long, 1. / long];
            let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            // What stands between the place and the lamp takes the light, softly.
            let mut lit = 1f32;
            for i in 1..=14 {
                let t = 0.16 * i as f32;
                let over = self.high(x + lamp[0] * t, y + lamp[1] * t) - (z + lamp[2] * t) - 0.01;
                lit = lit.min(1. - (over * 9. / t.max(0.2)).clamp(0., 1.));
            }
            // In narrow places less of the room is seen.
            let mut open = 0.;
            for i in 0..8 {
                let (s, c) = (i as f32 * FRAC_PI_2 / 2.).sin_cos();
                let rise = self.high(x + 0.45 * c, y + 0.45 * s) - z;
                open += 1. - (rise / 0.6).clamp(0., 1.);
            }
            let light = 0.2 + 0.3 * open / 8. + 0.68 * lit * dot(normal, lamp).max(0.);
            let to = |v: f32, long: usize| ((v * self.scale) as usize).min(long - 1);
            let at = to(y.max(0.), self.height) * self.width + to(x.max(0.), self.width);
            let on = x > 0. && y > 0. && x < w && y < h && z > floor + 0.02;
            let colour = if on {
                self.colour[at].map(f32::from)
            } else {
                [226., 226., 224.]
            };
            let view = [eye[0], eye[1], cos];
            let half = [0, 1, 2].map(|k| view[k] + lamp[k]);
            let size = dot(half, half).sqrt().max(1e-6);
            let gleam = (dot(normal, half) / size).max(0.).powi(40);
            let gleam = if on { 46. * gleam * lit } else { 0. };
            colour.map(|c| (c * light.min(1.15) + gleam).clamp(0., 255.) as u8)
        };
        let mut data = vec![0u8; width * height * 3];
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        let part = height.div_ceil(cores).max(1);
        std::thread::scope(|scope| {
            for (i, rows) in data.chunks_mut(part * width * 3).enumerate() {
                let point = &point;
                scope.spawn(move || {
                    for (j, out) in rows.chunks_exact_mut(3).enumerate() {
                        out.copy_from_slice(&point(j % width, i * part + j / width));
                    }
                });
            }
        });
        let points = Points {
            data,
            width,
            height,
            clear: false,
        };
        (points, scale)
    }
}
