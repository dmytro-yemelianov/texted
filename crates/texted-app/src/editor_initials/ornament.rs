//! Editor-only illumination. The central letter and its interlacing remain inside
//! a quiet inset; the border never paints over counters or Ukrainian diacritics.
use crate::{
    publication::{InitialArt, InitialPattern, PixelDetail},
    publication_vector::{Command, Path, Scene},
};
use std::f32::consts::TAU;

fn path(points: impl IntoIterator<Item = [f32; 2]>, ink: usize, stroke: f32) -> Path {
    Path {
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
            .collect(),
        ink,
        stroke: Some(stroke),
    }
}
fn inset(command: &mut Command) {
    let point = |x: &mut f32, y: &mut f32| {
        *x = 0.12 + *x * 0.76;
        *y = 0.10 + *y * 0.80;
    };
    match command {
        Command::Move(x, y) | Command::Line(x, y) => point(x, y),
        Command::Quad(x, y, u, v) => {
            point(x, y);
            point(u, v);
        }
        Command::Cubic(x, y, u, v, a, b) => {
            point(x, y);
            point(u, v);
            point(a, b);
        }
        Command::Close => {}
    }
}
fn motif(paths: &mut Vec<Path>, at: [f32; 2], radius: f32, angular: bool, phase: f32) {
    let points = (0..=48).map(|i| {
        let t = i as f32 / 48. * TAU;
        let r = if angular {
            radius / (t.cos().abs() + t.sin().abs())
        } else {
            radius * (0.72 + 0.28 * (t * 5. + phase).cos())
        };
        [at[0] + r * t.cos(), at[1] + r * t.sin()]
    });
    paths.push(path(points, 3, 0.006));
    paths.push(path(
        [
            [at[0] - radius * 0.25, at[1]],
            [at[0] + radius * 0.25, at[1]],
        ],
        1,
        0.009,
    ));
}
pub(super) fn scene(ch: char, mut art: InitialArt, height: u32) -> Scene {
    // Mixed really varies by letter, while remaining stable during typing/repaint.
    if art.pattern == InitialPattern::Mixed && art.pixels.detail != PixelDetail::Simple {
        art.seed = art.seed.wrapping_add((ch as u32).wrapping_mul(31));
    }
    let rich = art.pixels.detail == PixelDetail::Rich && height >= 96;
    let decorated = height >= 96 && art.pixels.detail != PixelDetail::Simple;
    let mut core = crate::publication_vector::initial(ch, art);
    // A flourish is its own frame.
    if !decorated || art.pattern == InitialPattern::Flourished {
        return core;
    }
    for p in &mut core.paths {
        for command in &mut p.commands {
            inset(command);
        }
        if let Some(stroke) = &mut p.stroke {
            *stroke *= 0.80;
        }
    }
    let angular = matches!(
        art.pattern,
        InitialPattern::Geometric | InitialPattern::Embroidered
    ) || (art.pattern == InitialPattern::Mixed && art.seed % 3 != 0);
    let seed = art
        .seed
        .wrapping_mul(0x9e3779b9)
        .wrapping_add(ch as u32 * 17);
    let phase = (seed % 997) as f32 / 997. * TAU;
    let mut paths = Vec::new();
    // Open double corners leave the ornament airy instead of boxing the text in.
    for [x, y, sx, sy] in [
        [0.025, 0.025, 1., 1.],
        [0.975, 0.025, -1., 1.],
        [0.025, 0.975, 1., -1.],
        [0.975, 0.975, -1., -1.],
    ] {
        paths.push(path(
            [[x, y + sy * 0.17], [x, y], [x + sx * 0.17, y]],
            3,
            0.006,
        ));
        if rich {
            paths.push(path(
                [
                    [x + sx * 0.018, y + sy * 0.13],
                    [x + sx * 0.018, y + sy * 0.018],
                    [x + sx * 0.13, y + sy * 0.018],
                ],
                1,
                0.0035,
            ));
        }
    }
    // Two entwined strands on each horizontal border, with seed-shaped waves.
    for y in [0.065, 0.935] {
        let repeats = if rich { 5. + (seed % 3) as f32 } else { 4. };
        for (ink, side) in [(2, 1.), (3, -1.)] {
            paths.push(path(
                (0..=128).map(|i| {
                    let t = i as f32 / 128.;
                    let wave = if angular {
                        1. - 4. * ((t * repeats + phase / TAU).fract() - 0.5).abs()
                    } else {
                        (t * repeats * TAU + phase).sin()
                    };
                    [0.15 + t * 0.70, y + side * wave * 0.016]
                }),
                ink,
                0.0055,
            ));
        }
        motif(&mut paths, [0.5, y], 0.026, angular, phase);
    }
    // Side vines and stitched diamonds live entirely outside the inset artwork.
    let count = if rich { 7 } else { 4 };
    for (x, side) in [(0.072, 1.), (0.928, -1.)] {
        paths.push(path(
            (0..=96).map(|i| {
                let t = i as f32 / 96.;
                [x + (t * TAU * 2. + phase).sin() * 0.008, 0.14 + t * 0.72]
            }),
            2,
            0.006,
        ));
        for i in 0..count {
            let y = 0.17 + i as f32 * 0.66 / (count - 1) as f32;
            if angular {
                motif(&mut paths, [x, y], 0.018, true, phase);
            } else {
                let tip = [x + side * 0.028, y - 0.025];
                paths.push(Path {
                    ink: if i % 2 == 0 { 2 } else { 1 },
                    stroke: None,
                    commands: vec![
                        Command::Move(x, y),
                        Command::Cubic(
                            x + side * 0.035,
                            y,
                            tip[0] + side * 0.01,
                            tip[1],
                            tip[0],
                            tip[1],
                        ),
                        Command::Cubic(
                            tip[0] - side * 0.013,
                            tip[1],
                            x - side * 0.01,
                            y - 0.01,
                            x,
                            y,
                        ),
                        Command::Close,
                    ],
                });
                paths.push(path([[x, y], tip], 3, 0.003));
            }
        }
    }
    // A fine gold keyline and fuller colored stem keep the letter substantial
    // beside the filigree. These underlays retain the letter contours and their diacritics.
    if rich {
        for letter in core
            .paths
            .iter()
            .filter(|p| p.ink == 0 && p.stroke.is_none())
        {
            paths.push(Path {
                commands: letter.commands.clone(),
                ink: 3,
                stroke: Some(0.014),
            });
            paths.push(Path {
                commands: letter.commands.clone(),
                ink: 0,
                stroke: Some(0.009),
            });
        }
    }
    // Draw the letter last. Even foreground underpass knockouts stay in the inset.
    paths.extend(core.paths);
    Scene { paths }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn illumination_is_reproducible_bounded_and_preserves_the_complete_letter() {
        let art = crate::appearance::EditorInitialSettings::default().art;
        for ch in ['Ї', 'Є', 'Ґ', 'Ж', 'Н', 'А'] {
            let source = crate::publication_vector::initial(ch, art);
            let decorated = scene(ch, art, 128);
            assert_eq!(decorated, scene(ch, art, 128));
            assert!(decorated.paths.len() > source.paths.len() + 20);
            assert!(decorated.paths.len() < 256);
            let mut expected = source.clone();
            for p in &mut expected.paths {
                for command in &mut p.commands {
                    inset(command);
                }
                if let Some(stroke) = &mut p.stroke {
                    *stroke *= 0.8;
                }
            }
            assert_eq!(
                &decorated.paths[decorated.paths.len() - source.paths.len()..],
                expected.paths
            );
            assert_eq!(
                source,
                crate::publication_vector::initial(ch, art),
                "editor illumination never changes publication artwork"
            );
            assert_ne!(decorated, scene(ch, InitialArt { seed: 18, ..art }, 128));
            let simple = InitialArt {
                pixels: crate::publication::PixelSettings {
                    detail: PixelDetail::Simple,
                    ..art.pixels
                },
                ..art
            };
            assert_eq!(
                scene(ch, simple, 128),
                crate::publication_vector::initial(ch, simple)
            );
            assert_eq!(
                scene(ch, art, 32),
                source,
                "tiny tiles retain the readable simpler artwork"
            );
        }
    }
}
