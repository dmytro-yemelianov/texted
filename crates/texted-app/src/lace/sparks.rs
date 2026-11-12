//! Caret sparks: a few pixels thrown up from the caret by each typed character, falling
//! and fading within about half a second.

/// Sparks alive at once, at most; older ones go first.
const MOST: usize = 120;
/// How many sparks one character throws.
const PER_CHARACTER: usize = 5;
/// Gravity, in font pixels per second squared.
const GRAVITY: f32 = 90.0;

#[derive(Clone, Copy, Debug)]
struct Spark {
    at: [f32; 2],
    velocity: [f32; 2],
    born: f64,
    life: f32,
    colour: u32,
}

/// The sparks in flight. Positions are in screen pixels; speeds scale with the font
/// pixel so they look the same at every text size.
#[derive(Debug, Default)]
pub struct Sparks {
    list: Vec<Spark>,
    seed: u64,
}

impl Sparks {
    /// Throws a handful of sparks from `at` (screen pixels) at clock `now` (seconds).
    pub fn spawn(&mut self, at: [f32; 2], colour: u32, now: f64, pixel: f32) {
        for _ in 0..PER_CHARACTER {
            let (a, b, c) = (self.unit(), self.unit(), self.unit());
            self.list.push(Spark {
                at,
                velocity: [(a - 0.5) * 40.0 * pixel, -(20.0 + b * 30.0) * pixel],
                born: now,
                life: 0.4 + c * 0.3,
                colour,
            });
        }
        if self.list.len() > MOST {
            let extra = self.list.len() - MOST;
            self.list.drain(..extra);
        }
    }

    /// The sparks alive at `now`: where each is, how far it has faded (0 new, 1 gone),
    /// and its colour. Spent sparks are dropped.
    pub fn live(&mut self, now: f64, pixel: f32) -> Vec<([f32; 2], f32, u32)> {
        self.list
            .retain(|s| ((now - s.born) as f32) < s.life && now >= s.born);
        self.list
            .iter()
            .map(|s| {
                let t = (now - s.born) as f32;
                let fall = 0.5 * GRAVITY * pixel * t * t;
                let at = [
                    s.at[0] + s.velocity[0] * t,
                    s.at[1] + s.velocity[1] * t + fall,
                ];
                (at, t / s.life, s.colour)
            })
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// splitmix64 in [0, 1).
    fn unit(&mut self) -> f32 {
        self.seed = self.seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_character_throws_sparks_that_rise_spread_and_go_out() {
        let mut sparks = Sparks::default();
        sparks.spawn([100.0, 50.0], 0xffaa00, 10.0, 2.0);
        let start = sparks.live(10.0, 2.0);
        assert_eq!(start.len(), PER_CHARACTER);
        assert!(start.iter().all(|s| s.0 == [100.0, 50.0] && s.1 == 0.0));
        let soon = sparks.live(10.15, 2.0);
        assert_eq!(soon.len(), PER_CHARACTER);
        assert!(soon.iter().all(|s| s.0[1] < 50.0), "they rise first");
        assert!(soon.iter().any(|s| s.0[0] < 100.0) && soon.iter().any(|s| s.0[0] > 100.0));
        assert!(soon
            .iter()
            .all(|s| s.1 > 0.0 && s.1 < 1.0 && s.2 == 0xffaa00));
        assert!(sparks.live(11.0, 2.0).is_empty());
        assert!(sparks.is_empty(), "spent sparks are dropped");
    }

    #[test]
    fn fast_typing_keeps_the_newest_sparks() {
        let mut sparks = Sparks::default();
        for i in 0..100 {
            sparks.spawn([i as f32, 0.0], i, 0.0, 1.0);
        }
        let live = sparks.live(0.0, 1.0);
        assert_eq!(live.len(), MOST);
        assert!(live.iter().any(|s| s.2 == 99) && live.iter().all(|s| s.2 >= 76));
    }
}
