//! The face of a stamp as a body of rubber: how high each place stands, and how it gives way
//! when a hand presses it on paper.
//!
//! Rubber is a bed of springs that pull each other down. A place carries what it is pressed in,
//! and sinks a little where its neighbours are loaded. So a thin line, with nothing beside it,
//! carries more than the middle of a broad face; a stamp held askew lifts one side; and if the
//! relief is shallow or the hand heavy, the ground between the letters comes down to the paper.
use crate::{
    plane::{rows, Plane},
    stamp::Stamp,
};

/// How much of its give is a place's own; the rest it shares with what is around.
const OWN: f32 = 0.6;
/// The body of rubber under the ground, in millimetres.
const BODY: f32 = 1.6;

/// What of a stamp stands where, a number for each point by rows.
#[derive(Clone, Copy, Debug)]
pub struct Face<'a> {
    /// 1 where it stands up, 0 where it is cut away.
    pub stands: &'a [f32],
    /// How much higher than the rest it is there, in millimetres: letters set by hand and the
    /// wheels of a numbering stamp are never quite level.
    pub lift: Option<&'a [f32]>,
    /// 1 where there is rubber at all. Without it nothing between the letters can touch.
    pub ground: Option<&'a [f32]>,
}
impl<'a> Face<'a> {
    /// All letters level, and nothing else.
    pub fn flat(stands: &'a [f32]) -> Self {
        Self {
            stands,
            lift: None,
            ground: None,
        }
    }
    pub(crate) fn fits(&self, count: usize) -> bool {
        let all = [Some(self.stands), self.lift, self.ground];
        all.into_iter().flatten().all(|v| v.len() == count)
    }
}
/// How a pressed stamp lies on the paper.
pub(crate) struct Squeeze {
    /// How many points of the face one number here stands for, in both ways.
    cell: usize,
    /// How far the paper would come into a level face there, in millimetres.
    reach: Plane,
    /// How far the rubber there is pulled down by what is around.
    sunk: Plane,
    /// What a millimetre of its own carries.
    stiff: f32,
}
impl Squeeze {
    fn read(&self, plane: &Plane, x: usize, y: usize) -> f32 {
        let at = |v: usize| (v as f32 + 0.5) / self.cell as f32 - 0.5;
        plane.between(at(x), at(y))
    }
    pub fn reach(&self, x: usize, y: usize) -> f32 {
        self.read(&self.reach, x, y)
    }
    /// What a place carries that stands `lift` higher than the rest. 1 is ordinary.
    pub fn load(&self, x: usize, y: usize, lift: f32) -> f32 {
        ((self.reach(x, y) + lift) * self.stiff).max(0.)
    }
}
/// The body of a stamp, to be looked at from any side.
pub struct Relief {
    /// How high each point is, in millimetres: 0 is the top of a level letter.
    pub high: Vec<f32>,
    /// Whether there is rubber.
    pub there: Vec<bool>,
    /// What each point carries while it is pressed; 1 is ordinary.
    pub load: Vec<f32>,
    /// Where nothing is.
    pub floor: f32,
}
impl Stamp {
    /// Lets the rubber find its rest under the hand.
    pub(crate) fn squeeze(
        &self,
        face: Face,
        width: usize,
        scale: f32,
        [left, top, right, foot]: [f32; 4],
    ) -> Squeeze {
        let height = face.stands.len() / width;
        let cell = (0.2 * scale).round().max(1.) as usize;
        let size = [width.div_ceil(cell), height.div_ceil(cell)];
        let plane = || Plane::new(size[0], size[1]);
        // How much of each cell stands, how high, and how much is ground.
        let (mut stands, mut lift, mut ground) = (plane(), plane(), plane());
        for y in 0..height {
            for x in 0..width {
                let (i, at) = (y * width + x, y / cell * size[0] + x / cell);
                let own = face.stands[i];
                stands.at[at] += own;
                lift.at[at] += own * face.lift.map_or(0., |l| l[i]);
                ground.at[at] += face.ground.map_or(0., |g| (g[i] - own).max(0.));
            }
        }
        let each = 1. / (cell * cell) as f32;
        for i in 0..stands.at.len() {
            lift.at[i] /= stands.at[i].max(1e-6);
            stands.at[i] *= each;
            ground.at[i] *= each;
        }
        let fine = scale / cell as f32;
        // The hand feels what it stands on, not what hangs lower.
        let tops = stands.at.iter().zip(&lift.at);
        let felt = tops.map(|(own, lift)| own * ((lift + 0.16) / 0.06).clamp(0., 1.));
        let area = felt.sum::<f32>() / (fine * fine);
        // On a large face people press harder, but not as much harder as it is larger.
        let force = self.press * area * (area.max(1.) / 250.).powf(-0.15) * fine * fine;
        let give = self.rubber.give;
        let stiff = 1. / (OWN * give);
        // What does not give way does not forgive a hand that leans, nor a table that is not flat.
        let lean = 0.75 * give.max(0.04);
        let mut askew = Plane::noise(
            size[0],
            size[1],
            (5. * fine).max(0.6),
            u64::from(self.seed) << 8 | 24,
        );
        askew.level(0., 0.006);
        for (i, v) in askew.at.iter_mut().enumerate() {
            let at = |v: usize, low: f32, high: f32| {
                2. * (v as f32 * cell as f32 - low) / (high - low).max(1.) - 1.
            };
            let (across, down) = (at(i % size[0], left, right), at(i / size[0], top, foot));
            *v += lean * (self.lean[0] * across + self.lean[1] * down);
        }
        let mut sunk = plane();
        let mut down = give;
        for _ in 0..28 {
            let (mut load, mut sum, mut firm) = (plane(), 0., 0.);
            for (i, out) in load.at.iter_mut().enumerate() {
                let reach = down + askew.at[i] - sunk.at[i];
                let mut touch = |share: f32, deep: f32| {
                    if share > 0. && deep > 0. {
                        *out += share * deep * stiff;
                        firm += share * stiff;
                    }
                };
                touch(stands.at[i], reach + lift.at[i]);
                touch(ground.at[i], reach - self.depth);
                sum += *out;
            }
            down += if firm > 0. {
                ((force - sum) / firm).clamp(-0.5, 0.5)
            } else {
                0.5 * give + 0.02
            };
            let mut wide = load.clone();
            load.blur((0.5 * fine).max(0.5));
            wide.blur((1.6 * fine).max(0.5));
            for ((s, a), b) in sunk.at.iter_mut().zip(&load.at).zip(&wide.at) {
                let pulled = (1. - OWN) * give * 0.5 * (a + b);
                *s += 0.6 * (pulled - *s);
            }
        }
        let mut reach = askew;
        for (r, s) in reach.at.iter_mut().zip(&sunk.at) {
            *r += down - s;
        }
        Squeeze {
            cell,
            reach,
            sunk,
            stiff,
        }
    }
    /// The stamp as a body, `scale` points to a millimetre, at rest or as the paper presses it.
    pub fn relief(
        &self,
        face: Face,
        width: usize,
        scale: f32,
        pressed: bool,
    ) -> Result<Relief, String> {
        self.check()?;
        let height = face.stands.len() / width.max(1);
        if width == 0 || face.stands.len() != width * height || !face.fits(width * height) {
            return Err("the face must be a full picture".into());
        }
        let noise = |sigma: f32, salt: u64| {
            let seed = u64::from(self.seed) << 8 | salt;
            let mut noise = Plane::noise(width, height, (sigma * scale).max(0.6), seed);
            noise.level(0., 1.);
            noise
        };
        let mut whole = Plane {
            width,
            height,
            at: face.stands.to_vec(),
        };
        self.crumble(&mut whole, scale, false, &noise);
        // How far each point is from the nearest edge, and to which letter a slope belongs.
        let outside = nearest(&whole.at, width, |v| v >= 0.5);
        let inside = nearest(&whole.at, width, |v| v < 0.5);
        let rough = noise(0.06, 31);
        let round = self.rubber.round + 0.07 * self.wear + 0.01;
        let lift = |i: usize| face.lift.map_or(0., |l| l[i]);
        let mut high = vec![0.; width * height];
        rows(&mut high, width, |y, row| {
            for (x, out) in row.iter_mut().enumerate() {
                let i = y * width + x;
                let far = |to: u32| {
                    let to = to as usize;
                    let (dx, dy) = (
                        (to % width) as f32 - x as f32,
                        (to / width) as f32 - y as f32,
                    );
                    dx.hypot(dy)
                };
                let own = whole.at[i];
                let ground = -self.depth
                    + self.rubber.grain
                        * (0.012 * rough.at[i] + 0.012 * (y as f32 / scale * 25.).sin());
                *out = if own >= 0.5 {
                    let deep = match inside[i] {
                        u32::MAX => f32::MAX,
                        to => (far(to) - 1. + own - whole.at[to as usize]).max(0.) / scale,
                    };
                    // The corner is a quarter of a circle.
                    let short = (round - deep).max(0.);
                    let worn = round - (round * round - short * short).max(0.).sqrt();
                    lift(i) - worn + 0.004 * self.rubber.grain * rough.at[i]
                } else {
                    match outside[i] {
                        u32::MAX => ground,
                        to => {
                            let out = (far(to) - whole.at[to as usize] + 0.5).max(0.) / scale;
                            (lift(to as usize) - round - 3.2 * out).max(ground)
                        }
                    }
                };
            }
        });
        let floor = -self.depth - BODY;
        let there: Vec<bool> = match face.ground {
            Some(ground) => ground
                .iter()
                .zip(face.stands)
                .map(|(g, s)| g.max(*s) >= 0.5)
                .collect(),
            None => vec![true; width * height],
        };
        let mut load = vec![0.; width * height];
        if let (true, Some(frame)) = (pressed, crate::stamp::frame(face.stands, width)) {
            let face = Face {
                stands: &whole.at,
                ..face
            };
            let rest = self.squeeze(face, width, scale, frame);
            for (i, (high, load)) in high.iter_mut().zip(&mut load).enumerate() {
                let (x, y) = (i % width, i / width);
                *load = rest.load(x, y, *high);
                *high = high.min(-rest.reach(x, y)) - rest.read(&rest.sunk, x, y);
            }
        }
        for (high, there) in high.iter_mut().zip(&there) {
            if !there {
                *high = floor;
            }
        }
        Ok(Relief {
            high,
            there,
            load,
            floor,
        })
    }
}
/// For each point the nearest one that is `meant`, or `u32::MAX` if there is none.
/// After Felzenszwalb and Huttenlocher: first down each column, then along each row.
fn nearest(all: &[f32], width: usize, meant: impl Fn(f32) -> bool) -> Vec<u32> {
    const NONE: u32 = u32::MAX;
    let height = all.len() / width;
    let mut column = vec![NONE; all.len()];
    for x in 0..width {
        let mut last = NONE;
        for y in 0..height {
            if meant(all[y * width + x]) {
                last = y as u32;
            }
            column[y * width + x] = last;
        }
        last = NONE;
        for y in (0..height).rev() {
            let at = y * width + x;
            if column[at] == y as u32 {
                last = y as u32;
            }
            let (above, below) = (column[at], last);
            let far = |to: u32| {
                if to == NONE {
                    u32::MAX
                } else {
                    to.abs_diff(y as u32)
                }
            };
            column[at] = if far(below) < far(above) {
                below
            } else {
                above
            };
        }
    }
    let mut out = vec![NONE; all.len()];
    rows(&mut out, width, |y, row| {
        let column = &column[y * width..][..width];
        let far = |x: usize| (column[x] as f32 - y as f32).powi(2);
        // The lowest of the bowls that stand on the points of this row.
        let mut bowls: Vec<(usize, f32)> = Vec::new();
        for x in (0..width).filter(|&x| column[x] != NONE) {
            let mut from = f32::NEG_INFINITY;
            while let Some(&(old, start)) = bowls.last() {
                let (a, b) = (old as f32, x as f32);
                from = ((far(x) + b * b) - (far(old) + a * a)) / (2. * (b - a));
                if from > start {
                    break;
                }
                bowls.pop();
                from = f32::NEG_INFINITY;
            }
            bowls.push((x, from));
        }
        let mut at = 0;
        for (x, out) in row.iter_mut().enumerate() {
            while at + 1 < bowls.len() && bowls[at + 1].1 <= x as f32 {
                at += 1;
            }
            if let Some(&(from, _)) = bowls.get(at) {
                *out = column[from] * width as u32 + from as u32;
            }
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rubber;

    const SCALE: f32 = 12.;
    const SIDE: usize = 240;
    /// A broad square to the left and a thin line to the right, on a plate of rubber.
    fn stands() -> Vec<f32> {
        let inside = |i: usize| {
            let (x, y) = (i % SIDE, i / SIDE);
            (20..120).contains(&x) && (70..170).contains(&y)
                || (200..204).contains(&x) && (40..200).contains(&y)
        };
        (0..SIDE * SIDE)
            .map(|i| f32::from(u8::from(inside(i))))
            .collect()
    }
    fn stamp() -> Stamp {
        Stamp {
            wear: 0.,
            dirt: 0.,
            ..Stamp::default()
        }
    }
    fn pressed(stamp: Stamp, stands: &[f32], lift: Option<&[f32]>) -> Relief {
        let ground = vec![1.; stands.len()];
        let face = Face {
            stands,
            lift,
            ground: Some(&ground),
        };
        stamp.relief(face, SIDE, SCALE, true).unwrap()
    }
    fn at(all: &[f32], x: usize, y: usize) -> f32 {
        all[y * SIDE + x]
    }
    #[test]
    fn the_nearest_point_is_the_nearest() {
        let all = stands();
        let found = nearest(&all, SIDE, |v| v > 0.5);
        for i in (0..all.len()).step_by(977) {
            let far = |to: usize| {
                let (dx, dy) = (
                    (to % SIDE).abs_diff(i % SIDE),
                    (to / SIDE).abs_diff(i / SIDE),
                );
                dx * dx + dy * dy
            };
            let least = (0..all.len()).filter(|&j| all[j] > 0.5).map(far).min();
            assert_eq!(Some(far(found[i] as usize)), least);
        }
    }
    #[test]
    fn a_thin_line_carries_more_than_a_broad_face() {
        let load = pressed(stamp(), &stands(), None).load;
        let (broad, thin) = (at(&load, 70, 120), at(&load, 202, 120));
        assert!(thin > 1.25 * broad && broad > 0.3, "{thin} {broad}");
    }
    #[test]
    fn what_is_pressed_is_what_it_carries() {
        let all = stands();
        for press in [0.5, 1., 2.] {
            let load = pressed(Stamp { press, ..stamp() }, &all, None).load;
            let sum: f32 = load.iter().sum();
            let area: f32 = all.iter().sum();
            let force = press * area * (area / SCALE / SCALE / 250.).powf(-0.15);
            assert!((sum / force - 1.).abs() < 0.12, "{press}: {sum} {force}");
        }
    }
    #[test]
    fn metal_does_not_forgive_a_hand_that_leans() {
        let share = |rubber: Rubber| {
            let leans = Stamp {
                rubber,
                lean: [0.6, 0.],
                ..stamp()
            };
            let load = pressed(leans, &stands(), None).load;
            at(&load, 26, 120) / at(&load, 114, 120).max(0.01)
        };
        assert!(share(Rubber::BRASS) < 0.6 * share(Rubber::LASER));
    }
    #[test]
    fn a_shallow_ground_comes_down_under_a_heavy_hand() {
        let ground = |depth: f32, press: f32| {
            let load = pressed(
                Stamp {
                    depth,
                    press,
                    ..stamp()
                },
                &stands(),
                None,
            )
            .load;
            at(&load, 160, 120)
        };
        assert_eq!(ground(0.6, 1.), 0.);
        assert!(ground(0.1, 2.) > 0.);
    }
    #[test]
    fn a_letter_that_stands_lower_carries_less() {
        let all = stands();
        let lift: Vec<f32> = (0..all.len())
            .map(|i| if i % SIDE > 150 { -0.08 } else { 0. })
            .collect();
        let level = at(&pressed(stamp(), &all, None).load, 202, 120);
        let low = at(&pressed(stamp(), &all, Some(&lift)).load, 202, 120);
        assert!(low < 0.6 * level, "{low} {level}");
    }
    #[test]
    fn at_rest_letters_stand_as_high_as_they_are_cut() {
        let all = stands();
        let body = stamp()
            .relief(Face::flat(&all), SIDE, SCALE, false)
            .unwrap();
        assert!(at(&body.high, 70, 120).abs() < 0.02);
        assert!((at(&body.high, 160, 20) + stamp().depth).abs() < 0.05);
    }
}
