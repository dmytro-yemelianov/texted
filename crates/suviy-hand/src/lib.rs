//! Suviy's handwriting engine.
//!
//! It turns characters into [`Writing`]s: the path of a pen with its pressure, in the order
//! a hand would move. Painting, animation and font export all start from the same strokes,
//! so they always show the same letter. Nothing here knows about the editor, draws a pixel
//! or has a clock.
//!
//! A letter depends only on what stands before it. Whatever needs the next character is a
//! separate connection, so typing never changes ink that is already on the page.
pub mod check;
mod cursive;
mod face;
mod folder;
pub mod hands;
pub mod own;
pub mod paper;
pub mod proof;
pub mod signs;
pub mod small;
mod tool;
pub use face::{curve, Context, Error, Face, Flourishes, Over, Source, Tone};
pub use paper::Paper;
pub use tool::Tool;

pub type Point = [f32; 2];
/// Points of a pen's path, each with its pressure as a share of the pen's radius.
pub type Stroke = Vec<(Point, f32)>;

/// How much wider the ink of a heavy hand is.
pub const HEAVY: f32 = 1.75;
/// The largest side of a writing, in pixels.
pub const LARGEST: f32 = 2048.;

/// How the pen is held and how hurried it is, each from 0 to 1.
///
/// Style belongs to one letter: joins meet between letters of any style, so the speed can
/// come from the rhythm of typing.
#[derive(Clone, Copy, Default, Debug)]
pub struct Style {
    /// How far the pen turns to its broad edge. Only faces with a round nib heed it.
    pub nib: f32,
    pub speed: f32,
}
impl Style {
    /// The style of a letter typed in a hurry, from 0 to 1. Speed typing never becomes a
    /// full scrawl.
    pub fn hurried(self, hurry: f32) -> Self {
        let speed = self.speed + (1. - self.speed) * hurry.powf(1.5) * 0.7;
        Self { speed, ..self }
    }
}

/// One layer of one written letter, in pixels from the corner of its own frame.
#[derive(Clone, Debug)]
pub struct Writing {
    pub strokes: Vec<Stroke>,
    /// Half the pen's width at a pressure of 1.
    pub radius: f32,
    /// The frame that holds all the ink.
    pub width: u32,
    pub height: u32,
    /// Top left corner of the letter's cell, from the frame's own corner. Slanted ink reaches
    /// beyond the cell, so the two differ.
    pub origin: Point,
    /// The width of the letter's cell.
    pub advance: f32,
    /// How long the pen takes at the ordinary pace.
    pub seconds: f64,
    /// Dots and breves, written once the word is done.
    pub mark: bool,
    /// The stroke towards the next letter.
    pub connection: bool,
    /// How the ink lies, if it is not even.
    pub tone: Option<Tone>,
}
/// What a layer is, apart from its ink.
struct Layer {
    advance: f32,
    seconds: f64,
    mark: bool,
    connection: bool,
}
impl Writing {
    /// Frames strokes given in pixels from the cell's corner. `edge` is the room ink of a
    /// given pressure needs; a `line` height cuts the frame to the letter's own line.
    fn frame(
        mut strokes: Vec<Stroke>,
        radius: f32,
        edge: impl Fn(f32) -> f32,
        line: Option<f32>,
        layer: Layer,
    ) -> Option<Self> {
        let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for (p, w) in strokes.iter().flatten() {
            let edge = edge(*w);
            bounds[0] = bounds[0].min(p[0] - edge);
            bounds[1] = bounds[1].min(p[1] - edge);
            bounds[2] = bounds[2].max(p[0] + edge);
            bounds[3] = bounds[3].max(p[1] + edge);
        }
        if let Some(line) = line {
            bounds[1] = bounds[1].max(0.);
            bounds[3] = bounds[3].min(line);
        }
        let (left, top) = (bounds[0].floor(), bounds[1].floor());
        let (width, height) = ((bounds[2] - left).ceil(), (bounds[3] - top).ceil());
        if !(1. ..=LARGEST).contains(&width) || !(1. ..=LARGEST).contains(&height) {
            return None;
        }
        for (p, _) in strokes.iter_mut().flatten() {
            p[0] -= left;
            p[1] -= top;
        }
        Some(Self {
            strokes,
            radius,
            width: width as u32,
            height: height as u32,
            origin: [-left, -top],
            advance: layer.advance,
            seconds: layer.seconds,
            mark: layer.mark,
            connection: layer.connection,
            tone: None,
        })
    }
    /// The same letter written with a heavy hand.
    pub fn pressed(self) -> Self {
        self.broad(HEAVY)
    }
    /// The same way of a pen `by` times as wide.
    pub fn broad(mut self, by: f32) -> Self {
        let widest = self
            .strokes
            .iter()
            .flatten()
            .fold(0., |w: f32, p| w.max(p.1));
        let room = (widest * self.radius * (by - 1.)).max(0.).ceil();
        self.widen(room, |w| w * by);
        self
    }
    /// Gives every point another pressure, and the frame `room` pixels more on each side.
    fn widen(&mut self, room: f32, width: impl Fn(f32) -> f32) {
        for (p, w) in self.strokes.iter_mut().flatten() {
            *p = p.map(|v| v + room);
            *w = width(*w);
        }
        self.origin = self.origin.map(|v| v + room);
        self.width += 2 * room as u32;
        self.height += 2 * room as u32;
    }
}

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}
/// Evenly spread over −1..1, and always the same for the same seed.
pub fn noise(seed: u32) -> f32 {
    hash(seed) as f32 / u32::MAX as f32 * 2. - 1.
}
