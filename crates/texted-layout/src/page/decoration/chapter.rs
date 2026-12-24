//! Opening and closing ornaments in explicitly reserved physical regions.
use super::{diamond, motif, unit, Decoration, Ink, Kind};
use crate::page::Rect;
pub(super) fn headpiece(out: &mut Decoration, r: Rect, kind: Kind, seed: u32) {
    let c = [r.x + r.w * 0.5, r.y + r.h * 0.5];
    motif(out, c, 40.0f32.min(r.w * 0.2), kind, seed);
    let length = (r.w * 0.5 - 24.0).max(0.0);
    let phase = (unit(seed, 900) - 0.5) * 0.8;
    for side in [-1.0, 1.0] {
        let point = |t: f32| {
            [
                c[0] + side * (20.0 + t * length),
                c[1] + (t * std::f32::consts::PI + phase).sin() * r.h * 0.14,
            ]
        };
        out.path(
            (0..=64).map(|i| point(i as f32 / 64.0)).collect(),
            false,
            Ink::Main,
        );
        let count = (length / 14.0).floor().clamp(3.0, 14.0) as usize;
        for i in 0..count {
            let t = (i as f32 + 0.65) / (count as f32 + 0.5);
            let base = point(t);
            let up = if i % 2 == 0 { -1.0 } else { 1.0 };
            let size = r.h * (0.13 + unit(seed, 920 + i as u32) * 0.07);
            let tip = [base[0] + side * size * 0.8, base[1] + up * size];
            match kind {
                Kind::Botanical => {
                    let mid = [(base[0] + tip[0]) * 0.5, (base[1] + tip[1]) * 0.5];
                    let breadth = size * 0.28;
                    out.path(
                        vec![
                            base,
                            [mid[0] - breadth, mid[1]],
                            tip,
                            [mid[0] + breadth, mid[1]],
                            base,
                        ],
                        true,
                        Ink::Main,
                    );
                    out.path(vec![base, tip], false, Ink::Accent);
                }
                Kind::Geometric => diamond(
                    out,
                    base,
                    size * 0.45,
                    if i % 3 == 0 { Ink::Accent } else { Ink::Main },
                ),
                Kind::Embroidered => {
                    out.path(
                        vec![
                            [base[0] - size * 0.35, base[1] - size * 0.35],
                            [base[0] + size * 0.35, base[1] + size * 0.35],
                        ],
                        false,
                        Ink::Main,
                    );
                    out.path(
                        vec![
                            [base[0] - size * 0.35, base[1] + size * 0.35],
                            [base[0] + size * 0.35, base[1] - size * 0.35],
                        ],
                        false,
                        Ink::Accent,
                    );
                }
                Kind::Classic => {
                    if i == count - 1 {
                        diamond(out, base, 2.0, Ink::Accent);
                    }
                }
            }
        }
    }
}
pub(super) fn ending(out: &mut Decoration, r: Rect, kind: Kind, seed: u32) {
    let c = [r.x + r.w * 0.5, r.y + r.h * 0.42];
    motif(out, c, 36.0f32.min(r.w * 0.4), kind, seed);
    for side in [-1.0, 1.0] {
        out.path(
            (0..=24)
                .map(|i| {
                    let t = i as f32 / 24.0;
                    [
                        c[0] + side * (18.0 + t * 18.0),
                        c[1] - ((t * std::f32::consts::PI).sin()) * r.h * 0.15,
                    ]
                })
                .collect(),
            false,
            Ink::Main,
        );
    }
    diamond(out, [c[0], r.y + r.h * 0.8], r.h * 0.09, Ink::Accent);
}
