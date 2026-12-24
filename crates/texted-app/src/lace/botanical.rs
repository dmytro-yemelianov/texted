//! Botanical details follow the actual stem tangent and share a bounded spacing
//! and collision policy. Rejected details leave a continuous, quiet stem.
use super::{cubic, normal, place, placements, Drawing, Rng, Walk, Wave, END, P};
use crate::visuals::LaceStyle;
use std::collections::HashSet;

pub(super) fn draw(path: &[P], style: LaceStyle, variant: u32, shape: [f32; 3]) -> Drawing {
    let [size, spacing, detail] = shape;
    let source = Walk::new(path);
    let length = source.len();
    let side = if variant & 1 == 0 { 1.0 } else { -1.0 };
    let (amplitude, wavelength) = match style {
        LaceStyle::Vine => (size, spacing * 1.6),
        LaceStyle::Leaves => (detail * 0.55, 10.0),
        _ => (0.45, 13.0),
    };
    let mut rng = Rng::new(variant, path);
    let wave = Wave::seeded(length, side * amplitude, wavelength, &mut rng);
    let stem = Walk::new(
        &source
            .samples()
            .map(|s| wave.at(&source, s))
            .collect::<Vec<_>>(),
    );
    let mut art = Drawing {
        lines: vec![stem.points.clone()],
        fills: Vec::new(),
    };
    let stem_pixels = pixels(&art);
    let mut occupied = HashSet::new();

    let gap = match style {
        LaceStyle::Vine => 25.0 + spacing * 1.3,
        LaceStyle::Leaves => size * 1.25 + spacing,
        _ => size + spacing * 1.2,
    };
    let margin = match style {
        LaceStyle::Vine => 5.0,
        _ => size * 0.6 + 1.0,
    };
    let sites = placements(stem.len(), gap, margin, 0.08, &mut rng);
    for (i, s) in sites.into_iter().enumerate() {
        if style == LaceStyle::Vine && (size <= 0.0 || rng.unit() >= detail) {
            continue;
        }
        let (base, tangent) = stem.frame(s);
        // Avoid decorating the inside of a tight turn. It closes counters and
        // points leaves back into their parent stem even when slots are spaced.
        let before = stem.frame(s - 2.0).1;
        let after = stem.frame(s + 2.0).1;
        if before[0] * after[0] + before[1] * after[1] < 0.65 {
            continue;
        }
        let out = if i % 2 == 0 { side } else { -side };
        // Restrained size variation keeps a coherent branch without a repeating stamp.
        let cadence = 0.82 + rng.unit() * 0.26;
        let reach = size * cadence;
        for reduction in [1.0, 0.8] {
            let feature = match style {
                LaceStyle::Vine => curl(
                    base,
                    tangent,
                    out,
                    (1.3 + size * (0.18 + rng.unit() * 0.12)) * reduction,
                    0.55 + rng.unit() * 0.4,
                ),
                LaceStyle::Leaves => leaf(
                    base,
                    tangent,
                    out,
                    reach * reduction,
                    0.78 + rng.unit() * 0.36,
                ),
                _ => root(base, tangent, out, reach * reduction, rng.unit() < detail),
            };
            let marks = pixels(&feature);
            if clear(&marks, &stem_pixels, &occupied, base, &source) {
                occupied.extend(marks);
                art.lines.extend(feature.lines);
                art.fills.extend(feature.fills);
                break;
            }
        }
    }
    art
}

type Pixel = (i32, i32);
fn pixels(art: &Drawing) -> HashSet<Pixel> {
    let sprite = super::super::sprite::paint(&art.lines, &art.fills);
    sprite
        .coverage
        .iter()
        .enumerate()
        .filter(|&(_, &ink)| ink != 0)
        .map(|(i, _)| {
            (
                sprite.origin[0] + i as i32 % sprite.width as i32,
                sprite.origin[1] + i as i32 / sprite.width as i32,
            )
        })
        .collect()
}

