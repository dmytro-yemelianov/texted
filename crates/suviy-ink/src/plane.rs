//! A number for every point of a sheet, and work on all of them at once.
use crate::random::Random;

#[derive(Clone, Debug)]
pub struct Plane {
    pub width: usize,
    pub height: usize,
    pub at: Vec<f32>,
}
/// Gives each row of `all`, `long` numbers, to `each` with its place. Rows are shared out among
/// the cores, so a row must not depend on another.
pub fn rows<T: Send>(all: &mut [T], long: usize, each: impl Fn(usize, &mut [T]) + Sync) {
    share(all, long, true, each);
}
fn share<T: Send>(
    all: &mut [T],
    long: usize,
    together: bool,
    each: impl Fn(usize, &mut [T]) + Sync,
) {
    let count = all.len() / long.max(1);
    // Small sheets are done before threads would start.
    let cores = match all.len() {
        0..=100_000 => 1,
        _ if !together => 1,
        _ => std::thread::available_parallelism().map_or(1, usize::from),
    };
    let part = count.div_ceil(cores).max(1);
    let work = |first: usize, part: &mut [T]| {
        for (i, row) in part.chunks_exact_mut(long).enumerate() {
            each(first + i, row);
        }
    };
    if cores == 1 {
        return work(0, all);
    }
    std::thread::scope(|scope| {
        for (i, part) in all.chunks_mut(part * long).enumerate() {
            let (work, first) = (&work, i * count.div_ceil(cores).max(1));
            scope.spawn(move || work(first, part));
        }
    });
}
impl Plane {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            at: vec![0.; width * height],
        }
    }
    /// Hills of chance about `sigma` points broad.
    pub fn noise(width: usize, height: usize, sigma: f32, seed: u64) -> Self {
        // Broad hills need few points: the rest lies on straight lines between them.
        let coarse = (sigma / 2.).floor().max(1.) as usize;
        let size = |long: usize| match coarse {
            1 => long,
            _ => long / coarse + 2,
        };
        let mut few = Self::new(size(width), size(height));
        let long = few.width;
        rows(&mut few.at, long, |y, row| {
            let mut chance = Random::of(seed, y as u64);
            row.iter_mut().for_each(|v| *v = chance.normal());
        });
        few.blur(sigma / coarse as f32);
        if coarse == 1 {
            return few;
        }
        let mut all = Self::new(width, height);
        rows(&mut all.at, width, |y, row| {
            let (j, v) = (y / coarse, (y % coarse) as f32 / coarse as f32);
            let (above, below) = (
                &few.at[j * long..][..long],
                &few.at[(j + 1) * long..][..long],
            );
            for (x, out) in row.iter_mut().enumerate() {
                let (i, u) = (x / coarse, (x % coarse) as f32 / coarse as f32);
                let along = |row: &[f32]| row[i] + (row[i + 1] - row[i]) * u;
                let top = along(above);
                *out = top + (along(below) - top) * v;
            }
        });
        all
    }
    /// Smooths over `sigma` points; beyond an edge the last point goes on.
    pub fn blur(&mut self, sigma: f32) {
        self.smooth(sigma, true);
    }
    /// The same, on the core that asks if not `together`.
    pub fn smooth(&mut self, sigma: f32, together: bool) {
        let reach = (3. * sigma).ceil() as usize;
        if reach == 0 || self.at.is_empty() {
            return;
        }
        let mut weights: Vec<f32> = (0..=2 * reach)
            .map(|i| (-0.5 * ((i as f32 - reach as f32) / sigma).powi(2)).exp())
            .collect();
        let sum: f32 = weights.iter().sum();
        weights.iter_mut().for_each(|w| *w /= sum);
        let (width, height) = (self.width, self.height);
        let add = |row: &mut [f32], from: &[f32], w: f32| {
            row.iter_mut().zip(from).for_each(|(r, v)| *r += w * v);
        };
        let old = std::mem::replace(&mut self.at, vec![0.; width * height]);
        share(&mut self.at, width, together, |y, row| {
            // Down first, then along, so that one row is all it takes to remember.
            let mut wide = vec![0.; width + 2 * reach];
            let middle = &mut wide[reach..reach + width];
            for (i, &w) in weights.iter().enumerate() {
                let from = (y + i).saturating_sub(reach).min(height - 1);
                add(middle, &old[from * width..][..width], w);
            }
            let (first, last) = (middle[0], middle[width - 1]);
            wide[..reach].fill(first);
            wide[reach + width..].fill(last);
            for (i, &w) in weights.iter().enumerate() {
                add(row, &wide[i..], w);
            }
        });
    }
    /// Moves and stretches all numbers so that they spread by `spread` around `mean`.
    pub fn level(&mut self, mean: f32, spread: f32) {
        let count = self.at.len().max(1) as f64;
        let (sum, squares) = self.at.iter().fold((0., 0.), |(sum, squares), &v| {
            let v = f64::from(v);
            (sum + v, squares + v * v)
        });
        let old = sum / count;
        let wide = (squares / count - old * old).max(0.).sqrt();
        let scale = spread / wide.max(1e-9) as f32;
        let old = old as f32;
        let width = self.width;
        rows(&mut self.at, width, |_, row| {
            row.iter_mut().for_each(|v| *v = (*v - old) * scale + mean);
        });
    }
    pub fn add(&mut self, other: &Self) {
        let width = self.width;
        rows(&mut self.at, width, |y, row| {
            let from = &other.at[y * width..][..width];
            row.iter_mut().zip(from).for_each(|(a, b)| *a += b);
        });
    }
    /// The number at a place between points, on straight lines from one to the next.
    pub fn between(&self, x: f32, y: f32) -> f32 {
        let last = [self.width - 1, self.height - 1];
        let [x, y] = [x.clamp(0., last[0] as f32), y.clamp(0., last[1] as f32)];
        let (i, j) = (x as usize, y as usize);
        let row = |j: usize| {
            let row = &self.at[j.min(last[1]) * self.width..];
            row[i] + (row[(i + 1).min(last[0])] - row[i]) * (x - i as f32)
        };
        let above = row(j);
        above + (row(j + 1) - above) * (y - j as f32)
    }
    /// The number at a point, or at the nearest one inside.
    pub fn near(&self, x: f32, y: f32) -> f32 {
        let x = (x.max(0.) as usize).min(self.width - 1);
        let y = (y.max(0.) as usize).min(self.height - 1);
        self.at[y * self.width + x]
    }
}
