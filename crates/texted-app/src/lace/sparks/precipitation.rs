//! Letter-shaped landing surfaces and deterministic wind-driven falls.
use super::wind::Wind;

#[derive(Clone, Debug)]
pub struct Roof {
    pub left: f32,
    pub step: f32,
    pub heights: Vec<Option<f32>>,
}
impl Roof {
    pub fn flat(left: f32, width: f32, y: f32) -> Self {
        Self {
            left,
            step: width.max(1.) / 16.,
            heights: vec![Some(y); 16],
        }
    }
    pub fn sample(&self, unit: f32) -> Option<[f32; 2]> {
        let count = self.heights.iter().flatten().count();
        let index =
            ((unit.clamp(0., 0.999999) * count as f32) as usize).min(count.saturating_sub(1));
        self.heights
            .iter()
            .enumerate()
            .filter_map(|(i, y)| y.map(|y| [self.left + (i as f32 + 0.5) * self.step, y]))
            .nth(index)
    }
    fn y(&self, x: f32) -> Option<f32> {
        let index = (x - self.left) / self.step;
        if index < 0. {
            return None;
        }
        self.heights.get(index.floor() as usize).copied().flatten()
    }
}
#[derive(Clone, Debug)]
pub(super) struct Flight {
    points: Vec<[f32; 2]>,
    dt: f32,
    pub collides: bool,
    pub impact: f32,
    pub landing: [f32; 2],
}
impl Flight {
    // Integrate backwards from actual ink. This places the source upwind, so the
    // fall reaches the letter instead of steering horizontally at the last frame.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        roof: &Roof,
        unit: f32,
        born: f64,
        duration: f32,
        pixel: f32,
        weather: [u8; 3],
        wind: Wind,
        rain: bool,
        snow: bool,
    ) -> Option<Self> {
        let landing = roof.sample(unit)?;
        let steps = (duration * 60.).ceil().max(2.) as usize;
        let dt = duration / steps as f32;
        let force = |at: [f32; 2], t: f32| {
            wind.force(
                at.map(|v| v / pixel),
                born + f64::from(t),
                weather[0],
                weather[1],
                weather[2],
            )
            .map(|v| v * pixel)
        };
        let gust = force(landing, duration);
        let gravity = if snow { 12. } else { 100. } * pixel;
        let height = (if snow { 22. } else { 28. } + unit * 12.) * pixel;
        let mut velocity = [
            if weather[0] == 0 && rain {
                24. * pixel
            } else {
                gust[0] * duration * if rain { 1.8 } else { 1.2 }
            },
            height / duration + gravity * duration * 0.5,
        ];
        let mut at = landing;
        let mut points = vec![landing];
        for i in (0..steps).rev() {
            let f = force(at, (i as f32 + 0.5) * dt);
            for axis in 0..2 {
                let acceleration = f[axis] + if axis == 1 { gravity } else { 0. };
                at[axis] -= velocity[axis] * dt - acceleration * dt * dt * 0.5;
                velocity[axis] -= acceleration * dt;
            }
            // Updrafts slow descent, but droplets do not launch upwards from letters.
            velocity[1] = velocity[1].max(6. * pixel);
            points.push(at);
        }
        points.reverse();
        let mut flight = Self {
            points,
            dt,
            collides: true,
            impact: duration,
            landing,
        };
        // A crosswind can encounter a taller stroke before the chosen landing column.
        for i in 1..flight.points.len() {
            let a = flight.points[i - 1];
            let b = flight.points[i];
            let taps = ((b[0] - a[0]).abs().max((b[1] - a[1]).abs()).ceil() as usize).clamp(1, 64);
            for j in 1..=taps {
                let u = j as f32 / taps as f32;
                let x = a[0] + (b[0] - a[0]) * u;
                let y = a[1] + (b[1] - a[1]) * u;
                if let Some(top) = roof.y(x) {
                    if y >= top && a[1] <= top {
                        flight.impact = (i as f32 - 1. + u) * dt;
                        flight.landing = [x, top];
                        return Some(flight);
                    }
                }
            }
        }
        Some(flight)
    }
    pub fn position(&self, t: f32) -> [f32; 2] {
        if !self.collides && t >= self.impact {
            let a = self.points[self.points.len() - 2];
            let b = *self.points.last().unwrap();
            return std::array::from_fn(|i| b[i] + (b[i] - a[i]) * (t - self.impact) / self.dt);
        }
        if t >= self.impact {
            return self.landing;
        }
        let step = t.max(0.) / self.dt;
        let i = (step as usize).min(self.points.len() - 1);
        let a = self.points[i];
        let b = self.points[(i + 1).min(self.points.len() - 1)];
        std::array::from_fn(|j| a[j] + (b[j] - a[j]) * step.fract())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wind_changes_descent_but_landings_stay_on_real_ink_and_gaps_stay_empty() {
        let roof = Roof {
            left: 100.,
            step: 2.,
            heights: vec![Some(80.), None, Some(96.), Some(90.), None, Some(82.)],
        };
        for unit in [0., 0.25, 0.5, 0.99] {
            let calm =
                Flight::new(&roof, unit, 10., 0.6, 2., [0, 0, 0], Wind(42), false, false).unwrap();
            let windy = Flight::new(
                &roof,
                unit,
                10.,
                0.6,
                2.,
                [100, 100, 100],
                Wind(42),
                false,
                false,
            )
            .unwrap();
            assert_ne!(calm.position(0.), windy.position(0.));
            for flight in [calm, windy] {
                assert!(flight.position(0.)[1] < flight.landing[1]);
                assert!((roof.y(flight.landing[0]).unwrap() - flight.landing[1]).abs() < 0.01);
                assert_eq!(flight.position(flight.impact), flight.landing);
                assert!(flight.points.len() <= 98);
                for pair in flight.points.windows(2) {
                    assert!(
                        pair[1][1] >= pair[0][1],
                        "gravity must keep descent downward"
                    );
                }
            }
        }
        assert_eq!(roof.y(103.), None);
    }
}
