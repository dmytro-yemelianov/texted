//! «Розчерковий»: initials written with a pen, after the flourished capitals of Lieven
//! Coppenol's plates (Amsterdam, 1618). The letter comes from the chancery hand and one
//! unbroken line loops around it. The same strokes paint the ink and drive the pen.
use crate::{
    cursive::WrittenStroke,
    ink_path::Plan,
    publication::InitialArt,
    publication_vector::{Command, Path, Scene},
};
use std::{
    f32::consts::{PI, TAU},
    sync::Arc,
};
use suviy_hand::{curve, noise};

/// Width of the tile the shapes are drawn for, as a share of its height.
const ASPECT: f32 = 0.85;
const LETTER_INK: usize = 0;
const LINE_INK: usize = 3;
/// Points `x, y, width` in shares of the tile's height, `y` down.
type Stroke = Vec<[f32; 3]>;

/// The chancery capital, centred. `None` for characters that hand does not write.
fn letter(ch: char) -> Option<Vec<Stroke>> {
    let strokes = suviy_hand::hands::chancery().strokes(ch)?;
    let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for &[x, y, _] in strokes.iter().flatten() {
        bounds[0] = bounds[0].min(x);
        bounds[1] = bounds[1].min(y);
        bounds[2] = bounds[2].max(x);
        bounds[3] = bounds[3].max(y);
    }
    let [left, low, right, high] = bounds;
    let scale = (0.62 / (high - low).max(1.)).min(0.64 * ASPECT / (right - left).max(0.5));
    let middle = [(left + right) / 2., (low + high) / 2.];
    Some(
        strokes
            .iter()
            .map(|s| {
                s.iter()
                    .map(|&[x, y, w]| {
                        [
                            ASPECT / 2. + (x - middle[0]) * scale,
                            0.5 - (y - middle[1]) * scale,
                            w * scale * 1.55 + 0.002,
                        ]
                    })
                    .collect()
            })
            .collect(),
    )
}

