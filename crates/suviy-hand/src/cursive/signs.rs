//! Frames and shading of text-mode art, drawn by hand on the character grid.
//!
//! Lines run exactly to the cell's edges, so that neighbours meet; only their middles
//! tremble.
use crate::{
    cursive::LINE,
    face::{Entry, Letter, Node, Pen},
};
use std::collections::HashMap;

/// The top of the line, in x-heights.
pub(crate) fn top(pen: &Pen) -> f32 {
    pen.baseline / pen.x_height
}
pub(crate) fn bottom(pen: &Pen) -> f32 {
    (pen.baseline - LINE) / pen.x_height
}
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
/// Round corners: the side they reach, and whether they turn up.
const ROUND: &[(char, f32, bool)] = &[
    ('╭', 1., false),
    ('╮', 0., false),
    ('╰', 1., true),
    ('╯', 0., true),
];
/// Shaded blocks: left, right, bottom and top of the filled part (−1 the cell's
/// foot, 0 its middle, 1 its top), line distance, crossed.
type Shade = (char, [f32; 4], f32, bool);
const SHADES: &[Shade] = &[
    ('░', [0., 1., -1., 1.], 0.42, false),
    ('▒', [0., 1., -1., 1.], 0.24, false),
    ('▓', [0., 1., -1., 1.], 0.24, true),
    ('█', [0., 1., -1., 1.], 0.085, false),
    ('▀', [0., 1., 0., 1.], 0.085, false),
    ('▄', [0., 1., -1., 0.], 0.085, false),
    ('▌', [0., 0.5, -1., 1.], 0.085, false),
    ('▐', [0.5, 1., -1., 1.], 0.085, false),
];

/// The frame of one character cell.
struct Cell {
    top: f32,
    middle: f32,
    bottom: f32,
    hair: f32,
}
impl Cell {
    fn node(&self, [x, y]: [f32; 2], sharp: bool) -> Node {
        let w = self.hair;
        Node { x, y, w, sharp }
    }
    fn line(&self, points: &[[f32; 2]]) -> Vec<Node> {
        points.iter().map(|&at| self.node(at, true)).collect()
    }
}
fn frame(cell: &Cell, sides: [u8; 4]) -> Vec<Vec<Node>> {
    let (top, middle, bottom) = (cell.top, cell.middle, cell.bottom);
    let line = |points: &[[f32; 2]]| cell.line(points);
    let center = [0.5, middle];
    let ends = [[0.5, top], [1., middle], [0.5, bottom], [0., middle]];
    let ways = [[0., 1.], [1., 0.], [0., -1.], [-1., 0.]];
    let there: Vec<usize> = (0..4).filter(|&i| sides[i] > 0).collect();
    if there.iter().any(|&i| sides[i] == 1) {
        return match there[..] {
            // One line, or one turn, without lifting the pen.
            [a, b] => {
                let middle = cell.node(center, (b - a) != 2);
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
fn shade(
    cell: &Cell,
    [left, right, low, high]: [f32; 4],
    step: f32,
    crossed: bool,
) -> Vec<Vec<Node>> {
    const RISE: f32 = 0.5;
    let edge = |share: f32| match share {
        s if s < 0. => cell.bottom,
        s if s > 0. => cell.top,
        _ => cell.middle,
    };
    let (bottom, top) = (edge(low), edge(high));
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
                strokes.push(cell.line(&[[from, y(from)], [to, y(to)]]));
            }
        }
    }
    strokes
}
/// Gives a face the frames and shading it does not draw itself.
pub(crate) fn add(all: &mut HashMap<char, Letter>, pen: &Pen) {
    let (top, bottom) = (top(pen), bottom(pen));
    let cell = Cell {
        top,
        middle: (top + bottom) / 2.,
        bottom,
        hair: pen.hair,
    };
    let mut put = |ch: char, strokes: Vec<Vec<Node>>| {
        let letter = Letter::plain(1., Entry::Grid, strokes);
        all.entry(ch).or_insert(letter);
    };
    for &(ch, sides) in FRAMES {
        put(ch, frame(&cell, sides));
    }
    for &(ch, side, up) in ROUND {
        let (bend, end) = if up { (0.4, top) } else { (-0.4, bottom) };
        let near = 0.5 + (side - 0.5) * 0.5;
        let stroke = [
            [side, cell.middle],
            [near, cell.middle + bend * 0.12],
            [0.5, cell.middle + bend],
            [0.5, end],
        ];
        put(ch, vec![stroke.map(|at| cell.node(at, false)).to_vec()]);
    }
    for &(ch, part, step, crossed) in SHADES {
        put(ch, shade(&cell, part, step, crossed));
    }
}
