//! An arm that writes.
//!
//! Shoulder and elbow carry the wrist along the line, forearm and wrist turn the hand on its
//! heel, and thumb, index and middle finger hold a pen that also lies on the hand. All of it is
//! in space, and the pen is where its sixteen joints bring it. Each joint is a mass between two
//! muscles that pull against each other; it follows what the writer wants only as fast as they
//! can. Letters become round when they are written in a hurry, and a pen
//! leaves the paper a moment after it was told to.
//!
//! Lengths are in millimetres with `y` down the page and `z` up from it, times in seconds, forces in newtons. The numbers
//! are chosen to look right, not measured on people.
mod body;
mod joint;
mod plan;
mod space;
#[cfg(test)]
mod tests;
pub use body::{Angles, Pose, FOREARM, HAND, JOINTS, PEN};
pub use plan::{Line, Mark, Stroke};
pub use space::V;

use body::Body;
use joint::Joint;
use plan::{Goal, STEP};
use std::f32::consts::TAU;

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
    /// The ways over the page from the pen to the wrist and on to the elbow, for a right hand or
    /// the mirror image of a left one.
    fn ways(self) -> [[f32; 2]; 2] {
        match self {
            Self::Right | Self::Left => [[0.66, 0.751_27], [0.6, 0.8]],
            Self::LeftSide => [[0.94, 0.341_17], [0.8, 0.6]],
            Self::LeftHook => [[0.6, -0.8], [0.992_8, -0.12]],
        }
    }
    /// 1, or −1 for a hand that is seen in a mirror.
    fn mirror(self) -> f32 {
        if self == Self::Right {
            1.
        } else {
            -1.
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
    /// How much the pressure wavers over words and letters, from 0 to 1.
    pub uneven: f32,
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
            uneven: 0.5,
            skill: 0.8,
            tremor: 0.1,
            tone: 0.2,
            seed: 1,
        }
    }
}
/// Two muscles that pull against each other, each from 0 to 1.
pub type Pair = [f32; 2];
/// What each pair of muscles moves, and the first of the two and the second.
pub const MUSCLES: [[&str; 3]; 8] = [
    ["shoulder", "on", "back"],
    ["elbow", "straighten", "bend"],
    ["forearm", "palm up", "palm down"],
    ["wrist", "back", "down"],
    ["wrist", "to the little finger", "to the thumb"],
    ["thumb", "straighten", "bend"],
    ["index finger", "straighten", "bend"],
    ["middle finger", "straighten", "bend"],
];
/// The joint of each pair, and the pull that is all it can.
const PULLED: [(usize, f32); 8] = [
    (0, -30.),
    (3, -30.),
    (4, 250.),
    (5, 250.),
    (6, 250.),
    (9, -900.),
    (12, -900.),
    (15, -900.),
];
/// How quick each joint is by itself, in swings a second.
const QUICK: Angles = [
    2.6, 2.6, 2.6, 2.6, 5.5, 5.5, 5.5, 7.5, 7.5, 7.5, 7.5, 7.5, 7.5, 7.5, 7.5, 7.5,
];
/// The first joints carry the hand, the others move the pen.
const CARRY: usize = 4;

