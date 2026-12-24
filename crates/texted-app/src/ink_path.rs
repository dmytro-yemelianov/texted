//! A native ink itinerary: thin the existing artwork, walk its branches, then
//! assign the surrounding ink to the nearest part of that walk. No font changes,
//! external stroke assets or work on the input thread. The grid is bounded.
use crate::graphics::CachedGlyph;
use std::collections::VecDeque;
use std::sync::Arc;
mod handwriting;

struct Sample {
    time: f32,
    at: [f32; 2],
    pressure: f32,
    down: bool,
}

pub(crate) struct Plan {
    width: usize,
    height: usize,
    arrival: Vec<f32>,
    trail: Vec<Sample>,
}
fn neighbors(i: usize, w: usize, h: usize) -> impl Iterator<Item = usize> {
    let (x, y) = (i % w, i / w);
    [
        (-1, -1),
        (0, -1),
        (1, -1),
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
    ]
    .into_iter()
    .filter_map(move |(dx, dy)| {
        let (x, y) = (x as isize + dx, y as isize + dy);
        (x >= 0 && y >= 0 && x < w as isize && y < h as isize).then(|| y as usize * w + x as usize)
    })
}
impl Plan {
    pub fn bytes(&self) -> usize {
        std::mem::size_of::<Self>()
            + self.arrival.capacity() * std::mem::size_of::<f32>()
            + self.trail.capacity() * std::mem::size_of::<Sample>()
    }

    /// A route authored together with its permanent ink. No skeleton inference:
    /// the same points paint the glyph and drive the single pen.
    pub fn traced(width: u32, height: u32, strokes: &[Vec<([f32; 2], f32)>], radius: f32) -> Self {
        let scale = (126. / width.max(height) as f32).min(1.);
        let (w, h) = (
            (width as f32 * scale).ceil() as usize,
            (height as f32 * scale).ceil() as usize,
        );
        let (gw, gh) = (w + 2, h + 2);
        let mut arrival = vec![f32::INFINITY; gw * gh];
        let mut trail: Vec<Sample> = Vec::new();
        let mut time = 0.;
        let point = |p: [f32; 2]| {
            [
                p[0] / width as f32 * w as f32 + 0.5,
                p[1] / height as f32 * h as f32 + 0.5,
            ]
        };
        let brush = radius * scale + 1.;
        for (index, stroke) in strokes.iter().enumerate() {
            if stroke.is_empty() {
                continue;
            }
            if index > 0 {
                trail.push(Sample {
                    time,
                    at: point(stroke[0].0),
                    pressure: 0.,
                    down: false,
                });
                time += 3.;
            }
            trail.push(Sample {
                time,
                at: point(stroke[0].0),
                pressure: stroke[0].1,
                down: true,
            });
            for (i, pair) in stroke.windows(2).enumerate() {
                let a = point(pair[0].0);
                let b = point(pair[1].0);
                let d = [b[0] - a[0], b[1] - a[1]];
                let length = d[0].hypot(d[1]);
                let before = point(stroke[i.saturating_sub(6)].0);
                let after = point(stroke[(i + 7).min(stroke.len() - 1)].0);
                let u = [b[0] - before[0], b[1] - before[1]];
                let v = [after[0] - b[0], after[1] - b[1]];
                let norm = u[0].hypot(u[1]) * v[0].hypot(v[1]);
                let bend = if norm > 0.0001 {
                    1. - ((u[0] * v[0] + u[1] * v[1]) / norm).clamp(-1., 1.)
                } else {
                    0.
                };
                let dt = length.max(0.001) * (0.85 + pair[1].1 * 0.2) * (1. + 0.8 * bend);
                let r = brush * pair[0].1.max(pair[1].1).max(1.);
                let left = ((a[0].min(b[0]) - r).floor() as isize).max(1) as usize;
                let right = ((a[0].max(b[0]) + r).ceil() as usize).min(w);
                let top = ((a[1].min(b[1]) - r).floor() as isize).max(1) as usize;
                let bottom = ((a[1].max(b[1]) + r).ceil() as usize).min(h);
                for y in top..=bottom {
                    for x in left..=right {
                        let t = (((x as f32 - a[0]) * d[0] + (y as f32 - a[1]) * d[1])
                            / length.powi(2).max(0.00001))
                        .clamp(0., 1.);
                        if (x as f32 - a[0] - t * d[0]).hypot(y as f32 - a[1] - t * d[1]) <= r {
                            let cell = &mut arrival[y * gw + x];
                            *cell = cell.min(time + t * dt);
                        }
                    }
                }
                time += dt;
                trail.push(Sample {
                    time,
                    at: b,
                    pressure: pair[1].1,
                    down: true,
                });
            }
        }
        let total = time.max(0.001);
        for t in &mut arrival {
            *t /= total;
        }
        for sample in &mut trail {
            sample.time /= total;
        }
        Self {
            width: gw,
            height: gh,
            arrival,
            trail,
        }
    }

