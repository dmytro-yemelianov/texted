//! Graphite: the tops of the relief plane it off the lead, and the hollows stay white.
use crate::{
    paper::Sheet,
    path::{Arm, Felt, Hand, Touch, SLANT},
    plane::Plane,
    random::Random,
    Stroke,
};

/// A pencil with what its writing has done to it.
#[derive(Clone, Debug)]
pub struct Pencil {
    pub(crate) soft: f32,
    /// Clay and sand in a cheap lead, from 0 to 1.
    grit: f32,
    pub hand: Hand,
    /// What the hand did at each point of the strokes that are written next, for each stroke.
    /// Without it the tool makes that up from their shape.
    pub felt: Vec<Vec<Felt>>,
    chance: Random,
    /// How long a grain of sand goes on scratching, in points, and where on the lead it sits.
    scratch: [f32; 2],
    colour: [u8; 3],
    /// How blunt the lead is, from 0 to 1.
    pub(crate) blunt: f32,
}
impl Pencil {
    pub const GRAPHITE: [u8; 3] = [54, 54, 60];

    /// `soft` goes from 0 for a 2H to 1 for a 6B, `grit` from a good lead, 0, to one that
    /// scratches, 1.
    pub fn new(soft: f32, grit: f32, colour: [u8; 3]) -> Self {
        Self {
            soft: soft.clamp(0., 1.),
            grit: grit.clamp(0., 1.),
            hand: Hand::default(),
            felt: Vec::new(),
            chance: Random::new(4),
            scratch: [0.; 2],
            colour,
            blunt: 0.,
        }
    }
    /// Writes strokes in the order they come.
    pub fn write<'a>(&mut self, sheet: &mut Sheet, strokes: impl IntoIterator<Item = &'a Stroke>) {
        let layer = sheet.layer(self.colour, 0.2 + 0.5 * self.soft, 1. - 0.35 * self.soft);
        // A lead is far broader than a fibre: it rests on several and feels only their hills.
        let mut felt = sheet.relief.clone();
        felt.blur((0.013 * sheet.scale).max(0.4));
        felt.level(0.5, sheet.stock.spread());
        if let Some(under) = &sheet.under {
            felt.add(under);
        }
        let give = sheet.backing.give.min(1.5);
        let (ink, pressed) = (&mut sheet.layers[layer].plane, &mut sheet.pressed);
        let mut arm = Arm::new(
            self.hand,
            sheet.seed,
            strokes,
            std::mem::take(&mut self.felt),
        );
        for at in 0..arm.len() {
            for touch in arm.stroke(at, sheet.scale) {
                self.rub(touch, &mut felt, ink, pressed, sheet.scale, give);
            }
        }
    }
    fn rub(
        &mut self,
        t: Touch,
        felt: &mut Plane,
        ink: &mut Plane,
        pressed: &mut Plane,
        scale: f32,
        give: f32,
    ) {
        // A soft lead is crushed broad under a heavy hand.
        let crushed = 1. + (0.12 + 0.2 * self.soft) * (t.lean - 1.);
        // A lead that lies lower touches with more of its side.
        let low = 1. + 1.2 * (t.slant[0].hypot(t.slant[1]) - SLANT);
        let half = t.half * (1. + 0.14 * self.blunt) * crushed.max(0.6) * low.clamp(0.7, 1.5);
        // One place of the tool is a point further than the last, whatever a point is.
        let step = 47. / scale;
        // The most a hollow holds, and how much rubs off at once.
        let full = 0.7 + 0.85 * self.soft;
        let rate = (0.11 + 0.17 * self.soft) * step;
        // The way up is lighter, but a lead rests on the paper by its own weight too.
        let deep = (0.42 + 0.22 * self.soft) * (0.4 + 0.6 * t.press) * (0.88 + 0.12 * give);
        // A hard lead cuts deeper into the sheet than a soft one.
        let sink = (0.3 - 0.14 * self.soft) * t.press * t.press.sqrt();
        // A grain of sand scratches a pale hair until it breaks out; then a crumb of graphite
        // is left behind.
        self.scratch[0] -= 1.;
        let mut crumb = 1.;
        if self.scratch[0] < 0. && self.chance.share() < 0.012 * self.grit * step {
            let long = self.chance.within(0.3, 2.) * scale;
            self.scratch = [long, self.chance.within(-0.7, 0.7)];
        } else if (0. ..1.).contains(&self.scratch[0]) {
            crumb = 6.;
        }
        let scratch = (self.scratch[0] >= 1.).then_some(self.scratch[1]);
        let mut lost = 0.;
        disc(ink.width, ink.height, t.x, t.y, half, |at, dx, dy| {
            let q = (1. - (dx * dx + dy * dy) / (half * half)).max(0.).sqrt();
            // How far down into the relief the lead reaches here.
            let reach = 0.80 - deep * q;
            let touch = ((felt.at[at] - reach) / 0.5).clamp(0., 1.);
            let side = (dx * t.to[1] - dy * t.to[0]) / half;
            let bare = scratch.is_some_and(|s| (side - s).abs() < 0.16);
            let rate = if bare { 0.15 * rate } else { crumb * rate };
            let add = rate * touch * (1. - ink.at[at] / full).max(0.);
            ink.at[at] += add;
            // What was rubbed flat takes less the next time.
            felt.at[at] -= 0.08 * add;
            lost += add;
            pressed.at[at] = pressed.at[at].max(q * sink);
        });
        self.blunt = (self.blunt + lost * step * step * (1. + self.soft) * 1e-6).min(1.);
    }
}
/// Calls `each` for the points inside a circle with their place in a plane and their distance
/// from its middle.
pub(crate) fn disc(
    width: usize,
    height: usize,
    x: f32,
    y: f32,
    half: f32,
    mut each: impl FnMut(usize, f32, f32),
) {
    let range = |middle: f32, most: usize| {
        let from = (middle - half - 0.5).ceil().max(0.) as usize;
        let to = (middle + half + 0.5).floor().max(-1.) + 1.;
        from.min(most)..(to as usize).min(most)
    };
    for j in range(y, height) {
        let dy = j as f32 + 0.5 - y;
        for i in range(x, width) {
            let dx = i as f32 + 0.5 - x;
            if dx * dx + dy * dy <= half * half {
                each(j * width + i, dx, dy);
            }
        }
    }
}