/// The arm at one moment.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Frame {
    pub at: f32,
    pub tip: [f32; 2],
    /// How high the pen is over the paper; 0 when it touches.
    pub height: f32,
    /// How hard the pen presses.
    pub force: f32,
    /// The way from the pen's tip to its other end, as long as one.
    pub pen: V,
    /// All the joints, in radians. For a left hand those of its mirror image.
    pub joints: Angles,
    /// The hand is off the paper.
    pub lifted: bool,
    /// As in [`MUSCLES`].
    pub muscles: [Pair; MUSCLES.len()],
}
impl Frame {
    /// How steep the pen stands over the page, in radians.
    pub fn steep(&self) -> f32 {
        self.pen[2].clamp(-1., 1.).asin()
    }
}
/// A writing as an arm made it.
#[derive(Clone, Debug)]
pub struct Motion {
    pub frames: Vec<Frame>,
    /// What the pen did on the paper.
    pub strokes: Vec<Line>,
    body: Body,
    mirror: f32,
}
impl Motion {
    pub fn shoulder(&self) -> V {
        self.seen(self.body.shoulder)
    }
    fn seen(&self, [x, y, z]: V) -> V {
        [x * self.mirror, y, z]
    }
    /// Where every bone is.
    pub fn pose(&self, frame: &Frame) -> Pose {
        let mut pose = self.body.pose(&frame.joints);
        let all = [
            &mut pose.elbow,
            &mut pose.wrist,
            &mut pose.tip,
            &mut pose.tail,
        ];
        let all = all.into_iter().chain(&mut pose.knuckles);
        for p in all.chain(pose.fingers.iter_mut().flatten()) {
            *p = self.seen(*p);
        }
        pose
    }
    /// The paper that the pen reaches while the hand stays as it lies in this frame and no joint
    /// is strained.
    pub fn zone(&self, frame: &Frame) -> Vec<[f32; 2]> {
        let wrist = self.body.pose(&frame.joints).wrist;
        let zone = self.body.zone([wrist[0], wrist[1]]);
        zone.into_iter()
            .map(|[x, y]| [x * self.mirror, y])
            .collect()
    }
    /// Where on the page the pen would be if hand and fingers were at ease. It goes where the
    /// hand goes.
    pub fn ease(&self, frame: &Frame) -> [f32; 2] {
        let [x, y] = self.body.ease(&frame.joints);
        [x * self.mirror, y]
    }
    /// Its length in seconds.
    pub fn seconds(&self) -> f32 {
        self.frames.last().map_or(0., |f| f.at)
    }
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
        uneven: sane(writer.uneven, 0., 1.),
        skill: sane(writer.skill, 0., 1.),
        tremor: sane(writer.tremor, 0., 1.),
        tone: sane(writer.tone, 0., 1.),
        ..*writer
    };
    let mirror = writer.hold.mirror();
    let turned = |s: &Stroke| Stroke {
        points: s
            .points
            .iter()
            .map(|p| [p[0] * mirror, p[1], p[2]])
            .collect(),
    };
    let strokes: Vec<Stroke> = strokes.iter().map(turned).collect();
    let [way, fore] = writer.hold.ways();
    let still = Body::new([0.; 2], way, fore);
    let goals = plan::plan(writer, &strokes, still.room(), mirror);
    let body = Body::new(goals.first().map_or([0.; 2], |g| g.ease), way, fore);
    let mut motion = Motion {
        frames: Vec::with_capacity(goals.len()),
        strokes: Vec::new(),
        body,
        mirror,
    };
    if goals.is_empty() {
        return motion;
    }
    // Tense muscles are stiffer springs.
    let quick = 0.85 + 0.5 * writer.tone;
    // The arm goes after the hand's place, late as it is.
    let carry = |goal: &Goal| {
        let high = if goal.lifted { 7. } else { 0. };
        body.reach(body.wrist(goal.ease, high))
    };
    let first = carry(&goals[0]);
    let mut arm = [0, 1, 2, 3].map(|n| Joint::at(first[n], QUICK[n] * quick));
    let ahead = (plan::LEAD / STEP) as usize;
    let mut before = [0.; JOINTS];
    before[..CARRY].copy_from_slice(&first);
    body.hold(
        &mut before,
        [goals[0].tip[0], goals[0].tip[1], goals[0].height],
    );
    let mut pulls = Vec::with_capacity(goals.len());
    // What the hand must do for the pen to be where it should, with the arm where it is.
    let wanted: Vec<Angles> = (0..goals.len())
        .map(|i| {
            let mut all = [0.; JOINTS];
            let aims = carry(&goals[(i + ahead).min(goals.len() - 1)]);
            let mut pull = [0.; CARRY];
            for (n, joint) in arm.iter_mut().enumerate() {
                pull[n] = joint.pull(near(aims[n], joint.at), STEP);
                all[n] = joint.at;
            }
            pulls.push(pull);
            let goal = &goals[i];
            body.hold(&mut all, [goal.tip[0], goal.tip[1], goal.height]);
            for n in CARRY..JOINTS {
                all[n] = near(all[n], before[n]);
            }
            before = all;
            all
        })
        .collect();
    let mut joints = [0; JOINTS];
    for (n, joint) in joints.iter_mut().enumerate() {
        *joint = n;
    }
    let mut joints = joints.map(|n| Joint::at(wanted[0][n], QUICK[n] * quick));
    for (i, goal) in goals.iter().enumerate() {
        // How far each joint must run ahead of itself to be in time.
        let want = |n: usize| {
            let at = |j: usize| wanted[j.min(wanted.len() - 1)][n];
            let (old, now, new) = (at(i.saturating_sub(2)), at(i), at(i + 2));
            let wide = 2. * STEP;
            let speed = (new - old) / (2. * wide);
            let gain = (new - 2. * now + old) / (wide * wide);
            // Muscles tremble eight or ten times a second.
            let shake = plan::wave(writer.seed ^ n as u32, goal.at * 9.);
            let size = if n < 7 { 0.004 } else { 0.012 };
            now + writer.skill * joints[n].ahead(speed, gain) + writer.tremor * size * shake
        };
        let mut aims = wanted[i];
        for (n, aim) in aims.iter_mut().enumerate().skip(CARRY) {
            *aim = want(n);
        }
        let mut pull = [0.; JOINTS];
        pull[..CARRY].copy_from_slice(&pulls[i]);
        let mut all = wanted[i];
        for n in CARRY..JOINTS {
            pull[n] = joints[n].pull(aims[n], STEP);
            all[n] = joints[n].at;
        }
        let pen = body.pen(&all);
        let force = plan::force(pen.tip[2]);
        let muscles = PULLED.map(|(n, most)| {
            // Fingers also hold the pen, and press it.
            let held = if n > 7 { 0.06 + 0.12 * force } else { 0. };
            let [a, b] = pair(pull[n] / most, writer.tone);
            [a, (b + held).min(1.)]
        });
        motion.frames.push(Frame {
            at: goal.at,
            tip: [pen.tip[0] * mirror, pen.tip[1]],
            height: pen.tip[2].max(0.),
            force,
            pen: motion.seen(pen.way),
            joints: all,
            lifted: goal.lifted,
            muscles,
        });
    }
    motion.strokes = lines(&motion.frames, &goals);
    motion
}
/// The same angle, as near as can be to another.
fn near(angle: f32, to: f32) -> f32 {
    angle + ((to - angle) / TAU).round() * TAU
}
/// A pull shared by two muscles that are tensed already.
fn pair(pull: f32, tone: f32) -> Pair {
    let rest = 0.05 + 0.3 * tone;
    [pull, -pull].map(|v| (rest + v).clamp(0., 1.))
}
/// The lines that the pen leaves where it touches.
fn lines(frames: &[Frame], goals: &[Goal]) -> Vec<Line> {
    let mut all = Vec::new();
    let marks = |f: &Frame| f.force > 0.06;
    let mut from = 0;
    for run in frames.chunk_by(|a, b| marks(a) == marks(b)) {
        if marks(&run[0]) && run.len() > 1 {
            let speed = |i: usize| {
                let [a, b] = [&run[i.max(1) - 1], &run[i.max(1)]];
                (b.tip[0] - a.tip[0]).hypot(b.tip[1] - a.tip[1]) / STEP
            };
            let widths = goals[from..].iter().map(|g| g.width);
            all.push(Line {
                points: run
                    .iter()
                    .zip(widths)
                    .map(|(f, w)| [f.tip[0], f.tip[1], w])
                    .collect(),
                marks: (0..run.len())
                    .map(|i| Mark {
                        force: run[i].force,
                        speed: speed(i),
                        pen: run[i].pen,
                    })
                    .collect(),
                start: run[0].at,
                seconds: run.len() as f32 * STEP,
            });
        }
        from += run.len();
    }
    all
}
