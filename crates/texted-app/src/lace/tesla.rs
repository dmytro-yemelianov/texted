//! Slowly evolving arc channels with overlapping lifetimes, pinned electrodes and fine forks.
use super::{normal, place, Drawing, Walk, P};
use std::f32::consts::{PI, TAU};
fn hash(seed: u32, n: u32) -> f32 {
    let mut x = seed ^ n.wrapping_mul(0x9e3779b9);
    x = (x ^ (x >> 16)).wrapping_mul(0x7feb352d);
    x = (x ^ (x >> 15)).wrapping_mul(0x846ca68b);
    (x ^ (x >> 16)) as f32 / u32::MAX as f32
}
fn ribbon(art: &mut Drawing, path: &[P], width: f32) {
    if width < 0.005 {
        return;
    }
    for pair in path.windows(2) {
        let d = [pair[1][0] - pair[0][0], pair[1][1] - pair[0][1]];
        let length = d[0].hypot(d[1]).max(0.001);
        let n = [-d[1] / length * width * 0.5, d[0] / length * width * 0.5];
        art.fills.push(vec![
            [pair[0][0] + n[0], pair[0][1] + n[1]],
            [pair[1][0] + n[0], pair[1][1] + n[1]],
            [pair[1][0] - n[0], pair[1][1] - n[1]],
            [pair[0][0] - n[0], pair[0][1] - n[1]],
        ]);
    }
}
pub(super) fn draw(path: &[P], seed: u32, shape: [f32; 3], clock: f64) -> Drawing {
    let mut art = Drawing::default();
    if path.len() < 2 {
        return art;
    }
    art.lines.push(vec![path[0]]);
    art.lines.push(vec![*path.last().unwrap()]);
    let walk = Walk::new(path);
    let length = walk.len();
    let phase = clock.max(0.) / f64::from(shape[1].max(2.)) + f64::from(hash(seed, 77));
    let generation = phase.floor() as u32;
    let fraction = phase.fract() as f32;
    let blend = fraction * fraction * (3. - 2. * fraction);
    // The old channel thins while the next thickens. Their total energy never drops to zero.
    for (generation, energy) in [
        (generation, 1. - blend),
        (generation.wrapping_add(1), blend),
    ] {
        let salt = seed ^ generation.wrapping_mul(0x85ebca6b);
        let steps = (length * 3.).ceil().clamp(8., 192.) as usize;
        let mut points = Vec::with_capacity(steps + 1);
        for i in 0..=steps {
            let u = i as f32 / steps as f32;
            let (p, t) = walk.frame(u * length);
            let edge = (PI * u).sin().powi(2);
            let low = (u * PI * 3. + hash(salt, 1) * TAU + clock as f32 * 0.28).sin();
            let medium = (u * PI * 13. + hash(salt, 2) * TAU - clock as f32 * 0.41).sin();
            let fine = (u * PI * 43. + hash(salt, 3) * TAU + clock as f32 * 0.63).sin();
            let offset = shape[0] * edge * (low * 0.58 + medium * 0.27 + fine * 0.15);
            points.push(place(p, t, normal(t), 0., offset));
        }
        // Exact endpoints preserve attachment even as every interior segment evolves.
        points[0] = path[0];
        points[steps] = *path.last().unwrap();
        ribbon(&mut art, &points, 0.65 * energy);
        let forks = (shape[2] * 6.).round() as usize;
        for branch in 0..forks {
            let u = 0.18 + hash(salt, 20 + branch as u32) * 0.64;
            let i = (u * steps as f32) as usize;
            let (_, t) = walk.frame(u * length);
            let n = normal(t);
            let side = if hash(salt, 40 + branch as u32) > 0.5 {
                1.
            } else {
                -1.
            };
            let reach = shape[0] * (0.7 + hash(salt, 60 + branch as u32)) * side;
            let mut fork = vec![points[i]];
            for j in 1..=12 {
                let v = j as f32 / 12.;
                fork.push(place(
                    points[i],
                    t,
                    n,
                    v * 2.,
                    reach * v + (v * 22. + clock as f32 * 0.5).sin() * 0.18 * v,
                ));
            }
            // Tapering streamer tips disappear into the air instead of ending in blunt stubs.
            for (j, segment) in fork.windows(2).enumerate() {
                ribbon(&mut art, segment, 0.38 * energy * (1. - j as f32 / 12.));
            }
        }
    }
    art
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arcs_evolve_slowly_handoff_continuously_and_keep_electrodes() {
        let path = [[0.5, 8.5], [80.5, 8.5]];
        let make = |time| draw(&path, 42, [2., 4., 1.], time);
        assert_eq!(make(1.), make(1.));
        assert_ne!(make(1.), make(2.));
        let boundary = (1. - f64::from(hash(42, 77))) * 4.;
        let a = make(boundary - 0.0001).paint_smooth();
        let b = make(boundary + 0.0001).paint_smooth();
        let energy =
            |s: &super::super::Sprite| s.coverage.iter().map(|&c| u64::from(c)).sum::<u64>();
        assert!((energy(&a) as f64 - energy(&b) as f64).abs() < energy(&a) as f64 * 0.03);
        for frame in 0..120 {
            let art = make(frame as f64 / 16.);
            assert!(art.fills.len() < 600);
            let sprite = art.paint_smooth();
            assert!(sprite.lit(0, 8) && sprite.lit(80, 8));
            assert!(energy(&sprite) > 1000);
        }
    }
}
