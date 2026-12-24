//! A bounded vector-to-pixel initial tile. Geometry is independent of grid,
//! palette and viewing scale; detail is selected before rasterization.
use crate::publication::{InitialArt, PixelDetail};
use serde::Serialize;

const EMPTY: u8 = 255;
#[derive(Clone, Copy)]
pub struct GlyphMask<'a> {
    pub width: u32,
    pub height: u32,
    pub coverage: &'a [u8],
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Artwork {
    pub width: u32,
    pub height: u32,
    pub palette: [u32; 4],
    /// Row-major palette indices; 255 means transparent paper.
    pub pixels: Vec<u8>,
    pub leaf_count: usize,
    pub vein_count: usize,
}
#[derive(Clone, Copy)]
pub(crate) struct Cubic(pub(crate) [[f32; 2]; 4]);
impl Cubic {
    pub(crate) fn at(self, t: f32) -> [f32; 2] {
        let u = 1.0 - t;
        let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
        [0, 1].map(|axis| (0..4).map(|i| self.0[i][axis] * w[i]).sum())
    }
}
pub(crate) struct Leaf {
    pub(crate) base: [f32; 2],
    pub(crate) tip: [f32; 2],
    pub(crate) width: f32,
    pub(crate) secondary: bool,
}
pub(crate) struct Geometry {
    pub(crate) stem: Cubic,
    pub(crate) leaves: Vec<Leaf>,
    pub(crate) flower: [f32; 2],
    pub(crate) flower_radius: f32,
}
fn sample(seed: u64, key: u64) -> f32 {
    let mut n = seed.wrapping_add(key.wrapping_mul(0x9e3779b97f4a7c15));
    n = (n ^ (n >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    n = (n ^ (n >> 27)).wrapping_mul(0x94d049bb133111eb);
    ((n ^ (n >> 31)) >> 40) as f32 / (1u32 << 24) as f32
}
pub(crate) fn geometry(width: f32, height: f32, ch: char, seed: u32) -> Geometry {
    let seed = u64::from(seed) ^ (ch as u64).wrapping_mul(0x9e3779b97f4a7c15);
    let pad = (width * 0.55).max(3.0);
    let x = width + pad * 0.50;
    let lean = (sample(seed, 0) - 0.5) * pad * 0.35;
    let stem = Cubic([
        [x, height * 0.94],
        [x - pad * (0.35 + sample(seed, 1) * 0.35), height * 0.66],
        [x + pad * (0.25 + sample(seed, 2) * 0.5), height * 0.36],
        [x + lean, height * 0.13],
    ]);
    let mut leaves = vec![];
    for i in 0..10 {
        let t = 0.09 + i as f32 * 0.075;
        let base = stem.at(t);
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let length = pad * (0.26 + sample(seed, 10 + i) * 0.10);
        let tip = [
            (base[0] + side * length).clamp(width + 0.45, width + pad - 0.2),
            base[1] - length * (0.65 + sample(seed, 30 + i) * 0.6),
        ];
        leaves.push(Leaf {
            base,
            tip,
            width: length * (0.22 + sample(seed, 50 + i) * 0.13),
            secondary: i % 3 == 1,
        });
    }
    Geometry {
        stem,
        leaves,
        flower: stem.at(1.0),
        flower_radius: pad * (0.14 + sample(seed, 72) * 0.06),
    }
}
struct Raster {
    left: usize,
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}
impl Raster {
    fn set(&mut self, x: i32, y: i32, ink: u8) {
        if x >= 0
            && y >= 0
            && (x as usize) >= self.left
            && (x as usize) < self.width
            && (y as usize) < self.height
        {
            self.pixels[y as usize * self.width + x as usize] = ink;
        }
    }
    fn line(&mut self, a: [f32; 2], b: [f32; 2], ink: u8) {
        let [mut x, mut y] = a.map(|v| v.round() as i32);
        let [tx, ty] = b.map(|v| v.round() as i32);
        let dx = (tx - x).abs();
        let dy = -(ty - y).abs();
        let sx = if x < tx { 1 } else { -1 };
        let sy = if y < ty { 1 } else { -1 };
        let mut e = dx + dy;
        loop {
            self.set(x, y, ink);
            if x == tx && y == ty {
                break;
            }
            let d = e * 2;
            if d >= dy {
                e += dy;
                x += sx;
            }
            if d <= dx {
                e += dx;
                y += sy;
            }
        }
    }
    fn polygon(&mut self, p: &[[f32; 2]], ink: u8) {
        let lo = [0, 1].map(|a| {
            p.iter()
                .map(|p| p[a])
                .fold(f32::MAX, f32::min)
                .floor()
                .max(0.0) as usize
        });
        let hi = [0, 1].map(|a| {
            p.iter()
                .map(|p| p[a])
                .fold(f32::MIN, f32::max)
                .ceil()
                .max(0.0) as usize
        });
        for y in lo[1]..=hi[1].min(self.height - 1) {
            for x in lo[0]..=hi[0].min(self.width - 1) {
                let mut inside = false;
                for i in 0..p.len() {
                    let a = p[i];
                    let b = p[(i + 1) % p.len()];
                    let [cx, cy] = [x as f32 + 0.5, y as f32 + 0.5];
                    if (a[1] > cy) != (b[1] > cy)
                        && cx < a[0] + (cy - a[1]) * (b[0] - a[0]) / (b[1] - a[1])
                    {
                        inside = !inside;
                    }
                }
                if inside {
                    self.set(x as i32, y as i32, ink);
                }
            }
        }
    }
}
/// Generate from one source mask. `screen_height` can select a coarser raster for
/// preview; None keeps the document's chosen pixel grid for export. Pan/zoom do
/// not participate in geometry or seed. Source dimensions are limited to 64².
pub fn generate(
    glyph: GlyphMask<'_>,
    ch: char,
    art: InitialArt,
    screen_height: Option<u32>,
) -> Result<Artwork, String> {
    if art.pixels.version != 1 {
        return Err("Unsupported initial pixel renderer version".into());
    }
    if glyph.width == 0
        || glyph.height == 0
        || glyph.width > 64
        || glyph.height > 64
        || glyph.coverage.len() != (glyph.width * glyph.height) as usize
    {
        return Err("Initial mask must contain 1–64 by 1–64 pixels".into());
    }
    let requested = art.pixels.grid.scale();
    let scale = screen_height.map_or(requested, |h| {
        [1, 2, 4, 8]
            .into_iter()
            .filter(|s| *s <= requested && glyph.height * s <= h.max(glyph.height))
            .max()
            .unwrap_or(1)
    });
    let w = glyph.width as f32;
    let h = glyph.height as f32;
    let pad = (w * 0.55).max(3.0);
    let width = ((w + pad) * scale as f32).ceil() as usize;
    let height = (glyph.height * scale) as usize;
    if width * height > 256 * 256 {
        return Err("Initial raster exceeds 256² pixels".into());
    }
    let mut r = Raster {
        left: 0,
        width,
        height,
        pixels: vec![EMPTY; width * height],
    };
    // The bitmap's exact occupied cells form vector rectangles. Rasterize them
    // at integer scale so counters and separated diacritics cannot disappear.
    for y in 0..glyph.height as usize {
        for x in 0..glyph.width as usize {
            if glyph.coverage[y * glyph.width as usize + x] < 128 {
                continue;
            }
            for dy in 0..scale as usize {
                for dx in 0..scale as usize {
                    r.set(
                        (x * scale as usize + dx) as i32,
                        (y * scale as usize + dy) as i32,
                        0,
                    );
                }
            }
        }
    }
    // Selective ordered dithering only inside thick letter strokes. It changes
    // pigment, never coverage, and leaves the boundary and tiny strokes solid.
    const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    let amount = art.pixels.dither.min(100) as f32 / 100.0;
    for y in 1..height - 1 {
        for x in 1..(glyph.width * scale) as usize - 1 {
            let at = y * width + x;
            if [at, at - 1, at + 1, at - width, at + width]
                .into_iter()
                .all(|a| r.pixels[a] != EMPTY)
            {
                let coverage = amount * (0.25 + 0.50 * (1.0 - y as f32 / height as f32));
                if (BAYER[y % 4][x % 4] as f32 + 0.5) / 16.0 < coverage {
                    r.pixels[at] = 1;
                }
            }
        }
    }
    r.left = (glyph.width * scale + 1) as usize;
    let g = geometry(w, h, ch, art.seed);
    let s = scale as f32;
    let point = |p: [f32; 2]| p.map(|v| v * s);
    let steps = (height * 2).clamp(16, 512);
    let mut prev = point(g.stem.at(0.0));
    for i in 1..=steps {
        let p = point(g.stem.at(i as f32 / steps as f32));
        r.line(prev, p, 2);
        prev = p;
    }
    let rich = match art.pixels.detail {
        PixelDetail::Simple => false,
        PixelDetail::Automatic => height >= 64,
        PixelDetail::Rich => true,
    };
    let mut leaf_count = 0;
    let mut vein_count = 0;
    for leaf in &g.leaves {
        let base = point(leaf.base);
        let tip = point(leaf.tip);
        let delta = [tip[0] - base[0], tip[1] - base[1]];
        let length = delta[0].hypot(delta[1]);
        // Minor geometry is omitted before rasterization. Main leaves retain
        // a connected stem even when the blade becomes a three-pixel accent.
        if (leaf.secondary && (!rich || length < 4.0)) || length < 1.5 {
            continue;
        }
        let normal = [-delta[1] / length, delta[0] / length];
        let breadth = (leaf.width * s).max(0.75);
        let mid = [base[0] + delta[0] * 0.52, base[1] + delta[1] * 0.52];
        let polygon = [
            base,
            [mid[0] + normal[0] * breadth, mid[1] + normal[1] * breadth],
            tip,
            [mid[0] - normal[0] * breadth, mid[1] - normal[1] * breadth],
        ];
        r.polygon(&polygon, 2);
        r.line(base, tip, 2);
        leaf_count += 1;
        if rich && length >= 7.0 && breadth >= 2.0 {
            r.line(
                [base[0] + delta[0] * 0.2, base[1] + delta[1] * 0.2],
                [base[0] + delta[0] * 0.8, base[1] + delta[1] * 0.8],
                3,
            );
            vein_count += 1;
        }
    }
    let c = point(g.flower);
    let radius = (g.flower_radius * s).max(1.0);
    if rich && radius >= 2.0 {
        for i in 0..5 {
            let a = i as f32 * std::f32::consts::TAU / 5.0;
            let tip = [c[0] + a.cos() * radius, c[1] + a.sin() * radius];
            r.line(c, tip, 3);
        }
    } else {
        r.set(c[0].round() as i32, c[1].round() as i32, 3);
    }
    Ok(Artwork {
        width: width as u32,
        height: height as u32,
        palette: art.colors(),
        pixels: r.pixels,
        leaf_count,
        vein_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        graphics::{DrawList, FontEngine},
        publication::{InitialPalette, InitialPattern, PixelGrid, PixelSettings},
    };
    #[test]
    fn grids_preserve_source_counters_diacritics_and_are_reproducible() {
        let mut font = FontEngine::new(16.0);
        for ch in ['Ї', 'Є', 'Ґ', 'О', 'Ж'] {
            let source = font.glyph(ch);
            let glyph = GlyphMask {
                width: source.width,
                height: source.height,
                coverage: &source.coverage,
            };
            for grid in PixelGrid::ALL {
                let art = InitialArt {
                    pattern: InitialPattern::Manuscript,
                    pixels: PixelSettings {
                        grid,
                        ..Default::default()
                    },
                    seed: 42,
                    ..Default::default()
                };
                let tile = generate(glyph, ch, art, None).unwrap();
                assert_eq!(tile, generate(glyph, ch, art, None).unwrap());
                let scale = grid.scale() as usize;
                for y in 0..source.height as usize {
                    for x in 0..source.width as usize {
                        let at =
                            (y * scale + scale / 2) * tile.width as usize + x * scale + scale / 2;
                        assert_eq!(
                            tile.pixels[at] != EMPTY,
                            source.coverage[y * source.width as usize + x] >= 128,
                            "{ch} {grid:?} {x}/{y}"
                        );
                    }
                }
                let mono = generate(
                    glyph,
                    ch,
                    InitialArt {
                        palette: InitialPalette::Ink,
                        ..art
                    },
                    None,
                )
                .unwrap();
                assert_eq!(tile.pixels, mono.pixels);
                assert_ne!(
                    tile.pixels,
                    generate(glyph, ch, InitialArt { seed: 43, ..art }, None)
                        .unwrap()
                        .pixels
                );
                assert!(tile.pixels.iter().all(|p| *p < 4 || *p == EMPTY));
            }
        }
    }
    #[test]
    fn detail_and_dither_are_bounded_and_view_size_never_changes_geometry() {
        let mut font = FontEngine::new(16.0);
        let source = font.glyph('Ж');
        let glyph = GlyphMask {
            width: source.width,
            height: source.height,
            coverage: &source.coverage,
        };
        let art = InitialArt {
            pixels: PixelSettings {
                grid: PixelGrid::Fine,
                ..Default::default()
            },
            ..Default::default()
        };
        let full = generate(glyph, 'Ж', art, None).unwrap();
        let small = generate(glyph, 'Ж', art, Some(32)).unwrap();
        assert!(
            small.height < full.height
                && small.leaf_count <= full.leaf_count
                && small.vein_count < full.vein_count
        );
        assert_eq!(small, generate(glyph, 'Ж', art, Some(33)).unwrap());
        let plain = generate(
            glyph,
            'Ж',
            InitialArt {
                pixels: PixelSettings {
                    dither: 0,
                    ..art.pixels
                },
                ..art
            },
            None,
        )
        .unwrap();
        assert_ne!(plain.pixels, full.pixels);
        assert!(plain
            .pixels
            .iter()
            .zip(&full.pixels)
            .all(|(a, b)| (*a == EMPTY) == (*b == EMPTY)));
        let mut bad = glyph;
        bad.coverage = &[];
        assert!(generate(bad, 'Ж', art, None).is_err());
    }
    #[test]
    fn pixel_vines_remain_connected_across_seeds_and_grids() {
        let mut font = FontEngine::new(16.0);
        let source = font.glyph('Ї');
        let glyph = GlyphMask {
            width: source.width,
            height: source.height,
            coverage: &source.coverage,
        };
        for grid in PixelGrid::ALL {
            for seed in 0..64 {
                let art = InitialArt {
                    seed,
                    pixels: PixelSettings {
                        grid,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let tile = generate(glyph, 'Ї', art, None).unwrap();
                let plant: std::collections::BTreeSet<_> = tile
                    .pixels
                    .iter()
                    .enumerate()
                    .filter_map(|(at, p)| (*p == 2 || *p == 3).then_some(at))
                    .collect();
                let mut seen = std::collections::BTreeSet::new();
                let mut stack = vec![*plant.first().unwrap()];
                while let Some(at) = stack.pop() {
                    if !seen.insert(at) {
                        continue;
                    }
                    let x = at % tile.width as usize;
                    let y = at / tile.width as usize;
                    for dy in -1..=1 {
                        for dx in -1..=1 {
                            let nx = x as isize + dx;
                            let ny = y as isize + dy;
                            if nx < 0
                                || ny < 0
                                || nx >= tile.width as isize
                                || ny >= tile.height as isize
                            {
                                continue;
                            }
                            let next = ny as usize * tile.width as usize + nx as usize;
                            if plant.contains(&next) && !seen.contains(&next) {
                                stack.push(next);
                            }
                        }
                    }
                }
                assert_eq!(seen, plant, "{grid:?}, seed {seed}: disconnected vine");
            }
        }
    }
    #[test]
    fn comparison_sheet() {
        let Ok(dir) = std::env::var("TEXTED_MANUSCRIPT_EVIDENCE") else {
            return;
        };
        use std::io::Write;
        std::fs::create_dir_all(&dir).unwrap();
        let (w, h) = (1200, 900);
        let mut font = FontEngine::new(16.0);
        let mut draws = DrawList::default();
        draws.reset(0xfffdf6);
        for (col, grid) in PixelGrid::ALL.into_iter().enumerate() {
            for (row, ch) in ['Ї', 'Є', 'Ґ', 'Ж'].into_iter().enumerate() {
                let source = font.glyph(ch);
                let art = InitialArt {
                    pattern: InitialPattern::Manuscript,
                    palette: if row == 3 {
                        InitialPalette::Ink
                    } else {
                        InitialPalette::Wine
                    },
                    seed: 42,
                    pixels: PixelSettings {
                        grid,
                        ..Default::default()
                    },
                };
                let tile = generate(
                    GlyphMask {
                        width: source.width,
                        height: source.height,
                        coverage: &source.coverage,
                    },
                    ch,
                    art,
                    None,
                )
                .unwrap();
                let x = 32 + col * 396;
                let y = 24 + row * 220;
                font.draw_string(
                    &mut draws,
                    w,
                    h,
                    x,
                    y,
                    &format!("{ch} / {} / {}px", grid.name(), tile.height),
                    0x292821,
                );
                for ink in 0..4 {
                    let sprite = crate::lace::sprite::Sprite {
                        origin: [0, 0],
                        width: tile.width,
                        height: tile.height,
                        coverage: tile
                            .pixels
                            .iter()
                            .map(|p| if *p == ink { 255 } else { 0 })
                            .collect(),
                    };
                    let cached = font.sprite_glyph(&std::sync::Arc::new(sprite));
                    draws.push_within(
                        [x as f32 + 60.0, y as f32 + 24.0, 180.0, 176.0],
                        [0.0, 0.0, w as f32, h as f32],
                        tile.palette[ink as usize],
                        Some(cached),
                    );
                }
            }
        }
        let mut raster = crate::raster::Rasterizer::default();
        let pixels = raster
            .render(
                &draws,
                w as u32,
                h as u32,
                crate::framebuffer::ScreenMapping::new((w as u32, h as u32), None),
            )
            .unwrap();
        let mut file =
            std::fs::File::create(std::path::Path::new(&dir).join("grid-comparison.ppm")).unwrap();
        write!(file, "P6\n{w} {h}\n255\n").unwrap();
        file.write_all(pixels).unwrap();
    }
}
