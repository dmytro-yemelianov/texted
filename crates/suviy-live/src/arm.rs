//! The strokes of a text as an arm makes them, for ink to follow: see the crate `suviy-arm`.
use suviy_arm::{write, Frame, Hold, Stroke, Writer};
use suviy_ink::{Felt, Timed};

/// An ordinary hand presses so hard, in newtons.
const PRESS: f32 = 1.2;
/// A pen goes so fast in the middle of a long straight line, in millimetres a second.
const SPEED: f32 = 100.;
/// The place of the hand is told so many moments apart, a fiftieth of a second.
const EVERY: usize = 10;

#[derive(Default)]
pub struct Made {
    pub strokes: Vec<Timed>,
    pub felt: Vec<Vec<Felt>>,
    /// When, where the pen would be at ease, and whether the hand is off the paper.
    pub places: Vec<(f32, [f32; 2], bool)>,
}
/// How a hand writes that is asked for one letter to a box, or for a living line. `press` is 1
/// for an ordinary one.
pub fn writer(hold: Hold, press: f32, uneven: f32, pace: f32, life: f32, seed: u32) -> Writer {
    let life = life.clamp(0., 1.);
    Writer {
        hold,
        pace,
        press: PRESS * press,
        uneven,
        skill: 1. - 0.15 * life,
        tremor: 0.12 * life,
        seed,
        ..Writer::default()
    }
}
/// Writes strokes in millimetres, in the order they are given.
pub fn made(writer: &Writer, strokes: Vec<Vec<[f32; 3]>>) -> Made {
    let mut all = Made::default();
    let mut clock = 0.;
    for (i, part) in rows(strokes).into_iter().enumerate() {
        let writer = Writer {
            seed: writer.seed.wrapping_add(i as u32),
            ..*writer
        };
        let motion = write(&writer, &part);
        let place = |f: &Frame| (clock + f.at, motion.ease(f), f.lifted);
        all.places
            .extend(motion.frames.iter().step_by(EVERY).map(place));
        // The hand is taken off before it is laid down for the next part.
        all.places.extend(
            motion
                .frames
                .last()
                .map(|f| (clock + f.at, motion.ease(f), true)),
        );
        for line in &motion.strokes {
            all.felt.push(
                line.marks
                    .iter()
                    .map(|m| Felt {
                        press: m.force / PRESS,
                        speed: m.speed / SPEED,
                        slant: [m.pen[0], m.pen[1]],
                    })
                    .collect(),
            );
            all.strokes.push(Timed {
                points: line.points.clone(),
                start: clock + line.start,
                seconds: line.seconds,
            });
        }
        clock += motion.seconds();
    }
    all
}
/// Long texts in parts that end with a row, so that no movement has to be kept as a whole.
fn rows(strokes: Vec<Vec<[f32; 3]>>) -> Vec<Vec<Stroke>> {
    const MANY: usize = 150;
    let mut all: Vec<Vec<Stroke>> = vec![Vec::new()];
    let mut last: Option<[f32; 3]> = None;
    for points in strokes {
        let new = last
            .zip(points.first())
            .is_some_and(|(a, b)| b[0] < a[0] - 25. && b[1] > a[1]);
        if new && all.last().is_some_and(|part| part.len() >= MANY) {
            all.push(Vec::new());
        }
        last = points.last().copied().or(last);
        if let Some(part) = all.last_mut() {
            part.push(Stroke { points });
        }
    }
    all
}
