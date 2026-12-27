//! An arm that writes.
//!
//! Shoulder and elbow carry the wrist along the line, the wrist turns the hand on its heel, three
//! fingers draw the pen in and push it out, and press it to the paper or lift it. Each joint is
//! a mass between two muscles that pull against each other; it follows what the writer wants
//! only as fast as they can. Letters become round when they are written in a hurry, and a pen
//! leaves the paper a moment after it was told to.
//!
//! Lengths are in millimetres with `y` down, times in seconds, forces in newtons. The numbers
//! are chosen to look right, not measured on people.
mod joint;
mod plan;
#[cfg(test)]
mod tests;
pub use plan::Stroke;

use joint::Joint;
use plan::{Goal, STEP};

/// Where the hand lies against the pen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hold {
    Right,
    Left,
    /// A left hand on the line that it writes.
    LeftSide,
    /// A left hand bent around from above.
    LeftHook,
}
impl Hold {
    pub const ALL: [(&'static str, Self); 4] = [
        ("right", Self::Right),
        ("left", Self::Left),
        ("left_side", Self::LeftSide),
        ("left_hook", Self::LeftHook),
    ];
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(n, _)| *n == name).map(|h| h.1)
    }
    /// The way from the pen to the wrist.
    fn way(self) -> [f32; 2] {
        match self {
            Self::Right => [0.66, 0.751_27],
            Self::Left => [-0.66, 0.751_27],
            Self::LeftSide => [-0.94, 0.341_17],
            Self::LeftHook => [-0.6, -0.8],
        }
    }
    /// From the elbow to the shoulder, seen from above.
    fn upper(self) -> [f32; 2] {
        match self {
            Self::Right => [-70., 185.],
            Self::Left | Self::LeftSide => [70., 185.],
            Self::LeftHook => [90., 260.],
        }
    }
}
/// What there is to say about a writer.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Writer {
    pub hold: Hold,
    /// 1 is ordinary, 2 twice as fast.
    pub pace: f32,
    /// How hard the pen is pressed, in newtons.
    pub press: f32,
    /// How well the slowness of the muscles is made up for, from 0 to 1.
    pub skill: f32,
    /// From a steady hand, 0, to a shaking one, 1.
    pub tremor: f32,
    /// How far the muscles are tensed against each other, from 0 to 1. A tense hand is quicker
    /// and tires sooner.
    pub tone: f32,
    pub seed: u32,
}
impl Default for Writer {
    fn default() -> Self {
        Self {
            hold: Hold::Right,
            pace: 1.,
            press: 1.2,
            skill: 0.8,
            tremor: 0.1,
            tone: 0.2,
            seed: 1,
        }
    }
}
/// From the wrist to the tip of the pen, with fingers at ease.
pub const HAND: f32 = 92.;
pub const FOREARM: f32 = 250.;
/// How far the wrist turns to a side while the heel of the hand stays, in radians.
pub const TURN: f32 = 0.16;
/// How far the fingers draw the pen in or push it out.
pub const REACH: f32 = 11.;