/// The nodes of the long line. It unwinds from a spiral above the letter, loops outwards at
/// the four corners, runs once round through the loops and winds up below the letter.
fn line(seed: u32) -> Vec<[f32; 2]> {
    let mut salt = 0;
    let mut stray = |by: f32| {
        salt += 1;
        noise(seed.wrapping_mul(0x9e37_79b9) ^ (salt * 7919)) * by
    };
    let on = |c: [f32; 2], r: f32, t: f32| [c[0] + r * t.cos(), c[1] + r * t.sin()];
    let spiral = |c: [f32; 2], radius: f32, turns: f32, end: f32, opening: bool| {
        let steps = (turns * 8.) as usize;
        let mut nodes: Vec<_> = (0..=steps)
            .map(|i| {
                let share = i as f32 / steps as f32;
                let back = (1. - share) * turns * TAU;
                on(
                    c,
                    0.012 + (radius - 0.012) * share.powf(1.15),
                    if opening { end - back } else { end + back },
                )
            })
            .collect();
        if !opening {
            nodes.reverse();
        }
        nodes
    };
    let left = 0.165 + stray(0.012);
    let right = ASPECT - 0.165 + stray(0.012);
    let top = 0.165 + stray(0.012);
    let bottom = 0.835 + stray(0.012);
    let radii = [(); 4].map(|_| 0.074 + stray(0.012));
    // Three quarters of a turn against the line's own direction, longer towards the corner.
    let loop_at = |c: [f32; 2], r: f32, start: f32, corner: f32| {
        (1..8).map(move |i| {
            let t = start - i as f32 * TAU * 0.75 / 8.;
            on(c, r * (1. + 0.3 * (t - corner).cos()), t)
        })
    };
    let [a, b, c, d] = radii;
    let mut nodes = spiral(
        [0.215 + stray(0.01), top + 0.115],
        0.115,
        2.1 + stray(0.2),
        -PI / 2.,
        true,
    );
    nodes.push([ASPECT / 2., top - 0.012]);
    nodes.extend(loop_at([right + a, top - a], a, PI / 2., -PI / 4.));
    nodes.push([right + 0.01, 0.5]);
    nodes.extend(loop_at([right + b, bottom + b], b, PI, PI / 4.));
    nodes.push([ASPECT / 2., bottom + 0.012]);
    nodes.extend(loop_at([left - c, bottom + c], c, -PI / 2., PI * 0.75));
    nodes.push([left - 0.01, 0.5]);
    nodes.extend(loop_at([left - d, top - d], d, 0., -PI * 0.75));
    let sway = stray(PI);
    for i in 1..20 {
        let share = i as f32 / 19.;
        let t = -PI / 2. + share * 1.19 * TAU;
        let tuck = 1. - 0.13 * ((share - 0.78) / 0.22).max(0.);
        nodes.push([
            ASPECT / 2. + (0.385 + 0.012 * (3. * t + sway).sin()) * tuck * t.cos(),
            0.5 + (0.462 + 0.01 * (2. * t).cos()) * tuck * t.sin(),
        ]);
    }
    nodes.extend(spiral(
        [ASPECT - 0.215 + stray(0.01), bottom - 0.115],
        0.118,
        2.0 + stray(0.2),
        TAU * 0.06,
        false,
    ));
    if noise(seed ^ 41) > 0. {
        // Upside down it still leaves both corners beside a slanted letter to the spirals.
        for n in &mut nodes {
            *n = [ASPECT - n[0], 1. - n[1]];
        }
    }
    nodes
}
fn flourish(seed: u32) -> Vec<Stroke> {
    let nodes: Vec<_> = line(seed).into_iter().map(|[x, y]| [x, y, 0.]).collect();
    let mut path = curve(&nodes);
    // The loops swing a little past their nodes: draw the whole line in until it fits.
    let reach = path.iter().fold(0f32, |far, p| {
        far.max((p[0] - ASPECT / 2.).abs() / (ASPECT / 2. - 0.01))
            .max((p[1] - 0.5).abs() / 0.49)
    });
    if reach > 1. {
        for p in &mut path {
            p[0] = ASPECT / 2. + (p[0] - ASPECT / 2.) / reach;
            p[1] = 0.5 + (p[1] - 0.5) / reach;
        }
    }
    let written: Stroke = (0..path.len())
        .map(|i| {
            let (p, q) = (path[i.saturating_sub(4)], path[(i + 4).min(path.len() - 1)]);
            let way = (q[1] - p[1]).atan2(q[0] - p[0]);
            // The nib swells only on its way down to the right.
            let swell = (way - PI / 4.).cos().max(0.).powi(3);
            [path[i][0], path[i][1], 0.003 + 0.0095 * swell]
        })
        .collect();
    let drop = |p: [f32; 3]| vec![[p[0], p[1], 0.018], [p[0] + 0.001, p[1], 0.018]];
    let ends = [drop(written[0]), drop(written[written.len() - 1])];
    std::iter::once(written).chain(ends).collect()
}
fn seed(ch: char, art: InitialArt) -> u32 {
    art.seed.wrapping_add((ch as u32).wrapping_mul(31))
}

/// The outline of a stroke of changing width, with round ends.
fn ribbon(stroke: &Stroke, ink: usize, thinnest: f32) -> [Path; 3] {
    let half = |p: [f32; 3]| p[2].max(thinnest) / 2.;
    let side = |i: usize, sign: f32| {
        let (p, q) = (
            stroke[i.saturating_sub(1)],
            stroke[(i + 1).min(stroke.len() - 1)],
        );
        let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
        let by = sign * half(stroke[i]) / dx.hypot(dy).max(1e-6);
        [(stroke[i][0] - dy * by) / ASPECT, stroke[i][1] + dx * by]
    };
    let polygon = |points: Vec<[f32; 2]>| Path {
        commands: points
            .into_iter()
            .enumerate()
            .map(|(i, [x, y])| {
                if i == 0 {
                    Command::Move(x, y)
                } else {
                    Command::Line(x, y)
                }
            })
            .chain([Command::Close])
            .collect(),
        ink,
        stroke: None,
    };
    let round = |p: [f32; 3]| {
        polygon(
            (0..16)
                .map(|i| {
                    let t = i as f32 / 16. * TAU;
                    [
                        (p[0] + half(p) * t.cos()) / ASPECT,
                        p[1] + half(p) * t.sin(),
                    ]
                })
                .collect(),
        )
    };
    let there = (0..stroke.len()).map(|i| side(i, 1.));
    let back = (0..stroke.len()).rev().map(|i| side(i, -1.));
    [
        polygon(there.chain(back).collect()),
        round(stroke[0]),
        round(stroke[stroke.len() - 1]),
    ]
}

