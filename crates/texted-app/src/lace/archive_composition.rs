//! Compose whole archive repeats. No cell noise, resampling or guessed motif edits.
//! Like UPA's continuation model, every internal join comes from the periodic source.
use super::{Arrangement, Pattern};

pub(super) struct Band {
    pub width: usize,
    pub cells: Vec<u8>,
}

/// Choose the quietest cut in a cyclic repeat. Cutting fewer eight-neighbour ink
/// contacts keeps leaves/diamonds intact; equal endpoint weight breaks ties.
fn phases(pattern: &Pattern) -> Vec<usize> {
    let w = pattern.width();
    let score = |phase: usize| {
        let left = (phase + w - 1) % w;
        let mut contacts = 0;
        let mut ends = [0_usize; 2];
        for (y, row) in pattern.rows.iter().enumerate() {
            ends[0] += usize::from(row.as_bytes()[phase] != b'B');
            ends[1] += usize::from(row.as_bytes()[left] != b'B');
            if row.as_bytes()[left] != b'B' {
                for yy in y.saturating_sub(1)..=(y + 1).min(pattern.height() - 1) {
                    contacts += usize::from(pattern.rows[yy].as_bytes()[phase] != b'B');
                }
            }
        }
        (contacts, ends[0].abs_diff(ends[1]), ends[0] + ends[1])
    };
    let best = (0..w).map(score).min().unwrap();
    (0..w).filter(|&phase| score(phase) == best).collect()
}

pub(super) fn compose(
    pattern: &Pattern,
    available: usize,
    arrangement: Arrangement,
    variation: u8,
) -> Band {
    let w = pattern.width();
    let repeat = || Band {
        width: available / w * w,
        cells: pattern
            .rows
            .iter()
            .flat_map(|row| row.bytes().cycle().take(available / w * w))
            .collect(),
    };
    // Two solid rails enclose a band. Inserting gaps would chop up its frame.
    let framed = [0, pattern.height() - 1]
        .iter()
        .all(|&y| pattern.rows[y].bytes().all(|c| c != b'B'));
    if arrangement == Arrangement::Repeat || framed {
        return repeat();
    }
    let variant = usize::from(variation.clamp(1, 8) - 1);
    let (requested, extra_gap) = [
        (1, 0),
        (1, 1),
        (2, 0),
        (2, 1),
        (3, 0),
        (3, 1),
        (2, 2),
        (3, 2),
    ][variant];
    let gap = (pattern.height() / 2).clamp(2, 4) + extra_gap;
    let possible = phases(pattern);
    let phase = possible[(variant / 2) % possible.len()];
    let mut band;
    match arrangement {
        Arrangement::Repeat => unreachable!(),
        Arrangement::Spaced => {
            // A short group reads as one gesture. The same complete group repeats
            // at an even cadence; residual width becomes equal outer margins.
            let group = requested.min(available.saturating_sub(gap) / (2 * w));
            if group == 0 {
                return repeat();
            }
            let span = group * w;
            let count = (available + gap) / (span + gap);
            let width = count * span + (count - 1) * gap;
            band = Band {
                width,
                cells: vec![b'B'; width * pattern.height()],
            };
            for n in 0..count {
                stamp(&mut band, pattern, n * (span + gap), span, phase);
            }
        }
        Arrangement::Balanced => {
            // Two intact wings with a deliberate central pause. Mirror the entire
            // wing, including colour, so mass and endpoints balance exactly.
            let centre = gap + 2 + variant % 3;
            let half = available.saturating_sub(centre) / 2;
            let units = half / w;
            if units == 0 {
                return repeat();
            }
            let group = requested.min(units);
            let span = group * w;
            let count = ((half + gap) / (span + gap)).max(1);
            let wing = count * span + (count - 1) * gap;
            let width = 2 * wing + centre;
            band = Band {
                width,
                cells: vec![b'B'; width * pattern.height()],
            };
            for n in 0..count {
                stamp(&mut band, pattern, n * (span + gap), span, phase);
            }
            for y in 0..pattern.height() {
                for x in 0..wing {
                    band.cells[y * width + width - 1 - x] = band.cells[y * width + x];
                }
            }
        }
    }
    band
}

fn stamp(band: &mut Band, pattern: &Pattern, start: usize, span: usize, phase: usize) {
    for (y, row) in pattern.rows.iter().enumerate() {
        for x in 0..span {
            band.cells[y * band.width + start + x] = row.as_bytes()[(x + phase) % pattern.width()];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lace::archive::patterns;

    #[test]
    fn every_composition_fits_and_balanced_wings_are_exact_reflections() {
        for p in patterns() {
            let framed = [0, p.height() - 1]
                .iter()
                .all(|&y| p.rows[y].bytes().all(|c| c != b'B'));
            for width in [p.width(), p.width() * 2, 60, 96, 180, 511] {
                for variant in 1..=8 {
                    for arrangement in [
                        Arrangement::Repeat,
                        Arrangement::Spaced,
                        Arrangement::Balanced,
                    ] {
                        let band = compose(p, width, arrangement, variant);
                        assert!(band.width <= width && band.width >= p.width());
                        assert_eq!(band.cells.len(), band.width * p.height());
                        assert!(
                            band.cells
                                .iter()
                                .all(|c| *c == b'B'
                                    || p.rows.iter().any(|r| r.as_bytes().contains(c)))
                        );
                        if arrangement == Arrangement::Balanced
                            && !framed
                            && width >= 2 * p.width() + 8
                        {
                            for row in band.cells.chunks_exact(band.width) {
                                assert!(row.iter().eq(row.iter().rev()), "pattern {}", p.number);
                            }
                        }
                        assert_eq!(band.cells, compose(p, width, arrangement, variant).cells);
                    }
                }
            }
        }
    }

    #[test]
    fn narrow_and_framed_bands_keep_source_while_compositions_have_breathing_room() {
        for p in patterns() {
            let original = compose(p, p.width(), Arrangement::Repeat, 1);
            for arrangement in [Arrangement::Spaced, Arrangement::Balanced] {
                assert_eq!(original.cells, compose(p, p.width(), arrangement, 8).cells);
            }
        }
        let frame = crate::lace::archive::pattern(7);
        assert_eq!(
            compose(frame, 180, Arrangement::Repeat, 1).cells,
            compose(frame, 180, Arrangement::Balanced, 8).cells
        );
        let p = crate::lace::archive::pattern(70);
        let a = compose(p, 180, Arrangement::Spaced, 1);
        let b = compose(p, 180, Arrangement::Spaced, 5);
        assert_ne!(a.cells, b.cells);
        assert!((0..a.width).any(|x| (0..p.height()).all(|y| a.cells[y * a.width + x] == b'B')));
        // Every nonblank group consists of complete, consistently phased units.
        let gap = (p.height() / 2).clamp(2, 4);
        for row in a.cells.chunks_exact(a.width).zip(&p.rows) {
            for group in row.0.chunks(p.width() + gap) {
                assert!((0..p.width()).any(|phase| group[..p.width()]
                    .iter()
                    .enumerate()
                    .all(|(x, c)| *c == row.1.as_bytes()[(x + phase) % p.width()])));
            }
        }
    }
}
