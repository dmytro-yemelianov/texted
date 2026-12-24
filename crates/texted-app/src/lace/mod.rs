//! The lace layer: a document's letters joined by connecting strokes.
//!
//! Window-independent. Glyphs are modelled as lines and arcs in model units
//! (x-height 8, y up); [`connectors`] finds where a stroke may continue out of a
//! letter, and later modules turn those into ligatures between neighbours.

pub mod archive;
pub mod connectors;
pub mod geom;
pub mod layer;
pub mod ligatures;
#[cfg(test)]
pub mod model_font;
pub mod ornaments;
pub mod service;
pub mod sparks;
pub mod sprite;
pub mod style;
pub mod table;
pub mod vectorize;