    pub fn new(layers: &[(u32, Arc<CachedGlyph>)], seed: u32) -> Self {
        Self::for_letter(layers, seed, None)
    }
    pub fn for_letter(layers: &[(u32, Arc<CachedGlyph>)], seed: u32, ch: Option<char>) -> Self {
        let (w, h) = layers.first().map_or((1, 1), |(_, g)| {
            let scale = 126. / g.width.max(g.height) as f32;
            (
                (g.width as f32 * scale.min(1.)).ceil() as usize,
                (g.height as f32 * scale.min(1.)).ceil() as usize,
            )
        });
        let (width, height) = (w + 2, h + 2);
        let mut ink = vec![false; width * height];
        // Max pooling keeps thin vines and detached Ukrainian diacritics.
        for (_, g) in layers {
            for (i, &a) in g.coverage.iter().enumerate() {
                if a < 32 {
                    continue;
                }
                let x = i % g.width as usize * w / g.width as usize + 1;
                let y = i / g.width as usize * h / g.height as usize + 1;
                ink[y * width + x] = true;
            }
        }
        let mut spine = ink.clone();
        // Topology-preserving two-phase thinning. Endpoints, counters and
        // separate dots survive; the blank rim makes neighbor access safe.
        for _ in 0..64 {
            let mut changed = false;
            for pass in 0..2 {
                let mut remove = Vec::new();
                for y in 1..height - 1 {
                    for x in 1..width - 1 {
                        let i = y * width + x;
                        if !spine[i] {
                            continue;
                        }
                        let n = [
                            i - width,
                            i - width + 1,
                            i + 1,
                            i + width + 1,
                            i + width,
                            i + width - 1,
                            i - 1,
                            i - width - 1,
                        ]
                        .map(|j| spine[j]);
                        let count = n.iter().filter(|&&v| v).count();
                        let turns = (0..8).filter(|&k| !n[k] && n[(k + 1) % 8]).count();
                        let keep = if pass == 0 {
                            n[2] && n[4] && (n[0] || n[6])
                        } else {
                            n[0] && n[6] && (n[2] || n[4])
                        };
                        if (2..=6).contains(&count) && turns == 1 && !keep {
                            remove.push(i);
                        }
                    }
                }
                changed |= !remove.is_empty();
                for i in remove {
                    spine[i] = false;
                }
            }
            if !changed {
                break;
            }
        }
        let strokes = handwriting::strokes(&spine, &ink, width, height, ch);
        let point = |i: usize| [(i % width) as f32, (i / width) as f32];
        let length: f32 = strokes
            .iter()
            .map(|s| {
                s.pixels
                    .windows(2)
                    .map(|p| {
                        let a = point(p[0]);
                        let b = point(p[1]);
                        (a[0] - b[0]).hypot(a[1] - b[1])
                    })
                    .sum::<f32>()
                    .max(1.)
            })
            .sum();
        let pause = (length * 0.055).clamp(1.5, 12.);
        let mut arrival = vec![f32::INFINITY; ink.len()];
        let mut trail: Vec<Sample> = Vec::new();
        let mut queue = VecDeque::new();
        let mut time = 0.;
        let mut previous = None;
        for stroke in &strokes {
            let first = stroke.pixels[0];
            let lift = previous != Some(first) || stroke.mark;
            if lift {
                trail.push(Sample {
                    time,
                    at: point(first),
                    pressure: 0.,
                    down: false,
                });
                // A real pen lift has no visible nib or growing ink between strokes.
                time += pause * if stroke.mark { 1.5 } else { 1. };
            }
            for (i, &pixel) in stroke.pixels.iter().enumerate() {
                if i > 0 {
                    time += travel_time(&stroke.pixels, i, width);
                }
                let phase = i as f32 / (stroke.pixels.len().saturating_sub(1)).max(1) as f32;
                let pressure = if stroke.mark {
                    0.8
                } else {
                    0.5 + 0.45 * (std::f32::consts::PI * phase).sin()
                };
                trail.push(Sample {
                    time,
                    at: point(pixel),
                    pressure,
                    down: true,
                });
                if !arrival[pixel].is_finite() {
                    arrival[pixel] = time;
                    queue.push_back(pixel);
                }
            }
            // Dots and short marks get an intentional touch, not a zero-time flash.
            if stroke.mark || stroke.pixels.len() == 1 {
                time += pause * 0.7;
                trail.push(Sample {
                    time,
                    at: point(*stroke.pixels.last().unwrap()),
                    pressure: 0.6,
                    down: true,
                });
            }
            previous = stroke.pixels.last().copied();
        }
        // Grow timestamps out to the stroke edges without crossing counters.
        while let Some(i) = queue.pop_front() {
            for j in neighbors(i, width, height) {
                if ink[j] && !arrival[j].is_finite() {
                    arrival[j] = arrival[i];
                    queue.push_back(j);
                }
            }
        }
        // Reserve a short settling interval after the final ink contact.
        let total = (time / 0.965).max(1.);
        if let Some(last) = trail.last() {
            trail.push(Sample {
                time: total,
                at: last.at,
                pressure: 0.,
                down: false,
            });
        }
        let power = 0.97 + (seed % 7) as f32 / 100.;
        for t in &mut arrival {
            *t = (*t / total).powf(power);
        }
        for sample in &mut trail {
            sample.time = (sample.time / total).powf(power);
        }
        Self {
            width,
            height,
            arrival,
            trail,
        }
    }
    pub fn coverage(&self, glyph: &crate::graphics::CachedGlyph, progress: f32) -> Vec<u8> {
        glyph
            .coverage
            .iter()
            .enumerate()
            .map(|(i, &a)| {
                if progress >= 1. {
                    return a;
                }
                let x = i % glyph.width as usize * (self.width - 2) / glyph.width as usize + 1;
                let y = i / glyph.width as usize * (self.height - 2) / glyph.height as usize + 1;
                let t = self.arrival[y * self.width + x];
                let v = ((progress - t) / 0.025).clamp(0., 1.);
                // The faint dry guide keeps the letter readable throughout.
                (a as f32 * (0.16 + 0.84 * v * v * (3. - 2. * v))).round() as u8
            })
            .collect()
    }
    /// Reveal strength at a normalized point of the original ink tile.
    pub fn reveal(&self, point: [f32; 2], progress: f32) -> f32 {
        if progress >= 1. {
            return 1.;
        }
        let x = (point[0].clamp(0., 0.99999) * (self.width - 2) as f32) as usize + 1;
        let y = (point[1].clamp(0., 0.99999) * (self.height - 2) as f32) as usize + 1;
        let t = self.arrival[y * self.width + x];
        let v = ((progress - t) / 0.025).clamp(0., 1.);
        v * v * (3. - 2. * v)
    }
    pub fn tip(&self, progress: f32) -> Option<([f32; 2], f32)> {
        let next = self.trail.partition_point(|s| s.time <= progress);
        let current = self.trail.get(next.checked_sub(1)?)?;
        if !current.down {
            return None;
        }
        let mut at = current.at;
        let mut pressure = current.pressure;
        if let Some(following) = self.trail.get(next).filter(|s| s.down) {
            let t = ((progress - current.time) / (following.time - current.time).max(0.00001))
                .clamp(0., 1.);
            at = std::array::from_fn(|i| current.at[i] + (following.at[i] - current.at[i]) * t);
            pressure += (following.pressure - pressure) * t;
        }
        Some((
            [
                (at[0] - 0.5) / (self.width - 2) as f32,
                (at[1] - 0.5) / (self.height - 2) as f32,
            ],
            pressure,
        ))
    }
}

