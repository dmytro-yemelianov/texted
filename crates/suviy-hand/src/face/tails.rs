//! Flourishes that end a word: a letter's last stroke runs on once a space follows.
//!
//! A tail has no points of its own. It is a run with a few properties, each a number or a
//! range, and every writing takes its own values from the ranges.
use super::{node, noise, Form, Letter, Stroke};
use serde::Deserialize;
use std::f32::consts::{PI, TAU};

#[derive(Deserialize, Clone, Copy, Debug)]
#[serde(untagged)]
pub(super) enum Range {
    One(f32),
    Between([f32; 2]),
}
impl Range {
    fn ends(self) -> [f32; 2] {
        match self {
            Self::One(v) => [v, v],
            Self::Between(ends) => ends,
        }
    }
    pub fn within(self, what: &str, from: f32, to: f32) -> Result<(), String> {
        let [a, b] = self.ends();
        if from <= a && a <= b && b <= to {
            return Ok(());
        }
        Err(format!(
            "{what} is {a} to {b}, expected a range within {from} to {to}"
        ))
    }
    /// The value at a `share` from 0 to 1 of the way.
    pub fn at(self, share: f32) -> f32 {
        let [from, to] = self.ends();
        from + (to - from) * share
    }
}
const NONE: Range = Range::One(0.);

/// Lengths are in x-heights.
#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Tail {
    pub name: String,
    pub letters: String,
    /// How often a hand takes it, against the letter's other tails.
    #[serde(default = "one")]
    pub weight: f32,
    /// How far it runs to the right, and how much higher it ends.
    length: Range,
    #[serde(default = "none")]
    rise: Range,
    /// 0 rises evenly; the more, the later and the steeper.
    #[serde(default = "none")]
    bend: Range,
    /// How far it sags on the way.
    #[serde(default = "none")]
    dip: Range,
    #[serde(default = "none")]
    waves: Range,
    #[serde(default = "none")]
    swell: Range,
    /// The radius of a loop on the way: above the line, or below it when negative.
    #[serde(default = "none", rename = "loop")]
    looped: Range,
    /// Where the loop is, as a share of the length.
    #[serde(default = "half")]
    loop_at: Range,
    /// Turns under and runs back this far.
    #[serde(default = "none")]
    back: Range,
    /// How deep it turns under.
    #[serde(default = "half")]
    depth: Range,
    /// The turns of a spiral at the end: to the left, or to the right when negative.
    #[serde(default = "none")]
    curl: Range,
    #[serde(default = "quarter")]
    radius: Range,
    /// The width in the middle and at the end. The face's hairline unless given.
    press: Option<Range>,
    tip: Option<Range>,
}
pub(super) fn one() -> f32 {
    1.
}
pub(super) fn none() -> Range {
    NONE
}
pub(super) fn half() -> Range {
    Range::One(0.5)
}
pub(super) fn quarter() -> Range {
    Range::One(0.25)
}

