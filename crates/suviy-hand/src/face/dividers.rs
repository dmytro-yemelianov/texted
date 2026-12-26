//! Ornaments between the parts of a text and at its end.
//!
//! A line of its own that holds nothing but a mark, such as `***`, is written as one of the
//! ornaments the face has for that mark. Like a tail, an ornament is a few properties, and
//! every writing takes its own values from their ranges.
use super::{
    draw_lots, node, noise,
    tails::{half, none, one, quarter, turn, Range},
    trace, Form, Stroke,
};
use serde::Deserialize;
use std::f32::consts::{PI, TAU};

/// The width of the cell of one character of a mark, in x-heights.
pub(super) const CELL: f32 = 0.7;

/// Where a character stands in the mark of a line that is an ornament.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) struct Place {
    /// The first of the face's dividers with this mark.
    pub first: u8,
    pub at: u8,
    pub last: bool,
}

/// Lengths are in x-heights.
#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Divider {
    pub name: String,
    pub mark: String,
    /// How often a hand takes it, against others with the same mark.
    #[serde(default = "one")]
    pub weight: f32,
    width: Range,
    /// Strokes under each other, how far apart, and how wide the last is against the first.
    #[serde(default = "single")]
    rows: Range,
    #[serde(default = "quarter")]
    gap: Range,
    #[serde(default = "single")]
    narrow: Range,
    /// 1 narrows evenly; the less, the sooner.
    #[serde(default = "single")]
    fade: Range,
    /// The pen zigzags from one row into the next.
    #[serde(default)]
    joined: bool,
    /// Pieces each row is broken into.
    #[serde(default = "single")]
    pieces: Range,
    /// How far a row sags in the middle.
    #[serde(default = "none")]
    dip: Range,
    #[serde(default = "none")]
    waves: Range,
    #[serde(default = "none")]
    swell: Range,
    /// Loops along a row and their radius.
    #[serde(default = "none")]
    loops: Range,
    #[serde(default = "quarter")]
    size: Range,
    /// The turns of the spirals at both ends: up, or down when negative.
    #[serde(default = "none")]
    curl: Range,
    #[serde(default = "half")]
    radius: Range,
    press: Option<Range>,
    tip: Option<Range>,
}
fn single() -> Range {
    Range::One(1.)
}

