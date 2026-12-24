//! Deterministic page decoration in physical points, shared by preview and export.
//! Motifs fit whole repeats inside the supplied frame/divider; no text is moved.
use super::Rect;
mod chapter;

/// Physical stroke width for the outlined motif paths.
pub const PATH_WEIGHT: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Classic,
    Botanical,
    Geometric,
    Embroidered,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    Main,
    Accent,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Ring {
    pub rect: Rect,
    pub weight: f32,
    pub ink: Ink,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    pub points: Vec<[f32; 2]>,
    pub filled: bool,
    pub ink: Ink,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Decoration {
    pub rings: Vec<Ring>,
    pub paths: Vec<Path>,
}
impl Decoration {
    fn path(&mut self, points: Vec<[f32; 2]>, filled: bool, ink: Ink) {
        self.paths.push(Path {
            points,
            filled,
            ink,
        });
    }
}

pub fn compose(frame: Option<Rect>, divider: Option<Rect>, kind: Kind, seed: u32) -> Decoration {
    let mut out = Decoration::default();
    if let Some(r) = frame.filter(valid) {
        for (inset, weight) in [(0.0, 0.7), (4.0, 0.3)] {
            if r.w <= inset * 2.0 || r.h <= inset * 2.0 {
                continue;
            }
            out.rings.push(Ring {
                rect: Rect {
                    x: r.x + inset,
                    y: r.y + inset,
                    w: r.w - 2.0 * inset,
                    h: r.h - 2.0 * inset,
                },
                weight,
                ink: Ink::Main,
            });
        }
        if kind != Kind::Classic && r.w >= 96.0 && r.h >= 96.0 {
            for (origin, tangent, inward, length) in [
                ([r.x, r.y], [1.0, 0.0], [0.0, 1.0], r.w),
                ([r.x + r.w, r.y], [0.0, 1.0], [-1.0, 0.0], r.h),
                ([r.x + r.w, r.y + r.h], [-1.0, 0.0], [0.0, -1.0], r.w),
                ([r.x, r.y + r.h], [0.0, -1.0], [1.0, 0.0], r.h),
            ] {
                let map = |p: [f32; 2]| {
                    [
                        origin[0] + p[0] * tangent[0] + p[1] * inward[0],
                        origin[1] + p[0] * tangent[1] + p[1] * inward[1],
                    ]
                };
                let mut edge = Decoration::default();
                let count = ((length - 48.0) / 44.0).floor().clamp(1.0, 20.0) as usize;
                let step = (length - 48.0) / count as f32;
                for i in 0..count {
                    motif(
                        &mut edge,
                        [24.0 + (i as f32 + 0.5) * step, 9.0],
                        step.min(48.0),
                        kind,
                        seed,
                    );
                }
                // Each corner is an intentional L join with a complete central jewel.
                edge.path(vec![[9.0, 20.0], [9.0, 9.0], [20.0, 9.0]], false, Ink::Main);
                diamond(&mut edge, [9.0, 9.0], 2.0, Ink::Accent);
                for path in edge.paths {
                    out.path(
                        path.points.into_iter().map(map).collect(),
                        path.filled,
                        path.ink,
                    );
                }
            }
        }
    }
    if let Some(r) = divider.filter(valid) {
        let center = [r.x + r.w / 2.0, r.y + r.h / 2.0];
        let half = (r.w / 2.0 - 18.0).max(0.0);
        if half > 2.0 {
            for side in [-1.0, 1.0] {
                let bend = if kind == Kind::Classic {
                    0.0
                } else {
                    (r.h * 0.16).min(2.5) * (unit(seed, 1) * 2.0 - 1.0)
                };
                out.path(
                    (0..=32)
                        .map(|i| {
                            let t = i as f32 / 32.0;
                            [
                                center[0] + side * (18.0 + t * half),
                                center[1] + (t * std::f32::consts::PI).sin() * bend,
                            ]
                        })
                        .collect(),
                    false,
                    Ink::Main,
                );
            }
        }
        if r.w >= 36.0 && r.h >= 12.0 {
            motif(&mut out, center, 28.0, kind, seed);
        } else {
            diamond(&mut out, center, r.w.min(r.h) * 0.2, Ink::Main);
        }
    }
    out
}
/// The same physical ornaments are consumed by preview and PDF.
pub fn compose_sections(
    frame: Option<Rect>,
    divider: Option<Rect>,
    headpiece: Option<Rect>,
    closing: Option<Rect>,
    kind: Kind,
    seed: u32,
) -> Decoration {
    let mut out = compose(frame, divider, kind, seed);
    if let Some(r) = headpiece.filter(valid) {
        let first = out.paths.len();
        chapter::headpiece(&mut out, r, kind, seed ^ 0x48454144);
        for path in &mut out.paths[first..] {
            for p in &mut path.points {
                p[0] = p[0].clamp(r.x, r.x + r.w);
                p[1] = p[1].clamp(r.y, r.y + r.h);
            }
        }
    }
    if let Some(r) = closing.filter(valid) {
        let first = out.paths.len();
        chapter::ending(&mut out, r, kind, seed ^ 0x454e4421);
        for path in &mut out.paths[first..] {
            for p in &mut path.points {
                p[0] = p[0].clamp(r.x, r.x + r.w);
                p[1] = p[1].clamp(r.y, r.y + r.h);
            }
        }
    }
    out
}
fn valid(r: &Rect) -> bool {
    [r.x, r.y, r.w, r.h].into_iter().all(f32::is_finite) && r.w >= 12.0 && r.h >= 8.0
}
fn diamond(out: &mut Decoration, c: [f32; 2], r: f32, ink: Ink) {
    out.path(
        vec![
            [c[0] - r, c[1]],
            [c[0], c[1] - r],
            [c[0] + r, c[1]],
            [c[0], c[1] + r],
            [c[0] - r, c[1]],
        ],
        false,
        ink,
    );
}
fn unit(seed: u32, stream: u32) -> f32 {
    let mut h = seed.wrapping_add(stream.wrapping_mul(0x9e3779b9));
    h = (h ^ (h >> 16)).wrapping_mul(0x85ebca6b);
    h = (h ^ (h >> 13)).wrapping_mul(0xc2b2ae35);
    ((h ^ (h >> 16)) >> 8) as f32 / (1u32 << 24) as f32
}
fn motif(out: &mut Decoration, c: [f32; 2], span: f32, kind: Kind, seed: u32) {
    let half = span * 0.43;
    match kind {
        Kind::Classic => {
            out.path(
                vec![[c[0] - half, c[1]], [c[0] - 6.0, c[1]]],
                false,
                Ink::Main,
            );
            out.path(
                vec![[c[0] + 6.0, c[1]], [c[0] + half, c[1]]],
                false,
                Ink::Main,
            );
            diamond(out, c, 3.0, Ink::Main);
            diamond(out, c, 1.0, Ink::Accent);
        }
        Kind::Geometric => {
            let radius = 2.2 + unit(seed, 2) * 1.2;
            match (unit(seed, 3) * 4.0) as u32 {
                0 => {
                    diamond(out, c, radius + 1.0, Ink::Main);
                    diamond(out, c, radius * 0.4, Ink::Accent);
                    for side in [-1.0, 1.0] {
                        out.path(
                            vec![
                                [c[0] + side * (radius + 2.5), c[1]],
                                [c[0] + side * half, c[1]],
                            ],
                            false,
                            Ink::Main,
                        );
                    }
                }
                1 => {
                    let count = ((2.0 * half) / (radius * 2.0 + 2.0)).floor().max(1.0) as usize;
                    let step = 2.0 * half / count as f32;
                    for i in 0..count {
                        let at = [c[0] - half + (i as f32 + 0.5) * step, c[1]];
                        diamond(out, at, radius, Ink::Main);
                        diamond(out, at, radius * 0.35, Ink::Accent);
                    }
                }
                2 => {
                    for side in [-1.0, 1.0] {
                        for i in 0..3 {
                            let x = c[0] + side * (2.0 + i as f32 * (half - 3.0) / 3.0);
                            out.path(
                                vec![
                                    [x + side * radius, c[1] - radius],
                                    [x, c[1]],
                                    [x + side * radius, c[1] + radius],
                                ],
                                false,
                                if i == 1 { Ink::Accent } else { Ink::Main },
                            );
                        }
                    }
                }
                _ => {
                    for side in [-1.0, 1.0] {
                        let x = c[0] + side * 1.0;
                        out.path(
                            vec![
                                [x, c[1] + radius],
                                [x + side * (half - 1.0), c[1] + radius],
                                [x + side * (half - 1.0), c[1] - radius],
                                [x + side * 3.0, c[1] - radius],
                                [x + side * 3.0, c[1]],
                                [x + side * (half - 3.0), c[1]],
                            ],
                            false,
                            Ink::Main,
                        );
                    }
                    diamond(out, c, 1.0, Ink::Accent);
                }
            }
        }
        Kind::Botanical => {
            let phase = unit(seed, 2) * std::f32::consts::TAU;
            let cycles = 0.7 + unit(seed, 3) * 0.6;
            let amplitude = 0.8 + unit(seed, 4) * 0.8;
            let at = |t: f32| {
                [
                    c[0] + (t - 0.5) * 2.0 * half,
                    c[1] + (t * std::f32::consts::TAU * cycles + phase).sin()
                        * amplitude
                        * (t * std::f32::consts::PI).sin(),
                ]
            };
            out.path(
                (0..=24).map(|i| at(i as f32 / 24.0)).collect(),
                false,
                Ink::Main,
            );
            let count = 4 + (unit(seed, 5) * 3.0) as usize;
            for i in 0..count {
                let t = (i as f32 + 0.7) / (count as f32 + 0.4);
                let base = at(t);
                let side = if i % 2 == 0 { -1.0 } else { 1.0 };
                let tip = [
                    base[0] + 2.0 + unit(seed, 10 + i as u32) * 1.5,
                    base[1] + side * (2.4 + unit(seed, 20 + i as u32) * 1.7),
                ];
                let mid = [(base[0] + tip[0]) / 2.0, (base[1] + tip[1]) / 2.0];
                out.path(
                    vec![
                        base,
                        [mid[0] - 1.0, mid[1]],
                        tip,
                        [mid[0] + 1.0, mid[1]],
                        base,
                    ],
                    true,
                    Ink::Main,
                );
                out.path(vec![base, tip], false, Ink::Accent);
            }
        }
        Kind::Embroidered => {
            let count = ((2.0 * half) / (6.0 + unit(seed, 2) * 3.0))
                .floor()
                .max(1.0) as usize;
            let gap = 2.0 * half / count as f32;
            for i in 0..count {
                let x = c[0] - half + (i as f32 + 0.5) * gap;
                let r = 1.4 + unit(seed, 3) * 0.8;
                out.path(vec![[x - r, c[1] - r], [x + r, c[1] + r]], false, Ink::Main);
                out.path(
                    vec![[x - r, c[1] + r], [x + r, c[1] - r]],
                    false,
                    if i % 2 == 0 { Ink::Accent } else { Ink::Main },
                );
                if unit(seed, 4) > 0.5 && i % 2 == 0 {
                    diamond(out, [x, c[1]], r + 1.0, Ink::Accent);
                }
            }
        }
    }
}

/// Compose all section ornaments using stable section seeds, shared by preview and PDF.
pub fn compose_page(scene: &super::PageScene, border: bool, kind: Kind, seed: u32) -> Decoration {
    let mut geometry = compose_sections(
        scene.border.filter(|_| border),
        scene.divider,
        scene.headpiece,
        scene.closing,
        kind,
        seed,
    );
    for ornament in &scene.section_ornaments {
        let part = compose_sections(
            None,
            None,
            (!ornament.closing).then_some(ornament.rect),
            ornament.closing.then_some(ornament.rect),
            kind,
            seed ^ ornament.seed,
        );
        geometry.paths.extend(part.paths);
        geometry.rings.extend(part.rings);
    }
    geometry
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::{A4, PT_PER_MM};
    #[test]
    fn chapter_ornaments_are_reproducible_and_stay_inside_reserved_regions() {
        let head = Rect {
            x: 30.0,
            y: 40.0,
            w: 300.0,
            h: 32.0,
        };
        let end = Rect {
            x: 90.0,
            y: 700.0,
            w: 150.0,
            h: 22.0,
        };
        for kind in [
            Kind::Classic,
            Kind::Botanical,
            Kind::Geometric,
            Kind::Embroidered,
        ] {
            for seed in 0..64 {
                let d = compose_sections(None, None, Some(head), Some(end), kind, seed);
                assert_eq!(
                    d,
                    compose_sections(None, None, Some(head), Some(end), kind, seed)
                );
                assert!(!d.paths.is_empty() && d.paths.len() < 300);
                for p in d.paths {
                    for point in p.points {
                        assert!([head, end].into_iter().any(|r| point[0] >= r.x
                            && point[0] <= r.x + r.w
                            && point[1] >= r.y
                            && point[1] <= r.y + r.h));
                    }
                }
            }
        }
    }
    #[test]
    fn page_rules_vary_by_seed_and_keep_their_physical_bounds() {
        let bounds = Rect {
            x: 20.0,
            y: 30.0,
            w: 240.0,
            h: 12.0,
        };
        for kind in [Kind::Botanical, Kind::Geometric, Kind::Embroidered] {
            let mut shapes = std::collections::BTreeSet::new();
            for seed in 1..=64 {
                let d = compose(None, Some(bounds), kind, seed);
                assert_eq!(d, compose(None, Some(bounds), kind, seed));
                shapes.insert(
                    d.paths
                        .iter()
                        .flat_map(|p| p.points.iter().flatten().map(|v| v.to_bits()))
                        .collect::<Vec<_>>(),
                );
                for path in d.paths {
                    for [x, y] in path.points {
                        assert!(
                            x >= bounds.x
                                && x <= bounds.x + bounds.w
                                && y >= bounds.y
                                && y <= bounds.y + bounds.h,
                            "{kind:?} / {seed}: {x}, {y}"
                        );
                    }
                }
            }
            assert_eq!(shapes.len(), 64, "{kind:?}");
        }
    }
    #[test]
    fn complete_motifs_are_bounded_reproducible_and_clear_of_minimum_text_margins() {
        let frame = Rect {
            x: 10.0 * PT_PER_MM,
            y: 10.0 * PT_PER_MM,
            w: A4[0] - 20.0 * PT_PER_MM,
            h: A4[1] - 20.0 * PT_PER_MM,
        };
        let text = Rect {
            x: 18.0 * PT_PER_MM,
            y: 18.0 * PT_PER_MM,
            w: A4[0] - 36.0 * PT_PER_MM,
            h: A4[1] - 36.0 * PT_PER_MM,
        };
        for kind in [
            Kind::Classic,
            Kind::Botanical,
            Kind::Geometric,
            Kind::Embroidered,
        ] {
            let d = compose(Some(frame), None, kind, 42);
            assert_eq!(d, compose(Some(frame), None, kind, 42));
            assert_eq!(d.rings.len(), 2);
            assert!(d.paths.len() < 1200);
            for p in &d.paths {
                for &[x, y] in &p.points {
                    assert!(
                        x >= frame.x
                            && y >= frame.y
                            && x <= frame.x + frame.w
                            && y <= frame.y + frame.h
                    );
                    assert!(!text.contains([x, y]));
                }
            }
        }
        assert!(compose(None, None, Kind::Botanical, 42).paths.is_empty());
    }
}
