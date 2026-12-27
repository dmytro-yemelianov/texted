//! The bones of a right arm and how a pen lies in its hand. A left one is its mirror image.
use crate::space::*;
use std::f32::consts::PI;

pub const FOREARM: f32 = 250.;
/// From the wrist to the tip of the pen over the page, with fingers at ease.
pub const HAND: f32 = 126.;
/// The middle of the wrist is so high while the hand rests.
const WRIST: f32 = 22.;
const ELBOW: f32 = 45.;
/// The hand rises towards the knuckles, and is rolled onto its outer side, in radians.
const PITCH: f32 = 0.26;
const ROLL: f32 = 0.7;
/// Where the pen lies on the hand, behind the fingers: along it, to the thumb, to its back.
const WEB: V = [80., 27., 12.];
/// From the middle of the pen to the middle of a finger's pad.
const PAD: f32 = 9.5;
pub const PEN: f32 = 145.;

/// How many joints there are, counting the two far ones of a finger, which bend together, once.
pub const JOINTS: usize = 16;
/// Turn, lift and roll of the shoulder; the elbow; the turn of the forearm; the wrist, to the
/// back of the hand and to the side; and three for each of thumb, index and middle finger: to
/// the side, down, and its bend.
pub type Angles = [f32; JOINTS];

struct Finger {
    root: V,
    bones: [f32; 3],
    /// How far up the pen it holds.
    holds: f32,
    /// Which side of the pen it touches: towards the thumb and towards the back of the hand.
    side: [f32; 2],
    /// Which way its joints stand out.
    out: V,
}
const FINGERS: [Finger; 3] = [
    Finger {
        root: [22., 26., -8.],
        bones: [47., 36., 27.],
        holds: 31.,
        side: [0.9, -0.43],
        out: [0., 0.9, 0.43],
    },
    Finger {
        root: [88., 22., 3.],
        bones: [42., 24., 18.],
        holds: 27.,
        side: [0.1, 0.995],
        out: [0.3, 0., 1.],
    },
    Finger {
        root: [90., 0., 5.],
        bones: [46., 28., 19.],
        holds: 21.,
        side: [-0.85, -0.53],
        out: [0.3, -0.2, 1.],
    },
];
/// The far joint of a finger bends by so much of the one before it.
const FAR: f32 = 0.67;
/// A finger never bends more, and never is quite straight.
const BENDS: [f32; 2] = [0.03, 2.1];

