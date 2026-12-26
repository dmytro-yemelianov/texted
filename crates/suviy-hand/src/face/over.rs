//! What a hand does to words already written: it underlines, strikes and scribbles them out,
//! or puts a ring around them.
//!
//! Such a stroke lies over a stretch of a line, not over one letter. Every writing of it
//! differs, and the same seed gives the same one.
use super::{node, trace, Face};
use crate::{hash, noise, Layer, Writing};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Over {
    Underline,
    /// Two lines, the second written back without lifting the pen or on its own.
    Double,
    Wavy,
    Strike,
    /// A dense zigzag that leaves nothing to read.
    Scribble,
    /// A row of crosses, as on a typewriter.
    Crosses,
    Ring,
    Frame,
    /// A tick under words that are put in above the line.
    Caret,
}
impl Over {
    pub const ALL: [Self; 9] = [
        Self::Underline,
        Self::Double,
        Self::Wavy,
        Self::Strike,
        Self::Scribble,
        Self::Crosses,
        Self::Ring,
        Self::Frame,
        Self::Caret,
    ];
}

/// Smooth noise along a line, from −1 to 1.
fn drift(seed: u32, x: f32) -> f32 {
    let at = x.floor();
    let t = x - at;
    let t = t * t * (3. - 2. * t);
    let value = |i: f32| noise(seed ^ hash(i as i32 as u32));
    value(at) * (1. - t) + value(at + 1.) * t
}
/// Lots drawn one after another.
struct Lots(u32);
impl Lots {
    /// Around `middle`, at most `by` away.
    fn near(&mut self, middle: f32, by: f32) -> f32 {
        self.0 = hash(self.0.wrapping_add(0x9e37_79b9));
        middle + by * noise(self.0)
    }
}
type Path = Vec<[f32; 2]>;

