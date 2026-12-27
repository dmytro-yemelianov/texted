//! How a hand moves a tool along a stroke, and how hard it presses.
use crate::{random::hills, Stroke};

/// How heavy a hand is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Hand {
    /// From a light hand, 0.5, to one that nearly tears the paper, 2; 1 is ordinary.
    pub press: f32,
    /// How much its pressure wavers, from a machine, 0, to a restless hand, 1.
    pub uneven: f32,
}
impl Default for Hand {
    fn default() -> Self {
        Self {
            press: 1.,
            uneven: 0.5,
        }
    }
}
/// A hand at work on a text.
pub struct Arm<'a> {
    hand: Hand,
    seed: u32,
    strokes: Vec<&'a Stroke>,
    /// The width of an ordinary line of this text, in millimetres.
    usual: f32,
    /// How far it has written, in millimetres.
    gone: f32,
}
impl<'a> Arm<'a> {
    pub fn new(hand: Hand, seed: u32, strokes: impl IntoIterator<Item = &'a Stroke>) -> Self {
        let strokes: Vec<_> = strokes.into_iter().collect();
        let widths = || strokes.iter().flat_map(|s| s.iter()).map(|p| p[2]);
        let widths = || widths().filter(|w| w.is_finite() && *w > 0.);
        let usual = widths().sum::<f32>() / widths().count().max(1) as f32;
        let tame = |v: f32, most: f32| if v.is_finite() { v.clamp(0., most) } else { 1. };
        Self {
            hand: Hand {
                press: tame(hand.press, 3.),
                uneven: tame(hand.uneven, 1.),
            },
            seed,
            strokes,
            usual: usual.max(1e-3),
            gone: 0.,
        }
    }
    pub fn len(&self) -> usize {
        self.strokes.len()
    }
    /// Whether the pen stayed on the paper between stroke `at` and the one before it.
    pub fn stays(&self, at: usize) -> bool {
        let ends = at.checked_sub(1).and_then(|before| {
            let last = self.strokes.get(before)?.last()?;
            Some((last, self.strokes.get(at)?.first()?))
        });
        ends.is_some_and(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]) < 0.3 * self.usual)
    }
    /// The places of stroke `at`, a point apart, for a sheet with `scale` points to a millimetre.
    pub fn stroke(&mut self, at: usize, scale: f32) -> Vec<Touch> {
        let ends = [!self.stays(at), !self.stays(at + 1)];
        let mut touches = along(self.strokes[at], scale, ends);
        let long = touches.len();
        let wavers = 2. * self.hand.uneven;
        let wave = |salt: u32, x: f32| hills(self.seed ^ salt, x, 0.);
        let own = wave(0x51, at as f32 * 7.7);
        for (i, touch) in touches.iter_mut().enumerate() {
            let [from, to] = [i, long - 1 - i].map(|v| v as f32 / scale);
            let here = self.gone + from;
            // A hand tires and gathers itself over a word or two; fingers waver over a letter;
            // muscles tremble.
            let mut lean = 1.
                + wavers
                    * (0.26 * wave(0x52, here / 23.)
                        + 0.22 * wave(0x53, here / 3.1)
                        + 0.05 * wave(0x54, here / 0.45)
                        + 0.1 * own);
            // It leans where it is slow, and hardly touches where it flies.
            lean *= 1. + wavers * 0.22 * (0.75 - touch.speed);
            // It lands softly or with a thud, and mostly leaves in passing.
            if ends[0] {
                lean *= 1. + wavers * (0.35 * own - 0.12) * (-from / 0.4).exp();
            }
            if ends[1] && long as f32 > 1.2 * scale {
                lean *= 1. - (0.12 + 0.2 * wavers) * (-to / 0.45).exp();
            }
            touch.lean = (lean * self.hand.press).clamp(0.15, 3.);
            // A face has its broad lines where the hand presses.
            let broad = (2. * touch.half / scale / self.usual)
                .powf(0.35)
                .clamp(0.7, 1.4);
            touch.press *= touch.lean * broad;
        }
        self.gone += long as f32 / scale;
        touches
    }
}

/// The tool at one place, in points of the sheet.
#[derive(Clone, Copy, Debug)]
pub struct Touch {
    pub x: f32,
    pub y: f32,
    /// Half the width of the line.
    pub half: f32,
    /// Where it goes.
    pub to: [f32; 2],
    /// How hard it is pressed; 1 is ordinary.
    pub press: f32,
    /// The part of it that the width of the line does not show yet.
    pub lean: f32,
    /// How far its way turned since the last place, in radians.
    pub turn: f32,
    /// How fast it goes; 1 is in the middle of a long straight line.
    pub speed: f32,
}
/// Places a point apart along a stroke, for a sheet with `scale` points to a millimetre. `ends`
/// tells whether the pen comes down at its beginning and goes up at its end.
fn along(stroke: &Stroke, scale: f32, ends: [bool; 2]) -> Vec<Touch> {
    /// How far around a place its direction is taken, in millimetres.
    const REACH: f32 = 0.12;
    let points: Vec<_> = stroke
        .iter()
        .filter(|p| p.iter().all(|v| v.is_finite()))
        .map(|p| p.map(|v| v * scale))
        .collect();
    let mut places: Vec<[f32; 3]> = Vec::new();
    let mut left = 0.;
    for pair in points.windows(2) {
        let long = (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1]);
        let mut at = left;
        while at < long {
            let t = at / long;
            places.push([0, 1, 2].map(|i| pair[0][i] + (pair[1][i] - pair[0][i]) * t));
            at += 1.;
        }
        left = at - long;
    }
    // A dot, too, is pressed for a while.
    if places.len() < 2 {
        places = points.last().map_or(vec![], |&p| vec![p; 4]);
    }
    let reach = ((REACH * scale) as usize).max(1);
    let mut before: Option<[f32; 2]> = None;
    (0..places.len())
        .map(|i| {
            let from = places[i.saturating_sub(reach)];
            let next = places[(i + reach).min(places.len() - 1)];
            let way = [next[0] - from[0], next[1] - from[1]];
            let long = way[0].hypot(way[1]);
            let to = if long > 1e-3 {
                [way[0] / long, way[1] / long]
            } else {
                before.unwrap_or([0., 1.])
            };
            let old = before.replace(to).unwrap_or(to);
            let turn = (old[0] * to[1] - old[1] * to[0]).atan2(old[0] * to[0] + old[1] * to[1]);
            let [x, y, width] = places[i];
            // A hand slows down in a bend, and where it begins and ends.
            let bend = (turn.abs() * scale / 47.).cbrt();
            let [first, last] = [(ends[0], i), (ends[1], places.len() - 1 - i)]
                .map(|(there, far)| if there { far as f32 } else { f32::MAX });
            let end = first.min(last) / (0.5 * scale);
            Touch {
                x,
                y,
                half: (width / 2.).max(0.5),
                to,
                // The fingers pull down harder than they push up.
                press: 1. + 0.28 * to[1],
                lean: 1.,
                turn: turn.abs(),
                speed: (0.45 + 0.55 * end.min(1.)) / (1. + 5. * bend),
            }
        })
        .collect()
}
