//! Growth from continuous traits: a heading field, then tangent-attached branches.
//! Inspired by Florilegium's genome/curvature approach; no imported paths or code.
use super::{Rng, P};
use crate::visuals::FlourishSettings;

pub(super) fn grow(cell: P, x_top: f32, seed: u32, recipe: FlourishSettings) -> Vec<Vec<P>> {
    let mut rng = Rng::new(seed, &[[0.0, 0.0], cell]);
    let mut trait_value = |base: f32, amount: f32, low: f32, high: f32| {
        (base + (rng.unit() * 2.0 - 1.0) * amount * recipe.variation).clamp(low, high)
    };
    let reach = trait_value(recipe.reach, 1.0, 1.0, 3.5);
    let height = trait_value(recipe.height, 0.2, 0.3, 0.9);
    let bend = trait_value(recipe.bend, 1.0, -1.0, 1.0);
    let curl = trait_value(recipe.curl, 1.0, -1.0, 1.0);
    let branching = trait_value(recipe.branching, 0.65, 0.0, 1.0);
    let spread = trait_value(recipe.spread, 0.3, 0.0, 1.0);
    let stem = curve([0.0, 0.0], -1.4, 1.0, bend, curl);
    let mut paths = Vec::new();
    let count = (branching * 2.99) as usize;
    for i in 0..count {
        let t = (0.28 + i as f32 * 0.17 + rng.unit() * recipe.variation * 0.12).min(0.8);
        let at = (t * (stem.len() - 1) as f32) as usize;
        let a = stem[at];
        let b = stem[at + 1];
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let angle =
            ((b[1] - a[1]).atan2(b[0] - a[0]) + side * (0.4 + spread * 1.1)).clamp(-2.6, -0.25);
        let length = 0.25 + spread * 0.25 + rng.unit() * recipe.variation * 0.12;
        paths.push(curve(a, angle, length, -bend * 0.5, -curl * 0.65));
    }
    paths.insert(0, stem);
    // Fit the complete plant around its fixed glyph attachment, including forks.
    // Keep a small left/down allowance; never move the attachment to fit a loop.
    let mut lo = [0.0_f32; 2];
    let mut hi = [0.0_f32; 2];
    for p in paths.iter().flatten() {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let start = [cell[0] * 0.35, x_top + 0.5];
    let sx = cell[0] * reach / hi[0].max(0.05);
    let sy = (cell[1] * height + start[1]) / (-lo[1]).max(0.05);
    for p in paths.iter_mut().flatten() {
        let x = p[0] * sx;
        let y = p[1] * sy;
        *p = [
            start[0]
                + if x >= 0.0 {
                    x
                } else {
                    (start[0] + 0.5) * (x / (start[0] + 0.5)).tanh()
                },
            start[1] + if y <= 0.0 { y } else { 2.0 * (y / 2.0).tanh() },
        ];
    }
    paths
}

/// Integrate a smooth heading field. Signed bend changes the body silhouette;
/// signed tip turn curls either way and passes continuously through an open tip.
fn curve(start: P, heading: f32, length: f32, bend: f32, curl: f32) -> Vec<P> {
    let mut out = Vec::with_capacity(65);
    let mut p = start;
    out.push(p);
    for i in 0..64 {
        let t = (i as f32 + 0.5) / 64.0;
        let angle = heading
            + 1.2 * t
            + bend * 1.1 * (std::f32::consts::PI * t).sin()
            + curl * std::f32::consts::TAU * t.powi(4);
        p = [
            p[0] + angle.cos() * length / 64.0,
            p[1] + angle.sin() * length / 64.0,
        ];
        out.push(p);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn traits_change_geometry_and_zero_variation_locks_the_recipe() {
        let recipe = FlourishSettings {
            variation: 0.0,
            ..Default::default()
        };
        let original = grow([8.0, 16.0], 5.0, 1, recipe);
        assert_eq!(original, grow([8.0, 16.0], 5.0, u32::MAX, recipe));
        for i in 0..7 {
            let mut low = recipe;
            let mut high = recipe;
            let param = FlourishSettings::PARAMS[i];
            low.set(i, param.low);
            high.set(i, param.high);
            assert_ne!(
                grow([8.0, 16.0], 5.0, 1, low),
                grow([8.0, 16.0], 5.0, 1, high),
                "{} is ineffective",
                param.title
            );
        }
        let single = FlourishSettings {
            branching: 0.0,
            ..recipe
        };
        let forked = FlourishSettings {
            branching: 1.0,
            ..recipe
        };
        assert_eq!(grow([8.0, 16.0], 5.0, 1, single).len(), 1);
        assert_eq!(grow([8.0, 16.0], 5.0, 1, forked).len(), 3);
    }
    #[test]
    fn old_settings_default_and_traits_normalize_without_losing_valid_values() {
        let old: crate::visuals::LaceStyles = serde_json::from_str("{}").unwrap();
        assert_eq!(old.flourish, FlourishSettings::default());
        let mut recipe = FlourishSettings::default();
        for i in 0..7 {
            recipe.set(i, f32::NAN);
            assert_eq!(recipe.normalized(), FlourishSettings::default());
            recipe.set(i, FlourishSettings::PARAMS[i].high + 100.0);
            assert_eq!(
                recipe.normalized().values()[i],
                FlourishSettings::PARAMS[i].high
            );
            recipe = FlourishSettings::default();
        }
        let json = serde_json::to_string(&FlourishSettings {
            bend: -0.7,
            curl: 0.8,
            variation: 0.0,
            ..Default::default()
        })
        .unwrap();
        let read: FlourishSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(read, read.normalized());
    }
}