impl Divider {
    pub fn check(&self) -> Result<(), String> {
        let length = self.mark.chars().count();
        if !(3..=8).contains(&length) || self.mark.chars().any(|c| c.is_alphanumeric() || c == ' ')
        {
            return Err("a mark is 3 to 8 signs".into());
        }
        let hair = Range::One(0.1);
        for (what, range, from, to) in [
            ("width", self.width, 0.5, 24.),
            ("rows", self.rows, 1., 16.),
            ("gap", self.gap, 0.02, 2.),
            ("narrow", self.narrow, 0., 2.),
            ("fade", self.fade, 0.1, 4.),
            ("pieces", self.pieces, 1., 16.),
            ("dip", self.dip, -2., 2.),
            ("waves", self.waves, 0., 24.),
            ("swell", self.swell, 0., 1.),
            ("loops", self.loops, 0., 16.),
            ("size", self.size, 0.03, 1.5),
            ("curl", self.curl, -4., 4.),
            ("radius", self.radius, 0.03, 2.),
            ("press", self.press.unwrap_or(hair), 0.001, 2.),
            ("tip", self.tip.unwrap_or(hair), 0.001, 2.),
        ] {
            range.within(what, from, to)?;
        }
        Ok(())
    }
    /// Finds the mark that is all there is on a line.
    pub fn place(dividers: &[Self], line: &[char], at: usize) -> Option<Place> {
        if dividers.is_empty() {
            return None;
        }
        let start = line.iter().position(|c| !c.is_whitespace())?;
        let end = line.iter().rposition(|c| !c.is_whitespace())? + 1;
        if !(start..end).contains(&at) || end - start > 8 {
            return None;
        }
        let mark = || line[start..end].iter().copied();
        let first = dividers.iter().position(|d| d.mark.chars().eq(mark()))?;
        Some(Place {
            first: first as u8,
            at: (at - start) as u8,
            last: at + 1 == end,
        })
    }
    /// The one of those with the same mark that this writing takes.
    pub fn choose(dividers: &[Self], first: u8, seed: u32) -> Option<&Self> {
        let mark = &dividers.get(usize::from(first))?.mark;
        let mut same = dividers.iter().filter(|d| d.mark == *mark);
        let lots = same.clone().map(|d| (Form::salt(&d.name), d.weight));
        same.nth(draw_lots(lots, seed)?)
    }
    /// The ornament as one writing draws it, from x 0 to its width, `y` up from the baseline.
    pub fn strokes(&self, seed: u32, hair: f32) -> Vec<Vec<[f32; 3]>> {
        let mut salt = Form::salt(&self.name);
        let mut lot = || {
            salt = salt.wrapping_add(7919);
            noise(seed ^ salt)
        };
        let mut take = |range: Range| range.at((lot() + 1.) / 2.);
        let width = take(self.width);
        let rows = take(self.rows).round().max(1.) as usize;
        let pieces = take(self.pieces).round().max(1.) as usize;
        let (gap, narrow) = (take(self.gap), take(self.narrow));
        let fade = take(self.fade);
        let (dip, waves, swell) = (take(self.dip), take(self.waves), take(self.swell));
        let (loops, size) = (take(self.loops).round(), take(self.size));
        let (curl, radius) = (take(self.curl), take(self.radius));
        let press = self.press.map_or(hair, &mut take);
        let tip = self.tip.map_or(hair, &mut take);

        // Around the middle of small letters.
        let top = 0.5 + (rows - 1) as f32 * gap / 2.;
        let mut strokes: Vec<Vec<[f32; 2]>> = Vec::new();
        for row in 0..rows {
            let share = row as f32 / (rows - 1).max(1) as f32;
            let half = width / 2. * (1. + (narrow - 1.) * share.powf(fade));
            // No row is quite under the other, and none is quite level.
            let middle = width / 2. + lot() * 0.12 * gap.min(1.);
            let uneven = if self.joined { 0.18 } else { 0.05 };
            let (left, right) = (half * (1. + uneven * lot()), half * (1. + uneven * lot()));
            let tilt = 0.025 * half * lot();
            let y = top - row as f32 * gap;
            let steps = (8. * waves.max(loops * 1.5)).max(10.).ceil() as usize;
            let mut path: Vec<[f32; 2]> = (0..=steps)
                .map(|i| {
                    let t = i as f32 / steps as f32;
                    let ease = (PI * t).sin().max(0.);
                    let turn = TAU * loops * t;
                    let ring = if loops > 0. { size } else { 0. };
                    let down = match self.joined {
                        true if row % 2 == 1 => gap * (1. - t),
                        true => gap * t,
                        false => 0.,
                    };
                    let run = middle - left + (left + right) * t;
                    [
                        run - 1.4 * ring * turn.sin(),
                        y - down + ring * (1. - turn.cos()) - dip * ease
                            + swell * (TAU * waves * t).sin() * ease.sqrt()
                            + tilt * (2. * t - 1.),
                    ]
                })
                .collect();
            if curl.abs() > 0.02 {
                let steps = (curl.abs() * 10.).ceil() as usize;
                let shrink = |t: f32| radius * (1. - 0.65 * t);
                turn(&mut path, curl * TAU, steps, &shrink);
                path.reverse();
                turn(&mut path, -curl * TAU * (1. + 0.12 * lot()), steps, &shrink);
                path.reverse();
            }
            if self.joined {
                if row % 2 == 1 {
                    path.reverse();
                }
                match strokes.last_mut() {
                    // Both rows would have a point at the turn.
                    Some(last) => last.extend(path.into_iter().skip(1)),
                    None => strokes.push(path),
                }
            } else if pieces > 1 {
                strokes.extend((0..pieces).map(|k| {
                    let at = |share: f32| {
                        let i = share / pieces as f32 * (path.len() - 1) as f32;
                        let (a, b) = (path[i as usize], path[(i as usize + 1).min(path.len() - 1)]);
                        [0, 1].map(|axis| a[axis] + (b[axis] - a[axis]) * i.fract())
                    };
                    let k = k as f32;
                    vec![at(k + 0.02), at(k + 0.35), at(k + 0.68 + 0.08 * lot())]
                }));
            } else {
                strokes.push(path);
            }
        }
        strokes
            .iter()
            .map(|path| {
                let last = (path.len() - 1) as f32;
                let nodes: Stroke = path
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        let t = i as f32 / last;
                        let w = hair + (press - hair) * (PI * t).sin() + (tip - hair) * t.powi(4);
                        node(p[0], p[1], w.max(0.001))
                    })
                    .collect();
                trace(&nodes, 0)
            })
            .collect()
    }
}
