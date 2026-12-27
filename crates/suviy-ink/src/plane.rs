//! A number for every point of a sheet.
#[derive(Clone, Debug)]
pub struct Plane {
    pub width: usize,
    pub height: usize,
    pub at: Vec<f32>,
}
impl Plane {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            at: vec![0.; width * height],
        }
    }
    /// Smooths over `sigma` points; beyond an edge the last point goes on.
    pub fn blur(&mut self, sigma: f32) {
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
        let mut wide = Vec::with_capacity(width + 2 * reach);
        for row in self.at.chunks_exact_mut(width) {
            wide.clear();
            wide.extend(std::iter::repeat_n(row[0], reach));
            wide.extend_from_slice(row);
            wide.extend(std::iter::repeat_n(row[width - 1], reach));
            row.fill(0.);
            for (i, w) in weights.iter().enumerate() {
                row.iter_mut()
                    .zip(&wide[i..])
                    .for_each(|(r, v)| *r += w * v);
            }
        }
        // Rows above the one in hand are overwritten, so they are kept aside.
        let mut kept: std::collections::VecDeque<Vec<f32>> =
            std::iter::repeat_n(self.at[..width].to_vec(), reach).collect();
        for y in 0..height {
            let own = self.at[y * width..][..width].to_vec();
            let (row, below) = self.at[y * width..].split_at_mut(width);
            row.fill(0.);
            let mut add = |w: f32, from: &[f32]| {
                row.iter_mut().zip(from).for_each(|(r, v)| *r += w * v);
            };
            for (i, w) in weights.iter().enumerate() {
                match i.cmp(&reach) {
                    std::cmp::Ordering::Less => add(*w, &kept[i]),
                    std::cmp::Ordering::Equal => add(*w, &own),
                    std::cmp::Ordering::Greater => {
                        let under = (i - reach).min(height - 1 - y);
                        match under {
                            0 => add(*w, &own),
                            _ => add(*w, &below[(under - 1) * width..][..width]),
                        }
                    }
                }
            }
            kept.pop_front();
            kept.push_back(own);
        }
    }
    /// Moves and stretches all numbers so that they spread by `spread` around `mean`.
    pub fn level(&mut self, mean: f32, spread: f32) {
        let count = self.at.len().max(1) as f64;
        let old = self.at.iter().map(|&v| f64::from(v)).sum::<f64>() / count;
        let square = |v: &f32| (f64::from(*v) - old).powi(2);
        let wide = (self.at.iter().map(square).sum::<f64>() / count).sqrt();
        let scale = spread / wide.max(1e-9) as f32;
        let old = old as f32;
        self.at
            .iter_mut()
            .for_each(|v| *v = (*v - old) * scale + mean);
    }
    /// The number at a point, or at the nearest one inside.
    pub fn near(&self, x: f32, y: f32) -> f32 {
        let x = (x.max(0.) as usize).min(self.width - 1);
        let y = (y.max(0.) as usize).min(self.height - 1);
        self.at[y * self.width + x]
    }
}