fn clear(
    marks: &HashSet<Pixel>,
    stem: &HashSet<Pixel>,
    occupied: &HashSet<Pixel>,
    base: P,
    source: &Walk,
) -> bool {
    let endpoints = [source.at(0.0).0, source.at(source.len()).0];
    marks.iter().all(|&(x, y)| {
        let p = [x as f32 + 0.5, y as f32 + 0.5];
        let attached = (p[0] - base[0]).hypot(p[1] - base[1]) <= 1.6;
        (attached || !stem.contains(&(x, y)))
            && endpoints
                .iter()
                .all(|e| (p[0] - e[0]).hypot(p[1] - e[1]) >= END)
            && (-1..=1).all(|dy| (-1..=1).all(|dx| !occupied.contains(&(x + dx, y + dy))))
    })
}

fn leaf(base: P, t: P, out: f32, length: f32, blade: f32) -> Drawing {
    let n = normal(t);
    let tip = place(
        base,
        t,
        n,
        length * (0.45 + blade * 0.13),
        out * length * 0.85,
    );
    let axis = [tip[0] - base[0], tip[1] - base[1]];
    let side = normal(axis).map(|v| v * blade);
    // Two different Bezier shoulders make a tapered blade with a slight forward
    // lean. Width scales with the blade, so a divider leaf has a body rather than
    // becoming a long needle. The contour keeps tiny letter details visible.
    let mut rim = cubic(
        base,
        place(base, axis, side, 0.25, 0.36),
        place(tip, axis, side, -0.25, 0.24),
        tip,
        8,
    );
    rim.extend(cubic(
        tip,
        place(tip, axis, side, -0.3, -0.18),
        place(base, axis, side, 0.25, -0.28),
        base,
        8,
    ));
    Drawing {
        lines: vec![rim.clone()],
        fills: vec![rim],
    }
}

fn curl(base: P, t: P, out: f32, radius: f32, turns: f32) -> Drawing {
    let n = normal(t);
    let points = (0..=24)
        .map(|i| {
            let u = i as f32 / 24.0;
            let angle = u * std::f32::consts::TAU * turns;
            let r = radius * (1.0 - 0.22 * u);
            place(
                base,
                t,
                n,
                r * angle.sin(),
                out * (radius - r * angle.cos()),
            )
        })
        .collect();
    Drawing {
        lines: vec![points],
        fills: Vec::new(),
    }
}

fn root(base: P, t: P, out: f32, length: f32, fork: bool) -> Drawing {
    let n = normal(t);
    let tip = place(base, t, n, length, out * length * 0.8);
    let branch = cubic(
        base,
        place(base, t, n, length * 0.4, 0.0),
        place(tip, t, n, -length * 0.5, -out * 0.1),
        tip,
        12,
    );
    let mut lines = Vec::new();
    if fork && length >= 2.0 {
        let walk = Walk::new(&branch);
        let (bud, direction) = walk.frame(walk.len() * 0.52);
        let normal = normal(direction);
        let end = place(bud, direction, normal, length * 0.55, -out * length * 0.42);
        lines.push(cubic(
            bud,
            place(bud, direction, normal, length * 0.2, 0.0),
            place(end, direction, normal, -0.4, 0.0),
            end,
            8,
        ));
    }
    lines.push(branch);
    Drawing {
        lines,
        fills: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crowding_crossings_and_endpoint_intrusions_are_rejected() {
        let source = Walk::new(&[[0.5, 0.5], [20.5, 0.5]]);
        let stem = HashSet::from([(0, 0), (8, 0), (9, 0), (10, 0), (20, 0)]);
        let occupied = HashSet::from([(14, 3)]);
        assert!(clear(
            &HashSet::from([(8, 0), (9, 1), (10, 2)]),
            &stem,
            &occupied,
            [8.5, 0.5],
            &source
        ));
        for marks in [
            HashSet::from([(10, 0)]),
            HashSet::from([(13, 2)]),
            HashSet::from([(1, 0)]),
        ] {
            assert!(!clear(&marks, &stem, &occupied, [8.5, 0.5], &source));
        }
    }
}
