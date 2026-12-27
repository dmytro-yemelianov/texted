//! A ball that rolls a film of paste into the paper, and at times only slides.
use crate::{
    paper::Sheet,
    path::{Arm, Felt, Hand, Touch},
    pencil::disc,
    random::{hills, Random},
    Stroke,
};

/// How good a pen is and what paste it holds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Refill {
    /// From a pen that never fails, 0, to one that hardly writes, 1.
    pub faults: f32,
    /// How much paste the socket scrapes off and drops, from 0 to 1.
    pub clots: f32,
    /// How much colour the paste has: 1 is ordinary.
    pub rich: f32,
    pub sheen: f32,
}
impl Refill {
    /// A good pen with an oily, dark paste.
    pub const GOOD: Self = Self {
        faults: 0.03,
        clots: 0.12,
        rich: 1.25,
        sheen: 0.2,
    };
    pub const PLAIN: Self = Self {
        faults: 0.2,
        clots: 0.5,
        rich: 1.,
        sheen: 0.12,
    };
    /// A pen given away for nothing: pale, with blobs and gaps.
    pub const CHEAP: Self = Self {
        faults: 0.5,
        clots: 1.,
        rich: 0.72,
        sheen: 0.05,
    };
    /// A refill at its end.
    pub const DYING: Self = Self {
        faults: 0.95,
        clots: 0.25,
        rich: 0.6,
        sheen: 0.05,
    };
}
/// A ballpoint with the state of its ball.
#[derive(Clone, Debug)]
pub struct Ballpoint {
    colour: [u8; 3],
    refill: Refill,
    pub hand: Hand,
    /// What the hand did at each point of the strokes that are written next, for each stroke.
    /// Without it the tool makes that up from their shape.
    pub felt: Vec<Vec<Felt>>,
    seed: u32,
    chance: Random,
    /// Whether the ball turns, 1, or slides over the paper, 0.
    rolls: f32,
    /// How much paste is on the side of the ball that meets the paper.
    film: f32,
    /// Paste that gathered around the socket.
    clot: f32,
    /// How far the ball has turned, in radians, and where its dry patch is.
    turned: f32,
    bare: f32,
    /// How many times the ball slid, for tests and for the curious.
    pub slips: usize,
}
impl Ballpoint {
    pub fn new(colour: [u8; 3], refill: Refill, seed: u32) -> Self {
        let mut chance = Random::new(u64::from(seed) << 8 | 2);
        Self {
            colour,
            hand: Hand::default(),
            felt: Vec::new(),
            seed,
            refill: Refill {
                faults: refill.faults.clamp(0., 1.),
                ..refill
            },
            bare: chance.within(0., std::f32::consts::TAU),
            chance,
            rolls: 1.,
            film: 1.,
            clot: 0.,
            turned: 0.,
            slips: 0,
        }
    }
    /// Writes strokes in the order they come.
    pub fn write<'a>(&mut self, sheet: &mut Sheet, strokes: impl IntoIterator<Item = &'a Stroke>) {
        let layer = sheet.layer(self.colour, self.refill.sheen, 0.05);
        let mut arm = Arm::new(
            self.hand,
            self.seed,
            strokes,
            std::mem::take(&mut self.felt),
        );
        for at in 0..arm.len() {
            if !arm.stays(at) {
                // In the air the paste skins over and the ball stands still.
                self.film *= 1. - 0.25 * self.chance.share() - 0.45 * self.refill.faults;
                self.rolls = 1. - self.refill.faults * self.chance.share();
            }
            let hair = self.chance.within(0., 9.);
            for (i, touch) in arm.stroke(at, sheet.scale).into_iter().enumerate() {
                let hair = 0.25 * (hair + i as f32 / sheet.scale * 0.2).sin();
                self.roll(touch, hair, sheet, layer);
            }
        }
    }
    fn roll(&mut self, t: Touch, hair: f32, sheet: &mut Sheet, layer: usize) {
        let scale = sheet.scale;
        let step = 47. / scale;
        let give = sheet.give();
        // The ball sinks in, and then more of it touches.
        let half = t.half * (0.88 + 0.12 * t.lean) * (0.94 + 0.1 * give);
        let under = sheet.under.as_ref().map_or(0., |u| u.near(t.x, t.y));
        // Fingers leave grease on paper, and there the ball finds no hold.
        let place = [t.x, t.y].map(|v| v / scale / 1.3);
        let grease = (hills(sheet.seed ^ 0x6a, place[0], place[1]) * 3. - 1.4).clamp(0., 1.);
        let hold = t.press
            * (1. - 0.9 * grease * self.refill.faults.sqrt())
            * (0.6 + 0.8 * (sheet.relief.near(t.x, t.y) + 0.6 * under))
            // On something hard it finds less hold.
            * (0.85 + 0.25 * give);
        // A ball that turns keeps turning.
        let needs = 0.75 * self.refill.faults * (1.15 - 0.35 * self.rolls);
        let was = self.rolls;
        let ease = |rate: f32| 1. - (1. - rate).powf(step);
        self.rolls += (f32::from(hold > needs) - self.rolls) * ease(0.12);
        self.slips += usize::from(was >= 0.35 && self.rolls < 0.35);
        self.film += (self.rolls - self.film) * ease(0.07);
        self.turned += self.rolls / half.max(1.);
        // A dry patch comes round with the ball, until enough paste has covered it.
        let bare = ((self.turned + self.bare).cos() - 0.8).max(0.) * 5.;
        let paste = self.film * (1. - 0.8 * self.refill.faults * bare * (1.4 - self.film).min(1.));

        let ink = &mut sheet.layers[layer].plane;
        let (relief, pressed) = (&sheet.relief, &mut sheet.pressed);
        let full = 1.7 * self.refill.rich;
        // How far down the hollows it reaches: hardly, if the sheet cannot bend.
        let reach = (0.24 + 0.2 * give) * t.press;
        let sink = 0.42 * t.press * t.press.sqrt();
        let rate = 0.17 * t.press.sqrt() * step * paste * self.refill.rich;
        disc(ink.width, ink.height, t.x, t.y, half, |at, dx, dy| {
            let q = (1. - (dx * dx + dy * dy) / (half * half)).max(0.);
            let side = (dx * t.to[1] - dy * t.to[0]) / half;
            // The socket wipes a hair of the ball clean, and paste gathers at the edges.
            let wiped = (1. - ((side - hair) / 0.18).powi(2)).max(0.);
            let film = (0.62 + 0.38 * side * side) * (1. - 0.32 * wiped * wiped);
            let fill = ((relief.at[at] + under - 0.2 + reach * q) / 0.22).clamp(0., 1.);
            ink.at[at] += rate * film * fill * (1. - ink.at[at] / full).max(0.);
            pressed.at[at] = pressed.at[at].max(q * sink);
        });
        // What the socket scrapes off in a turn drops a little later.
        self.clot += t.turn * 0.45 * self.rolls * 1.5 * self.refill.clots;
        if self.clot > 1.6 && t.turn < 0.04 * step && self.chance.share() < 0.2 * step {
            self.clot = 0.;
            let small = (half * self.chance.within(0.28, 0.5)).max(0.8);
            let [x, y] = [t.x, t.y].map(|v| v + 0.35 * half * self.chance.normal());
            disc(ink.width, ink.height, x, y, small, |at, dx, dy| {
                ink.at[at] += 0.9 * (1. - (dx * dx + dy * dy) / (small * small)).max(0.);
            });
        }
    }
}
