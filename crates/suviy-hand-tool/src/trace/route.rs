//! The way a pen would go over lines: smoothly, through all of them, rarely twice.
use super::skeleton::{length, Line};
use std::{cmp::Reverse, collections::BinaryHeap, collections::HashMap};

/// Lines beyond this make too many ways to try.
const MOST: usize = 40;
const TRIES: usize = 200_000;
/// What is as bad as one x-height of ink written twice.
const TURN: f32 = 0.35;
const BACK: f32 = 0.9;
const AGAIN: (f32, f32) = (0.2, 0.9);
/// What an x-height of ink left out costs: of a letter in one stroke, and of one in several,
/// where the rest may belong to the others.
const MISSED: [f32; 2] = [1.6, 0.3];

struct Way {
    ends: [usize; 2],
    path: Vec<[f32; 2]>,
    /// Where the pen heads at the start and at the end.
    heads: [[f32; 2]; 2],
    length: f32,
}
fn head(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = d[0].hypot(d[1]).max(1e-6);
    d.map(|v| v / l)
}
fn ways(lines: &[Line], unit: f32) -> Vec<Way> {
    let reach = (unit * 0.35).max(2.) as usize;
    let way = |ends, path: Vec<[f32; 2]>| {
        let last = path.len() - 1;
        let k = reach.min(last);
        Way {
            ends,
            heads: [head(path[0], path[k]), head(path[last - k], path[last])],
            length: length(&path) / unit,
            path,
        }
    };
    let both = |l: &Line| {
        let [a, b] = l.ends;
        let back = l.path.iter().rev().copied().collect();
        [way([a, b], l.path.clone()), way([b, a], back)]
    };
    lines.iter().flat_map(both).collect()
}

/// Goes from the first hint to the last one, through the others in order.
pub fn route(lines: &[Line], hints: &[usize], unit: f32, alone: bool) -> Option<Vec<[f32; 2]>> {
    if lines.len() > MOST {
        return None;
    }
    let ways = ways(lines, unit);
    let missed = |done: u64| {
        let left = (0..lines.len()).filter(|i| done >> i & 1 == 0);
        MISSED[usize::from(!alone)] * left.map(|i| ways[2 * i].length).sum::<f32>()
    };
    // A step remembers the one before it.
    struct Step {
        cost: f32,
        done: u64,
        hint: usize,
        at: usize,
        way: Option<usize>,
        before: usize,
    }
    let mut steps = vec![Step {
        cost: 0.,
        done: 0,
        hint: 0,
        at: *hints.first()?,
        way: None,
        before: 0,
    }];
    // Costs are whole numbers in the queue, which floats cannot be.
    let key = |cost: f32, step: usize| Reverse(((cost * 1e4) as u64, step));
    let mut open = BinaryHeap::from([key(0., 0)]);
    let mut seen: HashMap<(u64, Option<usize>, usize), f32> = HashMap::new();
    let mut best: Option<(f32, usize)> = None;
    for _ in 0..TRIES {
        let Some(Reverse((_, now))) = open.pop() else {
            break;
        };
        let Step {
            cost,
            done,
            mut hint,
            at,
            way,
            ..
        } = steps[now];
        if best.is_some_and(|(least, _)| cost >= least) {
            break;
        }
        while hints.get(hint) == Some(&at) {
            hint += 1;
        }
        if hint == hints.len() && way.is_some() && at == hints[hint - 1] {
            let whole = cost + missed(done);
            if best.is_none_or(|(least, _)| whole < least) {
                best = Some((whole, now));
            }
        }
        let place = (done, way, hint);
        if seen.get(&place).is_some_and(|&least| least <= cost) {
            continue;
        }
        seen.insert(place, cost);
        for (number, next) in ways.iter().enumerate().filter(|(_, w)| w.ends[0] == at) {
            let turn = match way {
                None => 0.,
                Some(way) if way ^ 1 == number => BACK,
                Some(way) => {
                    let ([ax, ay], [bx, by]) = (ways[way].heads[1], next.heads[0]);
                    TURN * (ax * bx + ay * by).clamp(-1., 1.).acos().powi(2)
                }
            };
            let again = if done >> (number / 2) & 1 == 1 {
                AGAIN.0 + AGAIN.1 * next.length
            } else {
                0.
            };
            let cost = cost + turn + again;
            open.push(key(cost, steps.len()));
            steps.push(Step {
                cost,
                done: done | 1 << (number / 2),
                hint,
                at: next.ends[1],
                way: Some(number),
                before: now,
            });
        }
    }
    let mut now = best?.1;
    let mut order = Vec::new();
    while let Some(way) = steps[now].way {
        order.push(way);
        now = steps[now].before;
    }
    let path = order.iter().rev().flat_map(|&way| &ways[way].path);
    Some(path.copied().collect())
}
