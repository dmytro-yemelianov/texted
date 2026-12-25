//! Frames and shading of text-mode art, drawn by hand on the character grid.
//!
//! Lines run exactly to the cell's edges, so that neighbours meet; only their middles
//! tremble.
use super::{Entry, Exit, Form, Letter, Mood, Node};
use crate::cursive::{BASELINE, LINE, X_HEIGHT};
use std::collections::HashMap;

pub(crate) const TOP: f32 = BASELINE / X_HEIGHT;
pub(crate) const BOTTOM: f32 = (BASELINE - LINE) / X_HEIGHT;
const MIDDLE: f32 = (TOP + BOTTOM) / 2.;
/// Half the distance between the two lines of a double frame.
const GAP: f32 = 0.13;

/// Frame characters by the sides they reach: up, right, down, left; `2` is a double line.
const FRAMES: &[(char, [u8; 4])] = &[
    ('─', [0, 1, 0, 1]),
    ('│', [1, 0, 1, 0]),
    ('┌', [0, 1, 1, 0]),
    ('┐', [0, 0, 1, 1]),
    ('└', [1, 1, 0, 0]),
    ('┘', [1, 0, 0, 1]),
    ('├', [1, 1, 1, 0]),
    ('┤', [1, 0, 1, 1]),
    ('┬', [0, 1, 1, 1]),
    ('┴', [1, 1, 0, 1]),
    ('┼', [1, 1, 1, 1]),
    ('═', [0, 2, 0, 2]),
    ('║', [2, 0, 2, 0]),
    ('╔', [0, 2, 2, 0]),
    ('╗', [0, 0, 2, 2]),
    ('╚', [2, 2, 0, 0]),
    ('╝', [2, 0, 0, 2]),
    ('╠', [2, 2, 2, 0]),
    ('╣', [2, 0, 2, 2]),
    ('╦', [0, 2, 2, 2]),
    ('╩', [2, 2, 0, 2]),
    ('╬', [2, 2, 2, 2]),
];
const ROUND: &[(char, [f32; 2])] = &[
    ('╭', [1., BOTTOM]),
    ('╮', [0., BOTTOM]),
    ('╰', [1., TOP]),
    ('╯', [0., TOP]),
];
/// Shaded blocks: left, right, bottom and top of the filled part, line distance, crossed.
type Shade = (char, [f32; 4], f32, bool);
const SHADES: &[Shade] = &[
    ('░', [0., 1., BOTTOM, TOP], 0.42, false),
    ('▒', [0., 1., BOTTOM, TOP], 0.24, false),
    ('▓', [0., 1., BOTTOM, TOP], 0.24, true),
    ('█', [0., 1., BOTTOM, TOP], 0.085, false),
    ('▀', [0., 1., MIDDLE, TOP], 0.085, false),
    ('▄', [0., 1., BOTTOM, MIDDLE], 0.085, false),
    ('▌', [0., 0.5, BOTTOM, TOP], 0.085, false),
    ('▐', [0.5, 1., BOTTOM, TOP], 0.085, false),
];

fn line(points: &[[f32; 2]]) -> Vec<Node> {
    points.iter().map(|&at| Node { at, sharp: true }).collect()
}
fn frame(sides: [u8; 4]) -> Vec<Vec<Node>> {
    let center = [0.5, MIDDLE];
    let ends = [[0.5, TOP], [1., MIDDLE], [0.5, BOTTOM], [0., MIDDLE]];
    let ways = [[0., 1.], [1., 0.], [0., -1.], [-1., 0.]];
    let there: Vec<usize> = (0..4).filter(|&i| sides[i] > 0).collect();
    if there.iter().any(|&i| sides[i] == 1) {
        return match there[..] {
            // One line, or one turn, without lifting the pen.
            [a, b] => {
                let middle = Node {
                    at: center,
                    sharp: (b - a) != 2,
                };
                let mut stroke = line(&[ends[a], ends[b]]);
                stroke.insert(1, middle);
                vec![stroke]
            }
            _ => {
                let mut strokes = Vec::new();
                for (a, b) in [(3, 1), (0, 2)] {
                    let from = if sides[a] > 0 { ends[a] } else { center };
                    let to = if sides[b] > 0 { ends[b] } else { center };
                    strokes.push(line(&[from, to]));
                }
                strokes
            }
        };
    }
    // Double: follow each edge of the road from one open side to the next one round.
    let turn = |w: [f32; 2]| [w[1], -w[0]];
    let mut strokes = Vec::new();
    for (n, &a) in there.iter().enumerate() {
        let b = there[(n + 1) % there.len()];
        // Travelling in from side `a`, keep to the edge that faces `b`.
        let (out, next) = (ways[a], ways[b]);
        let (near, far) = (turn(out), turn(next));
        let start = [ends[a][0] + near[0] * GAP, ends[a][1] + near[1] * GAP];
        let end = [ends[b][0] - far[0] * GAP, ends[b][1] - far[1] * GAP];
        let quarter = (b + 4 - a) % 4;
        let corner = [
            center[0] + near[0] * GAP + if quarter == 1 { out[0] } else { -out[0] } * GAP,
            center[1] + near[1] * GAP + if quarter == 1 { out[1] } else { -out[1] } * GAP,
        ];
        strokes.push(if quarter == 2 {
            line(&[start, end])
        } else {
            line(&[start, corner, end])
        });
    }
    strokes
}
fn shade([left, right, bottom, top]: [f32; 4], step: f32, crossed: bool) -> Vec<Vec<Node>> {
    const RISE: f32 = 0.5;
    let mut strokes = Vec::new();
    for way in [1., -1.].into_iter().take(1 + usize::from(crossed)) {
        let slope = RISE * way;
        let count = ((top - bottom + RISE) / step).round();
        let step = (top - bottom + RISE) / count;
        for i in 0..count as usize {
            let base = bottom - RISE.min(RISE * way.max(0.)) + (i as f32 + 0.5) * step;
            // Height at the cell's left edge; keep the part inside the block.
            let y = |x: f32| base + slope * x;
            let at = |v: f32| (v - base) / slope;
            let (a, b) = (at(bottom).min(at(top)), at(bottom).max(at(top)));
            let (from, to) = (left.max(a), right.min(b));
            if to - from > 0.02 {
                strokes.push(line(&[[from, y(from)], [to, y(to)]]));
            }
        }
    }
    strokes
}
pub(super) fn add(all: &mut HashMap<char, Letter>) {
    let mut put = |ch: char, strokes: Vec<Vec<Node>>| {
        let form = Form {
            mood: Mood::Any,
            lead: Vec::new(),
            smooth: false,
            strokes,
            leave: None,
            low: None,
        };
        let letter = Letter {
            width: 1.,
            entry: Entry::Grid,
            exit: Exit::Lift,
            forms: vec![form],
            marks: Vec::new(),
        };
        assert!(all.insert(ch, letter).is_none(), "{ch} is authored twice");
    };
    for &(ch, sides) in FRAMES {
        put(ch, frame(sides));
    }
    for &(ch, [side, end]) in ROUND {
        let bend = if end == TOP { 0.4 } else { -0.4 };
        let near = 0.5 + (side - 0.5) * 0.5;
        let stroke = [
            [side, MIDDLE],
            [near, MIDDLE + bend * 0.12],
            [0.5, MIDDLE + bend],
            [0.5, end],
        ];
        put(
            ch,
            vec![stroke.map(|at| Node { at, sharp: false }).to_vec()],
        );
    }
    for &(ch, part, step, crossed) in SHADES {
        put(ch, shade(part, step, crossed));
    }
}
