//! Preview raster cache for physical page paths. Exporters consume the same
//! `texted_layout::page::decoration` geometry directly, without these sprites.
use crate::{
    graphics::{CachedGlyph, FontEngine},
    lace::sprite,
    publication::{FrameStyle, InitialArt},
};
use std::sync::Arc;
use texted_layout::page::{
    decoration::{self, Ink, Ring},
    Rect,
};

pub(crate) struct Cached {
    pub rings: Vec<(u32, Ring)>,
    pub paths: Vec<(u32, Rect, Arc<CachedGlyph>)>,
}
pub(crate) fn prepare(
    scene: &texted_layout::page::PageScene,
    border: bool,
    style: FrameStyle,
    art: InitialArt,
    font: &mut FontEngine,
    vector: bool,
) -> Cached {
    let scale = decoration::PATH_WEIGHT.recip();
    let geometry = decoration::compose_page(scene, border, style.kind(art), art.seed);
    let palette = art.colors();
    let color = |ink| match ink {
        Ink::Main => palette[0],
        Ink::Accent => palette[3],
    };
    let mut smooth_rings = Vec::new();
    let rings = geometry
        .rings
        .into_iter()
        .filter_map(|r| {
            if !vector {
                return Some((color(r.ink), r));
            }
            let Rect { x, y, w, h } = r.rect;
            // Narrow masks preserve antialiasing without allocating an entire
            // page-size transparent bitmap for each ring.
            for edge in [
                [[x, y], [x + w, y]],
                [[x + w, y], [x + w, y + h]],
                [[x + w, y + h], [x, y + h]],
                [[x, y + h], [x, y]],
            ] {
                let dx = edge[1][0] - edge[0][0];
                let dy = edge[1][1] - edge[0][1];
                let segments = (dx.abs().max(dy.abs()) / 400.0).ceil().max(1.0) as usize;
                for i in 0..segments {
                    let point = |n: usize| {
                        [
                            edge[0][0] + dx * n as f32 / segments as f32,
                            edge[0][1] + dy * n as f32 / segments as f32,
                        ]
                    };
                    if let Some((rect, sprite)) = crate::publication_vector::decoration(
                        &[point(i), point(i + 1)],
                        false,
                        r.weight,
                    ) {
                        smooth_rings.push((color(r.ink), rect, font.smooth_sprite_glyph(&sprite)));
                    }
                }
            }
            None
        })
        .collect();
    let paths = smooth_rings
        .into_iter()
        .chain(geometry.paths.into_iter().filter_map(|p| {
            if vector {
                return crate::publication_vector::decoration(
                    &p.points,
                    p.filled,
                    decoration::PATH_WEIGHT,
                )
                .map(|(rect, sprite)| (color(p.ink), rect, font.smooth_sprite_glyph(&sprite)));
            }
            let points = p
                .points
                .into_iter()
                .map(|[x, y]| [x * scale, y * scale])
                .collect::<Vec<_>>();
            let sprite = Arc::new(if p.filled {
                sprite::paint(&[], &[points])
            } else {
                sprite::paint(&[points], &[])
            });
            if sprite.width == 0 || sprite.height == 0 {
                return None;
            }
            let rect = Rect {
                x: sprite.origin[0] as f32 / scale,
                y: sprite.origin[1] as f32 / scale,
                w: sprite.width as f32 / scale,
                h: sprite.height as f32 / scale,
            };
            Some((color(p.ink), rect, font.sprite_glyph(&sprite)))
        }))
        .collect();
    Cached { rings, paths }
}
