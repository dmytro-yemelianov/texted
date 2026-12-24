//! Proportional row metrics, independent of a font rasterizer or window backend.
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct Measurement {
    /// One x position per source scalar boundary, including the end boundary.
    pub carets: Arc<[f32]>,
    /// Boundaries at which wrapping may split a shaped run.
    pub breaks: Arc<[bool]>,
}
pub trait TextMeasurer {
    fn measure(&self, text: &str) -> Measurement;
    /// Conservative width for the bounded fallback used by exceptionally long lines.
    fn maximum_advance(&self) -> f32;
}