/// A line from `x` to `to`, a little askew and never quite straight.
fn line(lots: &mut Lots, x: f32, to: f32, y: f32) -> Path {
    let long = (to - x).abs();
    // Askew by the same small height however long the line is.
    let tilt = lots.near(0., 0.07) * (long / 3.).min(1.);
    let bow = lots.near(0.02, 0.04) * (long / 4.).min(1.);
    let seed = lots.0;
    let steps = (long * 3.).ceil().clamp(4., 600.) as usize;
    let point = |i: usize| {
        let t = i as f32 / steps as f32;
        let run = x + (to - x) * t;
        let y = y + tilt * (2. * t - 1.) - bow * (PI * t).sin();
        [run, y + 0.03 * drift(seed, run * 0.6)]
    };
    (0..=steps).map(point).collect()
}
/// The strokes over a stretch `width` long whose letters reach up to `top`. The pen thins at
/// both ends. Everything is in x-heights, `y` up from the baseline.
fn paths(over: Over, width: f32, top: f32, lots: &mut Lots) -> Vec<Path> {
    let (from, to) = (lots.near(-0.05, 0.12), width + lots.near(0.05, 0.15));
    match over {
        Over::Underline => {
            let y = lots.near(-0.3, 0.05);
            vec![line(lots, from, to, y)]
        }
        Over::Double => {
            let y = lots.near(-0.27, 0.04);
            let gap = lots.near(0.2, 0.03);
            let first = line(lots, from, to, y);
            let end = to - lots.near(0.1, 0.12);
            if lots.near(0., 1.) > 0.2 {
                // The pen turns at the end and comes back.
                let back = line(lots, end, from + 0.1, y - gap);
                let turn = [to + 0.12, y - gap * 0.55];
                let path = first.into_iter().chain([turn]).chain(back);
                return vec![path.collect()];
            }
            let second = line(lots, from + 0.08, end, y - gap);
            vec![first, second]
        }
        Over::Wavy => {
            let y = lots.near(-0.32, 0.04);
            let (long, high) = (lots.near(0.62, 0.08), lots.near(0.085, 0.015));
            let base = line(lots, from, to, y);
            let seed = lots.0;
            let steps = ((to - from) / long * 10.).ceil().max(8.) as usize;
            let mut turn = 0.;
            let wave = (0..=steps).map(|i| {
                let t = i as f32 / steps as f32;
                let x = from + (to - from) * t;
                turn += TAU / 10. * (1. + 0.25 * drift(seed ^ 1, x * 1.5));
                let level = base[((base.len() - 1) as f32 * t) as usize][1];
                let high = high * (1. + 0.35 * drift(seed ^ 2, x * 1.3));
                [x, level + high * turn.sin()]
            });
            vec![wave.collect()]
        }
        Over::Strike => {
            let y = lots.near(0.45, 0.07);
            vec![line(lots, from, to, y)]
        }
        Over::Scribble => {
            // Up and down across the letters, leaning like them, and then level through the
            // middle: together they hide the word.
            let (low, high) = (-0.12, top.max(1.) + 0.08);
            let count = ((to - from) / 0.2).ceil().max(4.) as usize;
            let mut path: Path = Vec::with_capacity(count * 2 + 8);
            for i in 0..=count {
                let x = from + (to - from) * i as f32 / count as f32;
                path.push([
                    x + lots.near(-0.08, 0.07),
                    lots.near(low, 0.13 * (high - low)),
                ]);
                path.push([
                    x + lots.near(0.22, 0.08),
                    lots.near(high, 0.13 * (high - low)),
                ]);
            }
            let rows = ((high - low) / 0.42).round().max(2.) as usize;
            for row in 0..rows {
                let y = high - (high - low) * (row as f32 + 0.7) / (rows as f32 + 0.4);
                let (a, b) = (lots.near(to, 0.12), lots.near(from, 0.12));
                let (a, b) = if row % 2 == 0 { (a, b) } else { (b, a) };
                path.extend(line(lots, a, b, y));
            }
            vec![path]
        }
        Over::Crosses => {
            let count = (width / 0.75).round().max(1.);
            let step = width / count;
            (0..count as usize)
                .flat_map(|i| {
                    let x = step * (i as f32 + 0.5) + lots.near(0., 0.05);
                    let (wide, y) = (lots.near(0.33, 0.04), lots.near(0.45, 0.05));
                    let mut arm = |way: f32| {
                        let bend = lots.near(0., 0.05);
                        let high = lots.near(0.5, 0.05);
                        vec![
                            [x - way * wide, y + high],
                            [x + bend, y + bend],
                            [x + way * wide, y - high],
                        ]
                    };
                    [arm(1.), arm(-1.)]
                })
                .collect()
        }
        Over::Ring => {
            // From the upper left against the clock, and past where it began.
            let (rx, ry) = (
                width / 2. + lots.near(0.42, 0.08),
                top / 2. + lots.near(0.5, 0.06),
            );
            let (cx, cy) = (width / 2. + lots.near(0., 0.08), top / 2. - 0.12);
            let begin = lots.near(2.0, 0.2);
            let whole = TAU + lots.near(0.5, 0.2);
            let (grow, seed) = (lots.near(0.1, 0.06), lots.0);
            let steps = (24. + 4. * width).min(400.) as usize;
            // A long word gets a long ring, not a tall one: flat above and below.
            let square = (rx / ry).clamp(1., 2.5).sqrt().recip();
            let bulge = |v: f32| v.signum() * v.abs().powf(square);
            let point = |i: usize| {
                let t = i as f32 / steps as f32;
                let turn = begin + whole * t;
                // As far past the word whether it is long or short.
                let out = (grow * t).min(0.12) + 0.03 * drift(seed, t * 7.);
                [
                    cx + (rx + out) * turn.cos(),
                    cy + (ry + out) * bulge(turn.sin()),
                ]
            };
            vec![(0..=steps).map(point).collect()]
        }
        Over::Caret => {
            let (x, low) = (width / 2. + lots.near(0., 0.04), lots.near(-0.2, 0.05));
            let mut side = |way: f32| {
                let to = [x + way * lots.near(0.3, 0.05), top + lots.near(0., 0.08)];
                let middle = [
                    x + way * lots.near(0.11, 0.02),
                    low + (to[1] - low) * lots.near(0.5, 0.03),
                ];
                [middle, to]
            };
            let ([a, b], [c, d]) = (side(-1.), side(1.));
            // Down to the point and up again, each half a stroke, or the point would be round.
            vec![vec![b, a, [x, low]], vec![[x, low], c, d]]
        }
        Over::Frame => {
            let (low, high) = (lots.near(-0.45, 0.05), top + lots.near(0.3, 0.05));
            let (left, right) = (-lots.near(0.25, 0.05), width + lots.near(0.25, 0.05));
            // Corners meet almost.
            let mut off = || lots.near(0., 0.05);
            let sides = [
                [
                    [left + off(), high + off()],
                    [left + off(), low - 0.05 + off()],
                ],
                [
                    [left - 0.05 + off(), low + off()],
                    [right + off(), low + off()],
                ],
                [
                    [right + off(), low - 0.04 + off()],
                    [right + off(), high + off()],
                ],
                [
                    [right + 0.05 + off(), high + off()],
                    [left - 0.04 + off(), high + off()],
                ],
            ];
            let side = |[a, b]: [[f32; 2]; 2]| {
                let bend = lots.near(0., 0.03);
                let middle = [(a[0] + b[0]) / 2. + bend, (a[1] + b[1]) / 2. + bend];
                vec![a, middle, b]
            };
            sides.map(side).into()
        }
    }
}

