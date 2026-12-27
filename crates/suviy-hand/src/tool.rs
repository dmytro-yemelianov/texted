//! What a hand holds: its face's own pen, a ballpoint, a gel pen or a pencil.
//!
//! A tool changes how wide the line is and how the ink lies, never where the pen goes.
use crate::{face::Coat, Tone, Writing};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug, Serialize, Deserialize)]
pub enum Tool {
    /// The pen the face was made with.
    #[default]
    #[serde(rename = "pen")]
    Pen,
    #[serde(rename = "ballpoint")]
    Ballpoint,
    #[serde(rename = "gel")]
    Gel,
    #[serde(rename = "pencil_2h")]
    Pencil2H,
    #[serde(rename = "pencil_hb")]
    PencilHB,
    #[serde(rename = "pencil_2b")]
    Pencil2B,
    #[serde(rename = "pencil_6b")]
    Pencil6B,
}
/// Half the width of an ordinary line, in x-heights.
const ORDINARY: f32 = 0.04;
impl Tool {
    pub const ALL: [Self; 7] = [
        Self::Pen,
        Self::Ballpoint,
        Self::Gel,
        Self::Pencil2H,
        Self::PencilHB,
        Self::Pencil2B,
        Self::Pencil6B,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Pen => "Перо",
            Self::Ballpoint => "Кулькова ручка",
            Self::Gel => "Гелева ручка",
            Self::Pencil2H => "Олівець 2H",
            Self::PencilHB => "Олівець HB",
            Self::Pencil2B => "Олівець 2B",
            Self::Pencil6B => "Олівець 6B",
        }
    }
    /// Half the width of its ordinary line in x-heights, and how much of the face's own
    /// thick and thin is left: 0 is an even line.
    fn line(self) -> Option<[f32; 2]> {
        Some(match self {
            Self::Pen => return None,
            Self::Ballpoint => [0.036, 0.18],
            Self::Gel => [0.052, 0.08],
            Self::Pencil2H => [0.032, 0.2],
            Self::PencilHB => [0.04, 0.3],
            Self::Pencil2B => [0.05, 0.4],
            Self::Pencil6B => [0.068, 0.5],
        })
    }
    /// Half the width this tool gives a line that is `own` wide by the face's pen, both in
    /// x-heights.
    pub fn half(self, own: f32) -> f32 {
        self.line().map_or(own, |[half, contrast]| {
            half * (own / ORDINARY).max(0.05).powf(contrast)
        })
    }
    fn coat(self) -> Option<Coat> {
        let graphite = |dark, tooth| Some(Coat::Graphite { dark, tooth });
        match self {
            // Gel covers the paper evenly.
            Self::Pen | Self::Gel => None,
            Self::Ballpoint => Some(Coat::Paste),
            Self::Pencil2H => graphite(0.7, 0.35),
            Self::PencilHB => graphite(0.82, 0.45),
            Self::Pencil2B => graphite(0.93, 0.52),
            Self::Pencil6B => graphite(1., 0.57),
        }
    }
}
impl Writing {
    /// The same letter by another tool. `unit` is the height of small letters in pixels.
    pub fn with(mut self, tool: Tool, unit: f32, seed: u32) -> Self {
        if tool.line().is_none() {
            return self;
        }
        let radius = self.radius;
        // Thinner than a pixel it would only grow pale.
        let wide = |w: f32| (tool.half(w * radius / unit) * unit).max(0.52) / radius;
        let points = || self.strokes.iter().flatten();
        let more = points().fold(0., |more: f32, p| more.max(wide(p.1) - p.1));
        self.widen((more * radius).ceil(), wide);
        self.tone = tool.coat().map(|coat| Tone { seed, unit, coat });
        self
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{hands, Style};
    fn widths(writing: &Writing) -> Vec<f32> {
        let points = writing.strokes.iter().flatten();
        points.map(|p| p.1 * writing.radius).collect()
    }
    #[test]
    fn a_tool_changes_the_line_but_not_the_way() {
        for face in [hands::cursive(), hands::chancery(), hands::bastarda()] {
            let unit = face.x_height() * 100.;
            for own in face.render('д', Default::default(), 5, 100., Style::default()) {
                let route = |w: &Writing| -> Vec<_> {
                    let points = w.strokes.iter().flatten();
                    points
                        .map(|p| [p.0[0] - w.origin[0], p.0[1] - w.origin[1]])
                        .collect()
                };
                for tool in Tool::ALL {
                    let new = own.clone().with(tool, unit, 5);
                    for (a, b) in route(&own).iter().zip(route(&new)) {
                        assert!((a[0] - b[0]).abs() < 0.01 && (a[1] - b[1]).abs() < 0.01);
                    }
                    for (p, w) in new.strokes.iter().flatten() {
                        let r = w * new.radius;
                        assert!(p[0] - r >= -0.01 && p[0] + r <= new.width as f32 + 0.01);
                        assert!(p[1] - r >= -0.01 && p[1] + r <= new.height as f32 + 0.01);
                    }
                }
            }
        }
    }
    #[test]
    fn a_gel_line_is_even_and_a_soft_pencil_is_the_widest() {
        let face = hands::bastarda();
        let own = &face.render('м', Default::default(), 1, 100., Style::default())[0];
        let line = |tool| {
            let all = widths(&own.clone().with(tool, 33., 1));
            let widest = all.iter().copied().fold(0., f32::max);
            (
                widest,
                widest / all.iter().copied().fold(f32::MAX, f32::min),
            )
        };
        assert!(line(Tool::Gel).1 < line(Tool::Pen).1 / 1.3);
        let pencils = [
            Tool::Pencil2H,
            Tool::PencilHB,
            Tool::Pencil2B,
            Tool::Pencil6B,
        ];
        let wide = pencils.map(|tool| line(tool).0);
        assert!(wide.is_sorted() && wide[3] > 1.5 * wide[0], "{wide:?}");
    }
    #[test]
    fn a_harder_pencil_is_paler_and_a_softer_one_shows_the_paper() {
        let shares = |tool: Tool| -> (f32, f32) {
            let coat = tool.coat().unwrap();
            let tone = Tone {
                seed: 9,
                unit: 30.,
                coat,
            };
            let all: Vec<_> = (0..4000)
                .map(|i| tone.at((i % 80) as f32, (i / 80) as f32))
                .collect();
            assert!(all.iter().all(|s| (0.1..=1.).contains(s)));
            let mean = all.iter().sum::<f32>() / all.len() as f32;
            let spread = all.iter().map(|s| (s - mean).abs()).sum::<f32>() / all.len() as f32;
            (mean, spread)
        };
        let pencils = [
            Tool::Pencil2H,
            Tool::PencilHB,
            Tool::Pencil2B,
            Tool::Pencil6B,
        ];
        let pencils = pencils.map(shares);
        assert!(
            pencils.is_sorted_by(|a, b| a.0 < b.0 && a.1 < b.1),
            "{pencils:?}"
        );
        assert!(shares(Tool::Ballpoint).0 > 0.8);
    }
}
