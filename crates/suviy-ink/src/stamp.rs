//! A rubber stamp: a soft face with a film of ink on it is pressed on the sheet and lifted.
//!
//! Most of what tells a print of rubber from a drawing comes of three things. Where little rubber
//! stands, all the weight rests on little, so thin lines print whole while the middle of a broad
//! face hardly touches. Pressed ink flees to the edges: they grow and turn dark, and what is
//! between them is pale. And the film is never even, the less so the drier the pad.
use crate::{
    nib::{dry, Ink, Wet},
    paper::Sheet,
    pencil::disc,
    plane::{rows, Plane},
    random::Random,
    relief::Face,
};

/// What the face is made of.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rubber {
    /// How far its corners are rounded off, in millimetres.
    pub round: f32,
    /// How softly it follows the paper, from wood, 0, to sponge, 1.
    pub soft: f32,
    /// How many millimetres it gives way under an ordinary hand.
    pub give: f32,
    /// How uneven its surface is, from 0 to 1.
    pub grain: f32,
    /// How much ink it gives back, 1 as rubber does.
    pub gives: f32,
    pub colour: [u8; 3],
}
impl Rubber {
    /// Cut with a laser: sharp, with a fine grain.
    pub const LASER: Self = Self {
        round: 0.035,
        soft: 0.5,
        give: 0.12,
        grain: 0.45,
        gives: 1.,
        colour: [186, 104, 88],
    };
    /// Polymer hardened by light: smooth, and it takes water-based ink badly.
    pub const POLYMER: Self = Self {
        round: 0.055,
        soft: 0.65,
        give: 0.16,
        grain: 0.15,
        gives: 0.88,
        colour: [222, 186, 148],
    };
    /// Foam that holds the ink in itself, as in a stamp without a pad.
    pub const FLASH: Self = Self {
        round: 0.075,
        soft: 0.95,
        give: 0.35,
        grain: 0.3,
        gives: 1.1,
        colour: [92, 92, 100],
    };
    /// Cut by hand in linoleum.
    pub const LINO: Self = Self {
        round: 0.03,
        soft: 0.2,
        give: 0.05,
        grain: 0.9,
        gives: 0.95,
        colour: [132, 128, 112],
    };
    /// Brass, as old seals and postmarks are.
    pub const BRASS: Self = Self {
        round: 0.02,
        soft: 0.,
        give: 0.012,
        grain: 0.3,
        gives: 0.8,
        colour: [196, 164, 88],
    };
    pub const ALL: [(&'static str, Self); 5] = [
        ("laser", Self::LASER),
        ("polymer", Self::POLYMER),
        ("flash", Self::FLASH),
        ("lino", Self::LINO),
        ("brass", Self::BRASS),
    ];
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(n, _)| *n == name).map(|r| r.1)
    }
}
impl Ink {
    /// Of an ordinary pad: water, glycerine and dye.
    pub const PAD: Self = Self {
        colour: [44, 62, 148],
        dye: 0.82,
        thin: 0.45,
        edge: 0.45,
        shade: 0.5,
        sheen: 0.,
    };
    /// On alcohol, for glossy paper and plastic: dries at once, clear and even.
    pub const QUICK: Self = Self {
        colour: [52, 44, 140],
        dye: 0.95,
        thin: 0.75,
        edge: 0.25,
        shade: 0.3,
        sheen: 0.,
    };
    /// On oil, for metal faces: thick, dark and a little shiny.
    pub const OIL: Self = Self {
        colour: [34, 36, 46],
        dye: 1.25,
        thin: 0.12,
        edge: 0.12,
        shade: 0.3,
        sheen: 0.1,
    };
    /// With pigment, which lies on the paper and does not fade.
    pub const PIGMENT: Self = Self {
        colour: [150, 32, 40],
        dye: 1.15,
        thin: 0.05,
        edge: 0.2,
        shade: 0.25,
        sheen: 0.03,
    };
    /// Those for stamps.
    pub const PADS: [(&'static str, Self); 4] = [
        ("water", Self::PAD),
        ("quick", Self::QUICK),
        ("oil", Self::OIL),
        ("pigment", Self::PIGMENT),
    ];
}
/// A stamp in a hand.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Stamp {
    pub rubber: Rubber,
    pub ink: Ink,
    /// How much ink its face took: 1 from a good pad, less from a dry one or after other
    /// prints, up to 2 when it drips.
    pub film: f32,
    /// How hard it is pressed: 1 is ordinary.
    pub press: f32,
    /// Where the hand leans, across and down: from -1 to 1. The other side prints pale.
    pub lean: [f32; 2],
    /// How far it slid before it was lifted, in millimetres.
    pub slip: [f32; 2],
    /// How plainly it touched a second time as it was lifted, from 0 to 1.
    pub bounce: f32,
    /// How much of its face has crumbled away, from 0 to 1.
    pub wear: f32,
    /// Lint and old ink on it, from 0 to 1.
    pub dirt: f32,
    /// How deep the ground between the letters is cut, in millimetres.
    pub depth: f32,
    pub seed: u32,
}
impl Default for Stamp {
    fn default() -> Self {
        Self {
            rubber: Rubber::LASER,
            ink: Ink::PAD,
            film: 1.,
            press: 1.,
            lean: [0.; 2],
            slip: [0.; 2],
            bounce: 0.,
            wear: 0.1,
            dirt: 0.1,
            depth: 0.6,
            seed: 1,
        }
    }
}
fn ease(v: f32) -> f32 {
    let v = v.clamp(0., 1.);
    v * v * (3. - 2. * v)
}
impl Stamp {
    pub(crate) fn check(&self) -> Result<(), String> {
        let shares = [self.bounce, self.wear, self.dirt];
        let far = |v: f32| v.abs() <= 5.;
        if !(0.05..=2.).contains(&self.film)
            || !(0.2..=2.5).contains(&self.press)
            || !shares.iter().all(|s| (0. ..=1.).contains(s))
            || !self.lean.iter().all(|v| v.abs() <= 1.)
            || !(0.05..=3.).contains(&self.depth)
            || !self.slip.iter().all(|v| far(*v))
        {
            return Err("no hand can press a stamp like that".into());
        }
        Ok(())
    }
    /// Presses `face` on the sheet once. It has a number for each point of the sheet, by rows: 1
    /// where the rubber stands up and 0 where it is cut away, as the print will lie.
    pub fn press(&self, sheet: &mut Sheet, face: &[f32]) -> Result<(), String> {
        self.press_body(sheet, Face::flat(face))
    }
    /// The same for a face that is not level, or whose ground may touch.
    pub fn press_body(&self, sheet: &mut Sheet, body: Face) -> Result<(), String> {
        self.check()?;
        let face = body.stands;
        let [width, height] = sheet.size();
        if !body.fits(width * height) {
            return Err("the face must be as large as the sheet".into());
        }
        let Some(frame) = frame(face, width) else {
            return Ok(());
        };
        let wet = self.film(sheet, body, frame);
        let wet = self.lift(wet, sheet.scale);
        // Rubber hardly dents a sheet; metal does.
        let deep = 0.035 * self.press * (1.6 - 1.4 * self.rubber.soft);
        rows(&mut sheet.pressed.at, width, |y, row| {
            let face = &face[y * width..][..width];
            row.iter_mut()
                .zip(face)
                .for_each(|(p, f)| *p = p.max(deep * f));
        });
        let torn = Plane::new(width, height);
        dry(sheet, &Wet { ink: wet, torn }, self.ink);
        Ok(())
    }
    /// The ink that goes over to the paper, before it creeps.
    fn film(&self, sheet: &Sheet, body: Face, frame: [f32; 4]) -> Plane {
        let (scale, [width, height]) = (sheet.scale, sheet.size());
        let seed = u64::from(self.seed) << 8;
        let noise = |sigma: f32, salt: u64| {
            let mut noise = Plane::noise(width, height, (sigma * scale).max(0.6), seed | salt);
            noise.level(0., 1.);
            noise
        };
        let mut soft = Plane {
            width,
            height,
            at: body.stands.to_vec(),
        };
        self.crumble(&mut soft, scale, true, &noise);
        let rest = self.squeeze(
            Face {
                stands: &soft.at,
                ..body
            },
            width,
            scale,
            frame,
        );
        let mut near = soft.clone();
        let round = ((self.rubber.round + 0.05 * self.wear) * scale).max(0.45);
        // The edge of a letter is as high as the letter, and the ink there as little as it may be.
        let lift = body.lift.map(|lift| {
            let mut high = soft.clone();
            high.at.iter_mut().zip(lift).for_each(|(v, l)| *v *= l);
            high.blur(round);
            high
        });
        soft.blur(round);
        near.blur(0.4 * scale);
        let mut around = soft.clone();
        around.blur(0.11 * scale);
        let (fine, spots, clouds) = (noise(0.045, 21), noise(0.22, 22), noise(1.3, 23));
        // A dry film breaks up, a wet one closes.
        let broken = (1.35 - 0.75 * self.film).clamp(0.3, 1.25);
        let grain = self.rubber.grain;
        let mut wet = Plane::new(width, height);
        rows(&mut wet.at, width, |y, row| {
            for (x, out) in row.iter_mut().enumerate() {
                let at = y * width + x;
                let (soft, near) = (soft.at[at], near.at[at]);
                if soft < 0.98 && body.ground.is_some_and(|g| g[at] > 0.5) {
                    // The ground between the letters, where it comes down to the paper.
                    let rough = 0.02 * fine.at[at] + 0.02 * spots.at[at];
                    let load = rest.load(x, y, rough - self.depth);
                    *out = (1. - soft) * 0.55 * self.film * ease(load / 0.7);
                }
                if soft < 0.02 {
                    continue;
                }
                // Little rubber carries all the weight.
                let lift = lift.as_ref().map_or(0., |l| l.at[at] / soft);
                let press = rest.load(x, y, lift);
                let rests = press;
                // Hard faces touch only the hills of the paper.
                let hills = (sheet.relief.at[at] - 0.5) * (1.9 - 1.3 * self.rubber.soft);
                let pits = grain * (0.1 * fine.at[at] + 0.06 * spots.at[at]);
                let touch = ease((rests + hills + pits - 0.3) / 0.42);
                let fled = press * self.film;
                // Ink flees from the middle to the edge, and a little beyond.
                let grows = (0.2 * (fled - 0.5)).clamp(-0.1, 0.3);
                let cover = ease((soft - 0.5 + grows) / 0.34 + 0.5);
                let rim = (soft - around.at[at]).max(0.) * 2.;
                let middle = ((near - 0.55) / 0.45).clamp(0., 1.);
                let even =
                    1. + broken * (0.1 * fine.at[at] + 0.15 * spots.at[at] + 0.16 * clouds.at[at]);
                let film = self.film * self.rubber.gives * even.max(0.);
                let film =
                    film * (0.72 + 0.75 * fled.min(1.6) * rim - 0.2 * fled.min(1.5) * middle);
                *out = out.max(cover * touch * film);
            }
        });
        self.soil(&mut wet, &near, scale, [&fine, &spots], frame);
        wet
    }
    /// Takes away what has crumbled, most at the edges, and where lint lies if it does.
    pub(crate) fn crumble(
        &self,
        face: &mut Plane,
        scale: f32,
        lint: bool,
        noise: &dyn Fn(f32, u64) -> Plane,
    ) {
        let (width, height) = (face.width, face.height);
        if self.wear > 0. {
            let (chips, large) = (noise(0.07, 25), noise(0.3, 26));
            let mut inner = face.clone();
            inner.blur(0.1 * scale);
            rows(&mut face.at, width, |y, row| {
                for (x, v) in row.iter_mut().enumerate() {
                    let at = y * width + x;
                    let edge = (1. - inner.at[at]).clamp(0., 0.6);
                    let weak = 0.6 * chips.at[at] + 0.75 * large.at[at] + 2.2 * edge;
                    let lost = ease((weak - 4.1 + 3.5 * self.wear) * 1.6);
                    *v *= 1. - lost;
                }
            });
        }
        if !lint {
            return;
        }
        let mut chance = Random::new(u64::from(self.seed) << 8 | 27);
        let area = (width * height) as f32 / (scale * scale);
        let count = area * (0.002 + 0.03 * self.dirt * self.dirt);
        for _ in 0..(count + chance.share()) as usize {
            let (x, y) = (
                chance.within(0., width as f32),
                chance.within(0., height as f32),
            );
            let size = scale * (0.05 + 0.2 * chance.share() * chance.share());
            disc(width, height, x, y, size + 0.5, |at, dx, dy| {
                let bare = (size + 0.5 - dx.hypot(dy)).clamp(0., 1.);
                face.at[at] *= 1. - bare;
            });
        }
        // Hairs, thin and bent.
        for _ in 0..(area * 0.0016 * self.dirt + chance.share() * self.dirt) as usize {
            let (mut x, mut y) = (
                chance.within(0., width as f32),
                chance.within(0., height as f32),
            );
            let (mut way, bend) = (chance.within(0., 6.3), 0.035 * chance.normal());
            let half = (scale * chance.within(0.018, 0.035)).max(0.5);
            for _ in 0..(chance.within(1.5, 6.) * scale) as usize {
                way += (bend + 0.02 * chance.normal()) * 20. / scale;
                x += way.cos();
                y += way.sin();
                disc(width, height, x, y, half + 0.5, |at, dx, dy| {
                    let bare = (half + 0.5 - dx.hypot(dy)).clamp(0., 1.);
                    face.at[at] *= 1. - 0.9 * bare;
                });
            }
        }
    }
    /// What is cut away touches too where it is inky and pressed hard.
    fn soil(
        &self,
        wet: &mut Plane,
        near: &Plane,
        scale: f32,
        [fine, spots]: [&Plane; 2],
        [left, top, right, foot]: [f32; 4],
    ) {
        let much = self.dirt * self.press * self.film.sqrt();
        if much <= 0.05 {
            return;
        }
        let seed = u64::from(self.seed) << 8 | 28;
        let (width, height) = (wet.width, wet.height);
        let mut broad = Plane::noise(width, height, (1.6 * scale).max(0.6), seed);
        broad.level(0., 1.);
        rows(&mut wet.at, width, |y, row| {
            if (y as f32) < top || (y as f32) > foot {
                return;
            }
            for (x, out) in row.iter_mut().enumerate() {
                if (x as f32) < left || (x as f32) > right {
                    continue;
                }
                let at = y * width + x;
                let beside = (near.at[at] * 1.6).min(0.8);
                let lies = 0.75 * broad.at[at] + 0.3 * spots.at[at] + beside - 3. + 1.1 * much;
                // It touches only with its roughest points.
                let specks = ease(0.3 + 0.35 * fine.at[at] + 0.35 * spots.at[at]);
                *out = out.max(0.4 * ease(lies) * specks);
            }
        });
    }
    /// What becomes of the film as the stamp slides and comes off.
    fn lift(&self, wet: Plane, scale: f32) -> Plane {
        let (width, height) = (wet.width, wet.height);
        // The print as it would be elsewhere, between the points too.
        let moved = |x: usize, y: usize, [dx, dy]: [f32; 2]| {
            let (x, y) = (x as f32 - dx * scale, y as f32 - dy * scale);
            if x < 0. || y < 0. || x >= (width - 1) as f32 || y >= (height - 1) as f32 {
                return 0.;
            }
            let (at, across, down) = (y as usize * width + x as usize, x.fract(), y.fract());
            let row = |at: usize| wet.at[at] * (1. - across) + wet.at[at + 1] * across;
            row(at) * (1. - down) + row(at + width) * down
        };
        let mut out = wet.clone();
        let long = self.slip[0].hypot(self.slip[1]);
        if long * scale > 0.5 {
            // It wipes the ink along: a soft train, palest at its end.
            let steps = ((long * scale / 1.5).ceil() as usize).clamp(2, 60);
            let whole: f32 = (1..=steps)
                .map(|i| 1. - 0.7 * i as f32 / steps as f32)
                .sum();
            rows(&mut out.at, width, |y, row| {
                for (x, v) in row.iter_mut().enumerate() {
                    let mut train = 0.;
                    for i in 1..=steps {
                        let part = i as f32 / steps as f32;
                        train += (1. - 0.7 * part) * moved(x, y, self.slip.map(|v| v * part));
                    }
                    let train = 0.85 * train / whole;
                    *v = (*v * 0.94).max(train).max(0.55 * *v + 0.75 * train);
                }
            });
        }
        if self.bounce > 0. {
            let mut chance = Random::new(u64::from(self.seed) << 8 | 29);
            let (way, far) = (chance.within(0., 6.3), chance.within(0.35, 0.95));
            // Only one side touches again.
            let side = chance.within(0., 6.3);
            let share = 0.1 + 0.45 * self.bounce;
            rows(&mut out.at, width, |y, row| {
                let down = 2. * y as f32 / height as f32 - 1.;
                for (x, v) in row.iter_mut().enumerate() {
                    let across = 2. * x as f32 / width as f32 - 1.;
                    let near = ease(0.55 + 0.7 * (across * side.cos() + down * side.sin()));
                    let ghost = moved(x, y, [way.cos() * far, way.sin() * far]);
                    *v = v.max(share * near * ghost);
                }
            });
        }
        out
    }
}
/// The left, top, right and foot of what stands up.
pub(crate) fn frame(face: &[f32], width: usize) -> Option<[f32; 4]> {
    let mut all: Option<[usize; 4]> = None;
    for (y, row) in face.chunks_exact(width).enumerate() {
        let Some(left) = row.iter().position(|v| *v > 0.5) else {
            continue;
        };
        let right = row.iter().rposition(|v| *v > 0.5).unwrap_or(left);
        let old = all.unwrap_or([left, y, right, y]);
        all = Some([old[0].min(left), old[1], old[2].max(right), y]);
    }
    all.map(|f| f.map(|v| v as f32))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Stock;

    /// A broad bar above a thin line.
    fn printed(stamp: Stamp) -> (Vec<u8>, usize) {
        let mut sheet = Sheet::new(20., 12., 400., Stock::OFFICE, 1).unwrap();
        let [width, height] = sheet.size();
        let (w, h) = (width as f32, height as f32);
        let mut face = vec![0.; width * height];
        for (i, v) in face.iter_mut().enumerate() {
            let (x, y) = ((i % width) as f32 / w, (i / width) as f32 / h);
            let inside = (0.1..0.9).contains(&x);
            *v = f32::from(u8::from(
                inside && ((0.2..0.6).contains(&y) || (0.75..0.775).contains(&y)),
            ));
        }
        stamp.press(&mut sheet, &face).unwrap();
        (sheet.picture(), width)
    }
    /// How dark a part is, its sides given in shares of the sheet.
    fn dark((data, width): &(Vec<u8>, usize), [l, t, r, f]: [f32; 4]) -> f32 {
        let height = data.len() / 3 / width;
        let (w, h) = (*width as f32, height as f32);
        let (mut sum, mut count) = (0., 0.);
        for y in (t * h) as usize..(f * h) as usize {
            for x in (l * w) as usize..(r * w) as usize {
                sum += 255. - f32::from(data[(y * width + x) * 3]);
                count += 1.;
            }
        }
        sum / count
    }
    const BAR: [f32; 4] = [0.1, 0.2, 0.9, 0.6];
    fn clean() -> Stamp {
        Stamp {
            wear: 0.,
            dirt: 0.,
            ..Stamp::default()
        }
    }
    #[test]
    fn the_same_seed_gives_the_same_print() {
        let other = Stamp { seed: 2, ..clean() };
        assert_eq!(printed(clean()).0, printed(clean()).0);
        assert_ne!(printed(clean()).0, printed(other).0);
    }
    #[test]
    fn a_dry_or_worn_stamp_leaves_less() {
        let usual = dark(&printed(clean()), BAR);
        let dry = Stamp {
            film: 0.3,
            ..clean()
        };
        let worn = Stamp {
            wear: 0.9,
            ..clean()
        };
        assert!(dark(&printed(dry), BAR) < 0.7 * usual);
        // Thin lines crumble first.
        let line = [0.1, 0.752, 0.9, 0.772];
        let (worn, whole) = (dark(&printed(worn), line), dark(&printed(clean()), line));
        assert!(worn < 0.85 * whole, "{worn} {whole}");
    }
    #[test]
    fn ink_gathers_at_the_edge() {
        let print = printed(Stamp {
            film: 1.4,
            ..clean()
        });
        // A band of a quarter of a millimetre just inside the edge, and the middle.
        let edge = dark(&print, [0.2, 0.205, 0.8, 0.228]);
        let middle = dark(&print, [0.2, 0.35, 0.8, 0.45]);
        assert!(edge > 1.08 * middle, "{edge} {middle}");
    }
    #[test]
    fn the_side_the_hand_leans_on_is_darker() {
        let print = printed(Stamp {
            lean: [0.9, 0.],
            ..clean()
        });
        let (left, right) = (
            dark(&print, [0.1, 0.2, 0.3, 0.6]),
            dark(&print, [0.7, 0.2, 0.9, 0.6]),
        );
        assert!(right > 1.2 * left, "{left} {right}");
    }
    #[test]
    fn a_slip_leaves_a_train_on_one_side() {
        let print = printed(Stamp {
            slip: [0.8, 0.],
            ..clean()
        });
        let paper = dark(&print, [0., 0., 0.06, 1.]);
        assert!(dark(&print, [0.905, 0.25, 0.925, 0.55]) > paper + 20.);
        assert!(dark(&print, [0.07, 0.25, 0.09, 0.55]) < paper + 6.);
    }
    #[test]
    fn an_impossible_hand_or_face_is_refused() {
        let mut sheet = Sheet::new(20., 12., 300., Stock::OFFICE, 1).unwrap();
        let [width, height] = sheet.size();
        let face = vec![0.; width * height];
        assert!(clean().press(&mut sheet, &face[1..]).is_err());
        for press in [f32::NAN, 9.] {
            assert!(Stamp { press, ..clean() }.press(&mut sheet, &face).is_err());
        }
        // A bare face is no fault, and leaves the sheet as it was.
        let before = sheet.picture();
        clean().press(&mut sheet, &face).unwrap();
        assert_eq!(before, sheet.picture());
    }
}
