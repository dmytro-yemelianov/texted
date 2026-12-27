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
    /// Measures a part of a document's line that starts at this line and column. What stands
    /// around it may change its widths.
    fn measure_at(&self, text: &str, _place: (usize, usize)) -> Measurement {
        self.measure(text)
    }
    /// Conservative width for the bounded fallback used by exceptionally long lines.
    fn maximum_advance(&self) -> f32;
}