/// Two muscles that pull against each other, each from 0 to 1.
pub type Pair = [f32; 2];
/// The arm at one moment.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Frame {
    pub at: f32,
    pub tip: [f32; 2],
    /// How high the pen is over the paper; 0 when it touches.
    pub height: f32,
    /// How hard the pen presses.
    pub force: f32,
    pub wrist: [f32; 2],
    pub elbow: [f32; 2],
    /// The wrist's angle, in radians from the middle, and the fingers' reach.
    pub turn: f32,
    pub reach: f32,
    /// The heel of the hand is off the paper.
    pub lifted: bool,
    /// Those that push the pen out and draw it in.
    pub fingers: Pair,
    /// Those that turn the hand to either side.
    pub sides: Pair,
    /// Those that press the pen down and lift it.
    pub grip: Pair,
    /// Those that carry the forearm along the line and back.
    pub arm: Pair,
}
/// A writing as an arm made it.
#[derive(Clone, Debug)]
pub struct Motion {
    pub frames: Vec<Frame>,
    pub shoulder: [f32; 2],
    /// What the pen left on the paper: `x`, `y` and the width of the line, with the time of
    /// its beginning and how long it took.
    pub strokes: Vec<Stroke>,
    hold: Hold,
}
impl Motion {
    /// The strip of paper that the pen reaches while the heel of the hand stays at `wrist`.
    pub fn zone(&self, wrist: [f32; 2]) -> Vec<[f32; 2]> {
        let at = |turn: f32, reach: f32| place(self.hold, wrist, turn, reach);
        let sweep = |reach: f32, side: f32| {
            (0..=12).map(move |i| (side * (i as f32 / 6. - 1.) * TURN, reach))
        };
        sweep(REACH, 1.)
            .chain(sweep(-REACH, -1.))
            .map(|(turn, reach)| at(turn, reach))
            .collect()
    }
    /// Its length in seconds.
    pub fn seconds(&self) -> f32 {
        self.frames.last().map_or(0., |f| f.at)
    }
}
/// The tip of the pen for a wrist, an angle and a reach.
fn place(hold: Hold, wrist: [f32; 2], turn: f32, reach: f32) -> [f32; 2] {
    let [x, y] = hold.way();
    let (sin, cos) = turn.sin_cos();
    let long = HAND + reach;
    let way = [-(x * cos - y * sin), -(x * sin + y * cos)];
    [wrist[0] + way[0] * long, wrist[1] + way[1] * long]
}
/// The angle and the reach with which the pen comes to `tip`.
fn solve(hold: Hold, wrist: [f32; 2], tip: [f32; 2]) -> [f32; 2] {
    let [x, y] = hold.way().map(|v| -v);
    let [dx, dy] = [tip[0] - wrist[0], tip[1] - wrist[1]];
    let turn = (x * dy - y * dx).atan2(x * dx + y * dy);
    [turn, dx.hypot(dy) - HAND]
}
/// The elbow between a shoulder that stays and a wrist.
fn elbow(hold: Hold, shoulder: [f32; 2], wrist: [f32; 2]) -> [f32; 2] {
    let [dx, dy] = [shoulder[0] - wrist[0], shoulder[1] - wrist[1]];
    let upper = hold.upper();
    let upper = upper[0].hypot(upper[1]);
    let far = dx
        .hypot(dy)
        .clamp((FOREARM - upper).abs() + 1., FOREARM + upper - 1.);
    let along = (FOREARM * FOREARM - upper * upper + far * far) / (2. * far);
    let off = (FOREARM * FOREARM - along * along).max(0.).sqrt();
    // An elbow points away from the body.
    let side = if hold == Hold::Right { 1. } else { -1. };
    let [x, y] = [dx / far, dy / far];
    [
        wrist[0] + x * along + side * y * off,
        wrist[1] + y * along - side * x * off,
    ]
}
/// Writes strokes as an arm would.
pub fn write(writer: &Writer, strokes: &[Stroke]) -> Motion {
    let sane = |v: f32, from: f32, to: f32| {
        if v.is_finite() {
            v.clamp(from, to)
        } else {
            from
        }
    };
    let writer = &Writer {
        pace: sane(writer.pace, 0.2, 4.),
        press: sane(writer.press, 0.1, 6.),
        skill: sane(writer.skill, 0., 1.),
        tremor: sane(writer.tremor, 0., 1.),
        tone: sane(writer.tone, 0., 1.),
        ..*writer
    };
    let hold = writer.hold;
    let goals = plan::plan(writer, strokes);
    let mut motion = Motion {
        frames: Vec::with_capacity(goals.len()),
        shoulder: [0.; 2],
        strokes: Vec::new(),
        hold,
    };
    let Some(first) = goals.first() else {
        return motion;
    };
    let way = hold.way();
    let wrist_for = |ease: [f32; 2]| [ease[0] + way[0] * HAND, ease[1] + way[1] * HAND];
    // Tense muscles are stiffer springs.
    let quick = 0.85 + 0.5 * writer.tone;
    let start = wrist_for(first.ease);
    let mut arm = start.map(|v| Joint::at(v, 2.6 * quick));
    let over = arm.map(|j| j.at);
    motion.shoulder = [
        over[0] + way[0] * FOREARM + hold.upper()[0],
        over[1] + way[1] * FOREARM + hold.upper()[1],
    ];
    let ahead = (plan::LEAD / STEP) as usize;
    let carried: Vec<([f32; 2], Pair)> = (0..goals.len())
        .map(|i| {
            let goal = wrist_for(goals[(i + ahead).min(goals.len() - 1)].ease);
            let mut pull = [0.; 2];
            for (n, joint) in arm.iter_mut().enumerate() {
                pull[n] = joint.pull(goal[n], STEP);
            }
            let along = pull[0] / 2500.;
            ([arm[0].at, arm[1].at], pair(along, writer.tone))
        })
        .collect();
    // What wrist and fingers must do for the pen to be where it should.
    let wanted: Vec<[f32; 3]> = goals
        .iter()
        .zip(&carried)
        .map(|(goal, (wrist, _))| {
            let [turn, reach] = solve(hold, *wrist, goal.tip);
            [turn, reach, goal.height]
        })
        .collect();
    let mut joints = [
        Joint::at(wanted[0][0], 5.5 * quick),
        Joint::at(wanted[0][1], 6.5 * quick),
        Joint::at(wanted[0][2], 9. * quick),
    ];
    for (i, goal) in goals.iter().enumerate() {
        let (wrist, along) = carried[i];
        // How far each joint must run ahead of itself to be in time.
        let want = |n: usize| {
            let at = |j: usize| wanted[j.min(wanted.len() - 1)][n];
            let back = i.saturating_sub(2);
            let (old, now, new) = (at(back), at(i), at(i + 2));
            let wide = 2. * STEP;
            let speed = (new - old) / (2. * wide);
            let gain = (new - 2. * now + old) / (wide * wide);
            now + writer.skill * joints[n].ahead(speed, gain)
        };
        let shake = |salt: u32, size: f32| {
            // Muscles tremble eight or ten times a second.
            writer.tremor * size * plan::wave(writer.seed ^ salt, goal.at * 9.)
        };
        let aims = [
            want(0) + shake(1, 0.3 / HAND),
            want(1) + shake(2, 0.3),
            want(2) + shake(3, 0.35),
        ];
        let mut pull = [0.; 3];
        for (n, joint) in joints.iter_mut().enumerate() {
            pull[n] = joint.pull(aims[n], STEP);
        }
        let [turn, reach, height] = joints.map(|j| j.at);
        motion.frames.push(Frame {
            at: goal.at,
            tip: place(hold, wrist, turn, reach),
            height: height.max(0.),
            force: plan::force(height),
            wrist,
            elbow: elbow(hold, motion.shoulder, wrist),
            turn,
            reach,
            lifted: goal.lifted,
            fingers: pair(pull[1] / 6000., writer.tone),
            sides: pair(pull[0] * HAND / 6000., writer.tone),
            grip: pair(-pull[2] / 4000. + 0.12 * plan::force(height), writer.tone),
            arm: along,
        });
    }
    motion.strokes = left(&motion.frames, &goals, writer.press);
    motion
}
/// A pull shared by two muscles that are tensed already.
fn pair(pull: f32, tone: f32) -> Pair {
    let rest = 0.05 + 0.3 * tone;
    [pull, -pull].map(|v| (rest + v).clamp(0., 1.))
}
/// The lines that the pen leaves where it touches.
fn left(frames: &[Frame], goals: &[Goal], press: f32) -> Vec<Stroke> {
    let mut all = Vec::new();
    let marks = |f: &Frame| f.force > 0.06;
    let mut from = 0;
    for run in frames.chunk_by(|a, b| marks(a) == marks(b)) {
        if marks(&run[0]) && run.len() > 1 {
            let points = run.iter().zip(&goals[from..]).map(|(f, goal)| {
                let hard = (f.force / press).powf(0.3).clamp(0.35, 1.4);
                [f.tip[0], f.tip[1], goal.width * hard]
            });
            all.push(Stroke {
                points: points.collect(),
                start: run[0].at,
                seconds: run.len() as f32 * STEP,
            });
        }
        from += run.len();
    }
    all
}
