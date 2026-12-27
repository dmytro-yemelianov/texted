//! How long each part of a picture takes: `cargo run --release -p suviy-ink --example speed`.
//!
//! The best of several runs, since other programs only ever make a run slower. The last column
//! is a sum over the picture: it must stay the same when something is made faster.
use std::{hint::black_box, time::Instant};
use suviy_ink::{Ballpoint, Ink, Nib, Pencil, Point, Refill, Sheet, Stock};

const RUNS: usize = 4;
fn best<T>(mut work: impl FnMut() -> T) -> (f64, T) {
    let mut run = || {
        let start = Instant::now();
        let made = black_box(work());
        (start.elapsed().as_secs_f64() * 1e3, made)
    };
    let first = run();
    (1..RUNS).fold(first, |a, _| {
        let b = run();
        if b.0 < a.0 {
            b
        } else {
            a
        }
    })
}
/// About as many strokes and as much ink as a page of writing has.
fn page(width: f32, height: f32) -> Vec<Vec<[f32; 3]>> {
    let rows = (height / 9.) as usize;
    let words = (width / 16.) as usize;
    let word = |row: usize, word: usize| {
        let at = |i: usize| {
            let t = i as f32 / 240.;
            let [x, y] = [5. + 16. * word as f32 + 12. * t, 6. + 9. * row as f32];
            [x + (t * 40.).cos(), y + 1.5 * (t * 40.).sin(), 0.4]
        };
        (0..=240).map(at).collect()
    };
    (0..rows)
        .flat_map(|r| (0..words).map(move |w| (r, w)))
        .map(|(r, w)| word(r, w))
        .collect()
}
fn main() {
    println!("{:>22} {:>9} {:>9} {:>13}", "", "ms", "ns/point", "sum");
    for (name, width, height, dpi) in [("A6 1200", 148., 105., 1200.), ("A4 600", 210., 297., 600.)]
    {
        let strokes = page(width, height);
        let strokes = || strokes.iter().map(Vec::as_slice);
        let sheet = || Sheet::new(width, height, dpi, Stock::NOTEBOOK, 1).expect("it fits");
        let (made, clean) = best(sheet);
        let points = clean.size().iter().product::<usize>() as f64;
        let line = |part: &str, ms: f64, sum: u64| {
            println!(
                "{name:>9} {part:>12} {ms:9.1} {:9.2} {sum:13}",
                ms * 1e6 / points
            );
        };
        let sum = |s: &Sheet| s.picture().iter().map(|&v| u64::from(v)).sum::<u64>();
        line("paper", made, sum(&clean));
        // Copying the sheet is no part of writing.
        let (copied, _) = best(|| clean.clone());
        let (ms, written) = best(|| {
            let mut sheet = clean.clone();
            Ballpoint::new([38, 58, 150], Refill::PLAIN, 1).write(&mut sheet, strokes());
            sheet
        });
        line("ballpoint", ms - copied, sum(&written));
        let (ms, written) = best(|| {
            let mut sheet = clean.clone();
            Pencil::new(0.6, 0.15, Pencil::GRAPHITE).write(&mut sheet, strokes());
            sheet
        });
        line("pencil", ms - copied, sum(&written));
        for (part, stock) in [("nib", Stock::NOTEBOOK), ("nib, thirsty", Stock::NEWSPRINT)] {
            let clean = Sheet::new(width, height, dpi, stock, 1).expect("it fits");
            let (ms, written) = best(|| {
                let mut sheet = clean.clone();
                Nib::new(Ink::SCHOOL, Point::PLAIN, 1).write(&mut sheet, strokes());
                sheet
            });
            line(part, ms - copied, sum(&written));
        }
        let (ms, _) = best(|| written.picture());
        line("picture", ms, sum(&written));
    }
}