impl Tail {
    pub fn check(&self) -> Result<(), String> {
        let hair = Range::One(0.1);
        let limits = [
            ("length", self.length, 0.05, 6.),
            ("rise", self.rise, -4., 4.),
            ("bend", self.bend, 0., 6.),
            ("dip", self.dip, -2., 2.),
            ("waves", self.waves, 0., 6.),
            ("swell", self.swell, 0., 1.),
            ("loop", self.looped, -1.5, 1.5),
            ("loop_at", self.loop_at, 0.05, 0.95),
            ("back", self.back, 0., 8.),
            ("depth", self.depth, 0.1, 3.),
            ("curl", self.curl, -4., 4.),
            ("radius", self.radius, 0.03, 2.),
            ("press", self.press.unwrap_or(hair), 0.001, 2.),
            ("tip", self.tip.unwrap_or(hair), 0.001, 2.),
        ];
        for (what, range, from, to) in limits {
            range.within(what, from, to)?;
        }
        Ok(())
    }
    /// Whether some form of the letter lets the pen run on.
    pub fn fits(letter: &Letter) -> bool {
        letter.forms.iter().any(|f| f.exit != super::Exit::Lift)
    }
    pub fn salt(&self) -> u32 {
        Form::salt(&self.name)
    }
    /// The run as one writing draws it, from 0,0. `slope` is how steeply the letter leaves.
    pub fn stroke(&self, seed: u32, slope: f32, hair: f32) -> Stroke {
        /// Enough for three points on every wave.
        const STEPS: usize = 18;
        /// How far the hand moves on during a loop, in its radii.
        const CARRY: f32 = 0.6;
        let mut salt = self.salt();
        let mut take = |range: Range| {
            salt = salt.wrapping_add(7919);
            range.at((noise(seed ^ salt) + 1.) / 2.)
        };
        let (length, rise, bend) = (take(self.length), take(self.rise), take(self.bend));
        let (dip, waves, swell) = (take(self.dip), take(self.waves), take(self.swell));
        let (looped, loop_at) = (take(self.looped), take(self.loop_at));
        let (back, depth) = (take(self.back), take(self.depth));
        let (curl, radius) = (take(self.curl), take(self.radius));
        let press = self.press.map_or(hair, &mut take);
        let tip = self.tip.map_or(hair, &mut take);

        let plain = |t: f32| {
            let wave = swell * (TAU * waves * t).sin() * (PI * t).sin();
            // Deepest a third of the way.
            let sag = dip * 6.75 * t * (1. - t).powi(2);
            rise * t.powf(1. + bend) - sag + wave
        };
        // It leaves the way the letter's own stroke goes and soon forgets it.
        let bent = slope * length - plain(0.01) / 0.01;
        let base = |t: f32| [length * t, plain(t) + bent * t * (1. - t).powi(5)];
        let mut path: Vec<[f32; 2]> = Vec::new();
        // How far a loop has carried the rest along.
        let mut carried = 0.;
        for i in 1..=STEPS {
            let (before, t) = ((i - 1) as f32 / STEPS as f32, i as f32 / STEPS as f32);
            if looped.abs() > 0.02 && (before..t).contains(&loop_at) {
                let (p, q) = (base(loop_at - 0.02), base(loop_at + 0.02));
                let heading = (q[1] - p[1]).atan2(q[0] - p[0]);
                let start = base(loop_at);
                let radius = looped.abs();
                for k in 0..=8 {
                    let share = k as f32 / 8.;
                    let [x, y] = arc(heading, looped.signum() * TAU * share, radius);
                    // Taller than wide, as a quick hand makes it.
                    path.push([start[0] + 0.6 * x + CARRY * radius * share, start[1] + y]);
                }
                carried = CARRY * radius;
                continue;
            }
            // Points crowded around a loop would dent it.
            if carried > 0. && t - loop_at < 0.08 {
                continue;
            }
            let [x, y] = base(t);
            path.push([x + carried, y]);
        }
        if back > 0. {
            let end = path[path.len() - 1];
            let from = path[path.len() - 2];
            let heading = (end[1] - from[1]).atan2(end[0] - from[0]);
            turn(&mut path, -PI - heading, 6, &|_| depth / 2.);
            let [x, y] = path[path.len() - 1];
            for k in 1..=6 {
                let t = k as f32 / 6.;
                path.push([x - back * t, y - 0.12 * back.sqrt() * (PI * t).sin()]);
            }
        }
        if curl.abs() > 0.02 {
            let steps = (curl.abs() * 10.).ceil() as usize;
            turn(&mut path, curl * TAU, steps, &|t| radius * (1. - 0.65 * t));
        }
        let last = path.len() as f32;
        path.iter()
            .enumerate()
            .map(|(i, p)| {
                let t = (i + 1) as f32 / last;
                let middle = (PI * t).sin();
                let w = hair + (press - hair) * middle + (tip - hair) * t.powi(4);
                node(p[0], p[1], w.max(0.001))
            })
            .collect()
    }
}
/// Runs on from the end of `path` around an `angle`, on a radius that may change on the way.
pub(super) fn turn(
    path: &mut Vec<[f32; 2]>,
    angle: f32,
    steps: usize,
    radius: &dyn Fn(f32) -> f32,
) {
    let mut at = path[path.len() - 1];
    let from = path[path.len() - 2];
    let mut heading = (at[1] - from[1]).atan2(at[0] - from[0]);
    let part = angle / steps as f32;
    for k in 0..steps {
        let [x, y] = arc(heading, part, radius((k as f32 + 0.5) / steps as f32));
        at = [at[0] + x, at[1] + y];
        heading += part;
        path.push(at);
    }
}
/// How far the pen gets when it turns by `angle` on a circle: to the left when positive.
fn arc(heading: f32, angle: f32, radius: f32) -> [f32; 2] {
    let side = angle.signum() * radius;
    let to = heading + angle;
    [
        side * (to.sin() - heading.sin()),
        side * (heading.cos() - to.cos()),
    ]
}
