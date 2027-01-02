//! Ink that flows from a nib: it wets the paper, creeps along the fibres and dries. Paper and
//! nib change each other: wet fibres soften and rise, a point catches in them, a catch drops a
//! blot, and a nib that is not fed fast enough splits its line in two.
use crate::{
    paper::Sheet,
    path::{Arm, Felt, Hand, Touch},
    pencil::disc,
    plane::{rows, Plane},
    random::Random,
    Stroke,
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Ink {
    pub colour: [u8; 3],
    /// How dark a full line is; 1 is ordinary.
    pub dye: f32,
    /// How far it creeps, from paste, 0, to water, 1.
    pub thin: f32,
    /// How much of the dye gathers at the edge while it dries, from 0 to 1.
    pub edge: f32,
    /// How unevenly it lies where more or less of it flowed, from 0 to 1.
    pub shade: f32,
    pub sheen: f32,
}
impl Ink {
    /// Blue ink for schools: thin, clear, paler where the pen was quick.
    pub const SCHOOL: Self = Self {
        colour: [40, 58, 150],
        dye: 0.95,
        thin: 0.7,
        edge: 0.6,
        shade: 0.8,
        sheen: 0.,
    };
    /// Black ink with soot and shellac: thick, dark, shining, and it stays where it is.
    pub const INDIA: Self = Self {
        colour: [22, 21, 23],
        dye: 1.5,
        thin: 0.15,
        edge: 0.1,
        shade: 0.12,
        sheen: 0.45,
    };
    /// Iron-gall ink of old letters, browned by time.
    pub const GALL: Self = Self {
        colour: [70, 48, 36],
        dye: 1.1,
        thin: 0.5,
        edge: 0.45,
        shade: 1.,
        sheen: 0.05,
    };
    /// More water than dye.
    pub const WATERY: Self = Self {
        colour: [62, 88, 160],
        dye: 0.6,
        thin: 1.,
        edge: 1.,
        shade: 0.9,
        sheen: 0.,
    };
    pub const GEL: Self = Self {
        colour: [26, 30, 78],
        dye: 1.35,
        thin: 0.05,
        edge: 0.15,
        shade: 0.08,
        sheen: 0.15,
    };
    pub const ALL: [(&'static str, Self); 4] = [
        ("school", Self::SCHOOL),
        ("india", Self::INDIA),
        ("gall", Self::GALL),
        ("watery", Self::WATERY),
    ];
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(n, _)| *n == name).map(|i| i.1)
    }
}
/// How a nib is made and how it is fed.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Point {
    /// How fast ink comes; at 1 a broad quick line just stays whole.
    pub supply: f32,
    /// How easily it catches in paper, from a polished ball, 0, to a scratchy steel point, 1.
    pub sharp: f32,
    /// How far its halves spread when pressed, from a nail, 0, to a soft nib, 1.
    pub spring: f32,
}
impl Point {
    pub const GOOD: Self = Self {
        supply: 1.8,
        sharp: 0.08,
        spring: 0.8,
    };
    pub const PLAIN: Self = Self {
        supply: 1.3,
        sharp: 0.27,
        spring: 0.55,
    };
    pub const CHEAP: Self = Self {
        supply: 0.95,
        sharp: 0.5,
        spring: 0.35,
    };
    /// Nearly dry.
    pub const DYING: Self = Self {
        supply: 0.6,
        sharp: 0.35,
        spring: 0.5,
    };
    /// The ball of a gel pen gives ink evenly and catches nowhere.
    pub const GEL: Self = Self {
        supply: 9.,
        sharp: 0.,
        spring: 0.1,
    };
}
/// A nib with the ink in it.
#[derive(Clone, Debug)]
pub struct Nib {
    ink: Ink,
    point: Point,
    pub hand: Hand,
    /// What the hand did at each point of the strokes that are written next, for each stroke.
    /// Without it the tool makes that up from their shape.
    pub felt: Vec<Vec<Felt>>,
    seed: u32,
    chance: Random,
    /// Ink between the two halves of the point, from 0 to 1.
    film: f32,
    split: bool,
    /// How far the point is bent back by what it caught in.
    spring: f32,
    /// How long it still flies after it came free, and how far it was thrown aside, in points.
    flies: f32,
    aside: f32,
    /// A fibre that it drags along.
    lint: f32,
    /// How many times it caught, for tests and for the curious.
    pub catches: usize,
}
/// What strokes leave before it dries.
pub(crate) struct Wet {
    pub ink: Plane,
    /// How much the fibres are torn up.
    pub torn: Plane,
}
impl Nib {
    pub fn new(ink: Ink, point: Point, seed: u32) -> Self {
        Self {
            ink,
            point,
            hand: Hand::default(),
            felt: Vec::new(),
            seed,
            chance: Random::new(u64::from(seed) << 8 | 9),
            film: 1.,
            split: false,
            spring: 0.,
            flies: 0.,
            aside: 0.,
            lint: 0.,
            catches: 0,
        }
    }
    /// Writes strokes in the order they come and lets them dry together.
    pub fn write<'a>(&mut self, sheet: &mut Sheet, strokes: impl IntoIterator<Item = &'a Stroke>) {
        let [width, height] = sheet.size();
        let mut wet = Wet {
            ink: Plane::new(width, height),
            torn: Plane::new(width, height),
        };
        let mut arm = Arm::new(
            self.hand,
            self.seed,
            strokes,
            std::mem::take(&mut self.felt),
        );
        for at in 0..arm.len() {
            if !arm.stays(at) {
                // While the pen is in the air, ink catches up.
                self.film = (self.film + 0.25 * self.point.supply).min(1.);
                (self.split, self.spring, self.flies, self.aside) = (false, 0., 0., 0.);
            }
            for touch in arm.stroke(at, sheet.scale) {
                self.draw(touch, sheet, &mut wet);
            }
        }
        dry(sheet, &wet, self.ink);
    }
    fn draw(&mut self, mut t: Touch, sheet: &mut Sheet, wet: &mut Wet) {
        // The halves of the point spread under the hand; a ball has none.
        t.half *= t.lean.powf(0.5 * self.point.spring);
        let scale = sheet.scale;
        let step = 47. / scale;
        let (width, height) = (wet.ink.width, wet.ink.height);
        let thirst = sheet.stock.thirst;
        let soft = (wet.ink.near(t.x, t.y) * (0.4 + thirst) + wet.torn.near(t.x, t.y)).min(1.);
        // The way up pushes the point into the sheet, the way down drags it.
        let against = t.pushed();
        let ahead = [t.x + t.to[0] * 2., t.y + t.to[1] * 2.];
        let hill = (sheet.relief.near(ahead[0], ahead[1]) - sheet.relief.near(t.x, t.y)).max(0.);
        let rub = (0.25 + 5. * hill + 1.1 * soft) * (0.35 + against) * self.point.sharp;
        // It digs into a sheet that gives way, the more the harder it is pressed.
        let rub = rub * (0.8 + 0.33 * sheet.give()) * (0.6 + 0.4 * t.lean);
        let keep = 0.93f32.powf(step);
        self.spring = self.spring * keep + rub * (1. - keep);
        self.flies = (self.flies - step).max(0.);
        if self.flies == 0. && self.spring > 0.42 && self.chance.share() < 0.02 * step {
            self.slip(t, scale, wet);
        }
        self.aside *= 0.86f32.powf(step);
        let at = [t.x - t.to[1] * self.aside, t.y + t.to[0] * self.aside];

        // Broad and quick lines take more ink than thin and slow ones.
        let taken = 0.0042 * t.half * step * t.speed.max(0.2) * 0.8;
        self.film = (self.film + (0.02 * self.point.supply - taken) * step).clamp(0., 1.);
        // Once broken, the film needs more ink to close again.
        self.split = self.film < if self.split { 0.3 } else { 0.16 };
        let half = (t.half * (1. + 0.25 * self.lint)).max(0.6);
        self.lint *= 0.997f32.powf(step);
        if self.flies > 5. {
            return;
        }
        let flow = (0.5 / t.speed.max(0.05).powf(0.55)).clamp(0.6, 1.7);
        let flow = (1. + (flow - 1.) * self.ink.shade) * (0.45 + 0.55 * (1.6 * self.film).min(1.));
        let bare = self.split.then_some(self.film);
        let sink = 0.2 * t.press * t.press.sqrt() * (0.6 + 0.8 * self.point.sharp);
        let tears = 0.004 * thirst * (1. + 2. * soft) * t.press * step;
        disc(width, height, at[0], at[1], half + 0.5, |i, dx, dy| {
            let mut cover = (half + 0.5 - dx.hypot(dy)).clamp(0., 1.);
            if let Some(film) = bare {
                // Only the edges of the two halves still write, and here and there a hill of
                // the paper reaches the ink between them.
                let side = ((dx * t.to[1] - dy * t.to[0]) / half).abs();
                let hills = (sheet.relief.at[i] - 0.45 - 0.6 * (0.3 - film)).max(0.) * 5.;
                cover *= ((side - 0.5) * 5. + hills).clamp(0., 1.);
            }
            wet.ink.at[i] = wet.ink.at[i].max(cover * flow);
            wet.torn.at[i] = (wet.torn.at[i] + cover * tears).min(1.);
            // Its two halves leave a groove each.
            let side = ((dx * t.to[1] - dy * t.to[0]) / half).abs();
            let groove = cover * sink * (0.45 + 0.55 * side);
            sheet.pressed.at[i] = sheet.pressed.at[i].max(groove);
        });
    }
    /// The point comes free: it drops a blot, flicks ink ahead and jumps.
    fn slip(&mut self, t: Touch, scale: f32, wet: &mut Wet) {
        let (width, height) = (wet.ink.width, wet.ink.height);
        let chance = &mut self.chance;
        self.catches += 1;
        self.spring = 0.;
        self.flies = chance.within(9., 20.);
        let side = if chance.share() < 0.5 { -1. } else { 1. };
        self.aside = side * t.half * chance.within(0.3, 0.7);
        self.lint = (self.lint + 0.35).min(1.);
        let blot = t.half * 1.3;
        disc(width, height, t.x, t.y, blot, |i, dx, dy| {
            let cover = (blot - dx.hypot(dy)).clamp(0., 1.);
            wet.ink.at[i] += 0.6 * cover;
            wet.torn.at[i] = (wet.torn.at[i] + 0.5 * cover).min(1.);
        });
        let way = t.to[1].atan2(t.to[0]);
        for _ in 0..3 + (5. * chance.share()) as usize {
            let far = t.half * 1.4 - 0.7 * scale * (1. - chance.share()).max(1e-3).ln();
            let way = way + 0.45 * chance.normal();
            let (x, y) = (t.x + far * way.cos(), t.y + far * way.sin());
            let drop = (scale * chance.within(0.012, 0.045)).max(0.6);
            disc(width, height, x, y, drop + 0.5, |i, dx, dy| {
                let cover = (drop + 0.5 - dx.hypot(dy)).clamp(0., 1.);
                wet.ink.at[i] = wet.ink.at[i].max(0.8 * cover);
            });
        }
    }
}
/// Lets the ink creep and dry into the sheet.
///
/// The sheet is worked in bands, each with some rows of its neighbours around it. Ink creeps
/// less far than that, so the bands fit together.
pub(crate) fn dry(sheet: &mut Sheet, wet: &Wet, ink: Ink) {
    const BAND: usize = 256;
    const EDGE: usize = 48;
    let [width, height] = sheet.size();
    let layer = sheet.layer(ink.colour, ink.sheen, 0.02);
    let (scale, thirst) = (sheet.scale, sheet.stock.thirst);
    let relief = &sheet.relief;
    let mut dried = vec![0f32; width * height.next_multiple_of(BAND)];
    rows(&mut dried, width * BAND, |band, out| {
        let top = (band * BAND).saturating_sub(EDGE);
        let foot = ((band + 1) * BAND + EDGE).min(height);
        let part = |plane: &Plane| Plane {
            width,
            height: foot - top,
            at: plane.at[top * width..foot * width].to_vec(),
        };
        let wet = part(&wet.ink);
        if wet.at.iter().all(|v| *v <= 0.) {
            return;
        }
        let made = creep(wet, &part(relief), ink, thirst, scale);
        let from = (band * BAND - top) * width;
        let long = made.at.len().saturating_sub(from).min(out.len());
        out[..long].copy_from_slice(&made.at[from..from + long]);
    });
    dried.truncate(width * height);
    let dried = Plane {
        width,
        height,
        at: dried,
    };
    sheet.layers[layer].plane.add(&dried);
    // Torn fibres stay up, and the next line will feel them.
    let seed = u64::from(sheet.seed) << 8 | 12;
    rows(&mut sheet.relief.at, width, |y, row| {
        let torn = &wet.torn.at[y * width..][..width];
        let mut chance = Random::of(seed, y as u64);
        for (v, torn) in row.iter_mut().zip(torn).filter(|(_, t)| **t > 0.) {
            *v += 0.12 * torn * chance.normal();
        }
    });
}
/// How dark each point is once the ink has crept along the fibres and dried.
pub(crate) fn creep(mut wet: Plane, relief: &Plane, ink: Ink, thirst: f32, scale: f32) -> Plane {
    /// Columns that are worked or left out together.
    const BLOCK: usize = 32;
    let (width, height) = (wet.width, wet.height);
    let fine = scale / 47.;
    // Ink creeps as far on a coarse sheet as on a fine one, in fewer steps.
    let steps = (12. + 110. * thirst * ink.thin) * fine * fine;
    let steps = steps.ceil() as usize;
    let near = |x: usize, y: usize| {
        let x = (x.saturating_sub(1), (x + 1).min(width - 1));
        let y = (y.saturating_sub(1), (y + 1).min(height - 1));
        (x, y)
    };
    let blocks = width.div_ceil(BLOCK);
    let mut busy = vec![false; blocks * height.div_ceil(BLOCK)];
    for (at, _) in wet.at.iter().enumerate().filter(|(_, v)| **v > 0.) {
        let (i, j) = (at % width / BLOCK, at / width / BLOCK);
        for j in j.saturating_sub(1)..(j + 2).min(height.div_ceil(BLOCK)) {
            for i in i.saturating_sub(1)..(i + 2).min(blocks) {
                busy[j * blocks + i] = true;
            }
        }
    }
    let spans = |y: usize| {
        let row = &busy[y / BLOCK * blocks..][..blocks];
        row.iter()
            .enumerate()
            .filter(|(_, b)| **b)
            .map(|(i, _)| i * BLOCK..((i + 1) * BLOCK).min(width))
    };
    // How much a point keeps to itself, and how easily it gives along x and along y.
    let mut keeps = Plane::new(width, height);
    let mut gives = Plane::new(width, height);
    for y in 0..height {
        for x in spans(y).flatten() {
            let at = y * width + x;
            let ((left, right), (above, below)) = near(x, y);
            let across = relief.at[y * width + right] - relief.at[y * width + left];
            let down = relief.at[below * width + x] - relief.at[above * width + x];
            let (a, b) = (across * across, down * down);
            // Fibres run across the slope of their sides.
            gives.at[at] = 0.45 * (b - a) / (a + b + 1e-6);
            // Loose fibres are wicks; on paper with size, ink only settles into hollows.
            let high = (relief.at[at] - 0.5).clamp(-0.4, 0.4);
            let sized = 0.4 + 0.5 * high;
            let loose = 0.17 - 0.5 * high;
            keeps.at[at] = (sized + (loose - sized) * thirst).max(0.04);
        }
    }
    let mut dye = wet.clone();
    let (mut new_wet, mut new_dye) = (wet.clone(), dye.clone());
    let rate = 0.1 * (0.3 + 0.7 * ink.thin);
    // What goes from one point to a neighbour, along x if `way` is 1 and along y if it is -1.
    let goes = |wet: &Plane, from: usize, to: usize, way: f32| {
        let (a, b) = (wet.at[from], wet.at[to]);
        let free = a - keeps.at[from];
        if free <= 0. || b >= a {
            return 0.;
        }
        rate * free * (0.55 + way * gives.at[from]).max(0.05)
    };
    for _ in 0..steps {
        for y in 0..height {
            for x in spans(y).flatten() {
                let at = y * width + x;
                let ((left, right), (above, below)) = near(x, y);
                let (mut w, mut d) = (wet.at[at], dye.at[at]);
                let own = d / w.max(1e-6);
                let row = y * width;
                for (other, way) in [
                    (row + left, 1.),
                    (row + right, 1.),
                    (above * width + x, -1.),
                    (below * width + x, -1.),
                ] {
                    if other == at {
                        continue;
                    }
                    let out = goes(&wet, at, other, way);
                    if out > 0. {
                        w -= out;
                        d -= out * own;
                        continue;
                    }
                    let into = goes(&wet, other, at, way);
                    if into > 0. {
                        w += into;
                        d += into * dye.at[other] / wet.at[other].max(1e-6);
                    }
                }
                new_wet.at[at] = w;
                new_dye.at[at] = d;
            }
        }
        std::mem::swap(&mut wet, &mut new_wet);
        std::mem::swap(&mut dye, &mut new_dye);
    }
    // It dries from the edge, and what flows there leaves its dye.
    let mut inside = Plane::new(width, height);
    for y in 0..height {
        for x in spans(y).flatten() {
            let at = y * width + x;
            inside.at[at] = ((wet.at[at] - 0.08) / 0.09).clamp(0., 1.);
        }
    }
    let mut around = inside.clone();
    around.smooth(0.055 * scale, false);
    for y in 0..height {
        for x in spans(y).flatten() {
            let at = y * width + x;
            let edge = 2.6 * ink.edge * (1. - 0.6 * thirst) * (inside.at[at] - around.at[at]);
            // A thick layer is not much darker than a full one.
            let full = 1.6 * ink.dye;
            let dark = dye.at[at] * inside.at[at] * ink.dye * (1. - 0.2 * ink.edge + edge.max(0.));
            new_dye.at[at] = full * (1. - (-dark / full).exp()) * 1.2;
        }
    }
    new_dye
}
