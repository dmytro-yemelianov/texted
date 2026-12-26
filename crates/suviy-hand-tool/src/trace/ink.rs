//! The ink of a scanned page.
use std::path::Path;
use tiny_skia::Pixmap;

/// Blocks the colour of the paper is taken from, in pixels.
const BLOCK: usize = 8;
/// Ink is darker than this share of the paper around it.
const DARK: f32 = 0.74;

pub struct Page {
    width: usize,
    height: usize,
    grey: Vec<f32>,
    /// The paper's brightness by blocks, so that stains and shadows are no ink.
    paper: Vec<f32>,
    across: usize,
}

impl Page {
    pub fn open(path: &Path) -> Result<Self, String> {
        let map = Pixmap::load_png(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Self::new(&map))
    }
    pub fn new(map: &Pixmap) -> Self {
        let (width, height) = (map.width() as usize, map.height() as usize);
        let grey = map.pixels().iter().map(|p| {
            // What is transparent is paper.
            let clear = 255. - f32::from(p.alpha());
            0.299 * f32::from(p.red())
                + 0.587 * f32::from(p.green())
                + 0.114 * f32::from(p.blue())
                + clear
        });
        let grey: Vec<_> = grey.collect();
        let (across, down) = (width.div_ceil(BLOCK), height.div_ceil(BLOCK));
        let mean = |at: usize| {
            let (x, y) = (at % across * BLOCK, at / across * BLOCK);
            let rows = y..(y + BLOCK).min(height);
            let cells = rows.flat_map(|y| (x..(x + BLOCK).min(width)).map(move |x| y * width + x));
            let (sum, n) = cells.fold((0., 0.), |(s, n), at| (s + grey[at], n + 1.));
            sum / n
        };
        let blocks: Vec<f32> = (0..across * down).map(mean).collect();
        let around = |at: usize| {
            let (x, y) = (at % across, at / across);
            let rows = y.saturating_sub(4)..(y + 5).min(down);
            let row =
                move |y| (x.saturating_sub(4)..(x + 5).min(across)).map(move |x| y * across + x);
            rows.flat_map(row)
        };
        let brightest = |at| around(at).map(|i| blocks[i]).fold(0., f32::max);
        let light: Vec<f32> = (0..blocks.len()).map(brightest).collect();
        let even = |at| {
            let sum: f32 = around(at).map(|i| light[i]).sum();
            sum / around(at).count() as f32
        };
        let paper = (0..light.len()).map(even).collect();
        Self {
            width,
            height,
            grey,
            paper,
            across,
        }
    }
    /// How dark a point is, where 1 and more is ink.
    fn dark(&self, x: f32, y: f32) -> f32 {
        let at = |x: f32, y: f32| {
            let x = (x.max(0.) as usize).min(self.width - 1);
            let y = (y.max(0.) as usize).min(self.height - 1);
            let paper = self.paper[y / BLOCK * self.across + x / BLOCK];
            (1. - self.grey[y * self.width + x] / paper.max(1.)) / (1. - DARK)
        };
        let (x, y) = (x - 0.5, y - 0.5);
        let (u, v) = (x - x.floor(), y - y.floor());
        let (x, y) = (x.floor(), y.floor());
        let top = at(x, y) * (1. - u) + at(x + 1., y) * u;
        let foot = at(x, y + 1.) * (1. - u) + at(x + 1., y + 1.) * u;
        top * (1. - v) + foot * v
    }
}

/// Ink of one part of a page, `scale` times enlarged, with an empty edge.
pub struct Patch {
    pub width: usize,
    pub height: usize,
    pub ink: Vec<bool>,
    corner: [f32; 2],
    pub scale: f32,
}
impl Patch {
    pub fn cut(page: &Page, [x0, y0, x1, y1]: [f32; 4], scale: f32) -> Self {
        let width = ((x1 - x0) * scale).ceil() as usize + 2;
        let height = ((y1 - y0) * scale).ceil() as usize + 2;
        let mut patch = Self {
            width,
            height,
            ink: Vec::new(),
            corner: [x0, y0],
            scale,
        };
        let dark = (0..width * height).map(|at| {
            let [x, y] = patch.on_page([(at % width) as f32, (at / width) as f32]);
            page.dark(x, y).clamp(0., 2.)
        });
        let mut dark: Vec<f32> = dark.collect();
        // Enlarged pixels have corners, and each would grow a spur.
        for _ in 0..scale as usize {
            for step in [1, width] {
                let old = dark.clone();
                for at in step..old.len() - step {
                    dark[at] = (old[at - step] + 2. * old[at] + old[at + step]) / 4.;
                }
            }
        }
        let edge = |at: usize| {
            let (x, y) = (at % width, at / width);
            x == 0 || y == 0 || x + 1 == width || y + 1 == height
        };
        let ink = dark.iter().enumerate();
        patch.ink = ink.map(|(at, d)| *d > 1. && !edge(at)).collect();
        patch
    }
    pub fn on_page(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        let back = |v: f32, corner| (v - 0.5) / self.scale + corner;
        [back(x, self.corner[0]), back(y, self.corner[1])]
    }
    pub fn here(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        let to = |v: f32, corner| (v - corner) * self.scale + 0.5;
        [to(x, self.corner[0]), to(y, self.corner[1])]
    }
    /// The width of the stroke around a point, in pixels of the page.
    pub fn thickness(&self, [x, y]: [f32; 2]) -> f32 {
        let far = (self.scale * 12.) as i32;
        let (cx, cy) = (x.round() as i32, y.round() as i32);
        let paper = |x: i32, y: i32| {
            let inside =
                (0..self.width as i32).contains(&x) && (0..self.height as i32).contains(&y);
            !inside || !self.ink[y as usize * self.width + x as usize]
        };
        let mut near = far as f32;
        for r in 0..=far {
            if r as f32 > near {
                break;
            }
            for i in -r..=r {
                for (dx, dy) in [(i, -r), (i, r), (-r, i), (r, i)] {
                    if paper(cx + dx, cy + dy) {
                        near = near.min((dx as f32).hypot(dy as f32));
                    }
                }
            }
        }
        // The edge of the ink lies half a pixel before the middle of the first blank one.
        2. * (near - 0.5).max(0.) / self.scale
    }
}
