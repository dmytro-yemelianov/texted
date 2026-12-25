//! Spirals that grow from a capital's own strokes, as on Materot's plates.
//!
//! A free end that turns left over the top or along the baseline runs on into a spiral, so
//! one rule serves every capital.
use super::{node, noise, trace, Exit, Letter, Stroke, Swirl, HAIR};
use std::f32::consts::TAU;

/// A stroke's end that can run on: `cut` nodes give way to the spiral.
struct End {
    stroke: usize,
    /// The spiral leads into the stroke instead of out of it.
    start: bool,
    cut: usize,
    top: bool,
    left: bool,
}
fn ends(letter: &Letter, strokes: &[Stroke]) -> Vec<End> {
    let traced: Vec<_> = strokes.iter().map(|s| trace(s, 0)).collect();
    let leaving = (letter.exit != Exit::Lift).then(|| super::Hand::leaving(strokes));
    let mut found: Vec<End> = Vec::new();
    for (stroke, nodes) in strokes.iter().enumerate() {
        // Short strokes are bars and dots; those high above are breves.
        if nodes.len() < 4 || nodes.iter().all(|n| n.y > 2.6) {
            continue;
        }
        for start in [true, false] {
            if !start && leaving == Some(stroke) {
                continue;
            }
            let mut n = nodes.clone();
            if start {
                n.reverse();
            }
            let tip = n[n.len() - 1];
            let meets = traced
                .iter()
                .enumerate()
                .filter(|(other, _)| *other != stroke)
                .flat_map(|(_, path)| path)
                .any(|p| (p[0] - tip.x).hypot(p[1] - tip.y) < 0.22);
            if meets {
                continue;
            }
            // The nearest place to the tip where the stroke runs level.
            let level = (1..n.len() - 1).rev().take(6).find_map(|k| {
                let (before, y, after) = (n[k - 1].y, n[k].y, n[k + 1].y);
                let top = y > 2.2 && y >= before && y >= after;
                let bottom = y < 0.15 && y <= before + 0.12 && y <= after;
                (top || bottom).then_some((k, top))
            });
            let Some((k, top)) = level else { continue };
            let left = n[k].x < n[k - 1].x;
            if (top || left) && !found.iter().any(|e| (e.top, e.left) == (top, left)) {
                found.push(End {
                    stroke,
                    start,
                    cut: n.len() - 1 - k,
                    top,
                    left,
                });
            }
        }
    }
    if found.iter().any(|e| e.top && e.left) {
        // One spiral on top is enough.
        found.retain(|e| e.left);
    }
    found
}

/// Whether any spiral of the letter lies on its left.
pub(super) fn reach_left(letter: &Letter) -> bool {
    ends(letter, &letter.forms[0].1).iter().any(|e| e.left)
}
/// Lets the free ends of a capital sweep out into open spirals.
pub(super) fn grow(letter: &Letter, strokes: &mut [Stroke], size: Swirl, seed: u32) {
    let ends = ends(letter, strokes);
    let both = ends.iter().any(|e| e.top) && ends.iter().any(|e| !e.top);
    let rich = size != Swirl::Modest;
    let grand = matches!(size, Swirl::Grand | Swirl::GrandOpening);
    for (i, end) in ends.iter().enumerate() {
        let salt = seed ^ (i as u32 + 1).wrapping_mul(0x51ed);
        // A sweep below the line has room only where nothing stands before it.
        let large = if end.top {
            rich
        } else {
            matches!(size, Swirl::Opening | Swirl::GrandOpening)
        };
        // A grand sweep inside a line passes under the word before and unrolls below it.
        let hangs = size == Swirl::Grand && !end.top;
        let [radius, lead, rise, turns] = match (end.top, end.left, large) {
            (_, false, _) if grand => [0.62, 0.1, 0.1, 1.25],
            (true, ..) if grand => [1.18, 2.1, 0.75, 1.3],
            _ if hangs => [0.80, 1.7, 0.55, 1.15],
            _ if grand && both => [0.85, 1.4, 0.35, 1.15],
            _ if grand => [1.25, 1.9, 0.45, 1.3],
            (_, false, false) => [0.34, 0., 0., 0.95],
            (_, false, true) => [0.46, 0.05, 0.05, 1.1],
            (true, _, false) => [0.62, 0.42, 0.10, 1.05],
            (true, _, true) => [0.95, 1.15, 0.34, 1.2],
            (false, _, false) if both => [0.46, 0.25, 0.05, 0.95],
            (false, _, true) if both => [0.60, 0.75, 0.16, 1.05],
            (false, _, false) => [0.60, 0.45, 0.08, 1.05],
            (false, _, true) => [0.98, 1.25, 0.24, 1.25],
        };
        let radius = radius * (1. + noise(salt) * 0.08);
        let lead = lead * (1. + noise(salt ^ 17) * 0.15);
        let turns = turns + noise(salt ^ 29) * 0.13;
        let stroke = &mut strokes[end.stroke];
        if end.start {
            stroke.reverse();
        }
        stroke.truncate(stroke.len() - end.cut);
        let from = *stroke.last().expect("a level node");
        if lead > 0.1 && stroke.len() > 1 {
            // One long arc instead of a bend where the stroke used to run level.
            stroke.pop();
            let last = stroke.last_mut().unwrap();
            last.w = last.w.min(0.06);
        } else {
            let last = stroke.last_mut().unwrap();
            (last.w, last.sharp) = (0.04, false);
        }
        let up = if end.top { 1. } else { -1. };
        let way = if end.left { -1. } else { 1. };
        let fold = if hangs { 1. } else { up };
        let crest = [from.x + way * lead, from.y + up * rise];
        stroke.push(node(crest[0], crest[1], HAIR));
        let steps = (turns * 8.).round() as usize;
        for step in 1..=steps {
            let share = step as f32 / steps as f32;
            let (sin, cos) = (step as f32 / 8. * TAU).sin_cos();
            let r = radius * (1. - 0.74 * share.powf(1.25));
            // The nib presses once, on the way down the outer side.
            let press = match (step < 5, end.left) {
                (false, _) => 0.,
                (true, true) => 0.085,
                (true, false) => 0.05,
            };
            stroke.push(node(
                crest[0] + way * r * 1.12 * sin,
                crest[1] - fold * (radius - r * cos),
                HAIR + press * sin.max(0.).powf(1.6),
            ));
        }
        stroke.last_mut().unwrap().w = 0.05;
        if end.start {
            stroke.reverse();
        }
    }
    if rich && letter.exit == Exit::Lift {
        // The bar of «Г» and «Т» waves on over the next letters.
        for stroke in strokes.iter_mut() {
            let last = stroke.last_mut().unwrap();
            let bar = (2.6..2.7).contains(&last.y) && last.x > 1.3;
            if bar {
                last.w = HAIR;
                let (x, y) = (last.x, last.y);
                let far = if grand { 1.9 } else { 1. };
                stroke.push(node(x + 0.5 * far, y + 0.14 * far, HAIR));
                stroke.push(node(x + far, y - 0.02, 0.09));
            }
        }
    }
}
