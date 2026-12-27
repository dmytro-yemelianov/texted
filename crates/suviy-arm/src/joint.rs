//! A joint between two muscles: a mass on springs whose rest the nerves move.
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug)]
pub struct Joint {
    pub at: f32,
    speed: f32,
    /// How quick it is, in radians a second.
    own: f32,
}
impl Joint {
    /// At rest, with so many swings a second of its own.
    pub fn at(at: f32, swings: f32) -> Self {
        Self {
            at,
            speed: 0.,
            own: TAU * swings,
        }
    }
    /// Lets the muscles pull towards `aim` for a moment, and tells how hard they do. The flesh
    /// damps the joint just enough that it does not swing.
    pub fn pull(&mut self, aim: f32, seconds: f32) -> f32 {
        let pull = self.own * self.own * (aim - self.at);
        // The damping is taken at the end of the step, which holds for any length of it.
        self.speed = (self.speed + pull * seconds) / (1. + 2. * self.own * seconds);
        self.at += self.speed * seconds;
        pull
    }
    /// How much farther the aim must be for the joint to be in time at a speed and its change.
    pub fn ahead(&self, speed: f32, gain: f32) -> f32 {
        2. * speed / self.own + gain / (self.own * self.own)
    }
}
