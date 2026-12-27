//! What is printed on a page under handwriting, and how words keep to it.
use crate::noise;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Paper {
    #[default]
    Plain,
    Lines,
    Grid,
}
impl Paper {
    pub const ALL: [Self; 3] = [Self::Plain, Self::Lines, Self::Grid];
    pub fn name(self) -> &'static str {
        match self {
            Self::Plain => "Чистий",
            Self::Lines => "У лінійку",
            Self::Grid => "У клітинку",
        }
    }
    /// Whether rows stand as far apart as the paper says.
    pub fn sets_rows(self) -> bool {
        self != Self::Plain
    }
    /// How many printed lines there are to a row.
    pub fn rules(self) -> usize {
        match self {
            Self::Plain => 0,
            Self::Lines => 1,
            Self::Grid => 3,
        }
    }
    /// From one row to the next, in heights of a small letter, for a hand whose small letters
    /// take the share `x_height` of an em.
    ///
    /// A small letter is 5 mm high here. School notebooks in Ukraine have lines 6 to 9 mm
    /// apart, 9 mm for the first forms, and squares of 5 mm (ДСанПіН 5.5.6.084-02, table 5).
    /// On squares, two are for the letters and one is between the rows.
    pub fn pitch(self, x_height: f32) -> Option<f32> {
        /// The school hand, which fills its line best.
        const SCHOOL: f32 = 0.37;
        match self {
            Self::Plain => None,
            // Hands with small bodies have long tails, which would tangle with the next row,
            // so they write smaller between the same lines.
            Self::Lines => {
                Some((9. / 5. * (SCHOOL / x_height.max(0.1)).powi(2)).clamp(9. / 5., 3.))
            }
            Self::Grid => Some(3.),
        }
    }
}
/// How far above its line a word sits, in x-heights, `along` ems from its start. No hand puts
/// every word right on the line: most hang a little over it, some run into it, and a word may
/// climb or sink. `seed` is that of the word's first letter, so typing on moves nothing.
pub fn float(seed: u32, along: f32) -> f32 {
    let rise = 0.035 + 0.1 * noise(seed ^ 0x71);
    rise + 0.02 * noise(seed ^ 0x72) * along.min(6.)
}