/// The three joints and the end of a finger that is bent by `bend`, in the plane it bends in.
fn chain(bones: [f32; 3], bend: f32) -> [[f32; 2]; 4] {
    let mut at = [0f32; 2];
    let mut all = [at; 4];
    for (i, turn) in [0., -bend, -bend * (1. + FAR)].into_iter().enumerate() {
        at = [at[0] + bones[i] * turn.cos(), at[1] + bones[i] * turn.sin()];
        all[i + 1] = at;
    }
    all
}
fn span(bones: [f32; 3], bend: f32) -> f32 {
    let end = chain(bones, bend)[3];
    end[0].hypot(end[1])
}
/// The bend that brings the end of a finger so far from its root.
fn bend(bones: [f32; 3], far: f32) -> f32 {
    let [low, high] = BENDS;
    let [a, b, c] = bones;
    let mut bend = 1.3f32;
    // Newton's way to the square of the length, which falls evenly from one limit to the other.
    for _ in 0..6 {
        let [one, two, both] = [bend, bend * FAR, bend * (1. + FAR)].map(f32::sin_cos);
        let long = a * a + b * b + c * c + 2. * (a * b * one.1 + b * c * two.1 + a * c * both.1);
        let falls = 2. * (a * b * one.0 + FAR * b * c * two.0 + (1. + FAR) * a * c * both.0);
        let step = (long - far * far) / falls.max(1.);
        bend = (bend + step).clamp(low, high);
        if step.abs() < 1e-5 {
            break;
        }
    }
    bend
}
/// The hand in space.
#[derive(Clone, Copy, Debug)]
struct Hand {
    wrist: V,
    /// Towards the fingers, the thumb and the back of the hand.
    ways: Frame3,
}
impl Hand {
    fn at(&self, p: V) -> V {
        add(self.wrist, self.ways.out(p))
    }
}
/// A pen in the hand: its tip and the way to its other end.
#[derive(Clone, Copy, Debug)]
pub struct Pen {
    pub tip: V,
    pub way: V,
}
impl Pen {
    /// Where a finger's pad is when it holds the pen.
    fn held(&self, finger: &Finger, hand: &Hand) -> V {
        let thumb = square(hand.ways.0[1], self.way);
        let back = hand.ways.0[2];
        let back = square(sub(back, by(thumb, dot(back, thumb))), self.way);
        let side = add(by(thumb, finger.side[0]), by(back, finger.side[1]));
        add(by(self.way, finger.holds), by(side, PAD))
    }
}
/// An arm whose shoulder stays.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub shoulder: V,
    upper: f32,
    /// On which side of the line from wrist to shoulder the elbow is.
    side: f32,
    /// The way of the hand over the page, from the wrist to the pen.
    way: [f32; 2],
}
/// Everything there is to see of an arm.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pose {
    pub elbow: V,
    pub wrist: V,
    /// Thumb, index and middle finger, from the root to the end.
    pub fingers: [[V; 4]; 3],
    /// The roots of the ring finger and the little one.
    pub knuckles: [V; 2],
    pub tip: V,
    pub tail: V,
}
/// The first two joints of the arm and the way of the bone, and back.
fn aim(way: V) -> [f32; 2] {
    [way[1].atan2(way[0]), way[2].clamp(-1., 1.).asin()]
}
fn aimed([turn, lift]: [f32; 2]) -> V {
    [turn.cos() * lift.cos(), turn.sin() * lift.cos(), lift.sin()]
}
/// Two directions square to the upper arm.
fn around(way: V) -> [V; 2] {
    let first = square(UP, way);
    let second = square([way[1], -way[0], 0.], way);
    [first, second]
}
impl Body {
    /// `way` and `forearm` point over the page from the pen to the wrist and from the wrist to
    /// the elbow.
    pub fn new(ease: [f32; 2], way: [f32; 2], forearm: [f32; 2]) -> Self {
        let wrist = [ease[0] + way[0] * HAND, ease[1] + way[1] * HAND, WRIST];
        let flat = (FOREARM * FOREARM - (ELBOW - WRIST).powi(2)).sqrt();
        let elbow = [
            wrist[0] + forearm[0] * flat,
            wrist[1] + forearm[1] * flat,
            ELBOW,
        ];
        let shoulder = add(elbow, [-75., 170., 235.]);
        let [a, b] = [sub(shoulder, wrist), sub(elbow, wrist)];
        Self {
            shoulder,
            upper: long(sub(shoulder, elbow)),
            side: (a[0] * b[1] - a[1] * b[0]).signum(),
            way: way.map(|v| -v),
        }
    }
    /// Where the wrist lies for a pen at ease there, `high` over its rest.
    pub fn wrist(&self, ease: [f32; 2], high: f32) -> V {
        [
            ease[0] - self.way[0] * HAND,
            ease[1] - self.way[1] * HAND,
            WRIST + high,
        ]
    }
    /// The elbow stays low over the table.
    fn elbow(&self, wrist: V) -> V {
        let flat = |bone: f32, high: f32| (bone * bone - high * high).max(1.).sqrt();
        let fore = flat(FOREARM, ELBOW - wrist[2]);
        let upper = flat(self.upper, self.shoulder[2] - ELBOW);
        let [x, y] = [self.shoulder[0] - wrist[0], self.shoulder[1] - wrist[1]];
        let far = x.hypot(y).max(1.);
        let near = far.clamp((fore - upper).abs() + 0.1, fore + upper - 0.1);
        let along = (fore * fore - upper * upper + near * near) / (2. * near);
        let off = self.side * (fore * fore - along * along).max(0.).sqrt();
        let [x, y] = [x / far, y / far];
        [
            wrist[0] + x * along - y * off,
            wrist[1] + y * along + x * off,
            ELBOW,
        ]
    }
    /// The four joints that bring the wrist to a place.
    pub fn reach(&self, wrist: V) -> [f32; 4] {
        let elbow = self.elbow(wrist);
        let upper = unit(sub(elbow, self.shoulder));
        let fore = unit(sub(wrist, elbow));
        let [turn, lift] = aim(upper);
        let [a, b] = around(upper);
        [
            turn,
            lift,
            dot(fore, b).atan2(dot(fore, a)),
            dot(upper, fore).clamp(-1., 1.).acos(),
        ]
    }
    /// The elbow, the wrist and the way of the forearm for these joints.
    fn arm(&self, all: &Angles) -> [V; 3] {
        let upper = aimed([all[0], all[1]]);
        let elbow = add(self.shoulder, by(upper, self.upper));
        let [a, b] = around(upper);
        let side = add(by(a, all[2].cos()), by(b, all[2].sin()));
        let fore = add(by(upper, all[3].cos()), by(side, all[3].sin()));
        [elbow, add(elbow, by(fore, FOREARM)), fore]
    }
    fn hand(&self, all: &Angles) -> Hand {
        let [_, wrist, fore] = self.arm(all);
        let flat = palm_down(fore);
        let ([s, c], [sd, cd], [st, ct]) = {
            let part = |v: f32| [v.sin(), v.cos()];
            (part(all[4]), part(all[6]), part(all[5]))
        };
        let ways = [
            [cd * ct, c * sd * ct + s * st, s * sd * ct - c * st],
            [-sd, c * cd, s * cd],
            [cd * st, c * sd * st - s * ct, s * sd * st + c * ct],
        ];
        Hand {
            wrist,
            ways: Frame3(ways.map(|way| flat.out(way))),
        }
    }
    /// How far the hand must turn over the page for the pen to come there.
    pub fn turn(&self, wrist: V, tip: V) -> f32 {
        let [x, y] = self.way;
        let [dx, dy] = [tip[0] - wrist[0], tip[1] - wrist[1]];
        (x * dy - y * dx).atan2(x * dx + y * dy)
    }
    /// The hand as it lies on the paper, turned by `turn`.
    fn lying(&self, wrist: V, turn: f32) -> Hand {
        let ([x, y], (sin, cos)) = (self.way, turn.sin_cos());
        let ahead = [x * cos - y * sin, x * sin + y * cos, 0.];
        let fingers = add(by(ahead, PITCH.cos()), by(UP, PITCH.sin()));
        let (side, back) = (left(ahead), square(UP, fingers));
        Hand {
            wrist,
            ways: Frame3([
                fingers,
                add(by(side, ROLL.cos()), by(back, ROLL.sin())),
                sub(by(back, ROLL.cos()), by(side, ROLL.sin())),
            ]),
        }
    }
    /// The joints from the forearm to the fingers that bring the pen to `tip`, for an arm that
    /// is where `all` says.
    pub fn hold(&self, all: &mut Angles, tip: V) {
        let [_, wrist, fore] = self.arm(all);
        let hand = self.lying(wrist, self.turn(wrist, tip));
        let flat = palm_down(fore);
        let [a, b, c] = hand.ways.0.map(|way| flat.within(way));
        all[4] = b[2].atan2(b[1]);
        all[5] = c[0].atan2(a[0]);
        all[6] = -b[0].clamp(-1., 1.).asin();
        let pen = Pen {
            tip,
            way: unit(sub(hand.at(WEB), tip)),
        };
        for (finger, own) in FINGERS.iter().zip(all[7..].chunks_exact_mut(3)) {
            let pad = add(tip, pen.held(finger, &hand));
            let way = hand.ways.within(sub(pad, hand.at(finger.root)));
            own[..2].copy_from_slice(&aim(unit(way)));
            own[2] = bend(finger.bones, long(way));
        }
    }
    /// The pads of the fingers for these joints.
    fn pads(&self, hand: &Hand, all: &Angles) -> [V; 3] {
        [0, 1, 2].map(|i| {
            let (finger, own) = (&FINGERS[i], &all[7 + 3 * i..]);
            let way = by(aimed([own[0], own[1]]), span(finger.bones, own[2]));
            hand.at(add(finger.root, way))
        })
    }
    fn held(&self, hand: &Hand, all: &Angles) -> Pen {
        let (pads, web) = (self.pads(hand, all), hand.at(WEB));
        let middle = by(add(add(pads[0], pads[1]), pads[2]), 1. / 3.);
        let mut pen = Pen {
            tip: middle,
            way: unit(sub(web, middle)),
        };
        // The pen lies where the three pads agree, and its other end on the hand.
        for _ in 0..7 {
            let tips = [0, 1, 2].map(|i| sub(pads[i], pen.held(&FINGERS[i], hand)));
            pen.tip = by(add(add(tips[0], tips[1]), tips[2]), 1. / 3.);
            pen.way = unit(sub(web, pen.tip));
        }
        pen
    }
    /// Where on the page a pen at ease would be for these joints.
    pub fn ease(&self, all: &Angles) -> [f32; 2] {
        let wrist = self.arm(all)[1];
        [0, 1].map(|i| wrist[i] + self.way[i] * HAND)
    }
    /// Where these joints bring the pen.
    pub fn pen(&self, all: &Angles) -> Pen {
        self.held(&self.hand(all), all)
    }
    pub fn pose(&self, all: &Angles) -> Pose {
        let hand = self.hand(all);
        let pen = self.held(&hand, all);
        let fingers = [0, 1, 2].map(|i| {
            let (finger, own) = (&FINGERS[i], &all[7 + 3 * i..]);
            let way = aimed([own[0], own[1]]);
            let out = square(finger.out, way);
            let flat = chain(finger.bones, own[2]);
            let lean = flat[3][1].atan2(flat[3][0]);
            let (sin, cos) = lean.sin_cos();
            flat.map(|[x, y]| {
                let (x, y) = (x * cos + y * sin, y * cos - x * sin);
                hand.at(add(finger.root, add(by(way, x), by(out, y))))
            })
        });
        Pose {
            elbow: self.arm(all)[0],
            wrist: hand.wrist,
            fingers,
            knuckles: [hand.at([84., -20., 2.]), hand.at([76., -36., -3.])],
            tip: pen.tip,
            tail: add(pen.tip, by(pen.way, PEN)),
        }
    }
    /// Whether a hand that lies at `wrist` can bring the pen there without straining a joint.
    pub fn eases(&self, wrist: V, tip: V) -> bool {
        let mut all = [0.; JOINTS];
        all[..4].copy_from_slice(&self.reach(wrist));
        let mut rest = all;
        self.hold(&mut all, tip);
        self.hold(
            &mut rest,
            [
                wrist[0] + self.way[0] * HAND,
                wrist[1] + self.way[1] * HAND,
                0.,
            ],
        );
        let near = |i: usize, most: f32| (all[i] - rest[i]).abs() < most;
        let bends = [9, 12, 15].iter().all(|&i| (0.12..1.85).contains(&all[i]));
        let sides = [7, 10, 13].iter().all(|&i| near(i, 0.3));
        let falls = [8, 11, 14].iter().all(|&i| near(i, 0.3));
        near(4, 0.16) && near(5, 0.16) && near(6, 0.16) && bends && sides && falls
    }
    /// Around a pen at ease, as far each way as `eases` allows.
    pub fn zone(&self, wrist: [f32; 2]) -> Vec<[f32; 2]> {
        let ease = [wrist[0] + self.way[0] * HAND, wrist[1] + self.way[1] * HAND];
        let wrist = self.wrist(ease, 0.);
        let ray = |i: usize| {
            let (sin, cos) = (i as f32 * PI / 24.).sin_cos();
            let at = |far: f32| [ease[0] + cos * far, ease[1] + sin * far];
            let far = (1..60).take_while(|&n| {
                let [x, y] = at(n as f32);
                self.eases(wrist, [x, y, 0.])
            });
            at(far.count() as f32)
        };
        (0..48).map(ray).collect()
    }
    /// How far the pen may go from its ease along the line, back and on, before the hand must
    /// follow.
    pub fn room(&self) -> [f32; 2] {
        let zone = self.zone([-self.way[0] * HAND, -self.way[1] * HAND]);
        [zone[24][0], zone[0][0]].map(|x| x.abs().clamp(4., 25.))
    }
}
/// The forearm's own directions with the palm down: along it, to the thumb, up.
fn palm_down(fore: V) -> Frame3 {
    Frame3([fore, left(fore), square(UP, fore)])
}