/// Keeps a borrowed letter clear of the corner loops.
fn inset(command: Command) -> Command {
    let x = |v: f32| 0.5 + (v - 0.5) * 0.56;
    let y = |v: f32| 0.5 + (v - 0.5) * 0.62;
    match command {
        Command::Move(a, b) => Command::Move(x(a), y(b)),
        Command::Line(a, b) => Command::Line(x(a), y(b)),
        Command::Quad(a, b, c, d) => Command::Quad(x(a), y(b), x(c), y(d)),
        Command::Cubic(a, b, c, d, e, f) => Command::Cubic(x(a), y(b), x(c), y(d), x(e), y(f)),
        Command::Close => Command::Close,
    }
}

/// The whole initial. No line is thinner than `thinnest`, a share of the tile's height, so
/// hairlines survive small sizes. `outline` stands in for a letter this hand does not write.
pub(crate) fn scene(ch: char, art: InitialArt, thinnest: f32, outline: Vec<Command>) -> Scene {
    let mut paths: Vec<_> = flourish(seed(ch, art))
        .iter()
        .flat_map(|s| ribbon(s, LINE_INK, thinnest))
        .collect();
    match letter(ch) {
        Some(strokes) => paths.extend(strokes.iter().flat_map(|s| ribbon(s, LETTER_INK, thinnest))),
        None => paths.push(Path {
            commands: outline.into_iter().map(inset).collect(),
            ink: LETTER_INK,
            stroke: None,
        }),
    }
    Scene { paths }
}

