//! Spirals that grow from a capital's own strokes, as on Materot's plates.
//!
//! A free end that turns left over the top or along the baseline runs on into a spiral, so
//! one rule serves every capital.
use super::{node, noise, trace, Exit, Letter, Stroke, Swirl, HAIR};
use std::f32::consts::{PI, TAU};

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

/// Whether spirals lie on the letter's left, over the top and along the baseline.
pub(super) fn reach_left(letter: &Letter) -> [bool; 2] {
    let ends = ends(letter, &letter.forms[0].1);
    [true, false].map(|top| ends.iter().any(|e| e.left && e.top == top))
}
/// What the pen does at the far end of a sweep.
#[derive(Clone, Copy, PartialEq)]
enum Figure {
    Spiral,
    /// Half a turn, left open.
    Hook,
    /// A small loop on the way, then an open turn.
    Loop,
}
/// Lets the free ends of a capital sweep out into open spirals.
pub(super) fn grow(letter: &Letter, strokes: &mut [Stroke], size: Swirl, seed: u32) {
    let ends = ends(letter, strokes);
    let both = ends.iter().any(|e| e.top) && ends.iter().any(|e| !e.top);
    let rich = size != Swirl::Modest;
    let grand = matches!(size, Swirl::Grand | Swirl::GrandOpening);
    let mut looped = false;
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
            (true, ..) if grand => [1.08, 2.2, 0.78, 1.3],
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
        // Every sweep is a new gesture: its own figure, length, roundness and pressure.
        let vary = |k: u32| noise(salt ^ k.wrapping_mul(0x9e37));
        let figure = match vary(1) {
            _ if !end.left => Figure::Spiral,
            v if v < -0.35 => Figure::Hook,
            v if v > 0.55 && size != Swirl::Modest && !looped => Figure::Loop,
            _ => Figure::Spiral,
        };
        looped |= figure == Figure::Loop;
        let radius = radius * (1. + vary(2) * 0.14);
        let lead = lead * (1. + vary(3) * 0.28);
        let rise = rise * (1. + vary(4) * 0.25);
        let (turns, shrink) = match figure {
            Figure::Spiral => (turns + 0.12 + vary(5) * 0.28, 0.74 + vary(6) * 0.08),
            Figure::Hook => (0.60 + vary(5) * 0.10, 0.42 + vary(6) * 0.14),
            Figure::Loop => (0.78 + vary(5) * 0.16, 0.58 + vary(6) * 0.12),
        };
        let oval = 1.16 + vary(7) * 0.14;
        let tilt = vary(8) * 0.16;
        let closing = 1.2 + vary(9) * 0.3;
        let force = 1. + vary(10) * 0.35;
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
        if figure == Figure::Loop {
            // A small loop on the way out, as when the hand gathers speed.
            let q = radius * (0.36 + vary(11) * 0.09);
            let middle = [
                from.x + way * lead * 0.3,
                from.y + up * rise * (0.62 + vary(12) * 0.1),
            ];
            for step in 0..=8 {
                let (sin, cos) = (step as f32 / 8. * TAU).sin_cos();
                stroke.push(node(
                    middle[0] + way * (q * 1.7 * sin + q * 0.9 * step as f32 / 8.),
                    middle[1] - fold * q * (1. - cos),
                    HAIR + 0.02 * sin.max(0.),
                ));
            }
        }
        stroke.push(node(crest[0], crest[1], HAIR));
        let steps = (turns * 9.).ceil() as usize;
        for step in 1..=steps {
            let share = step as f32 / steps as f32;
            let angle = share * turns * TAU;
            let (sin, cos) = angle.sin_cos();
            // No hand draws a true circle.
            let waver = 1.
                + 0.05 * (angle + vary(13) * PI).sin()
                + 0.03 * (2. * angle + vary(14) * PI).sin();
            let r = radius * (1. - shrink * share.powf(closing)) * waver;
            // The nib presses once, on the way down the outer side.
            let press = match (angle < PI, end.left) {
                (false, _) => 0.,
                (true, true) => 0.085 * force,
                (true, false) => 0.05 * force,
            };
            let drop = fold * (radius - r * cos);
            stroke.push(node(
                crest[0] + way * r * oval * sin + tilt * drop,
                crest[1] - drop,
                HAIR + press * sin.max(0.).powf(1.6),
            ));
        }
        // It ends in a drop, or the pen simply leaves the paper.
        stroke.last_mut().unwrap().w = match figure {
            Figure::Hook => 0.09 + vary(15) * 0.04,
            _ if vary(15) > 0.2 => 0.075,
            _ => HAIR,
        };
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
