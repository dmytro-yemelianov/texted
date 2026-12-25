//! The rhythm of typing, as a handwriting speed for each typed letter.
//!
//! Only the measured level is kept with the letter; time itself is never stored, so
//! written ink does not change later.
use texted_buffer::character_ids::MAX_PACE;

/// Seconds between letters for a careful and for the most hurried hand.
const SLOW: f64 = 0.30;
const FAST: f64 = 0.08;
/// A longer pause ends the run: the next word starts carefully again.
const PAUSE: f64 = 1.2;
/// Shorter gaps come from a held key, not from a hand.
const REPEAT: f64 = 0.035;

#[derive(Default)]
pub(crate) struct Pace {
    last: Option<f64>,
    hurry: f64,
}
impl Pace {
    /// Takes a keystroke at `now` seconds and returns how hurried its letter is.
    pub fn strike(&mut self, now: f64) -> u8 {
        let gap = self.last.map_or(f64::MAX, |last| now - last);
        self.last = Some(now);
        if gap >= PAUSE {
            self.hurry = 0.;
        } else if gap >= REPEAT {
            let measured = ((SLOW - gap) / (SLOW - FAST)).clamp(0., 1.);
            // Speed builds up over several letters rather than jumping with each one.
            self.hurry += (measured - self.hurry) * 0.3;
        }
        (self.hurry * f64::from(MAX_PACE)).round() as u8
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn run(pace: &mut Pace, now: &mut f64, gap: f64, letters: usize) -> Vec<u8> {
        (0..letters)
            .map(|_| {
                *now += gap;
                pace.strike(*now)
            })
            .collect()
    }
    #[test]
    fn faster_typing_hurries_the_hand_gradually_and_a_pause_calms_it() {
        let (mut pace, mut now) = (Pace::default(), 10.);
        assert!(run(&mut pace, &mut now, 0.4, 10).iter().all(|&p| p == 0));
        let fast = run(&mut pace, &mut now, 0.09, 20);
        assert!(fast.windows(2).all(|p| p[0] <= p[1] && p[1] - p[0] <= 3));
        assert!(fast[0] <= 3 && *fast.last().unwrap() >= 9);
        let steady = *run(&mut pace, &mut now, 0.16, 20).last().unwrap();
        assert!((5..=8).contains(&steady));
        assert_eq!(
            run(&mut pace, &mut now, 0.01, 30),
            vec![steady; 30],
            "held key"
        );
        assert_eq!(run(&mut pace, &mut now, 2., 1), [0]);
    }
}
