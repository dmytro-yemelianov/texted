//! Deterministic illuminated initials for publication pages. Legacy families
//! stay clipped to the font mask; Manuscript rasterizes the original glyph and
//! a vector vine inside one reserved tile. Neither path creates a second font.

use crate::publication::{InitialArt, InitialPattern};
use crate::{graphics::CachedGlyph, lace::sprite::Sprite};
use std::sync::Arc;

/// Manuscript decoration stays within the region actually reserved by flow.
/// The ordinary glyph cell includes bearings which may extend into adjacent rows.
pub(crate) fn placement(
    glyph: &texted_layout::page::Glyph,
    art: InitialArt,
) -> texted_layout::page::Rect {
    if glyph.initial
        && matches!(
            art.pattern,
            InitialPattern::Manuscript | InitialPattern::Interlaced | InitialPattern::Flourished
        )
    {
        glyph.hit
    } else {
        glyph.rect
    }
}
const UPSCALE: u32 = 8;
/// Generate disjoint, separately tinted layers for the document pixel grid.
pub(crate) fn generate(glyph: &CachedGlyph, ch: char, art: InitialArt) -> Vec<(u32, Arc<Sprite>)> {
    generate_at(glyph, ch, art, None)
}
pub(crate) fn generate_at(
    glyph: &CachedGlyph,
    ch: char,
    art: InitialArt,
    screen_height: Option<u32>,
) -> Vec<(u32, Arc<Sprite>)> {
    if matches!(
        art.pattern,
        InitialPattern::Interlaced | InitialPattern::Flourished
    ) {
        let grid = art.pixels.grid.scale();
        let height = (glyph.height * grid)
            .clamp(32, 256)
            .min(screen_height.unwrap_or(256).max(16));
        let width = (height as f32 * 0.85).ceil() as u32;
        let mut scene = crate::publication_vector::initial(ch, art);
        if art.pattern == InitialPattern::Flourished {
            scene = crate::flourish::scene(
                ch,
                art,
                1.1 / height as f32,
                crate::publication_vector::initial_outline(ch),
            );
        }
        return crate::publication_vector::raster(&scene, width, height, art.colors())
            .into_iter()
            .map(|(color, sprite)| {
                let mut sprite = (*sprite).clone();
                for alpha in &mut sprite.coverage {
                    *alpha = if *alpha >= 128 { 255 } else { 0 };
                }
                (color, Arc::new(sprite))
            })
            .collect();
    }
    if art.pattern == InitialPattern::Manuscript {
        let Ok(tile) = crate::manuscript::generate(
            crate::manuscript::GlyphMask {
                width: glyph.width,
                height: glyph.height,
                coverage: &glyph.coverage,
            },
            ch,
            art,
            screen_height,
        ) else {
            return Vec::new();
        };
        return (0..4)
            .filter_map(|ink| {
                let coverage: Vec<u8> = tile
                    .pixels
                    .iter()
                    .map(|p| if *p == ink { 255 } else { 0 })
                    .collect();
                coverage.iter().any(|p| *p != 0).then(|| {
                    (
                        tile.palette[ink as usize],
                        Arc::new(Sprite {
                            origin: [0, 0],
                            width: tile.width,
                            height: tile.height,
                            coverage,
                        }),
                    )
                })
            })
            .collect();
    }
    if glyph.width == 0 || glyph.height == 0 || glyph.coverage.is_empty() {
        return Vec::new();
    }
    let scale = if u64::from(glyph.width) * u64::from(glyph.height) * 64 <= 256 * 256 {
        UPSCALE
    } else {
        4
    };
    let (width, height) = (glyph.width * scale, glyph.height * scale);
    let (width_usize, height_usize) = (width as usize, height as usize);
    let len = width_usize.saturating_mul(height_usize);
    if len == 0 || len > 256 * 256 {
        return Vec::new();
    }
    let mut mask = vec![false; len];
    for y in 0..height {
        for x in 0..width {
            let source_x = (x / scale) as usize;
            let source_y = (y / scale) as usize;
            let source_at = source_y * glyph.width as usize + source_x;
            mask[y as usize * width_usize + x as usize] = glyph.coverage[source_at] >= 128;
        }
    }
    if !mask.iter().any(|pixel| *pixel) {
        return Vec::new();
    }

    let mut seed = u64::from(art.seed) ^ (ch as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    seed = (seed ^ (seed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    seed = (seed ^ (seed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    seed ^= seed >> 31;
    // Explicit palettes stay fixed across letters and variants; Automatic follows the seed.
    let palette = art.colors();
    let mut layer = vec![u8::MAX; len];
    for y in 0..height_usize {
        for x in 0..width_usize {
            let at = y * width_usize + x;
            if !mask[at] {
                continue;
            }
            // A restrained diagonal thread glints through the solid letter fill.
            let period = 13 + (seed as usize % 13);
            let diagonal = if seed & 1 == 0 { x + 2 * y } else { 2 * x + y };
            if (diagonal + (seed >> 12) as usize % period) % period < 2 {
                layer[at] = 1;
            } else {
                layer[at] = 0;
            }
        }
    }

    let pattern = match art.pattern {
        InitialPattern::Mixed => seed % 3,
        InitialPattern::Botanical
        | InitialPattern::Manuscript
        | InitialPattern::Interlaced
        | InitialPattern::Flourished => 0,
        InitialPattern::Geometric => 1,
        InitialPattern::Embroidered => 2,
    };
    match pattern {
        0 => paint_vine(&mut layer, &mask, width_usize, height_usize, seed),
        1 => paint_geometric(&mut layer, &mask, width_usize, height_usize, seed),
        _ => paint_stitches(&mut layer, &mask, width_usize, height_usize, seed),
    }
    paint_outline(&mut layer, &mask, width_usize, height_usize);

    (0..palette.len())
        .filter_map(|ink| {
            let coverage: Vec<u8> = layer
                .iter()
                .map(|value| if usize::from(*value) == ink { 255 } else { 0 })
                .collect();
            coverage.iter().any(|value| *value != 0).then(|| {
                (
                    palette[ink],
                    Arc::new(Sprite {
                        origin: [0, 0],
                        width,
                        height,
                        coverage,
                    }),
                )
            })
        })
        .collect()
}

/// Independent streams keep plant structure, fill rhythm and accents reproducible.
fn sample(seed: u64, stream: u64) -> f32 {
    let mut z = seed.wrapping_add(stream.wrapping_mul(0x9e3779b97f4a7c15));
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
}
fn paint_vine(layer: &mut [u8], mask: &[bool], width: usize, height: usize, seed: u64) {
    if width < 12 || height < 20 {
        return;
    }
    let stems = 2 + (sample(seed, 1) * 3.0) as usize;
    let phase = sample(seed, 2) * std::f32::consts::TAU;
    let cycles = 0.6 + sample(seed, 3) * 1.7;
    for stem in 0..stems {
        let center = width as f32 * (0.2 + (stem as f32 + 0.5) * 0.6 / stems as f32);
        let amplitude = width as f32 * (0.06 + sample(seed, 4 + stem as u64) * 0.13);
        let lean = (sample(seed, 8 + stem as u64) - 0.5) * width as f32 * 0.3;
        let point = |t: f32| {
            let p = [
                center
                    + (t * std::f32::consts::TAU * cycles + phase + stem as f32).sin() * amplitude
                    + (t - 0.5) * lean,
                height as f32 * (0.06 + t * 0.88),
            ];
            // Follow the nearest ink lane so narrow or diagonal strokes carry
            // a plant too, rather than clipping an entire stem into a counter.
            let y = (p[1] as usize).min(height - 1);
            let mut best = None;
            let mut x = 0;
            while x < width {
                if !mask[y * width + x] {
                    x += 1;
                    continue;
                }
                let start = x;
                while x < width && mask[y * width + x] {
                    x += 1;
                }
                let center = (start + x - 1) as f32 * 0.5;
                let distance = (center - p[0]).abs();
                if best.is_none_or(|(_, d)| distance < d) {
                    best = Some((center, distance));
                }
            }
            [
                best.map_or(p[0], |(x, _)| x + (p[0] - x).clamp(-1.0, 1.0)),
                p[1],
            ]
        };
        let mut prev = point(0.0);
        for i in 1..=128 {
            let p = point(i as f32 / 128.0);
            draw_line(layer, mask, width, height, prev, p, 1, 2);
            prev = p;
        }
        let count = 4 + (sample(seed, 12 + stem as u64) * 7.0) as usize;
        for i in 0..count {
            let t = (i as f32 + 0.6) / (count as f32 + 0.2);
            let base = point(t);
            let side = if (i + stem) % 2 == 0 { -1.0 } else { 1.0 };
            let length = width as f32 * (0.1 + sample(seed, 24 + i as u64) * 0.12);
            let tip = [
                base[0] + side * length,
                base[1] - length * (0.4 + sample(seed, 48 + i as u64) * 0.6),
            ];
            draw_leaf(
                layer,
                mask,
                width,
                height,
                base,
                tip,
                length * (0.18 + sample(seed, 64) * 0.2),
            );
            if sample(seed, 70 + i as u64) > 0.6 {
                let p = point((t + 0.08).min(1.0));
                draw_line(
                    layer,
                    mask,
                    width,
                    height,
                    base,
                    [p[0] - side * length * 0.45, p[1]],
                    1,
                    3,
                );
            }
        }
        if sample(seed, 80 + stem as u64) > 0.35 {
            let c = point(0.25 + sample(seed, 84 + stem as u64) * 0.5);
            let petals = 4 + (sample(seed, 90) * 3.0) as usize;
            for i in 0..petals {
                let a = i as f32 * std::f32::consts::TAU / petals as f32;
                draw_line(
                    layer,
                    mask,
                    width,
                    height,
                    c,
                    [c[0] + a.cos() * 3.0, c[1] + a.sin() * 3.0],
                    1,
                    3,
                );
            }
        }
    }
}
fn paint_geometric(layer: &mut [u8], mask: &[bool], width: usize, height: usize, seed: u64) {
    if width < 12 || height < 20 {
        return;
    }
    let tile = 10.0 + sample(seed, 1) * 15.0;
    let offset = [sample(seed, 2) * tile, sample(seed, 3) * tile];
    let composition = (sample(seed, 4) * 5.0) as usize;
    if composition == 0 || composition == 1 {
        let rows = (height as f32 / tile).ceil() as usize + 1;
        let cols = (width as f32 / tile).ceil() as usize + 1;
        for row in 0..rows {
            for col in 0..cols {
                let c = [
                    col as f32 * tile + offset[0] - tile * 0.5 + (row % 2) as f32 * tile * 0.5,
                    row as f32 * tile + offset[1] - tile * 0.5,
                ];
                let radius = tile * (0.3 + sample(seed, 5) * 0.13);
                let p = [
                    [c[0] - radius, c[1]],
                    [c[0], c[1] - radius],
                    [c[0] + radius, c[1]],
                    [c[0], c[1] + radius],
                    [c[0] - radius, c[1]],
                ];
                for edge in p.windows(2) {
                    draw_line(layer, mask, width, height, edge[0], edge[1], 1, 2);
                }
                if composition == 1 {
                    draw_line(
                        layer,
                        mask,
                        width,
                        height,
                        [c[0] - radius, c[1]],
                        [c[0] + radius, c[1]],
                        1,
                        3,
                    );
                }
                stamp(layer, mask, width, height, c, 1, 3);
            }
        }
    } else if composition == 2 {
        for i in -16..=32 {
            let x = i as f32 * tile + offset[0];
            draw_line(
                layer,
                mask,
                width,
                height,
                [x, 0.0],
                [x - height as f32, height as f32],
                1,
                2,
            );
            draw_line(
                layer,
                mask,
                width,
                height,
                [x, 0.0],
                [x + height as f32, height as f32],
                1,
                3,
            );
        }
    } else if composition == 3 {
        for row in 0..=(height as f32 / tile) as usize {
            let y = row as f32 * tile + offset[1];
            for col in 0..=(width as f32 / tile) as usize {
                let x = col as f32 * tile + offset[0] - tile;
                let p = [
                    [x, y],
                    [x + tile * 0.75, y],
                    [x + tile * 0.75, y + tile * 0.5],
                    [x + tile * 0.25, y + tile * 0.5],
                    [x + tile * 0.25, y + tile * 0.25],
                ];
                for e in p.windows(2) {
                    draw_line(
                        layer,
                        mask,
                        width,
                        height,
                        e[0],
                        e[1],
                        1,
                        if row % 2 == 0 { 2 } else { 3 },
                    );
                }
            }
        }
    } else {
        let c = [
            width as f32 * sample(seed, 6),
            height as f32 * sample(seed, 7),
        ];
        for ring in 1..=8 {
            let radius = ring as f32 * tile * 0.5;
            let mut prev = [c[0] + radius, c[1]];
            for i in 1..=48 {
                let a = i as f32 * std::f32::consts::TAU / 48.0;
                let p = [c[0] + radius * a.cos(), c[1] + radius * a.sin()];
                draw_line(
                    layer,
                    mask,
                    width,
                    height,
                    prev,
                    p,
                    1,
                    if ring % 3 == 0 { 3 } else { 2 },
                );
                prev = p;
            }
        }
    }
}
fn paint_stitches(layer: &mut [u8], mask: &[bool], width: usize, height: usize, seed: u64) {
    if width < 12 || height < 20 {
        return;
    }
    let tile = 7.0 + sample(seed, 1) * 8.0;
    let offset = [sample(seed, 2) * tile, sample(seed, 3) * tile];
    let rhythm = (sample(seed, 4) * 4.0) as usize;
    for row in 0..=(height as f32 / tile) as usize {
        for col in 0..=(width as f32 / tile) as usize {
            if rhythm == 0 && (row + col) % 3 == 0 {
                continue;
            }
            if rhythm == 1 && (col + row * 2) % 4 == 0 {
                continue;
            }
            let x = col as f32 * tile + offset[0];
            let y = row as f32 * tile + offset[1];
            let r = tile * (0.22 + sample(seed, 5) * 0.12);
            draw_line(
                layer,
                mask,
                width,
                height,
                [x - r, y - r],
                [x + r, y + r],
                1,
                2,
            );
            draw_line(
                layer,
                mask,
                width,
                height,
                [x - r, y + r],
                [x + r, y - r],
                1,
                if (row + col) % 3 == 0 { 3 } else { 2 },
            );
            if rhythm >= 2 {
                draw_line(
                    layer,
                    mask,
                    width,
                    height,
                    [x + r, y],
                    [x + tile - r, y],
                    0,
                    3,
                );
            }
        }
    }
}

fn draw_leaf(
    layer: &mut [u8],
    mask: &[bool],
    width: usize,
    height: usize,
    base: [f32; 2],
    tip: [f32; 2],
    half_width: f32,
) {
    let dx = tip[0] - base[0];
    let dy = tip[1] - base[1];
    let length = (dx * dx + dy * dy).sqrt().max(1.0);
    let normal = [-dy / length * half_width, dx / length * half_width];
    let mid = [(base[0] + tip[0]) * 0.5, (base[1] + tip[1]) * 0.5];
    let polygon = [
        base,
        [mid[0] + normal[0], mid[1] + normal[1]],
        tip,
        [mid[0] - normal[0], mid[1] - normal[1]],
    ];
    fill_polygon(layer, mask, width, height, &polygon, 2);
    draw_line(layer, mask, width, height, base, tip, 1, 3);
}

fn paint_outline(layer: &mut [u8], mask: &[bool], width: usize, height: usize) {
    for y in 0..height {
        for x in 0..width {
            let at = y * width + x;
            if !mask[at] {
                continue;
            }
            let edge = [(-1, 0), (1, 0), (0, -1), (0, 1)]
                .into_iter()
                .any(|(dx, dy)| {
                    let nx = x as isize + dx;
                    let ny = y as isize + dy;
                    nx < 0
                        || ny < 0
                        || nx >= width as isize
                        || ny >= height as isize
                        || !mask[ny as usize * width + nx as usize]
                });
            if edge {
                layer[at] = 3;
            }
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "A pixel stroke needs its mask, bounds, endpoints, width and ink"
)]
fn draw_line(
    layer: &mut [u8],
    mask: &[bool],
    width: usize,
    height: usize,
    from: [f32; 2],
    to: [f32; 2],
    thickness: isize,
    ink: u8,
) {
    let x0 = from[0].round() as isize;
    let y0 = from[1].round() as isize;
    let x1 = to[0].round() as isize;
    let y1 = to[1].round() as isize;
    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut error = dx + dy;
    let (mut x, mut y) = (x0, y0);
    loop {
        stamp(
            layer,
            mask,
            width,
            height,
            [x as f32, y as f32],
            thickness,
            ink,
        );
        if x == x1 && y == y1 {
            break;
        }
        let doubled = 2 * error;
        if doubled >= dy {
            error += dy;
            x += sx;
        }
        if doubled <= dx {
            error += dx;
            y += sy;
        }
    }
}

fn stamp(
    layer: &mut [u8],
    mask: &[bool],
    width: usize,
    height: usize,
    point: [f32; 2],
    radius: isize,
    ink: u8,
) {
    let (cx, cy) = (point[0].round() as isize, point[1].round() as isize);
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            if dx * dx + dy * dy > radius * radius + 1 {
                continue;
            }
            let (x, y) = (cx + dx, cy + dy);
            if x >= 0 && y >= 0 && (x as usize) < width && (y as usize) < height {
                let at = y as usize * width + x as usize;
                if mask[at] {
                    layer[at] = ink;
                }
            }
        }
    }
}

fn fill_polygon(
    layer: &mut [u8],
    mask: &[bool],
    width: usize,
    height: usize,
    polygon: &[[f32; 2]],
    ink: u8,
) {
    let x0 = polygon
        .iter()
        .map(|p| p[0])
        .fold(f32::MAX, f32::min)
        .floor() as isize;
    let x1 = polygon.iter().map(|p| p[0]).fold(f32::MIN, f32::max).ceil() as isize;
    let y0 = polygon
        .iter()
        .map(|p| p[1])
        .fold(f32::MAX, f32::min)
        .floor() as isize;
    let y1 = polygon.iter().map(|p| p[1]).fold(f32::MIN, f32::max).ceil() as isize;
    for y in y0.max(0)..=y1.min(height as isize - 1) {
        for x in x0.max(0)..=x1.min(width as isize - 1) {
            let mut inside = false;
            for i in 0..polygon.len() {
                let a = polygon[i];
                let b = polygon[(i + 1) % polygon.len()];
                if (a[1] > y as f32 + 0.5) != (b[1] > y as f32 + 0.5)
                    && x as f32 + 0.5
                        < a[0] + (y as f32 + 0.5 - a[1]) * (b[0] - a[0]) / (b[1] - a[1])
                {
                    inside = !inside;
                }
            }
            let at = y as usize * width + x as usize;
            if inside && mask[at] {
                layer[at] = ink;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graphics::FontEngine;
    use crate::publication::InitialPalette;

    #[test]
    fn each_family_has_many_structures_with_the_same_letter_and_palette() {
        let mut font = FontEngine::new(16.0);
        let glyph = font.glyph('Ж');
        let colors = InitialArt {
            palette: InitialPalette::Wine,
            ..Default::default()
        }
        .colors();
        for pattern in InitialPattern::ALL {
            let mut structures = std::collections::BTreeSet::new();
            for seed in 1..=32 {
                let layers = generate(
                    &glyph,
                    'Ж',
                    InitialArt {
                        pattern,
                        palette: InitialPalette::Wine,
                        seed,
                        ..Default::default()
                    },
                );
                structures.insert(
                    layers
                        .iter()
                        // Ignore the seeded background thread: the motifs
                        // themselves must vary with a fixed palette.
                        .filter(|(color, _)| colors[2..].contains(color))
                        .flat_map(|(_, sprite)| sprite.coverage.iter().copied())
                        .collect::<Vec<_>>(),
                );
            }
            assert_eq!(structures.len(), 32, "{pattern:?}");
        }
    }

    #[test]
    #[ignore = "Exports initial structures for visual review"]
    fn export_initial_review_sheet() {
        use crate::{framebuffer::ScreenMapping, graphics::DrawList, raster::Rasterizer};
        use std::io::Write;
        let (w, h) = (1040, 660);
        let mut font = FontEngine::new(16.0);
        let mut draws = DrawList::default();
        draws.reset(0xfaf8f0);
        font.draw_string(
            &mut draws,
            w,
            h,
            16,
            12,
            "Same letter and Wine palette. Seeds 1-6; botanical / geometric / embroidered",
            0x39342d,
        );
        let glyph = font.glyph('Ж');
        for (row, pattern) in [
            InitialPattern::Botanical,
            InitialPattern::Geometric,
            InitialPattern::Embroidered,
        ]
        .into_iter()
        .enumerate()
        {
            for seed in 1..=6 {
                let x = 24 + (seed as usize - 1) * 170;
                let y = 50 + row * 200;
                font.draw_string(
                    &mut draws,
                    w,
                    h,
                    x,
                    y,
                    &format!("{pattern:?} {seed}"),
                    0x8b7860,
                );
                for (color, sprite) in generate(
                    &glyph,
                    'Ж',
                    InitialArt {
                        pattern,
                        palette: InitialPalette::Wine,
                        seed,
                        ..Default::default()
                    },
                ) {
                    let glyph = font.sprite_glyph(&sprite);
                    draws.push(
                        [
                            x as f32 + 28.0,
                            y as f32 + 28.0,
                            sprite.width as f32,
                            sprite.height as f32,
                        ],
                        [w as f32, h as f32],
                        color,
                        Some(glyph),
                    );
                }
            }
        }
        let mut raster = Rasterizer::default();
        let bytes = raster
            .render(
                &draws,
                w as u32,
                h as u32,
                ScreenMapping::new((w as u32, h as u32), None),
            )
            .unwrap();
        let path = std::env::var_os("TEXTED_INITIAL_SHEET")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join("suviy-initials.ppm"));
        let mut file = std::fs::File::create(path).unwrap();
        write!(file, "P6\n{w} {h}\n255\n").unwrap();
        file.write_all(bytes).unwrap();
    }

    #[test]
    fn recipes_are_repeatable_and_every_layer_stays_inside_the_letter_mask() {
        let mut font = FontEngine::new(16.0);
        for ch in ['Ї', 'Є', 'Ґ', 'О', 'А'] {
            let glyph = font.glyph(ch);
            for pattern in InitialPattern::ALL.into_iter().filter(|p| {
                !matches!(
                    p,
                    InitialPattern::Manuscript
                        | InitialPattern::Interlaced
                        | InitialPattern::Flourished
                )
            }) {
                let art = InitialArt {
                    pattern,
                    palette: InitialPalette::Wine,
                    seed: 42,
                    ..Default::default()
                };
                let layers = generate(&glyph, ch, art);
                assert!(!layers.is_empty());
                assert_eq!(layers, generate(&glyph, ch, art));
                let width = glyph.width * UPSCALE;
                for y in 0..glyph.height * UPSCALE {
                    for x in 0..width {
                        let at = (y * width + x) as usize;
                        let count = layers.iter().filter(|(_, s)| s.coverage[at] != 0).count();
                        let ink = glyph.coverage
                            [((y / UPSCALE) * glyph.width + x / UPSCALE) as usize]
                            >= 128;
                        assert_eq!(count, usize::from(ink), "{ch}: overlap or counter filled");
                    }
                }
                assert_ne!(layers, generate(&glyph, ch, InitialArt { seed: 43, ..art }));
                let recolored = generate(
                    &glyph,
                    ch,
                    InitialArt {
                        palette: InitialPalette::Indigo,
                        ..art
                    },
                );
                assert_eq!(
                    layers.iter().map(|(_, s)| s).collect::<Vec<_>>(),
                    recolored.iter().map(|(_, s)| s).collect::<Vec<_>>()
                );
                assert_ne!(layers, recolored);
            }
        }
    }
}
