//! Outline-derived attachment points and collision checks. Raster samples are
//! used only to inspect real glyph ink; connecting artwork stays continuous.
use crate::{
    lace::{
        style::{Drawing, P},
        table::Shape,
    },
    publication_vector,
};
use std::sync::Arc;
use texted_layout::page::{self, ShapedCluster};
pub(super) const EM: f32 = 16.0;
const RES: f32 = 4.0;
pub(super) struct Glyph {
    baseline: f32,
    pub bounds: [f32; 4],
    pub body: [f32; 4],
    pub shape: Shape,
    width: usize,
    height: usize,
    mask: Vec<u8>,
}
impl Glyph {
    pub fn new(
        family: crate::appearance::VectorFontFamily,
        cluster: &ShapedCluster,
    ) -> Option<Self> {
        let glyph = page::Glyph {
            shaped: Some(cluster.clone()),
            role: page::GlyphRole::Body,
            ch: '\0',
            source: 0..1,
            rect: page::Rect {
                x: 0.,
                y: 0.,
                w: 1.,
                h: 1.,
            },
            hit: page::Rect {
                x: 0.,
                y: 0.,
                w: 0.,
                h: 0.,
            },
            initial: false,
        };
        let (scene, b) = publication_vector::body_preview_with(family, &glyph);
        if scene.paths.iter().all(|p| p.commands.is_empty()) {
            return None;
        }
        let bounds = [
            b.x * cluster.advance * EM,
            b.y * EM,
            (b.x + b.w) * cluster.advance * EM,
            (b.y + b.h) * EM,
        ];
        let width = ((bounds[2] - bounds[0]) * RES).ceil().max(1.) as usize;
        let height = ((bounds[3] - bounds[1]) * RES).ceil().max(1.) as usize;
        if width > 256 || height > 256 {
            return None;
        }
        let (_, sprite) = publication_vector::raster(&scene, width as u32, height as u32, [0; 4])
            .into_iter()
            .next()?;
        let mask = sprite.coverage.clone();
        // Keep detached accents/dots protected, but never choose one as the
        // principal stem to which a decorative connection is attached.
        let mut visited = vec![false; mask.len()];
        let mut largest = Vec::new();
        for at in 0..mask.len() {
            if visited[at] || mask[at] < 80 {
                continue;
            }
            let mut component = vec![at];
            visited[at] = true;
            let mut i = 0;
            while i < component.len() {
                let p = component[i];
                i += 1;
                for q in [
                    p.checked_sub(width),
                    p.checked_add(width).filter(|&v| v < mask.len()),
                    (p % width > 0).then(|| p - 1),
                    (p % width + 1 < width).then_some(p + 1),
                ]
                .into_iter()
                .flatten()
                {
                    if !visited[q] && mask[q] >= 80 {
                        visited[q] = true;
                        component.push(q);
                    }
                }
            }
            if component.len() > largest.len() {
                largest = component;
            }
        }
        if largest.is_empty() {
            return None;
        }
        let lx = largest.iter().map(|p| p % width).min()? as f32;
        let rx = largest.iter().map(|p| p % width).max()? as f32 + 1.;
        let ty = largest.iter().map(|p| p / width).min()? as f32;
        let by = largest.iter().map(|p| p / width).max()? as f32 + 1.;
        let point = |x: f32, y: f32| {
            [
                bounds[0] + x / width as f32 * (bounds[2] - bounds[0]),
                bounds[1] + y / height as f32 * (bounds[3] - bounds[1]),
            ]
        };
        let lo = point(lx, ty);
        let hi = point(rx, by);
        let body = [lo[0], lo[1], hi[0], hi[1]];
        let mut curved = 0;
        let mut straight = 0;
        for c in scene.paths.iter().flat_map(|p| &p.commands) {
            match c {
                publication_vector::Command::Quad(..) | publication_vector::Command::Cubic(..) => {
                    curved += 1
                }
                publication_vector::Command::Line(..) => straight += 1,
                _ => {}
            }
        }
        let round = curved as f32 / (curved + straight).max(1) as f32;
        Some(Self {
            baseline: crate::outline_font::baseline(family) * EM,
            bounds,
            body,
            shape: Shape {
                round,
                straight: 1. - round,
                sharp: (1. - round) * 0.8,
                ascender: body[1] < EM * 0.29,
                descender: body[3] > crate::outline_font::baseline(family) * EM + 0.3,
            },
            width,
            height,
            mask,
        })
    }
    pub fn bytes(&self) -> usize {
        std::mem::size_of::<Self>() + self.mask.capacity()
    }
    pub fn hit(&self, p: P) -> bool {
        if p[0] < self.bounds[0]
            || p[1] < self.bounds[1]
            || p[0] >= self.bounds[2]
            || p[1] >= self.bounds[3]
        {
            return false;
        }
        let x = ((p[0] - self.bounds[0]) / (self.bounds[2] - self.bounds[0]) * self.width as f32)
            as usize;
        let y = ((p[1] - self.bounds[1]) / (self.bounds[3] - self.bounds[1]) * self.height as f32)
            as usize;
        self.mask[y.min(self.height - 1) * self.width + x.min(self.width - 1)] > 24
    }
    pub fn horizontal(&self, right: bool, serifs: bool) -> Vec<P> {
        let baseline = self.baseline;
        [if serifs { 0.15 } else { 0.9 }, 1.4, 2.1, 3.0, 4.0]
            .into_iter()
            .filter_map(|offset| {
                let y = baseline - offset;
                if y < self.body[1] || y > self.body[3] {
                    return None;
                }
                let py = ((y - self.bounds[1]) / (self.bounds[3] - self.bounds[1])
                    * self.height as f32) as usize;
                let range = 0..self.width;
                let x = if right {
                    range
                        .rev()
                        .find(|&x| self.mask[py.min(self.height - 1) * self.width + x] > 96)?
                        as f32
                        + 1.
                } else {
                    range
                        .into_iter()
                        .find(|&x| self.mask[py.min(self.height - 1) * self.width + x] > 96)?
                        as f32
                };
                Some([
                    self.bounds[0] + x / self.width as f32 * (self.bounds[2] - self.bounds[0]),
                    y,
                ])
            })
            .collect()
    }
    pub fn vertical(&self, bottom: bool) -> Vec<P> {
        [0.25, 0.5, 0.75]
            .into_iter()
            .filter_map(|t| {
                let x = self.body[0] + (self.body[2] - self.body[0]) * t;
                let px = ((x - self.bounds[0]) / (self.bounds[2] - self.bounds[0])
                    * self.width as f32) as usize;
                let rows: Vec<_> = (0..self.height)
                    .filter(|&y| {
                        let at = self.bounds[1]
                            + (y as f32 + 0.5) / self.height as f32
                                * (self.bounds[3] - self.bounds[1]);
                        at >= self.body[1]
                            && at <= self.body[3]
                            && self.mask[y * self.width + px.min(self.width - 1)] > 96
                    })
                    .collect();
                let y = if bottom {
                    *rows.last()? as f32 + 1.
                } else {
                    *rows.first()? as f32
                };
                Some([
                    x,
                    self.bounds[1] + y / self.height as f32 * (self.bounds[3] - self.bounds[1]),
                ])
            })
            .collect()
    }
}
pub(super) struct Cluster {
    pub origin: P,
    pub glyph: Arc<Glyph>,
    pub source: usize,
    pub ch: char,
}
pub(super) struct Row {
    pub line: usize,
    pub start: usize,
    pub clusters: Vec<Cluster>,
}
fn distance(a: P, b: P) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn inside(poly: &[P], p: P) -> bool {
    let mut yes = false;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            yes = !yes;
        }
    }
    yes
}
pub(super) fn safe(art: &Drawing, origin: P, ends: &[P], rows: &[Row]) -> bool {
    let exempt = |p: P| ends.iter().any(|&e| distance(p, e) < 0.7);
    let blocked = |p: P| {
        !exempt(p)
            && rows.iter().any(|r| {
                let start = r
                    .clusters
                    .partition_point(|g| g.origin[0] < p[0] - EM * 2.0);
                r.clusters
                    .iter()
                    .skip(start)
                    .take_while(|g| g.origin[0] <= p[0] + EM * 2.0)
                    .any(|g| g.glyph.hit([p[0] - g.origin[0], p[1] - g.origin[1]]))
            })
    };
    for line in &art.lines {
        if let [only] = line.as_slice() {
            if blocked(translated_point(*only, origin)) {
                return false;
            }
        }
        for segment in line.windows(2) {
            let [a, b] = [segment[0], segment[1]];
            let len = distance(a, b);
            let steps = (len / 0.22).ceil().max(1.) as usize;
            let normal = [
                -(b[1] - a[1]) / len.max(0.001) * 0.18,
                (b[0] - a[0]) / len.max(0.001) * 0.18,
            ];
            for i in 0..=steps {
                let t = i as f32 / steps as f32;
                let p = [
                    origin[0] + a[0] + (b[0] - a[0]) * t,
                    origin[1] + a[1] + (b[1] - a[1]) * t,
                ];
                if [
                    p,
                    [p[0] + normal[0], p[1] + normal[1]],
                    [p[0] - normal[0], p[1] - normal[1]],
                ]
                .into_iter()
                .any(blocked)
                {
                    return false;
                }
            }
        }
    }
    for poly in &art.fills {
        if poly.is_empty() {
            continue;
        }
        let lo = [
            poly.iter().map(|p| p[0]).fold(f32::INFINITY, f32::min) + origin[0],
            poly.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min) + origin[1],
        ];
        let hi = [
            poly.iter().map(|p| p[0]).fold(f32::NEG_INFINITY, f32::max) + origin[0],
            poly.iter().map(|p| p[1]).fold(f32::NEG_INFINITY, f32::max) + origin[1],
        ];
        for row in rows {
            let first = row
                .clusters
                .partition_point(|g| g.origin[0] < lo[0] - EM * 2.0);
            for g in row
                .clusters
                .iter()
                .skip(first)
                .take_while(|g| g.origin[0] <= hi[0] + EM * 2.0)
            {
                let bb = g.glyph.bounds;
                if g.origin[0] + bb[2] < lo[0]
                    || g.origin[0] + bb[0] > hi[0]
                    || g.origin[1] + bb[3] < lo[1]
                    || g.origin[1] + bb[1] > hi[1]
                {
                    continue;
                }
                let x0 = ((lo[0] - g.origin[0] - bb[0]) / (bb[2] - bb[0]) * g.glyph.width as f32)
                    .floor()
                    .max(0.) as usize;
                let x1 = ((hi[0] - g.origin[0] - bb[0]) / (bb[2] - bb[0]) * g.glyph.width as f32)
                    .ceil()
                    .max(0.) as usize;
                let y0 = ((lo[1] - g.origin[1] - bb[1]) / (bb[3] - bb[1]) * g.glyph.height as f32)
                    .floor()
                    .max(0.) as usize;
                let y1 = ((hi[1] - g.origin[1] - bb[1]) / (bb[3] - bb[1]) * g.glyph.height as f32)
                    .ceil()
                    .max(0.) as usize;
                for y in y0..y1.min(g.glyph.height) {
                    for x in x0..x1.min(g.glyph.width) {
                        if g.glyph.mask[y * g.glyph.width + x] <= 24 {
                            continue;
                        }
                        let p = [
                            g.origin[0]
                                + bb[0]
                                + (x as f32 + 0.5) / g.glyph.width as f32 * (bb[2] - bb[0]),
                            g.origin[1]
                                + bb[1]
                                + (y as f32 + 0.5) / g.glyph.height as f32 * (bb[3] - bb[1]),
                        ];
                        if !exempt(p) && inside(poly, [p[0] - origin[0], p[1] - origin[1]]) {
                            return false;
                        }
                    }
                }
            }
        }
    }
    true
}
fn translated_point(p: P, origin: P) -> P {
    [p[0] + origin[0], p[1] + origin[1]]
}
pub(super) fn bridge(a: P, b: P, vertical: bool, seed: u32) -> Vec<P> {
    // Canonical local geometry keeps cache keys and procedural RNG stable while
    // large viewport offsets change the rounding of absolute coordinates.
    let d = [b[0] - a[0], b[1] - a[1]].map(|v| (v * 1024.0).round() / 1024.0);
    let bend = ((seed >> 8) % 101) as f32 / 100.0;
    let (c1, c2) = if vertical {
        ([0., d[1] * 0.35], [d[0], d[1] * 0.65])
    } else {
        (
            [d[0] * 0.3, 0.],
            [d[0] * 0.7, d[1] + (bend - 0.4) * d[0].abs().min(4.) * 0.35],
        )
    };
    (0..=32)
        .map(|i| {
            let t = i as f32 / 32.;
            let u = 1. - t;
            [
                3. * u * u * t * c1[0] + 3. * u * t * t * c2[0] + t * t * t * d[0],
                3. * u * u * t * c1[1] + 3. * u * t * t * c2[1] + t * t * t * d[1],
            ]
        })
        .collect()
}
