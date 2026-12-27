//! What the writer wants: where the pen should be at each moment, how high, and where the hand
//! should lie for that.
use crate::Writer;

/// The moments are so far apart, in seconds.
pub const STEP: f32 = 0.002;
/// The arm is told where to go so long before the pen needs it there.
pub const LEAD: f32 = 0.1;
/// A finger gives way by a millimetre under so many newtons.
const SPRING: f32 = 1.2;
/// The pen goes so far up and down the page before the hand follows.
const HIGH: f32 = 9.;
/// No writing takes longer, in moments; the rest of it is left out.
const MOST: usize = 900_000;

/// One movement of the pen over the paper.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stroke {
    /// `x`, `y` and the width of the line there.
    pub points: Vec<[f32; 3]>,
}
/// What a pen did from where it touched the paper to where it left it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    /// `x`, `y` and the width that was asked for there.
    pub points: Vec<[f32; 3]>,
    /// One for each point.
    pub marks: Vec<Mark>,
    /// When it began and how long it took, in seconds.
    pub start: f32,
    pub seconds: f32,
}
/// How a pen touched the paper at one point.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mark {
    /// In newtons.
    pub force: f32,
    /// In millimetres a second.
    pub speed: f32,
    /// The way from the pen's tip to its other end, as long as one.
    pub pen: [f32; 3],
}
#[derive(Clone, Copy, Debug)]
pub struct Goal {
    pub at: f32,
    pub tip: [f32; 2],
    pub width: f32,
    /// Over the paper, or under it by as much as the finger should bend.
    pub height: f32,
    /// Where the pen would be if the hand were at ease.
    pub ease: [f32; 2],
    pub lifted: bool,
}
pub fn force(height: f32) -> f32 {
    (-height * SPRING).max(0.)
}
/// Smooth noise from −1 to 1.
pub fn wave(seed: u32, x: f32) -> f32 {
    let value = |i: f32| {
        let mut v = (i as i32 as u32).wrapping_mul(0x9e37_79b9) ^ seed.wrapping_mul(0x85eb_ca6b);
        v = (v ^ v >> 15).wrapping_mul(0x2c1b_3c6d);
        v = (v ^ v >> 12).wrapping_mul(0x297a_2d39);
        (v ^ v >> 15) as f32 / u32::MAX as f32 * 2. - 1.
    };
    let (i, t) = (x.floor(), x - x.floor());
    let t = t * t * (3. - 2. * t);
    value(i) * (1. - t) + value(i + 1.) * t
}
fn far(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
/// Strokes that go on where the last one ended are one movement.
fn joined(strokes: &[Stroke]) -> Vec<Vec<[f32; 3]>> {
    let mut all: Vec<Vec<[f32; 3]>> = Vec::new();
    for stroke in strokes {
        let points = stroke.points.iter().copied();
        let points = points.filter(|p| p.iter().all(|v| v.is_finite() && v.abs() < 1e5));
        let points: Vec<_> = points.collect();
        let Some(&first) = points.first() else {
            continue;
        };
        match all.last_mut() {
            Some(last) if far(last[last.len() - 1], first) < 0.15 => last.extend(points),
            _ => all.push(points),
        }
    }
    all
}
/// Points a tenth of a millimetre apart.
fn even(points: &[[f32; 3]]) -> Vec<[f32; 3]> {
    const APART: f32 = 0.1;
    let mut all = vec![points[0]];
    let mut left = APART;
    for pair in points.windows(2) {
        let long = far(pair[0], pair[1]);
        while left <= long && all.len() < MOST {
            let t = left / long;
            all.push([0, 1, 2].map(|i| pair[0][i] + (pair[1][i] - pair[0][i]) * t));
            left += APART;
        }
        left -= long;
    }
    all.push(points[points.len() - 1]);
    all
}
/// How fast a hand goes at each point: slower where it bends, by the law of the third root, and
/// never changing its speed at once.
fn speeds(points: &[[f32; 3]], pace: f32) -> Vec<f32> {
    let count = points.len();
    let mut all: Vec<f32> = (0..count)
        .map(|i| {
            let [a, b, c] = [i.saturating_sub(3), i, (i + 3).min(count - 1)].map(|i| points[i]);
            let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
            let turn = (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]);
            let bend = 2. * turn.abs() / (far(a, b) + far(b, c)).max(0.05);
            (38. * (bend + 0.04).powf(-1. / 3.)).min(105.) * pace
        })
        .collect();
    let gain = 1800. * pace * pace;
    let slow = 9. * pace;
    all[0] = all[0].min(slow);
    all[count - 1] = all[count - 1].min(slow);
    let reached = |v: f32, long: f32| (v * v + 2. * gain * long).sqrt();
    for i in 1..count {
        all[i] = all[i].min(reached(all[i - 1], far(points[i - 1], points[i])));
    }
    for i in (1..count).rev() {
        all[i - 1] = all[i - 1].min(reached(all[i], far(points[i - 1], points[i])));
    }
    all
}
/// `room` is how far the pen may go from its ease to either side of the page. The text goes on
/// to where `on` points.
pub fn plan(writer: &Writer, strokes: &[Stroke], room: [f32; 2], on: f32) -> Vec<Goal> {
    // How far the pen goes on, and falls back, before the hand follows.
    let [back, ahead] = if on > 0. { room } else { [room[1], room[0]] };
    let off = |x: f32, ease: f32| (x - ease) * on;
    let mut all: Vec<Goal> = Vec::new();
    let moves = joined(strokes);
    let deep = writer.press / SPRING;
    let mut ease: Option<[f32; 2]> = None;
    let add = |all: &mut Vec<Goal>, goal: Goal| {
        if all.len() < MOST {
            let at = all.len() as f32 * STEP;
            all.push(Goal { at, ..goal });
        }
    };
    let mut last: Option<[f32; 3]> = None;
    let mut gone = 0f32;
    for (number, points) in moves.iter().enumerate() {
        let own = wave(writer.seed ^ 0x51, number as f32 * 7.7);
        let first = points[0];
        // Where the hand lies for this stroke.
        let old = ease;
        let fresh = [first[0] + 0.7 * back * on, first[1]];
        let line = old.is_none_or(|e| (first[1] - e[1]).abs() > 7.);
        let out = old.is_none_or(|e| !(-back..0.6 * ahead).contains(&off(first[0], e[0])));
        let mut now = if line || out {
            fresh
        } else {
            old.unwrap_or(fresh)
        };
        // The way through the air: longer ways take longer, but not as much longer.
        let from = last.unwrap_or([first[0] - 4. * on, first[1] - 4., first[2]]);
        let long = far(from, first);
        let flies = long > 25.;
        let seconds = (0.08 + 0.045 * long.sqrt() + 0.1 * f32::from(flies)) / writer.pace;
        let count = (seconds / STEP) as usize;
        let high = (1.2 + 0.45 * long.sqrt()).min(7.);
        for i in 0..count {
            let t = (i + 1) as f32 / (count + 1) as f32;
            let s = t * t * t * (10. + t * (6. * t - 15.));
            // The first time it only comes down.
            let up = if last.is_some() { t } else { t.max(0.5) };
            let arch = (4. * up * (1. - up)).powf(0.7);
            // The arm sets off when the pen is off the paper, not before.
            let waits = flies && t * seconds < LEAD + 0.06;
            add(
                &mut all,
                Goal {
                    at: 0.,
                    tip: [0, 1].map(|n| from[n] + (first[n] - from[n]) * s),
                    width: first[2],
                    height: high * arch - deep * (1. - arch).powi(4),
                    ease: old.filter(|_| waits).unwrap_or(now),
                    lifted: flies && (0.15..0.9).contains(&t),
                },
            );
        }
        let points = even(points);
        let speeds = speeds(&points, writer.pace);
        // A dot is pressed for a moment.
        let least = (0.05 / writer.pace / STEP) as usize;
        let (mut at, mut part, mut made) = (0, 0f32, 0);
        while at + 1 < points.len() || made < least {
            let next = (at + 1).min(points.len() - 1);
            let (a, b) = (points[at], points[next]);
            let long = far(a, b).max(1e-4);
            let t = (part / long).min(1.);
            let p = [0, 1, 2].map(|n| a[n] + (b[n] - a[n]) * t);
            now[0] = p[0] - on * off(p[0], now[0]).clamp(-back, ahead);
            // Letters are made by the fingers, and only a long sweep takes the hand along.
            now[1] = p[1] - (p[1] - now[1]).clamp(-HIGH, HIGH);
            let down = (b[1] - a[1]) / long;
            // A hand tires and gathers itself over a word or two, and fingers waver over a
            // letter.
            let waver = 0.26 * wave(writer.seed ^ 0x52, gone / 23.)
                + 0.22 * wave(writer.seed ^ 0x53, gone / 3.1)
                + 0.1 * own;
            let hard = 1. + 0.22 * down + 2. * writer.uneven * waver;
            add(
                &mut all,
                Goal {
                    at: 0.,
                    tip: [p[0], p[1]],
                    width: p[2],
                    height: -deep * hard.max(0.25),
                    ease: now,
                    lifted: false,
                },
            );
            made += 1;
            if all.len() >= MOST {
                break;
            }
            let speed = speeds[at] + (speeds[next] - speeds[at]) * t;
            part += speed.max(1.) * STEP;
            gone += speed.max(1.) * STEP;
            while at + 1 < points.len() {
                let long = far(points[at], points[at + 1]);
                if part < long {
                    break;
                }
                part -= long;
                at += 1;
            }
        }
        last = points.last().copied();
        ease = Some(now);
    }
    // The pen is put away.
    if let Some(end) = all.last().copied() {
        for i in 0..(0.25 / STEP) as usize {
            let t = i as f32 * STEP / 0.25;
            add(
                &mut all,
                Goal {
                    height: end.height + (5. - end.height) * t,
                    lifted: false,
                    ..end
                },
            );
        }
    }
    all
}
