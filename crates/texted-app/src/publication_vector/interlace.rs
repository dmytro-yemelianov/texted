//! Letter-aware interlacing. Foreground crossings are short, alternate with
//! underpasses and avoid the top quarter containing Ukrainian diacritics.
use super::*;
fn line(points: &[[f32; 2]]) -> Vec<Command> {
    points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            if i == 0 {
                Command::Move(p[0], p[1])
            } else {
                Command::Line(p[0], p[1])
            }
        })
        .collect()
}
fn unit(seed: u32, key: u32) -> f32 {
    let mut value = seed ^ key.wrapping_mul(0x9e3779b9);
    value = (value ^ (value >> 16)).wrapping_mul(0x7feb352d);
    value = (value ^ (value >> 15)).wrapping_mul(0x846ca68b);
    (value ^ (value >> 16)) as f32 / u32::MAX as f32
}
pub(super) fn compose(ch: char, art: InitialArt, letter: Vec<Command>) -> Scene {
    let mut mask = tiny_skia::Pixmap::new(128, 128).unwrap();
    if let Some(path) = skia_path(&letter) {
        mask.fill_path(
            &path,
            &tiny_skia::Paint::default(),
            tiny_skia::FillRule::Winding,
            tiny_skia::Transform::from_scale(128.0, 128.0),
            None,
        );
    }
    let occupied = |p: [f32; 2]| {
        let x = (p[0] * 128.0).clamp(0.0, 127.0) as usize;
        let y = (p[1] * 128.0).clamp(0.0, 127.0) as usize;
        mask.data()[(y * 128 + x) * 4 + 3] > 64
    };
    let seed = art.seed.wrapping_add(ch as u32 * 31);
    let family = match art.pattern {
        InitialPattern::Geometric => 1,
        InitialPattern::Embroidered => 2,
        InitialPattern::Mixed => art.seed % 3,
        _ => 0,
    };

    let stems = if unit(seed, 1) > 0.7 && !matches!(ch, 'Ї' | 'І' | 'I' | 'i' | 'l') {
        3
    } else {
        2
    };
    let mut paths = Vec::new();
    let mut vines = Vec::new();
    for stem in 0..stems {
        let key = 100 + stem as u32 * 37;
        let base = 0.31 + stem as f32 * 0.45 / (stems - 1) as f32;
        let tilt = (unit(seed, key) - 0.5) * 0.16;
        let bend_a = (unit(seed, key + 1) - 0.5) * 0.26;
        let bend_b = (unit(seed, key + 2) - 0.5) * 0.26;
        let points: Vec<_> = (0..=128)
            .map(|i| {
                let t = i as f32 / 128.0;
                let u = 1.0 - t;
                let y = u * u * u * (base + tilt)
                    + 3.0 * u * u * t * (base + bend_a)
                    + 3.0 * u * t * t * (base + bend_b)
                    + t * t * t * (base - tilt);
                let y = if family == 0 {
                    y
                } else {
                    let repeats = 2.0 + (unit(seed, key + 4) * 3.0).floor();
                    let phase = unit(seed, key + 5);
                    let triangle = |q: f32| 1.0 - 4.0 * ((q.fract() + 1.0).fract() - 0.5).abs();
                    base + tilt * (t - 0.5)
                        + (0.025 + unit(seed, key + 6) * 0.055) * triangle(t * repeats + phase)
                };
                [0.04 + t * 0.90, y]
            })
            .collect();
        paths.push(Path {
            commands: line(&points),
            ink: 2,
            stroke: Some(0.008),
        });
        // Leaves grow in unoccupied paper, with clearance from the letter.
        let spacing = 10 + (unit(seed, key + 3) * 6.0) as usize;
        for (leaf, i) in (8..120).step_by(spacing).enumerate() {
            let base = points[i];
            let side = if (leaf + stem) % 2 == 0 { -1.0 } else { 1.0 };
            let tangent = [
                points[i + 1][0] - points[i - 1][0],
                points[i + 1][1] - points[i - 1][1],
            ];
            let norm = tangent[0].hypot(tangent[1]);
            let tangent = tangent.map(|v| v / norm);
            let length = 0.045 + unit(seed, key + 10 + leaf as u32) * 0.035;
            let tip = [
                base[0] + tangent[0] * length * 0.45 - tangent[1] * side * length,
                base[1] + tangent[1] * length * 0.45 + tangent[0] * side * length,
            ];
            if [
                base,
                tip,
                [(base[0] + tip[0]) / 2.0, (base[1] + tip[1]) / 2.0],
            ]
            .into_iter()
            .any(occupied)
            {
                continue;
            }
            if family != 0 {
                let r = 0.012 + unit(seed, key + 30 + leaf as u32) * 0.012;
                let center = [(base[0] + tip[0]) * 0.5, (base[1] + tip[1]) * 0.5];
                let motif = if family == 1 {
                    vec![
                        [center[0] - r, center[1]],
                        [center[0], center[1] - r],
                        [center[0] + r, center[1]],
                        [center[0], center[1] + r],
                        [center[0] - r, center[1]],
                    ]
                } else {
                    vec![
                        [center[0] - r, center[1] - r],
                        [center[0] + r, center[1] + r],
                    ]
                };
                if motif.iter().copied().all(|p| !occupied(p)) && center[1] > 0.25 {
                    paths.push(Path {
                        ink: if leaf % 2 == 0 { 2 } else { 3 },
                        stroke: Some(0.004),
                        commands: line(&motif),
                    });
                    if family == 2 {
                        paths.push(Path {
                            ink: 3,
                            stroke: Some(0.004),
                            commands: line(&[
                                [center[0] + r, center[1] - r],
                                [center[0] - r, center[1] + r],
                            ]),
                        });
                    }
                }
                continue;
            }
            paths.push(Path {
                ink: 2,
                stroke: None,
                commands: vec![
                    Command::Move(base[0], base[1]),
                    Command::Cubic(
                        base[0] + 0.035,
                        base[1],
                        tip[0] + 0.025,
                        tip[1] - side * 0.02,
                        tip[0],
                        tip[1],
                    ),
                    Command::Cubic(
                        tip[0] - 0.025,
                        tip[1],
                        base[0],
                        base[1] + side * 0.025,
                        base[0],
                        base[1],
                    ),
                    Command::Close,
                ],
            });
            paths.push(Path {
                ink: 3,
                stroke: Some(0.002),
                commands: line(&[base, tip]),
            });
        }
        vines.push(points);
    }
    paths.push(Path {
        commands: letter.clone(),
        ink: 0,
        stroke: None,
    });
    paths.push(Path {
        commands: letter,
        ink: 3,
        stroke: Some(0.002),
    });
    for (stem, points) in vines.iter().enumerate() {
        let mut at = 0;
        let mut crossing = 0;
        while at < points.len() {
            if !occupied(points[at]) {
                at += 1;
                continue;
            }
            let start = at;
            while at < points.len() && occupied(points[at]) {
                at += 1;
            }
            // Keep every other intersection behind the letter. Long intersections
            // run along a stroke and must stay behind it to preserve recognition.
            if (crossing + stem + seed as usize) % 2 == 0
                && at - start <= 18
                && points[start][1] > 0.25
            {
                let part = &points[start.saturating_sub(2)..(at + 2).min(points.len())];
                paths.push(Path {
                    commands: line(part),
                    ink: 4,
                    stroke: Some(0.018),
                });
                paths.push(Path {
                    commands: line(part),
                    ink: 2,
                    stroke: Some(0.007),
                });
                paths.push(Path {
                    commands: line(part),
                    ink: 3,
                    stroke: Some(0.0015),
                });
            }
            crossing += 1;
        }
    }
    // Terminal curls attach to each stem and share its direction of growth.
    for (stem, points) in vines.iter().enumerate() {
        let end = points[128];
        if family != 0 {
            let r = 0.025 + unit(seed, 850 + stem as u32) * 0.015;
            paths.push(Path {
                ink: 3,
                stroke: Some(0.004),
                commands: line(&[
                    end,
                    [end[0] + r, end[1] - r],
                    [end[0] + r * 1.8, end[1]],
                    [end[0] + r, end[1] + r],
                    end,
                ]),
            });
            continue;
        }

        let r = 0.025 + unit(seed, 900 + stem as u32) * 0.025;
        let side = if stem % 2 == 0 { -1.0 } else { 1.0 };
        paths.push(Path {
            ink: 2,
            stroke: Some(0.005),
            commands: vec![
                Command::Move(end[0], end[1]),
                Command::Cubic(
                    end[0] + r,
                    end[1],
                    end[0] + r,
                    end[1] + side * r * 1.8,
                    end[0],
                    end[1] + side * r * 1.8,
                ),
                Command::Cubic(
                    end[0] - r * 0.7,
                    end[1] + side * r * 1.8,
                    end[0] - r * 0.7,
                    end[1] + side * r * 0.8,
                    end[0],
                    end[1] + side * r,
                ),
            ],
        });
    }
    Scene { paths }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interlacing_has_both_layers_varies_and_preserves_diacritics() {
        let mut crossings = 0;
        for ch in ['Ї', 'Є', 'Ґ', 'А', 'Б', 'Д', 'М', 'A', 'R'] {
            let art = InitialArt {
                pattern: InitialPattern::Interlaced,
                seed: 31,
                ..Default::default()
            };
            let scene = initial(ch, art);
            assert_eq!(scene, initial(ch, art));
            assert_ne!(scene, initial(ch, InitialArt { seed: 97, ..art }));
            assert!(scene.paths.iter().any(|p| p.ink == 0 && p.stroke.is_none()));
            for p in scene.paths.iter().filter(|p| p.ink == 4) {
                crossings += 1;
                assert!(p
                    .commands
                    .iter()
                    .all(|c| matches!(c,Command::Move(_,y)|Command::Line(_,y) if *y>0.20)));
            }
            let layers = raster(&scene, 128, 160, art.colors());
            assert!(!layers.is_empty());
            assert!(layers.len() <= 4);
            assert!(layers
                .iter()
                .all(|(_, s)| s.width == 128 && s.height == 160));
        }
        assert!(
            crossings >= 8,
            "actual intersections must weave above and below strokes"
        );
    }
}
