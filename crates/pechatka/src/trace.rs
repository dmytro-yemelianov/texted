//! Turns a picture into edges, so that it prints as sharply as letters do.
use std::{collections::HashMap, fs::File, io::BufReader, path::Path};

pub const MOST_POINTS: usize = 30_000;
/// Larger pictures are made smaller first.
const SIDE: usize = 700;

/// The edges of what is dark in a PNG file, or of what is light, one unit high around its middle.
pub fn file(path: &Path, light: bool) -> Result<Vec<Vec<[f32; 2]>>, String> {
    let wrong = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let file = File::open(path).map_err(|e| wrong(&e))?;
    let mut decoder = png::Decoder::new(BufReader::new(file));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| wrong(&e))?;
    let (width, height) = (reader.info().width as usize, reader.info().height as usize);
    if width * height > 60_000_000 {
        return Err(wrong(&"the picture is too large"));
    }
    let long = reader
        .output_buffer_size()
        .ok_or("the picture is too large")?;
    let mut data = vec![0; long];
    let info = reader.next_frame(&mut data).map_err(|e| wrong(&e))?;
    let each = info.color_type.samples();
    let at = |x: usize, y: usize| -> f32 {
        let p = &data[y * info.line_size + x * each..][..each];
        let p: Vec<f32> = p.iter().map(|v| f32::from(*v) / 255.).collect();
        let (grey, cover) = match p[..] {
            [v] => (v, 1.),
            [v, a] => (v, a),
            [r, g, b] => (0.3 * r + 0.59 * g + 0.11 * b, 1.),
            [r, g, b, a] => (0.3 * r + 0.59 * g + 0.11 * b, a),
            _ => (1., 0.),
        };
        cover * if light { grey } else { 1. - grey }
    };
    let step = (width.max(height) as f32 / SIDE as f32).max(1.);
    let (w, h) = (
        (width as f32 / step) as usize,
        (height as f32 / step) as usize,
    );
    // With an empty row around, every edge closes.
    let mut few = vec![0f32; (w + 2) * (h + 2)];
    for y in 0..h {
        for x in 0..w {
            let range = |v: usize, most: usize| {
                let from = (v as f32 * step) as usize;
                from..(((v + 1) as f32 * step) as usize).clamp(from + 1, most)
            };
            let (mut sum, mut count) = (0., 0.);
            for j in range(y, height) {
                for i in range(x, width) {
                    sum += at(i, j);
                    count += 1.;
                }
            }
            few[(y + 1) * (w + 2) + x + 1] = sum / f32::max(count, 1.);
        }
    }
    let edges = edges(&few, w + 2);
    if edges.is_empty() {
        return Err("there is nothing to print in the picture: try light = true".into());
    }
    let (mid, unit) = ([(w + 2) as f32 / 2., (h + 2) as f32 / 2.], h as f32);
    // Coarser until it is small enough to keep.
    for loose in [0.18f32, 0.35, 0.7, 1.4] {
        let all: Vec<Vec<[f32; 2]>> = edges
            .iter()
            .map(|line| fewer(line, loose))
            .filter(|line| line.len() > 2)
            .collect();
        if all.iter().map(Vec::len).sum::<usize>() <= MOST_POINTS {
            let small = |v: f32| (v * 1e4).round() / 1e4;
            let place = |p: &[f32; 2]| [0, 1].map(|i| small((p[i] + 0.5 - mid[i]) / unit));
            return Ok(all.iter().map(|l| l.iter().map(place).collect()).collect());
        }
    }
    Err("the picture has too many small parts for a stamp".into())
}
/// Closed lines along which the numbers pass one half.
fn edges(at: &[f32], width: usize) -> Vec<Vec<[f32; 2]>> {
    /// A side between two points: that from the one with this number to the right, or down.
    type Side = (usize, bool);
    let height = at.len() / width;
    let place = |(i, down): Side| -> [f32; 2] {
        let (x, y) = ((i % width) as f32, (i / width) as f32);
        let (a, b) = (at[i], at[if down { i + width } else { i + 1 }]);
        let part = ((0.5 - a) / (b - a)).clamp(0., 1.);
        if down {
            [x, y + part]
        } else {
            [x + part, y]
        }
    };
    let mut next: HashMap<Side, Side> = HashMap::new();
    for y in 0..height - 1 {
        for x in 0..width - 1 {
            let i = y * width + x;
            let corners = [i, i + 1, i + width + 1, i + width].map(|c| at[c] > 0.5);
            let sides: [Side; 4] = [(i, false), (i + 1, true), (i + width, false), (i, true)];
            // From where the line comes in, with what prints on its right, to where it leaves.
            for from in 0..4 {
                let (a, b) = (corners[from], corners[(from + 1) % 4]);
                if a || !b {
                    continue;
                }
                let mut to = (from + 1) % 4;
                while corners[(to + 1) % 4] {
                    to = (to + 1) % 4;
                }
                next.insert(sides[from], sides[to]);
            }
        }
    }
    let mut all = Vec::new();
    let mut starts: Vec<Side> = next.keys().copied().collect();
    starts.sort_unstable();
    for start in starts {
        let mut line = Vec::new();
        let mut side = start;
        while let Some(to) = next.remove(&side) {
            line.push(place(side));
            side = to;
        }
        if line.len() > 3 {
            all.push(line);
        }
    }
    all
}
/// The same closed line without the points that hardly bend it.
fn fewer(line: &[[f32; 2]], loose: f32) -> Vec<[f32; 2]> {
    let mut keep = vec![false; line.len()];
    let half = line.len() / 2;
    let mut parts = vec![(0, half), (half, line.len() - 1)];
    [0, half, line.len() - 1].map(|i| keep[i] = true);
    while let Some((from, to)) = parts.pop() {
        let (a, b) = (line[from], line[to]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let long = dx.hypot(dy).max(1e-6);
        let off = |p: [f32; 2]| ((p[0] - a[0]) * dy - (p[1] - a[1]) * dx).abs() / long;
        let far = (from + 1..to).max_by(|&i, &j| off(line[i]).total_cmp(&off(line[j])));
        if let Some(far) = far.filter(|&i| off(line[i]) > loose) {
            keep[far] = true;
            parts.extend([(from, far), (far, to)]);
        }
    }
    line.iter()
        .zip(keep)
        .filter(|(_, k)| *k)
        .map(|(p, _)| *p)
        .collect()
}