impl Face {
    /// The strokes of `over` along `width` ems of a line whose letters reach `top` ems above
    /// the baseline, in ems from the start of the stretch on the baseline, with `y` down. Each
    /// point has the width of the ink, and each stroke the seconds it takes.
    pub fn over(&self, over: Over, width: f32, top: f32, seed: u32) -> Vec<(Vec<[f32; 3]>, f64)> {
        let unit = self.pen.x_height;
        let mut lots = Lots(seed ^ hash(over as u32 + 0x71));
        // As heavy as an ordinary stroke of the letters, or the line would look printed.
        let press = self.pen.hair.max(0.075) * lots.near(1., 0.1);
        let paths = paths(over, width.max(0.) / unit, top / unit, &mut lots);
        let strokes = paths.into_iter().enumerate().map(|(i, path)| {
            let long: f32 = path
                .windows(2)
                .map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]))
                .sum();
            let nodes: Vec<_> = path.iter().map(|p| node(p[0], p[1], press)).collect();
            let mut points = trace(&nodes, 0);
            let mut along = 0.;
            let mut last = points[0];
            for p in &mut points {
                along += (p[0] - last[0]).hypot(p[1] - last[1]);
                last = *p;
                let ends = (along.min((long - along).max(0.)) / 0.35).min(1.);
                let ends = 0.55 + 0.45 * ends.sqrt();
                p[2] *= ends * (1. + 0.14 * drift(seed ^ 0x72 ^ i as u32, along * 0.9));
            }
            self.ink
                .wear(&mut points, seed ^ hash(i as u32 + 0x73), [true; 2]);
            for p in &mut points {
                *p = [p[0] * unit, -p[1] * unit, p[2] * unit];
            }
            // A line runs faster than a letter, and a long one faster still.
            (points, f64::from((0.05 * long.powf(0.75)).clamp(0.08, 1.4)))
        });
        strokes.collect()
    }
    /// The same in pixels for letters of the size `em`, from the top left corner of the
    /// stretch. None if it is wider than a writing can be.
    pub fn cross(&self, over: Over, width: f32, top: f32, seed: u32, em: f32) -> Option<Writing> {
        let radius = 0.05 * self.pen.x_height * em;
        let strokes = self.over(over, width / em, top / em, seed);
        let seconds = strokes.iter().map(|s| s.1).sum();
        let ink = |&[x, y, w]: &[f32; 3]| {
            let at = [x * em, (self.pen.baseline + y) * em];
            (at, (w * em).max(1.05) / 2. / radius)
        };
        let strokes = strokes.iter().map(|(s, _)| s.iter().map(ink).collect());
        let layer = Layer {
            advance: width,
            seconds,
            mark: false,
            connection: false,
        };
        let edge = |w| w * radius + 1.;
        Writing::frame(strokes.collect(), radius, edge, None, layer).map(|w| Writing {
            tone: self.tone(seed, em),
            ..w
        })
    }
}