fn route<'a>(strokes: impl IntoIterator<Item = &'a Stroke>, width: u32, height: u32) -> Plan {
    const NIB: f32 = 0.02;
    let strokes: Vec<Vec<_>> = strokes
        .into_iter()
        .map(|s| {
            s.iter()
                .map(|&[x, y, w]| ([x / ASPECT * width as f32, y * height as f32], w / 2. / NIB))
                .collect()
        })
        .collect();
    Plan::traced(width, height, &strokes, NIB * height as f32)
}
/// The pen's own route: the letter first, then the long line around it.
pub(crate) fn plan(ch: char, art: InitialArt, width: u32, height: u32) -> Option<Plan> {
    let (letter, line) = (letter(ch)?, flourish(seed(ch, art)));
    Some(route(letter.iter().chain(&line), width, height))
}
/// The same route as separate strokes for the letter's layer and the line's, in that order,
/// for the pen that writes them in turn with the text.
pub(crate) fn written(
    ch: char,
    art: InitialArt,
    width: u32,
    height: u32,
) -> Option<[Arc<WrittenStroke>; 2]> {
    let (letter, line) = (letter(ch)?, flourish(seed(ch, art)));
    let stroke = |strokes: &[Stroke], seconds| {
        Arc::new(WrittenStroke {
            plan: Arc::new(route(strokes, width, height)),
            mark: false,
            gone: false,
            seconds,
            connection: false,
            origin: [0., 0.],
            advance: width as f32,
            strokes: Vec::new(),
        })
    };
    Some([stroke(&letter, 0.8), stroke(&line, 1.6)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::publication::InitialPattern;

    fn art(seed: u32) -> InitialArt {
        InitialArt {
            pattern: InitialPattern::Flourished,
            seed,
            ..Default::default()
        }
    }
    #[test]
    fn flourishes_stay_inside_the_tile_and_vary_with_the_seed() {
        for seed in 0..40 {
            for stroke in flourish(seed) {
                for [x, y, w] in stroke {
                    assert!(x - w / 2. >= 0. && x + w / 2. <= ASPECT, "{seed}: x {x}");
                    assert!(y - w / 2. >= 0. && y + w / 2. <= 1., "{seed}: y {y}");
                }
            }
        }
        assert_ne!(line(1), line(2));
        assert_eq!(line(7), line(7));
    }
    #[test]
    fn the_line_never_breaks() {
        for seed in 0..40 {
            let written = &flourish(seed)[0];
            for p in written.windows(2) {
                assert!((p[0][0] - p[1][0]).hypot(p[0][1] - p[1][1]) < 0.05);
            }
        }
    }
    #[test]
    fn the_pen_writes_every_pixel_of_the_initial() {
        for ch in "АЩЇQ".chars() {
            let (width, height) = (170, 200);
            let art = art(5);
            let layers = crate::publication_vector::raster(
                &scene(ch, art, 1. / height as f32, Vec::new()),
                width,
                height,
                art.colors(),
            );
            let plan = plan(ch, art, width, height).unwrap();
            for (_, sprite) in layers {
                let glyph = crate::graphics::CachedGlyph {
                    key: crate::graphics::GlyphKey(0, 0),
                    smooth: true,
                    width,
                    height,
                    coverage: sprite.coverage.clone(),
                    pen: None,
                };
                assert_eq!(plan.coverage(&glyph, 1.), glyph.coverage, "{ch}");
                assert_ne!(plan.coverage(&glyph, 0.2), glyph.coverage, "{ch}");
            }
        }
    }
    #[test]
    fn the_typing_pen_follows_the_letter_and_then_the_line() {
        let art = art(5);
        let (width, height) = (170, 200);
        let layers = crate::publication_vector::raster(
            &scene('Щ', art, 1. / height as f32, Vec::new()),
            width,
            height,
            art.colors(),
        );
        let written = written('Щ', art, width, height).unwrap();
        assert_eq!(layers.len(), written.len());
        for ((_, sprite), stroke) in layers.iter().zip(&written) {
            let glyph = crate::graphics::CachedGlyph {
                key: crate::graphics::GlyphKey(0, 0),
                smooth: true,
                width,
                height,
                coverage: sprite.coverage.clone(),
                pen: None,
            };
            assert_eq!(stroke.plan.coverage(&glyph, 1.), glyph.coverage);
        }
        assert!(super::written('&', art, width, height).is_none());
    }
    /// Pictures to look at: set `SUVIY_CURSIVE_REVIEW` to a directory.
    #[test]
    fn flourish_review() {
        let Some(dir) = std::env::var_os("SUVIY_CURSIVE_REVIEW") else {
            return;
        };
        let (width, height) = (204, 240);
        let (across, down) = (6, 4);
        let mut sheet = vec![0xf6u8; (width * across * height * down * 3) as usize];
        for (n, ch) in "АБВГҐДЄЖЇЙКЛМОРСУФЩЮЯQR&".chars().enumerate() {
            let art = art(n as u32);
            let scene = crate::publication_vector::initial(ch, art);
            for (color, sprite) in
                crate::publication_vector::raster(&scene, width, height, art.colors())
            {
                for (i, &a) in sprite.coverage.iter().enumerate() {
                    let (x, y) = (i as u32 % width, i as u32 / width);
                    let at = ((n as u32 / across * height + y) * width * across
                        + n as u32 % across * width
                        + x) as usize
                        * 3;
                    for (k, shift) in [16, 8, 0].into_iter().enumerate() {
                        let c = (color >> shift & 255) as f32;
                        let old = sheet[at + k] as f32;
                        sheet[at + k] = (old + (c - old) * a as f32 / 255.) as u8;
                    }
                }
            }
        }
        let mut ppm = format!("P6\n{} {}\n255\n", width * across, height * down).into_bytes();
        ppm.extend(sheet);
        std::fs::write(std::path::PathBuf::from(dir).join("flourish.ppm"), ppm).unwrap();
    }
}
