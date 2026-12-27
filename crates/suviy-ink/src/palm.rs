//! The hand that holds the pen. Its outer side rests on the sheet, and when it moves on it drags
//! what is not yet dry with it. How it moves is said from outside: see the crate `suviy-arm`.
use crate::{
    paper::Sheet,
    plane::{rows, Plane},
    random::hills,
};

/// Which hand writes, and how it is held.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Grip {
    /// The hand lies below the line and to the right of it, where nothing is written yet.
    Right,
    /// Below the line, to the left.
    Left,
    /// Behind the pen, on the line that it writes.
    LeftSide,
    /// Bent around from above, on the lines that are written.
    LeftHook,
}
impl Grip {
    pub const ALL: [(&'static str, Self); 4] = [
        ("right", Self::Right),
        ("left", Self::Left),
        ("left_side", Self::LeftSide),
        ("left_hook", Self::LeftHook),
    ];
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(n, _)| *n == name).map(|g| g.1)
    }
    /// From the pen to the middle of the rest, in millimetres.
    fn rest(self) -> [f32; 2] {
        match self {
            Self::Right => [34., 34.],
            Self::Left => [-34., 34.],
            Self::LeftSide => [-36., 9.],
            Self::LeftHook => [-20., -34.],
        }
    }
    /// The half axes of the rest and the way its long one points.
    fn shape(self) -> ([f32; 2], [f32; 2]) {
        let [x, y] = self.rest();
        let long = x.hypot(y);
        ([26., 10.], [x / long, y / long])
    }
}
/// One movement of the pen and when it was made, in seconds.
#[derive(Clone, Debug)]
pub struct Timed {
    pub points: Vec<[f32; 3]>,
    pub start: f32,
    pub seconds: f32,
}
/// The rest slid from one place to another while the pen went on.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Slide {
    from: [f32; 2],
    to: [f32; 2],
    at: f32,
}
/// How long what a tool leaves stays loose.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Loose {
    /// Seconds until most of it has dried on ordinary paper. Graphite never does.
    pub dries: f32,
    /// How much of it a hand takes along at once while it is fresh, from 0 to 1.
    pub share: f32,
}
impl Loose {
    pub const INK: Self = Self {
        dries: 6.,
        share: 0.6,
    };
    pub const GEL: Self = Self {
        dries: 3.5,
        share: 0.6,
    };
    pub const PASTE: Self = Self {
        dries: 1.5,
        share: 0.25,
    };
    /// `soft` as for a pencil.
    pub fn graphite(soft: f32) -> Self {
        Self {
            dries: f32::INFINITY,
            share: 0.05 + 0.2 * soft.clamp(0., 1.),
        }
    }
}
/// A hand on its way over a sheet.
#[derive(Clone, Debug)]
pub struct Palm {
    grip: Grip,
    slides: Vec<Slide>,
}
impl Palm {
    /// A hand that rests on the sheet. The places say when, where the pen would be if the hand
    /// were at ease, and whether the hand is off the paper; in seconds and millimetres.
    pub fn new(grip: Grip, places: impl IntoIterator<Item = (f32, [f32; 2], bool)>) -> Self {
        /// It is looked at again when it has gone so far.
        const APART: f32 = 1.;
        let [side, below] = grip.rest();
        let mut slides = Vec::new();
        let mut last: Option<[f32; 2]> = None;
        for (at, [x, y], lifted) in places {
            if !(x.is_finite() && y.is_finite()) {
                continue;
            }
            let to = [x + side, y + below];
            match last {
                Some(_) if lifted => last = None,
                Some(from) if (to[0] - from[0]).hypot(to[1] - from[1]) >= APART => {
                    slides.push(Slide { from, to, at });
                    last = Some(to);
                }
                None if !lifted => last = Some(to),
                _ => {}
            }
        }
        Self { grip, slides }
    }
    /// How many millimetres the hand slid over the paper.
    pub fn slid(&self) -> f32 {
        let far = |s: &Slide| (s.to[0] - s.from[0]).hypot(s.to[1] - s.from[1]);
        self.slides.iter().map(far).sum()
    }
    /// Smears what was written last. The strokes are those the tool wrote on the sheet.
    pub fn smear(&self, sheet: &mut Sheet, strokes: &[Timed], loose: Loose) {
        /// Cells to a millimetre.
        const FINE: f32 = 2.;
        let [width, height] = sheet.size();
        let scale = sheet.scale;
        let Some(layer) = sheet.layers.last_mut().filter(|l| !l.paper) else {
            return;
        };
        let cells = [width, height].map(|v| (v as f32 / scale * FINE).ceil() as usize + 1);
        let cell = |x: f32, y: f32| {
            let [i, j] = [x * FINE, y * FINE];
            let inside = i >= 0. && j >= 0. && i < cells[0] as f32 && j < cells[1] as f32;
            inside.then(|| j as usize * cells[0] + i as usize)
        };
        // When each cell was written, by its strokes in order.
        let mut written = vec![Vec::<f32>::new(); cells[0] * cells[1]];
        for stroke in strokes {
            let count = stroke.points.len().max(2) - 1;
            for (i, p) in stroke.points.iter().enumerate() {
                let at = stroke.start + stroke.seconds * i as f32 / count as f32;
                if let Some(cell) = cell(p[0], p[1]) {
                    if written[cell].last().is_none_or(|t| at - t > 0.5) {
                        written[cell].push(at);
                    }
                }
            }
        }
        // Ink stays wet for long on paper that does not drink it.
        let dries = loose.dries * 0.3 / (0.1 + sheet.stock.thirst);
        let ([long, wide], way) = self.grip.shape();
        // How much was rubbed off each cell, and how much of that to the right.
        let mut rubbed = Plane::new(cells[0], cells[1]);
        for slide in &self.slides {
            let [from, to] = [slide.from, slide.to];
            let far = (to[0] - from[0]).hypot(to[1] - from[1]);
            let reach = long + far;
            let middle = [(from[0] + to[0]) / 2., (from[1] + to[1]) / 2.];
            let range = |middle: f32, most: usize| {
                let first = ((middle - reach) * FINE).max(0.) as usize;
                let last = ((middle + reach) * FINE).max(0.) as usize;
                first.min(most)..last.min(most)
            };
            for j in range(middle[1], cells[1]) {
                for i in range(middle[0], cells[0]) {
                    let times = &written[j * cells[0] + i];
                    let Some(first) = times.first().filter(|t| **t < slide.at) else {
                        continue;
                    };
                    let when = times.iter().rfind(|t| **t < slide.at).unwrap_or(first);
                    let [x, y] = [i, j].map(|v| (v as f32 + 0.5) / FINE);
                    let [dx, dy] = [x - middle[0], y - middle[1]];
                    let a = (dx * way[0] + dy * way[1]) / (long + 0.5 * far);
                    let b = (dx * way[1] - dy * way[0]) / (wide + 0.5 * far);
                    // The rest is round: its middle bears most of the weight.
                    let weight = (1.3 * (1. - a * a - b * b)).clamp(0., 1.);
                    let fresh = (-(slide.at - when) / dries).exp();
                    rubbed.at[j * cells[0] + i] += loose.share * weight * fresh * far / 8.;
                }
            }
        }
        if rubbed.at.iter().all(|v| *v < 1e-3) {
            return;
        }
        let (relief, seed) = (&sheet.relief, sheet.seed);
        // Most stays near, and a haze goes far.
        let keeps = [1.1f32, 7.].map(|mm| (-1. / (mm * scale)).exp());
        rows(&mut layer.plane.at, width, |y, row| {
            let down = y as f32 / scale;
            let mut carried = [0f32; 2];
            for (x, ink) in row.iter_mut().enumerate() {
                let right = x as f32 / scale;
                let taken = if *ink > 0. {
                    // Skin has ridges, and between them it does not touch.
                    let ridge = 0.65 + 0.7 * hills(seed ^ 0x71, right / 6., down / 0.32);
                    let much = rubbed.near(right * FINE, down * FINE) * ridge.max(0.05);
                    *ink * (1. - (-much).exp())
                } else {
                    0.
                };
                let high = 0.3 + 1.4 * relief.at[y * width + x].clamp(0., 1.);
                let mut left = 0.;
                for (hand, keep) in carried.iter_mut().zip(keeps) {
                    let gives = (*hand * (1. - keep) * high).min(*hand);
                    *hand -= gives;
                    left += gives;
                }
                carried[0] += 0.7 * taken;
                carried[1] += 0.3 * taken;
                *ink += left - taken;
            }
        });
    }
}
