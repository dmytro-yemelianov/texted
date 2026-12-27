//! Small words above the line. The same pen writes them, so their strokes are as wide as those
//! of the line; to stay open their letters are wider, with bigger bodies and shorter tails.
use crate::Writing;

/// Letters above the line are this small if there is room.
pub const SMALL: f32 = 0.62;
/// How much wider small letters and the gaps between them are.
pub const WIDE: f32 = 1.14;
/// Letters any smaller are only squeezed to fit, and their pen gets thinner with them.
const LEAST: f32 = 0.4;
/// The foot of small letters in ems, and the lowest it may be in x-heights.
const RAISED: f32 = 0.56;
const LOWEST: f32 = 1.2;
/// The height small letters need with their tails, in x-heights of their own.
const TALL: f32 = 1.6;

/// How much wider the pen is against small letters than against those of the line.
pub fn pen(share: f32) -> f32 {
    1. / share.clamp(LEAST, 1.)
}
/// How high above the line the foot of small words is, in ems, and their size. Rows `pitch`
/// ems apart may leave little room. They stand at least `clear` ems high.
pub fn above(x_height: f32, pitch: Option<f32>, clear: f32) -> (f32, f32) {
    let wished = RAISED.max(clear);
    let Some(pitch) = pitch else {
        return (wished, SMALL);
    };
    let high = (pitch - TALL * SMALL * x_height)
        .min(wished)
        .max(clear.max(LOWEST * x_height));
    let share = (pitch - high) / (TALL * x_height);
    (high, share.clamp(LEAST, SMALL))
}
/// The height of a point in a small letter, in x-heights over the line.
fn height(own: f32) -> f32 {
    const BODY: f32 = 1.1;
    const TAIL: f32 = 0.76;
    // The part of a height that is in a tail, without a bend where the body ends.
    let beyond = |v: f32| {
        let v = v.max(0.);
        v * v / (v + 0.25)
    };
    let tail = beyond(own - 0.9) - beyond(-own);
    own * BODY - (BODY - TAIL) * tail
}
impl Writing {
    /// The same letter as part of a small word, `share` of the size of the line. `unit` is its
    /// own height of small letters in pixels, and `baseline` is under the top of its cell.
    pub fn small(mut self, share: f32, unit: f32, baseline: f32) -> Self {
        let pen = pen(share);
        let place = |p: [f32; 2]| {
            let up = (baseline + self.origin[1] - p[1]) / unit;
            [(p[0] - self.origin[0]) * WIDE, baseline - height(up) * unit]
        };
        let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for (p, w) in self.strokes.iter_mut().flatten() {
            (*p, *w) = (place(*p), *w * pen);
            let edge = *w * self.radius + 1.;
            for i in 0..2 {
                bounds[i] = bounds[i].min((p[i] - edge).floor());
                bounds[i + 2] = bounds[i + 2].max((p[i] + edge).ceil());
            }
        }
        if bounds[0] > bounds[2] {
            return self;
        }
        for (p, _) in self.strokes.iter_mut().flatten() {
            *p = [p[0] - bounds[0], p[1] - bounds[1]];
        }
        self.origin = [-bounds[0], -bounds[1]];
        self.width = (bounds[2] - bounds[0]) as u32;
        self.height = (bounds[3] - bounds[1]) as u32;
        self.advance *= WIDE;
        // The grain is that of the paper, which stays the same.
        if let Some(tone) = &mut self.tone {
            tone.unit *= pen;
        }
        self
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{hands, Style};

    #[test]
    fn small_letters_keep_the_pen_but_not_the_proportions() {
        for face in [hands::cursive(), hands::chancery(), hands::bastarda()] {
            let (unit, foot) = (face.x_height() * 100., face.baseline() * 100.);
            for ch in ['н', 'д', 'б'] {
                for own in face.render(ch, Default::default(), 5, 100., Style::default()) {
                    let small = own.clone().small(SMALL, unit, foot);
                    let points = |w: &Writing| -> Vec<_> {
                        let points = w.strokes.iter().flatten();
                        points
                            .map(|p| [p.0[0] - w.origin[0], p.0[1] - w.origin[1], p.1])
                            .collect()
                    };
                    for (a, b) in points(&own).iter().zip(points(&small)) {
                        // On the page a small letter is `SMALL` as big, and its line as wide.
                        assert!((b[2] * SMALL - a[2]).abs() < 0.001);
                        assert!((b[0] - a[0] * WIDE).abs() < 0.01);
                    }
                    for (p, w) in small.strokes.iter().flatten() {
                        let edge = w * small.radius;
                        assert!(p[0] >= edge && p[0] + edge <= small.width as f32);
                        assert!(p[1] >= edge && p[1] + edge <= small.height as f32);
                    }
                }
            }
        }
        assert_eq!(height(0.), 0.);
        assert!((1.05..1.15).contains(&height(1.)));
        assert!(height(2.) < 1.95 && height(-1.) > -0.95);
        for i in -30..40 {
            assert!(height(i as f32 / 10. + 0.1) > height(i as f32 / 10.));
        }
    }
    #[test]
    fn small_words_find_room_between_close_rows() {
        let x = 0.37;
        assert_eq!(above(x, None, 0.), (RAISED, SMALL));
        assert_eq!(above(x, Some(2.), 0.), (RAISED, SMALL));
        // In a ruled notebook they are smaller and closer to the line.
        let (high, share) = above(x, Some(1.8 * x), 0.);
        assert!(high >= LOWEST * x && share < SMALL);
        assert!(high + share * x < 1.8 * x);
        // What covers the old words is kept clear all the same.
        assert_eq!(above(x, Some(1.8 * x), 0.7), (0.7, LEAST));
        assert_eq!(pen(0.1), 1. / LEAST);
    }
}
