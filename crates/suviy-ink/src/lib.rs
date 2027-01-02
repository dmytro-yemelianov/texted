//! Writing as a matter of materials: a sheet with a relief of fibres, and tools that rub, press,
//! roll and flow over it.
//!
//! A [`Sheet`] remembers. Graphite sticks to the tops of its relief and fills it, a ball presses
//! a groove, so what comes later lies on what was there before; strokes must come in the order
//! they were written in. Lengths are in millimetres, with `y` down.
//!
//! The numbers are chosen by eye and not yet measured on real writing.
mod backing;
mod ballpoint;
mod eraser;
mod nib;
mod palm;
mod paper;
mod path;
mod pencil;
mod plane;
mod random;
mod relief;
mod stamp;
pub use backing::{Backing, Surface};
pub use ballpoint::{Ballpoint, Refill};
pub use eraser::Eraser;
pub use nib::{Ink, Nib, Point};
pub use palm::{Grip, Loose, Palm, Timed};
pub use paper::{Sheet, Stock};
pub use path::{Felt, Hand};
pub use pencil::Pencil;
pub use relief::{Face, Relief};
pub use stamp::{Rubber, Stamp};

/// One movement of a tool without lifting it: `x`, `y` and the width of its line there.
pub type Stroke = [[f32; 3]];
#[cfg(test)]
mod tests;
