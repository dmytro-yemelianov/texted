//! Bounded, procedural typing particles. A burst is independent of ornament rendering.
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

mod precipitation;
use precipitation::Flight;
pub use precipitation::Roof;
mod wind;
use wind::Wind;

const MOST: usize = 240;
const WIND_STEP: f32 = 1. / 60.;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Motion {
    Fountain,
    Burst,
    Orbit,
    Confetti,
    #[default]
    Generative,
    Drops,
    Snow,
    Rain,
    Fireflies,
    Bubbles,
    Pen,
}
impl Motion {
    pub const ALL: [Self; 11] = [
        Self::Fountain,
        Self::Burst,
        Self::Orbit,
        Self::Confetti,
        Self::Generative,
        Self::Drops,
        Self::Snow,
        Self::Rain,
        Self::Fireflies,
        Self::Bubbles,
        Self::Pen,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Fountain => "Фонтан",
            Self::Burst => "Спалах",
            Self::Orbit => "Орбіта",
            Self::Confetti => "Конфеті",
            Self::Generative => "Генеративний",
            Self::Drops => "Краплі",
            Self::Snow => "Сніжинки",
            Self::Rain => "Косий дощ",
            Self::Fireflies => "Світлячки",
            Self::Bubbles => "Бульбашки",
            Self::Pen => "Перо",
        }
    }
}
/// A bounded set of motions to alternate between; old single-motion preferences still load.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Motions(u16);
impl Default for Motions {
    fn default() -> Self {
        Motion::Generative.into()
    }
}
impl From<Motion> for Motions {
    fn from(motion: Motion) -> Self {
        Self(1 << motion as u8)
    }
}
impl Motions {
    pub fn contains(self, motion: Motion) -> bool {
        self.0 & (1 << motion as u8) != 0
    }
    pub fn toggle(&mut self, motion: Motion) {
        self.0 ^= 1 << motion as u8;
    }
    pub fn iter(self) -> impl Iterator<Item = Motion> {
        Motion::ALL.into_iter().filter(move |&m| self.contains(m))
    }
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
    pub fn name(self) -> String {
        let names: Vec<_> = self.iter().map(Motion::name).collect();
        if names.is_empty() {
            "Не вибрано".into()
        } else {
            names.join(" / ")
        }
    }
}
impl Serialize for Motions {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.iter().collect::<Vec<_>>().serialize(serializer)
    }
}
impl<'de> Deserialize<'de> for Motions {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Stored {
            Single(Motion),
            Multiple(Vec<Motion>),
        }
        Ok(match Stored::deserialize(deserializer)? {
            Stored::Single(m) => m.into(),
            Stored::Multiple(motions) => {
                Self(motions.into_iter().fold(0, |bits, m| bits | (1 << m as u8)))
            }
        })
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Colours {
    Theme,
    Warm,
    Cool,
    #[default]
    Spectrum,
    Ukraine,
}
impl Colours {
    pub const ALL: [Self; 5] = [
        Self::Theme,
        Self::Warm,
        Self::Cool,
        Self::Spectrum,
        Self::Ukraine,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Theme => "Колір орнаменту",
            Self::Warm => "Теплі",
            Self::Cool => "Холодні",
            Self::Spectrum => "Спектр",
            Self::Ukraine => "Синьо-жовті",
        }
    }
    fn pick(self, theme: u32, unit: f32) -> u32 {
        let palette: &[u32] = match self {
            Self::Theme => return theme,
            Self::Warm => &[0xffbb55, 0xff7755, 0xffdd88, 0xee6688],
            Self::Cool => &[0x66ccff, 0x88eeee, 0xaaaaff, 0xcc99ff],
            Self::Spectrum => &[0xff7788, 0xffcc66, 0x99dd88, 0x66ccee, 0xaa99ff, 0xee88cc],
            Self::Ukraine => &[0x4b9fff, 0xffd84d],
        };
        palette[(unit * palette.len() as f32) as usize % palette.len()]
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub motion: Motions,
    pub colours: Colours,
    pub count: u8,
    pub spread: u8,
    pub lifetime: u8,
    pub trails: bool,
    pub wind: u8,
    pub gusts: u8,
    pub swirl: u8,
    /// Letters waiting for the pen show faintly. Omitted when on: older versions reject
    /// settings they do not know.
    #[serde(skip_serializing_if = "shown")]
    pub guide: bool,
}
fn shown(guide: &bool) -> bool {
    *guide
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            motion: Motions::default(),
            colours: Colours::Spectrum,
            count: 7,
            spread: 100,
            lifetime: 100,
            trails: true,
            wind: 60,
            gusts: 65,
            swirl: 55,
            guide: true,
        }
    }
}
impl Settings {
    pub fn normalized(mut self) -> Self {
        self.wind = self.wind.min(100);
        self.gusts = self.gusts.min(100);
        self.swirl = self.swirl.min(100);
        self.count = self.count.clamp(1, 16);
        self.spread = self.spread.clamp(25, 200);
        self.lifetime = self.lifetime.clamp(25, 200);
        self
    }
}
#[derive(Clone, Debug)]
struct Spark {
    at: [f32; 2],
    velocity: [f32; 2],
    born: f64,
    life: f32,
    colour: u32,
    motion: Motion,
    phase: f32,
    size: f32,
    pixel: f32,
    trails: bool,
    weather: [u8; 3],
    drift: Vec<[f32; 2]>,
    drift_velocity: [f32; 2],
    flight: Option<Flight>,
}
impl Spark {
    fn base_position(&self, t: f32) -> [f32; 2] {
        // The drop lands on a local baseline; splash children are sampled analytically.
        let t = if self.motion == Motion::Drops {
            t.min(self.life * 0.55)
        } else {
            t
        };
        if self.motion == Motion::Drops {
            let fall = t / (self.life * 0.55);
            return [
                self.at[0] + self.velocity[0] * t,
                self.at[1] + (16.0 + self.phase * 2.0) * self.pixel * fall * fall,
            ];
        }
        let (wave, gravity) = match self.motion {
            Motion::Drops => (0.0, 180.0),
            Motion::Rain => (0.0, 75.0),
            Motion::Snow => ((t * 5.0 + self.phase).sin() - self.phase.sin(), 5.0),
            Motion::Fireflies => ((t * 9.0 + self.phase).sin() - self.phase.sin(), -4.0),
            Motion::Bubbles => ((t * 4.0 + self.phase).sin() - self.phase.sin(), -15.0),
            Motion::Orbit => ((t * 15.0 + self.phase).sin() - self.phase.sin(), -8.0),
            Motion::Confetti => ((t * 11.0 + self.phase).sin() - self.phase.sin(), 65.0),
            Motion::Burst => (0.0, 22.0),
            _ => (0.0, 90.0),
        };
        [
            self.at[0] + self.velocity[0] * t + wave * 6.0 * self.pixel,
            self.at[1] + self.velocity[1] * t + 0.5 * gravity * self.pixel * t * t,
        ]
    }
    fn advance(&mut self, t: f32, wind: Wind) {
        if self.flight.is_some() || self.weather[0] == 0 {
            return;
        }
        let steps = (t.min(self.life) / WIND_STEP).ceil() as usize;
        // Fixed time steps make motion and its trail independent of repaint rate.
        // History is bounded by the maximum particle lifetime (under 100 samples).
        while self.drift.len() <= steps {
            let age = (self.drift.len() as f32 - 0.5) * WIND_STEP;
            let previous = *self.drift.last().unwrap();
            let base = self.base_position(age);
            let position = std::array::from_fn(|i| (base[i] + previous[i]) / self.pixel);
            let force = wind.force(
                position,
                self.born + f64::from(age),
                self.weather[0],
                self.weather[1],
                self.weather[2],
            );
            let mut next = previous;
            for i in 0..2 {
                self.drift_velocity[i] = (self.drift_velocity[i]
                    + force[i] * self.pixel * WIND_STEP)
                    * (-1.4 * WIND_STEP).exp();
                next[i] += self.drift_velocity[i] * WIND_STEP;
            }
            self.drift.push(next);
        }
    }
    fn position(&self, t: f32) -> [f32; 2] {
        if let Some(flight) = &self.flight {
            return flight.position(t);
        }
        let base = self.base_position(t);
        if self.weather[0] == 0 {
            return base;
        }
        let step = t / WIND_STEP;
        let index = (step as usize).min(self.drift.len() - 1);
        let a = self.drift[index];
        let b = self.drift[(index + 1).min(self.drift.len() - 1)];
        std::array::from_fn(|i| base[i] + a[i] + (b[i] - a[i]) * step.fract())
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    pub at: [f32; 2],
    pub fade: f32,
    pub colour: u32,
    pub size: f32,
    pub shape: Shape,
    pub angle: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Dot,
    Star,
    Drop,
    Snowflake,
    Streak,
    Glow,
    Ring,
}
#[derive(Debug)]
pub struct Sparks {
    list: Vec<Spark>,
    seed: u64,
    wind: Wind,
    next_motion: usize,
}
impl Default for Sparks {
    fn default() -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64);
        Self {
            list: Vec::new(),
            seed,
            wind: Wind(seed ^ 0x7769_6e64),
            next_motion: 0,
        }
    }
}
impl Sparks {
    pub fn spawn(&mut self, at: [f32; 2], colour: u32, now: f64, pixel: f32, settings: Settings) {
        let roof = Roof::flat(at[0] - 3. * pixel, 6. * pixel, at[1]);
        self.spawn_on(at, &roof, colour, now, pixel, settings);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_on(
        &mut self,
        at: [f32; 2],
        roof: &Roof,
        colour: u32,
        now: f64,
        pixel: f32,
        settings: Settings,
    ) -> Option<Motion> {
        if !now.is_finite()
            || !pixel.is_finite()
            || pixel <= 0.0
            || at.iter().any(|x| !x.is_finite())
        {
            return None;
        }
        let settings = settings.normalized();
        let count = settings.motion.iter().count();
        if count == 0 {
            return None;
        }
        // One chosen motion per character/action. Rotation lets every checked
        // option play without stacking all of them into the same burst.
        let selected = settings
            .motion
            .iter()
            .nth(self.next_motion % count)
            .unwrap();
        self.next_motion = (self.next_motion + 1) % count;
        if selected == Motion::Pen {
            return Some(selected);
        }
        let motion = if selected == Motion::Generative {
            let choices = [
                Motion::Fountain,
                Motion::Burst,
                Motion::Orbit,
                Motion::Confetti,
                Motion::Drops,
                Motion::Snow,
                Motion::Rain,
                Motion::Fireflies,
                Motion::Bubbles,
            ];
            choices[(self.unit() * choices.len() as f32) as usize]
        } else {
            selected
        };
        let spread = f32::from(settings.spread) / 100.0;
        let count = usize::from(settings.count) * if motion == Motion::Snow { 6 } else { 1 };
        for index in 0..count {
            let (a, b, c, d) = (self.unit(), self.unit(), self.unit(), self.unit());
            let angle = a * TAU;
            let speed = (18.0 + b * 38.0) * pixel * spread;
            let velocity = match motion {
                Motion::Drops => [(a - 0.5) * 14.0 * pixel * spread, (15.0 + b * 20.0) * pixel],
                Motion::Snow => [(a - 0.5) * 20.0 * pixel * spread, (10.0 + b * 15.0) * pixel],
                Motion::Rain => [
                    (22.0 + a * 30.0) * pixel * spread,
                    (65.0 + b * 45.0) * pixel,
                ],
                Motion::Fireflies => [(a - 0.5) * 30.0 * pixel * spread, -(8.0 + b * 12.0) * pixel],
                Motion::Bubbles => [
                    (a - 0.5) * 20.0 * pixel * spread,
                    -(15.0 + b * 20.0) * pixel,
                ],
                Motion::Burst => [angle.cos() * speed, angle.sin() * speed],
                Motion::Orbit => [
                    angle.cos() * speed * 0.5,
                    -(12.0 + b * 24.0) * pixel * spread,
                ],
                _ => [
                    (a - 0.5) * 65.0 * pixel * spread,
                    -(20.0 + b * 35.0) * pixel * spread,
                ],
            };
            let life = (0.35 + c * 0.45) * f32::from(settings.lifetime) / 100.0;
            let weather = [settings.wind, settings.gusts, settings.swirl];
            let has_ink = roof.sample(0.).is_some();
            let empty = Roof::flat(at[0] - 3. * pixel, 6. * pixel, at[1]);
            let flight = if matches!(motion, Motion::Drops | Motion::Rain | Motion::Snow) {
                Flight::new(
                    if has_ink { roof } else { &empty },
                    (index as f32 + a) / count as f32,
                    now,
                    life * 0.65,
                    pixel,
                    weather,
                    self.wind,
                    motion == Motion::Rain,
                    motion == Motion::Snow,
                )
            } else {
                None
            };
            let flight = flight.map(|mut flight| {
                flight.collides = has_ink;
                flight
            });
            self.list.push(Spark {
                at,
                velocity,
                born: now,
                life,
                colour: settings.colours.pick(colour, d),
                motion,
                phase: d * TAU,
                size: 0.7 + c * 1.3,
                pixel,
                trails: settings.trails,
                weather,
                flight,
                drift: vec![[0., 0.]],
                drift_velocity: [0., 0.],
            });
        }
        if self.list.len() > MOST {
            self.list.drain(..self.list.len() - MOST);
        }
        Some(selected)
    }
    pub fn live(&mut self, now: f64) -> Vec<Particle> {
        self.list
            .retain(|s| now.is_finite() && now >= s.born && (now - s.born) < f64::from(s.life));
        let mut samples = Vec::with_capacity(self.list.len() * 3);
        for s in &mut self.list {
            let t = (now - s.born) as f32;
            s.advance(t, self.wind);
            let impact = s.flight.as_ref().filter(|f| f.collides).map(|f| f.impact);
            if s.motion == Motion::Snow && impact.is_some_and(|impact| t >= impact) {
                continue;
            }
            if matches!(s.motion, Motion::Drops | Motion::Rain)
                && impact.is_some_and(|impact| t >= impact)
            {
                let impact = impact.unwrap();
                let age = t - impact;
                let at = s.position(impact);
                for i in 0..5 {
                    let angle = std::f32::consts::PI * (1.15 + i as f32 * 0.175);
                    let speed = (10.0 + s.phase) * s.pixel;
                    samples.push(Particle {
                        at: [
                            at[0] + angle.cos() * speed * age,
                            at[1] + angle.sin() * speed * age + 75.0 * s.pixel * age * age,
                        ],
                        fade: (age / (s.life - impact)).min(1.0),
                        colour: s.colour,
                        size: s.pixel * 0.3,
                        shape: Shape::Dot,
                        angle: 0.0,
                    });
                }
                continue;
            }
            for tail in 0..if s.trails && s.motion != Motion::Snow {
                3
            } else {
                1
            } {
                let delay = tail as f32 * 0.025;
                if t < delay {
                    continue;
                }
                samples.push(Particle {
                    at: s.position(t - delay),
                    fade: (t / s.life + tail as f32 * 0.22).min(1.0),
                    colour: s.colour,
                    size: s.pixel
                        * s.size
                        * match s.motion {
                            Motion::Snow => 1. / 7.,
                            Motion::Drops => 0.35,
                            Motion::Rain => 0.3,
                            _ => 1.,
                        }
                        * (1.0 - 0.18 * tail as f32)
                        * if s.motion == Motion::Fireflies {
                            1.0 + 0.3 * (s.phase + t * 8.0).sin()
                        } else {
                            1.0
                        },
                    shape: if tail != 0 {
                        Shape::Dot
                    } else {
                        match s.motion {
                            Motion::Burst => Shape::Star,
                            Motion::Drops => Shape::Drop,
                            Motion::Snow => Shape::Snowflake,
                            Motion::Rain => Shape::Streak,
                            Motion::Fireflies => Shape::Glow,
                            Motion::Bubbles => Shape::Ring,
                            _ => Shape::Dot,
                        }
                    },
                    angle: if s.motion == Motion::Rain {
                        let a = s.position((t - 0.016).max(0.));
                        let b = s.position((t + 0.016).min(s.life));
                        (b[1] - a[1]).atan2(b[0] - a[0])
                    } else {
                        s.phase + t * 1.5
                    },
                });
            }
        }
        samples
    }
    pub fn clear(&mut self) {
        self.list.clear();
    }
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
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
    fn wind_bends_every_motion_and_trails_without_depending_on_frame_rate() {
        for motion in Motion::ALL.into_iter().filter(|m| *m != Motion::Pen) {
            let make = |strength| {
                let mut sparks = Sparks {
                    list: Vec::new(),
                    seed: 42,
                    wind: Wind(42),
                    next_motion: 0,
                };
                sparks.spawn(
                    [100., 100.],
                    0xffffff,
                    10.,
                    2.,
                    Settings {
                        motion: motion.into(),
                        lifetime: 200,
                        wind: strength,
                        gusts: 100,
                        swirl: 100,
                        ..Default::default()
                    },
                );
                sparks
            };
            let mut low = make(100);
            let mut high = make(100);
            let mut skipped = make(100);
            let mut calm = make(0);
            for frame in 1..=6 {
                low.live(10. + frame as f64 / 12.);
            }
            for frame in 1..=60 {
                high.live(10. + frame as f64 / 120.);
            }
            let actual = low.live(10.5);
            assert_eq!(actual, high.live(10.5));
            assert_eq!(actual, skipped.live(10.5));
            assert_ne!(actual, calm.live(10.5), "wind must affect {motion:?}");
            if calm.list[0].flight.is_none() {
                assert_eq!(calm.list[0].position(0.5), calm.list[0].base_position(0.5));
            }
            let spark = &low.list[0];
            for (tail, particle) in actual[..3]
                .iter()
                .enumerate()
                .filter(|_| spark.flight.is_none())
            {
                assert_eq!(particle.at, spark.position(0.5 - tail as f32 * 0.025));
            }
            assert!(actual.iter().all(|p| p.at.iter().all(|v| v.is_finite())));
            assert!(low.list.iter().all(|s| s.drift.len() <= 98));
            let seed = low.wind.0;
            low.clear();
            assert_eq!(
                low.wind.0, seed,
                "clearing a burst must not restart the wind"
            );
            assert!(low.live(1000.).is_empty());
        }
    }

    #[test]
    fn pen_takes_its_own_turn_without_emitting_particles() {
        let mut sparks = Sparks::default();
        let mut settings = Settings {
            motion: Motion::Rain.into(),
            ..Default::default()
        };
        settings.motion.toggle(Motion::Pen);
        let roof = Roof::flat(10., 10., 100.);
        assert_eq!(
            sparks.spawn_on([10., 100.], &roof, 0xffffff, 0., 1., settings),
            Some(Motion::Rain)
        );
        let count = sparks.list.len();
        assert_eq!(
            sparks.spawn_on([20., 100.], &roof, 0xffffff, 0.1, 1., settings),
            Some(Motion::Pen)
        );
        assert_eq!(sparks.list.len(), count);
        assert_eq!(
            sparks.spawn_on([30., 100.], &roof, 0xffffff, 0.2, 1., settings),
            Some(Motion::Rain)
        );
        let stored = serde_json::to_string(&settings).unwrap();
        assert!(stored.contains("pen"));
        assert_eq!(serde_json::from_str::<Settings>(&stored).unwrap(), settings);
    }
    #[test]
    fn selected_motions_alternate_one_per_character_and_empty_selection_spawns_nothing() {
        let mut settings = Settings {
            motion: Motion::Fountain.into(),
            ..Settings::default()
        };
        settings.motion.toggle(Motion::Burst);
        let mut sparks = Sparks::default();
        for i in 0..8 {
            sparks.spawn([i as f32, 0.], 0xffffff, i as f64 * 0.01, 1., settings);
            let burst = &sparks.list[i * 7..(i + 1) * 7];
            let expected = if i % 2 == 0 {
                Motion::Fountain
            } else {
                Motion::Burst
            };
            assert!(burst.iter().all(|s| s.motion == expected));
        }
        for i in 0..100 {
            sparks.spawn([0., 0.], 0xffffff, i as f64 * 0.001, 1., settings);
        }
        assert_eq!(sparks.list.len(), MOST);
        settings.motion.toggle(Motion::Fountain);
        settings.motion.toggle(Motion::Burst);
        sparks.clear();
        sparks.spawn([0., 0.], 0xffffff, 1., 1., settings);
        assert!(sparks.is_empty());
    }
    #[test]
    fn saved_single_motion_migrates_and_multi_selection_roundtrips() {
        let old: Settings = serde_json::from_str(r#"{"motion":"orbit"}"#).unwrap();
        assert_eq!(old.motion.iter().collect::<Vec<_>>(), [Motion::Orbit]);
        let mut combined = old;
        combined.motion.toggle(Motion::Confetti);
        let saved = serde_json::to_string(&combined).unwrap();
        assert!(saved.contains(r#""motion":["orbit","confetti"]"#));
        assert_eq!(serde_json::from_str::<Settings>(&saved).unwrap(), combined);
        assert!(serde_json::from_str::<Settings>(r#"{"motion":["unknown"]}"#).is_err());
    }
    #[test]
    fn every_motion_is_bounded_varied_and_expires() {
        for motion in Motion::ALL.into_iter().filter(|m| *m != Motion::Pen) {
            let mut sparks = Sparks {
                list: Vec::new(),
                seed: 42,
                wind: Wind(42),
                next_motion: 0,
            };
            let settings = Settings {
                motion: motion.into(),
                ..Settings::default()
            };
            sparks.spawn([100.0, 50.0], 0xffaa00, 10.0, 2.0, settings);
            let start = sparks.live(10.0);
            let snow = sparks.list[0].motion == Motion::Snow;
            let count = if snow { 42 } else { 7 };
            assert_eq!(start.len(), count);
            assert!(start.iter().all(|s| s.fade == 0.));
            if sparks.list[0].flight.is_none() {
                assert!(start.iter().all(|s| s.at == [100., 50.]));
            } else {
                assert!(start.iter().all(|s| s.at[1] < 50.));
            }
            let soon = sparks.live(10.15);
            assert_eq!(soon.len(), count * if snow { 1 } else { 3 });
            assert!(soon.iter().any(|s| s.at[0] != 100.0));
            assert!(soon.iter().any(|s| s.colour != soon[0].colour));
            assert!(soon
                .iter()
                .all(|s| s.at.iter().all(|x| x.is_finite()) && s.fade <= 1.0));
            assert!(sparks.live(12.0).is_empty());
        }
    }
    #[test]
    fn fast_typing_keeps_newest_and_disabled_trails_cost_one_sample() {
        let mut sparks = Sparks::default();
        let settings = Settings {
            count: 16,
            colours: Colours::Theme,
            trails: false,
            ..Settings::default()
        };
        for i in 0..100 {
            sparks.spawn([0.0, 0.0], i, 0.0, 1.0, settings);
        }
        let live = sparks.live(0.1);
        assert_eq!(live.len(), MOST);
        assert!(live.iter().any(|s| s.colour == 99) && live.iter().all(|s| s.colour >= 85));
        sparks.clear();
        assert!(sparks.is_empty());
    }
    #[test]
    fn legacy_settings_migrate_and_extreme_parameters_are_clamped() {
        assert_eq!(
            serde_json::from_str::<Settings>("{}").unwrap(),
            Settings::default()
        );
        let s = Settings {
            count: 255,
            spread: 0,
            lifetime: 255,
            wind: 255,
            gusts: 255,
            swirl: 255,
            ..Settings::default()
        }
        .normalized();
        assert_eq!((s.count, s.spread, s.lifetime), (16, 25, 200));
        assert_eq!((s.wind, s.gusts, s.swirl), (100, 100, 100));
        assert_eq!(
            serde_json::from_str::<Settings>(&serde_json::to_string(&s).unwrap()).unwrap(),
            s
        );
    }
    #[test]
    fn weather_selection_roundtrips_above_eight_bits_and_drops_splash_after_impact() {
        let mut settings = Settings {
            motion: Motion::Drops.into(),
            wind: 0,
            count: 1,
            trails: false,
            ..Default::default()
        };
        for m in [
            Motion::Snow,
            Motion::Rain,
            Motion::Fireflies,
            Motion::Bubbles,
        ] {
            settings.motion.toggle(m);
        }
        let saved = serde_json::to_string(&settings).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&saved).unwrap(), settings);
        assert_eq!(settings.motion.iter().count(), 5);
        let mut sparks = Sparks::default();
        sparks.spawn([100., 100.], 0x66ccff, 10., 2., settings);
        let life = sparks.list[0].life;
        let falling = sparks.live(10. + f64::from(life) * 0.3);
        assert_eq!(falling.len(), 1);
        assert!(falling[0].at[1] < 100. && falling[0].shape == Shape::Drop);
        let impact_x = sparks.list[0].flight.as_ref().unwrap().landing[0];
        let splash = sparks.live(10. + f64::from(life) * 0.75);
        assert_eq!(splash.len(), 5);
        assert!(splash.iter().all(|p| p.shape == Shape::Dot));
        assert!(
            splash.iter().any(|p| p.at[0] < impact_x) && splash.iter().any(|p| p.at[0] > impact_x)
        );
        assert!(sparks.live(12.).is_empty());
    }
}
