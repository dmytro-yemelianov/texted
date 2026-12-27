//! The grain of pencil and ballpoint as a tile, so that it prints as sharply as the line.
use crate::Tool;
use std::fmt::Write;
use suviy_hand::noise;

/// Places in the tile from edge to edge.
const TILE: f32 = 400.;

/// How ink lies on the paper's tooth.
struct Tooth {
    /// The share of full ink in the hollows, and on the rest.
    ink: [f32; 2],
    /// Hollows across the tile, which is two small letters wide.
    across: usize,
    /// How many places have a hollow, and how much of its place one takes.
    often: f32,
    wide: f32,
}
fn tooth(tool: Tool) -> Option<Tooth> {
    let graphite = |dark: f32, tooth: f32, wide| Tooth {
        ink: [dark * (1. - tooth), dark],
        across: 26,
        often: 0.94,
        wide,
    };
    Some(match tool {
        Tool::Pen | Tool::Gel => return None,
        // Paste skips only here and there.
        Tool::Ballpoint => Tooth {
            ink: [0.62, 0.95],
            across: 16,
            often: 0.22,
            wide: 0.6,
        },
        Tool::Pencil2H => graphite(0.62, 0.45, 0.96),
        Tool::PencilHB => graphite(0.76, 0.55, 0.96),
        Tool::Pencil2B => graphite(0.9, 0.62, 0.98),
        Tool::Pencil6B => graphite(1., 0.68, 1.),
    })
}
/// An SVG `<pattern>` called `id` to fill the ink with, for small letters `unit` high. None
/// for a pen that covers the paper evenly. `id` and `color` must be checked by the caller.
pub(crate) fn pattern(tool: Tool, id: &str, color: &str, unit: f32, seed: u32) -> Option<String> {
    let tooth = tooth(tool)?;
    let across = tooth.across as i32;
    let place = TILE / across as f32;
    // Bends the rows and columns out of sight. Whole waves, so that tiles still meet.
    let bend = |along: f32, salt: u32| -> f32 {
        let wave = |n: u32| {
            let turn = std::f32::consts::TAU * (n as f32 * along / TILE);
            (turn + 3. * noise(seed ^ salt ^ n)).sin() / n as f32
        };
        place * (1.5 * wave(2) + 1.8 * wave(3) + 2.2 * wave(5))
    };
    let mut holes = String::new();
    // Holes over an edge are on the other side too.
    const EDGE: i32 = 4;
    for row in -EDGE..across + EDGE {
        for column in -EDGE..across + EDGE {
            let i = row.rem_euclid(across) * across + column.rem_euclid(across);
            let own = seed ^ (i as u32 + 1).wrapping_mul(0x9e37_79b9);
            let share = |salt: u32| noise(own ^ salt) * 0.5 + 0.5;
            if share(0) > tooth.often {
                continue;
            }
            // Many small hollows and some large ones, never out of their own place.
            let reach = 0.5 * place * tooth.wide * (0.35 + 0.65 * share(9));
            let loose = 0.5 * place * 0.96 - reach;
            let x = (column as f32 + 0.5) * place + loose * noise(own ^ 7);
            let y = (row as f32 + 0.5) * place + loose * noise(own ^ 8);
            let corners = (0..5u32).map(|corner| {
                let angle = (corner as f32 + share(1)) * std::f32::consts::TAU / 5.;
                let reach = reach * (0.75 + 0.25 * noise(own ^ (corner + 2)));
                let (x, y) = (x + reach * angle.cos(), y + reach * angle.sin());
                let x = x + bend(y, 0x51);
                [x, y + bend(x, 0x52)]
            });
            let corners: Vec<_> = corners.collect();
            if !corners
                .iter()
                .any(|c| c.iter().all(|v| (0. ..=TILE).contains(v)))
            {
                continue;
            }
            for (corner, [x, y]) in corners.iter().enumerate() {
                let letter = if corner == 0 { 'M' } else { 'L' };
                let _ = write!(holes, "{letter}{x:.0} {y:.0}");
            }
            holes.push('z');
        }
    }
    let [low, high] = tooth.ink;
    // What lies over the pale ink to make the full one.
    let over = 1. - (1. - high) / (1. - low);
    let size = 2. * unit;
    Some(format!(
        "<pattern id=\"{id}\" width=\"{size}\" height=\"{size}\" viewBox=\"0 0 {TILE} {TILE}\" \
         patternUnits=\"userSpaceOnUse\" patternTransform=\"rotate(27)\">\
         <path fill=\"{color}\" fill-opacity=\"{low:.3}\" d=\"M0 0h{TILE}v{TILE}h-{TILE}z\"/>\
         <path fill=\"{color}\" fill-opacity=\"{over:.3}\" fill-rule=\"evenodd\" \
         d=\"M0 0h{TILE}v{TILE}h-{TILE}z{holes}\"/></pattern>"
    ))
}
