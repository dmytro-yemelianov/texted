//! Stroke sprites: a ligature path rasterised one font pixel wide.

use std::collections::BTreeSet;

use super::geom::V2;

/// A bitmap of a connecting stroke. `origin` is the top-left pixel in font
/// pixels relative to the left/upper cell's top-left; coverage is 0 or 255.
#[derive(Clone, Debug, PartialEq)]
pub struct Sprite {
    pub origin: [i32; 2],
    pub width: u32,
    pub height: u32,
    pub coverage: Vec<u8>,
}

impl Sprite {
    pub(crate) fn retained_bytes(&self) -> usize {
        std::mem::size_of::<Self>() + self.coverage.capacity() + 2 * std::mem::size_of::<usize>()
    }
    pub fn lit(&self, x: i32, y: i32) -> bool {
        let (dx, dy) = (x - self.origin[0], y - self.origin[1]);
        dx >= 0
            && dy >= 0
            && (dx as u32) < self.width
            && (dy as u32) < self.height
            && self.coverage[dy as usize * self.width as usize + dx as usize] != 0
    }
}

/// Rasterise a polyline given in model units, x right and y up from the cell's
/// top-left corner (so y is `<= 0` inside the cell), at `k` units per font pixel.
pub fn rasterize(path: &[V2], k: f32) -> Sprite {
    let px: Vec<[f32; 2]> = path.iter().map(|p| [p[0] / k, -p[1] / k]).collect();
    paint(&[px], &[])
}

/// Polylines one pixel wide and filled polygons, both in font pixels (x right, y
/// down); a pixel is filled when its centre lies inside a polygon.
pub fn paint(lines: &[Vec<[f32; 2]>], fills: &[Vec<[f32; 2]>]) -> Sprite {
    let mut lit: BTreeSet<(i32, i32)> = BTreeSet::new();
    for px in lines {
        if let [only] = px.as_slice() {
            lit.insert((only[1].floor() as i32, only[0].floor() as i32));
        }
        for w in px.windows(2) {
            let (p, q) = (w[0], w[1]);
            let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
            let steps = dx.abs().max(dy.abs()).ceil().max(1.0) as u32;
            for i in 0..=steps {
                let t = i as f32 / steps as f32;
                lit.insert((
                    (p[1] + dy * t).floor() as i32,
                    (p[0] + dx * t).floor() as i32,
                ));
            }
        }
    }
    for polygon in fills {
        let xs = polygon.iter().map(|p| p[0]);
        let ys = polygon.iter().map(|p| p[1]);
        let (x0, x1) = (
            xs.clone().fold(f32::MAX, f32::min),
            xs.fold(f32::MIN, f32::max),
        );
        let (y0, y1) = (
            ys.clone().fold(f32::MAX, f32::min),
            ys.fold(f32::MIN, f32::max),
        );
        for y in y0.floor() as i32..=y1.floor() as i32 {
            for x in x0.floor() as i32..=x1.floor() as i32 {
                if inside(polygon, [x as f32 + 0.5, y as f32 + 0.5]) {
                    lit.insert((y, x));
                }
            }
        }
    }
    let (Some(y0), Some(y1)) = (lit.iter().map(|p| p.0).min(), lit.iter().map(|p| p.0).max())
    else {
        return Sprite {
            origin: [0, 0],
            width: 0,
            height: 0,
            coverage: Vec::new(),
        };
    };
    let x0 = lit.iter().map(|p| p.1).min().unwrap_or(0);
    let x1 = lit.iter().map(|p| p.1).max().unwrap_or(0);
    let (width, height) = ((x1 - x0 + 1) as u32, (y1 - y0 + 1) as u32);
    let mut coverage = vec![0u8; width as usize * height as usize];
    for (y, x) in lit {
        coverage[(y - y0) as usize * width as usize + (x - x0) as usize] = 255;
    }
    Sprite {
        origin: [x0, y0],
        width,
        height,
        coverage,
    }
}

/// Even-odd point in polygon.
fn inside(polygon: &[[f32; 2]], p: [f32; 2]) -> bool {
    let mut odd = false;
    let n = polygon.len();
    for i in 0..n {
        let (a, b) = (polygon[i], polygon[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if p[0] < x {
                odd = !odd;
            }
        }
    }
    odd
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horizontal_line_is_one_pixel_thick() {
        let s = rasterize(&[[1.0, -3.5], [5.0, -3.5]], 1.0);
        assert_eq!(s.height, 1);
        assert_eq!(s.origin, [1, 3]);
        assert!((1..=5).all(|x| s.lit(x, 3)));
        assert!(s.coverage.iter().all(|&c| c == 255));
    }

    #[test]
    fn diagonal_is_connected_and_scaled_by_k() {
        let s = rasterize(&[[0.0, 0.0], [-0.0, 0.0], [20.0, -20.0]], 2.0);
        assert_eq!(s.origin, [0, 0]);
        assert!(s.lit(0, 0) && s.lit(10, 10));
        for i in 0..=10 {
            assert!(s.lit(i, i), "{i}");
        }
    }

    #[test]
    fn polygons_fill_the_pixels_whose_centres_they_cover() {
        let square = vec![[1.0, 1.0], [4.0, 1.0], [4.0, 3.0], [1.0, 3.0]];
        let s = paint(&[], &[square]);
        assert_eq!((s.origin, s.width, s.height), ([1, 1], 3, 2));
        assert!(s.coverage.iter().all(|&c| c == 255));
    }

    #[test]
    fn empty_path_gives_empty_sprite() {
        let s = rasterize(&[], 1.0);
        assert_eq!((s.width, s.height), (0, 0));
    }
}
