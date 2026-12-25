//! Versioned per-document presentation settings. Session persistence keeps these
//! beside the matching text/draft; ordinary text Save never writes formatting.
use crate::appearance::FontFamily;
use serde::{Deserialize, Serialize};
pub use texted_layout::page::Opening;
use texted_layout::page::PageSpec;

/// Stable publication fallback, shared by preview, saved compositions and PDF.
pub const DEFAULT_FONT: FontFamily = FontFamily::Spleen;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InitialPattern {
    #[default]
    Mixed,
    Botanical,
    Geometric,
    Embroidered,
    Manuscript,
    Interlaced,
    Flourished,
}
impl InitialPattern {
    pub const ALL: [Self; 7] = [
        Self::Mixed,
        Self::Botanical,
        Self::Geometric,
        Self::Embroidered,
        Self::Manuscript,
        Self::Interlaced,
        Self::Flourished,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Mixed => "Змішаний",
            Self::Botanical => "Рослинний",
            Self::Geometric => "Геометричний",
            Self::Embroidered => "Вишитий",
            Self::Manuscript => "Рукописний",
            Self::Interlaced => "Переплетений",
            Self::Flourished => "Розчерковий",
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InitialPalette {
    #[default]
    Automatic,
    Wine,
    Indigo,
    Forest,
    Ink,
}
impl InitialPalette {
    pub const ALL: [Self; 5] = [
        Self::Automatic,
        Self::Wine,
        Self::Indigo,
        Self::Forest,
        Self::Ink,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Automatic => "Автоматично",
            Self::Wine => "Винний",
            Self::Indigo => "Індиго",
            Self::Forest => "Лісовий",
            Self::Ink => "Чорнило",
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameStyle {
    #[default]
    Classic,
    MatchInitial,
    Botanical,
    Geometric,
    Embroidered,
}
impl FrameStyle {
    pub const ALL: [Self; 5] = [
        Self::Classic,
        Self::MatchInitial,
        Self::Botanical,
        Self::Geometric,
        Self::Embroidered,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Classic => "Класичний",
            Self::MatchInitial => "Як буквиця",
            Self::Botanical => "Рослинний",
            Self::Geometric => "Геометричний",
            Self::Embroidered => "Вишитий",
        }
    }
    pub fn kind(self, art: InitialArt) -> texted_layout::page::decoration::Kind {
        use texted_layout::page::decoration::Kind;
        match self {
            Self::Classic => Kind::Classic,
            Self::Botanical => Kind::Botanical,
            Self::Geometric => Kind::Geometric,
            Self::Embroidered => Kind::Embroidered,
            Self::MatchInitial => match art.pattern {
                InitialPattern::Botanical
                | InitialPattern::Manuscript
                | InitialPattern::Interlaced
                | InitialPattern::Flourished => Kind::Botanical,
                InitialPattern::Geometric => Kind::Geometric,
                InitialPattern::Embroidered => Kind::Embroidered,
                InitialPattern::Mixed => {
                    [Kind::Botanical, Kind::Geometric, Kind::Embroidered][art.seed as usize % 3]
                }
            },
        }
    }
}
/// Pixel density inside an initial cell, independent of printer DPI.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PixelGrid {
    Coarse,
    #[default]
    Medium,
    Fine,
}
impl PixelGrid {
    pub const ALL: [Self; 3] = [Self::Coarse, Self::Medium, Self::Fine];
    pub fn name(self) -> &'static str {
        match self {
            Self::Coarse => "Грубий",
            Self::Medium => "Середній",
            Self::Fine => "Дрібний",
        }
    }
    pub fn scale(self) -> u32 {
        match self {
            Self::Coarse => 2,
            Self::Medium => 4,
            Self::Fine => 8,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PixelDetail {
    Simple,
    #[default]
    Automatic,
    Rich,
}
impl PixelDetail {
    pub const ALL: [Self; 3] = [Self::Simple, Self::Automatic, Self::Rich];
    pub fn name(self) -> &'static str {
        match self {
            Self::Simple => "Простий",
            Self::Automatic => "Автоматично",
            Self::Rich => "Насичений",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PixelSettings {
    pub version: u8,
    pub grid: PixelGrid,
    pub detail: PixelDetail,
    pub dither: u8,
}
impl Default for PixelSettings {
    fn default() -> Self {
        Self {
            version: 1,
            grid: PixelGrid::Medium,
            detail: PixelDetail::Automatic,
            dither: 25,
        }
    }
}
/// A document's reproducible initial artwork. Source offsets are not part of the recipe.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct InitialArt {
    pub pattern: InitialPattern,
    pub palette: InitialPalette,
    pub seed: u32,
    pub pixels: PixelSettings,
}

impl InitialArt {
    pub fn colors(self) -> [u32; 4] {
        const COLORS: [[u32; 4]; 3] = [
            [0x713244, 0xa95c4f, 0x4f7052, 0xd4b36b],
            [0x304e70, 0x607c98, 0x984655, 0xd8ba72],
            [0x405a48, 0x74815c, 0x8b4050, 0xd4b36b],
        ];
        COLORS[match self.palette {
            InitialPalette::Automatic => self.seed as usize % 3,
            InitialPalette::Wine => 0,
            InitialPalette::Indigo => 1,
            InitialPalette::Forest => 2,
            InitialPalette::Ink => return [0x292821; 4],
        }]
    }
}

pub fn rubric_color(art: InitialArt) -> u32 {
    if art.palette == InitialPalette::Ink {
        0x292821
    } else {
        0x8c303a
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RenderMode {
    #[default]
    Pixel,
    Vector,
}
impl RenderMode {
    pub const ALL: [Self; 2] = [Self::Vector, Self::Pixel];
    pub fn name(self) -> &'static str {
        match self {
            Self::Vector => "Векторний",
            Self::Pixel => "Піксельний",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub typography: texted_layout::page::Typography,
    pub opening: Opening,
    pub closing_ornament: bool,
    pub render_mode: RenderMode,
    pub version: u16,
    pub margin_mm: u16,
    pub font_points: u16,
    pub initial_lines: u8,
    pub initial_every_paragraph: bool,
    pub initial_art: InitialArt,
    pub border: bool,
    pub opening_divider: bool,
    pub frame_style: FrameStyle,
    pub font: Option<FontFamily>,
}
impl Default for Settings {
    fn default() -> Self {
        Self::new(PageSpec::default(), None)
    }
}
impl Settings {
    pub fn new(spec: PageSpec, font: Option<FontFamily>) -> Self {
        let spec = spec.normalized();
        Self {
            version: 1,
            typography: spec.typography,
            opening: spec.opening,
            closing_ornament: spec.closing_ornament,
            render_mode: if spec.vector {
                RenderMode::Vector
            } else {
                RenderMode::Pixel
            },
            margin_mm: spec.margin_mm,
            font_points: spec.font_points,
            initial_lines: spec.initial_lines,
            initial_every_paragraph: spec.initial_every_paragraph,
            initial_art: InitialArt::default(),
            border: spec.border,
            opening_divider: spec.opening_divider,
            frame_style: FrameStyle::default(),
            font,
        }
    }
    pub fn spec(self) -> PageSpec {
        PageSpec {
            typography: self.typography,
            opening: self.opening,
            closing_ornament: self.closing_ornament,
            vector: self.render_mode == RenderMode::Vector,
            margin_mm: self.margin_mm,
            font_points: self.font_points,
            initial_lines: self.initial_lines,
            initial_every_paragraph: self.initial_every_paragraph,
            border: self.border,
            opening_divider: self.opening_divider,
        }
        .normalized()
    }
    pub fn validated(self) -> Result<Self, String> {
        if self.initial_art.pixels.version != 1 {
            return Err("Unsupported initial pixel renderer version".into());
        }
        if self.version != 1 {
            return Err(format!(
                "unsupported publication settings version {}",
                self.version
            ));
        }
        Ok(Self {
            initial_art: InitialArt {
                pixels: PixelSettings {
                    dither: self.initial_art.pixels.dither.min(100),
                    ..self.initial_art.pixels
                },
                ..self.initial_art
            },
            frame_style: self.frame_style,
            ..Self::new(self.spec(), self.font)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_settings_default_the_recipe_and_validation_preserves_the_new_fields() {
        let old: Settings = serde_json::from_str(r#"{"version":1,"margin_mm":30}"#).unwrap();
        assert_eq!(old.opening, Opening::Body);
        assert!(!old.closing_ornament);
        assert_eq!(old.render_mode, RenderMode::Pixel);
        assert_eq!(old.initial_art, InitialArt::default());
        assert_eq!(old.initial_art.pixels, PixelSettings::default());
        assert_eq!(old.frame_style, FrameStyle::Classic);
        assert!(old.opening_divider);
        let recipe = InitialArt {
            pattern: InitialPattern::Embroidered,
            palette: InitialPalette::Forest,
            seed: u32::MAX,
            ..Default::default()
        };
        let settings = Settings {
            initial_art: recipe,
            frame_style: FrameStyle::MatchInitial,
            opening_divider: false,
            margin_mm: 999,
            ..Default::default()
        }
        .validated()
        .unwrap();
        assert_eq!(settings.margin_mm, 36);
        assert_eq!(settings.initial_art, recipe);
        assert_eq!(settings.frame_style, FrameStyle::MatchInitial);
        assert!(!settings.opening_divider);
        let saved = serde_json::to_string(&settings).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&saved).unwrap(), settings);
        let recipe:Settings=serde_json::from_str(r#"{"initial_art":{"pattern":"manuscript","palette":"ink","pixels":{"grid":"fine","detail":"rich","dither":255}}}"#).unwrap();
        let recipe = recipe.validated().unwrap();
        assert_eq!(recipe.initial_art.pixels.dither, 100);
        assert_eq!(recipe.initial_art.pixels.grid, PixelGrid::Fine);
        assert_eq!(recipe.initial_art.colors(), [0x292821; 4]);
        assert!(
            serde_json::from_str::<Settings>(r#"{"initial_art":{"pattern":"unknown"}}"#).is_err()
        );
    }
}