/// Arc length plus smoothed curvature and endpoint easing define local speed.
fn travel_time(path: &[usize], i: usize, width: usize) -> f32 {
    let p = |j: usize| [(path[j] % width) as f32, (path[j] / width) as f32];
    let a = p(i - 1);
    let b = p(i);
    let before = p(i.saturating_sub(3));
    let after = p((i + 3).min(path.len() - 1));
    let u = [b[0] - before[0], b[1] - before[1]];
    let v = [after[0] - b[0], after[1] - b[1]];
    let length = u[0].hypot(u[1]) * v[0].hypot(v[1]);
    let bend = if length > 0.001 {
        1. - ((u[0] * v[0] + u[1] * v[1]) / length).clamp(-1., 1.)
    } else {
        0.
    };
    let phase = i as f32 / (path.len() - 1).max(1) as f32;
    let ease = 1. + 0.65 * (1. - (std::f32::consts::PI * phase).sin());
    (b[0] - a[0]).hypot(b[1] - a[1]) * ease * (1. + 1.3 * bend)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graphics::{CachedGlyph, GlyphKey};
    use std::sync::Arc;

    #[test]
    fn ink_walk_preserves_counters_dots_and_finishes_exactly() {
        let width = 16;
        let mut coverage = vec![0; width * 20];
        for y in 5..18 {
            for x in 3..13 {
                if !(6..=9).contains(&x) || !(8..=14).contains(&y) {
                    coverage[y * width + x] = 255;
                }
            }
        }
        coverage[width + 5] = 200;
        coverage[width + 10] = 255;
        let g = Arc::new(CachedGlyph {
            pen: None,
            key: GlyphKey(1, 0),
            smooth: true,
            width: width as u32,
            height: 20,
            coverage,
        });
        let p = Plan::new(&[(0, g.clone())], 17);
        let p2 = Plan::new(&[(0, g.clone())], 17);
        assert_eq!(p.arrival, p2.arrival);
        let early = p.coverage(&g, 0.15);
        let late = p.coverage(&g, 0.7);
        assert_ne!(early, late);
        assert!(early.iter().zip(&late).all(|(a, b)| a <= b));
        assert_eq!(p.coverage(&g, 1.), g.coverage);
        assert!(g
            .coverage
            .iter()
            .enumerate()
            .all(|(i, &a)| a != 0 || late[i] == 0));
        assert!(
            p.arrival.iter().filter(|t| t.is_finite()).count()
                >= g.coverage.iter().filter(|&&a| a > 0).count()
        );
    }
    pub(super) fn glyph(
        ch: char,
        family: crate::appearance::VectorFontFamily,
        em: f32,
    ) -> Arc<CachedGlyph> {
        use texted_layout::page;
        let rect = page::Rect {
            x: 0.,
            y: 0.,
            w: crate::outline_font::advance(family, ch) * em,
            h: em,
        };
        let g = page::Glyph {
            shaped: None,
            role: page::GlyphRole::Body,
            ch,
            source: 0..ch.len_utf8(),
            rect,
            hit: rect,
            initial: false,
        };
        let (scene, bounds) = crate::publication_vector::body_preview_with(family, &g);
        let width = (bounds.w * rect.w).ceil().max(1.) as u32;
        let height = (bounds.h * em).ceil().max(1.) as u32;
        let layers = crate::publication_vector::raster(&scene, width, height, [0; 4]);
        Arc::new(CachedGlyph {
            pen: None,
            key: GlyphKey(ch as u64, 0),
            smooth: true,
            width,
            height,
            coverage: layers[0].1.coverage.clone(),
        })
    }
    #[test]
    fn ukrainian_routes_keep_ink_and_never_teleport_with_pen_down() {
        use crate::appearance::VectorFontFamily as Family;
        let alphabet = "абвгґдеєжзиіїйклмнопрстуфхцчшщьюяАБВГҐДЕЄЖЗИІЇЙКЛМНОПРСТУФХЦЧШЩЬЮЯ";
        for family in [Family::Caveat, Family::CormorantGaramond] {
            for ch in alphabet.chars() {
                assert!(!handwriting::guides(ch).is_empty(), "{ch}");
                let g = glyph(ch, family, 100.);
                let p = Plan::for_letter(&[(0, g.clone())], 3, Some(ch));
                assert!(p.trail.iter().any(|s| s.down), "{family:?} {ch}");
                for pair in p.trail.windows(2) {
                    assert!(pair[0].time <= pair[1].time);
                    if pair[0].down && pair[1].down {
                        let delta =
                            (pair[0].at[0] - pair[1].at[0]).hypot(pair[0].at[1] - pair[1].at[1]);
                        assert!(delta <= 1.415, "pen jump: {family:?} {ch}: {delta}");
                    }
                    if !pair[0].down && pair[1].time > pair[0].time {
                        assert!(p.tip((pair[0].time + pair[1].time) * 0.5).is_none());
                    }
                }
                assert!(p.tip(1.).is_none());
                let mut previous = p.coverage(&g, 0.);
                for frame in 1..=40 {
                    let next = p.coverage(&g, frame as f32 / 40.);
                    assert!(previous.iter().zip(&next).all(|(a, b)| a <= b));
                    previous = next;
                }
                assert_eq!(previous, g.coverage);
                // All solid ink is visited before the last frame, including detached marks.
                for (i, &a) in g.coverage.iter().enumerate() {
                    if a < 32 {
                        continue;
                    }
                    let x = i % g.width as usize * (p.width - 2) / g.width as usize + 1;
                    let y = i / g.width as usize * (p.height - 2) / g.height as usize + 1;
                    assert!(
                        p.arrival[y * p.width + x] < 0.98,
                        "unvisited {family:?} {ch}"
                    );
                }
            }
        }
    }
    #[test]
    fn rhythm_slows_at_curves_and_stroke_ends() {
        let straight: Vec<_> = (1..=13).map(|x| 20 + x).collect();
        let corner: Vec<_> = (1..=7)
            .map(|x| 20 + x)
            .chain((2..=7).map(|y| y * 20 + 7))
            .collect();
        assert!(travel_time(&straight, 1, 20) > travel_time(&straight, 6, 20));
        assert!(travel_time(&straight, 12, 20) > travel_time(&straight, 6, 20));
        assert!(travel_time(&corner, 6, 20) > 2. * travel_time(&straight, 6, 20));
    }
    #[test]
    fn handwriting_sequence_review() {
        let Some(dir) = std::env::var_os("SUVIY_PEN_RHYTHM_REVIEW") else {
            return;
        };
        use crate::appearance::VectorFontFamily as Family;
        let chars = ['ї', 'й', 'а', 'Є', 'Ґ', 'щ', 'Ж'];
        let (width, height) = (chars.len() * 100, 11 * 100);
        let mut pixels = vec![24u8; width * height * 3];
        for (col, ch) in chars.into_iter().enumerate() {
            let g = glyph(ch, Family::Caveat, 100.);
            let p = Plan::for_letter(&[(0, g.clone())], 3, Some(ch));
            for row in 0..11 {
                let t = row as f32 / 10.;
                let cover = p.coverage(&g, t);
                let x0 = col * 100 + (100 - g.width as usize) / 2;
                let y0 = row * 100 + (100 - g.height as usize) / 2;
                for (i, &a) in cover.iter().enumerate() {
                    let x = x0 + i % g.width as usize;
                    let y = y0 + i / g.width as usize;
                    let pixel = &mut pixels[(y * width + x) * 3..][..3];
                    pixel.copy_from_slice(&[24 + (a as f32 * 0.85) as u8; 3]);
                }
                if let Some((at, _)) = p.tip(t) {
                    let x = x0 + (at[0] * g.width as f32) as usize;
                    let y = y0 + (at[1] * g.height as f32) as usize;
                    for dy in -1..=1 {
                        for dx in -1..=1 {
                            let i = ((y as isize + dy) as usize * width
                                + (x as isize + dx) as usize)
                                * 3;
                            pixels[i..i + 3].copy_from_slice(&[255, 192, 64]);
                        }
                    }
                }
            }
        }
        std::fs::create_dir_all(&dir).unwrap();
        let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
        ppm.extend(pixels);
        std::fs::write(
            std::path::PathBuf::from(dir).join("handwriting-sequence.ppm"),
            ppm,
        )
        .unwrap();
    }
}
