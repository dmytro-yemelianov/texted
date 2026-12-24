//! Seeded, continuous wind shared by all bursts. Time is the editor/preview clock,
//! never a particle's age, so typing cannot restart the weather.
use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug)]
pub(super) struct Wind(pub u64);
impl Wind {
    fn random(self, cell: u64, channel: u64) -> f64 {
        let mut z = self.0 ^ cell.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ channel;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
    fn interval(time: f64, period: f64) -> (u64, f64) {
        let t = time.max(0.) / period;
        let f = t.fract();
        (t as u64, f * f * (3. - 2. * f))
    }
    fn noise(self, time: f64, period: f64, channel: u64) -> f64 {
        let (i, f) = Self::interval(time, period);
        let a = self.random(i, channel);
        a + (self.random(i.wrapping_add(1), channel) - a) * f
    }
    fn direction(self, time: f64) -> [f32; 2] {
        let (i, f) = Self::interval(time, 8.);
        let a = self.random(i, 17) * TAU;
        let b = self.random(i.wrapping_add(1), 17) * TAU;
        // Follow the short arc, smoothly slowing at each random heading.
        let delta = (b - a + TAU * 0.5).rem_euclid(TAU) - TAU * 0.5;
        let angle = a + delta * f;
        [angle.cos() as f32, angle.sin() as f32]
    }
    fn gust(self, time: f64) -> f32 {
        self.noise(time, 1.7, 53).powi(3) as f32
    }
    pub fn force(self, at: [f32; 2], time: f64, strength: u8, gusts: u8, swirl: u8) -> [f32; 2] {
        let direction = self.direction(time);
        let speed = 35. * (0.6 + self.noise(time, 11., 91) as f32 * 0.4)
            + 150. * f32::from(gusts) / 100. * self.gust(time);
        let phase = self.random(0, 137) * TAU;
        let x = f64::from(at[0]);
        let y = f64::from(at[1]);
        // Two divergence-free curl fields: broad eddies and smaller twisting air.
        let curl = [
            ((y / 64. + time * 0.35 + phase).sin() + 0.35 * (y / 23. - time * 0.51 + phase).sin())
                as f32,
            -((x / 64. - time * 0.27 + phase).sin() + 0.35 * (x / 23. + time * 0.43 + phase).sin())
                as f32,
        ];
        std::array::from_fn(|i| {
            f32::from(strength) / 100.
                * (direction[i] * speed + curl[i] * 60. * f32::from(swirl) / 100.)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn weather_is_smooth_varied_seeded_and_has_spatial_eddies() {
        let wind = Wind(42);
        let initial = wind.direction(0.);
        assert!(
            (1..20).any(|i| wind.direction(i as f64 * 8.)[0] * initial[0]
                + wind.direction(i as f64 * 8.)[1] * initial[1]
                < 0.)
        );
        let gusts: Vec<_> = (0..200).map(|i| wind.gust(i as f64 * 0.1)).collect();
        assert!(gusts.iter().copied().fold(0., f32::max) > 0.4);
        assert!(gusts.iter().copied().fold(1., f32::min) < 0.1);
        for i in 0..1200 {
            let time = i as f64 * 0.05;
            let a = wind.force([20., 30.], time, 100, 100, 100);
            let b = wind.force([20., 30.], time + 0.001, 100, 100, 100);
            assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1.));
            assert_eq!(wind.force([20., 30.], time, 0, 100, 100), [0., 0.]);
        }
        assert_ne!(
            wind.force([0., 0.], 10., 100, 0, 100),
            wind.force([80., 90.], 10., 100, 0, 100)
        );
        assert_eq!(
            wind.force([0., 0.], 10., 100, 0, 0),
            wind.force([80., 90.], 10., 100, 0, 0)
        );
        assert_ne!(
            wind.force([0., 0.], 10., 100, 100, 100),
            Wind(43).force([0., 0.], 10., 100, 100, 100)
        );
    }
}
