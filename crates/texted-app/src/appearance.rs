//! Versioned appearance values. Document contents and editing state are independent of these settings.
use crate::framebuffer::Framebuffer;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
pub use suviy_hand::Tool;
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    ModernDark,
    ModernLight,
    Vga,
    Ega,
    Atari,
    Commander,
    C64,
    ZxSpectrum,
    Amber,
    GreenCrt,
    /// ShaderWallpaper's Mac System 2.0 and Game Boy machines.
    MacSystem2,
    GameBoy,
    /// ShaderWallpaper's ZX Spectrum and Atari ST machines; Pixel SSH's own ZX Spectrum and
    /// Atari palettes are above.
    ZxBlue,
    AtariSt,
}
impl Theme {
    pub const ALL: [Self; 14] = [
        Self::ModernDark,
        Self::ModernLight,
        Self::Vga,
        Self::Ega,
        Self::Atari,
        Self::Commander,
        Self::C64,
        Self::ZxSpectrum,
        Self::Amber,
        Self::GreenCrt,
        Self::MacSystem2,
        Self::GameBoy,
        Self::ZxBlue,
        Self::AtariSt,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::ModernDark => "Сучасна темна",
            Self::ModernLight => "Сучасна світла",
            Self::Vga => "VGA",
            Self::Ega => "EGA",
            Self::Atari => "Atari",
            Self::Commander => "Commander",
            Self::C64 => "C64",
            Self::ZxSpectrum => "ZX Spectrum",
            Self::Amber => "Бурштин",
            Self::GreenCrt => "Зелений ЕПТ",
            Self::MacSystem2 => "Mac System 2.0",
            Self::GameBoy => "Game Boy",
            Self::ZxBlue => "ZX Blue",
            Self::AtariSt => "Atari ST",
        }
    }
    pub fn step(self, delta: i32) -> Self {
        let i = Self::ALL.iter().position(|v| *v == self).unwrap();
        Self::ALL[(i as i32 + delta).rem_euclid(Self::ALL.len() as i32) as usize]
    }
    pub fn palette(self) -> Palette {
        if self == Self::ModernDark {
            return Palette::default();
        }
        let (bg, fg, panel, muted, accent, selection, found, active) = match self {
            Self::ModernLight => (
                0xfafafa, 0x202020, 0xededed, 0x555555, 0x005a9e, 0xb6d6f2, 0xffedb0, 0xffd36b,
            ),
            Self::Vga => (
                0x101018, 0xdddddd, 0x202030, 0xaaaaaa, 0x55ffff, 0x004488, 0x504000, 0x806000,
            ),
            Self::Ega => (
                0x000000, 0xaaaaaa, 0x000055, 0xaaaaaa, 0x55ffff, 0x0000aa, 0x555500, 0x887700,
            ),
            Self::Atari => (
                0x101820, 0xd8d0a0, 0x202c38, 0x98a8b0, 0xffd880, 0x3b5060, 0x50502b, 0x807030,
            ),
            Self::Commander => (
                0x000080, 0xeeeeee, 0x0000aa, 0xaaaaff, 0x55ffff, 0x005555, 0x555500, 0x887700,
            ),
            Self::C64 => (
                0x352879, 0xb8abea, 0x40318d, 0x9b8fce, 0xe8dcff, 0x6454a0, 0x5a4b60, 0x806050,
            ),
            Self::ZxSpectrum => (
                0x000000, 0xd7d7d7, 0x171717, 0xaaaaaa, 0x00ffff, 0x004050, 0x504000, 0x806000,
            ),
            Self::Amber => (
                0x150e03, 0xffca70, 0x241805, 0xc29a55, 0xffe3a0, 0x5d3b0b, 0x62450e, 0x805b13,
            ),
            Self::GreenCrt => (
                0x061108, 0x90e69c, 0x0d2012, 0x68ac74, 0xc0ffd0, 0x234f2c, 0x375126, 0x536b2b,
            ),
            // Background, clock text, details and accent from ShaderWallpaper's palettes.
            Self::MacSystem2 => (
                0xe3e0d1, 0x141414, 0xd4d1c2, 0x2e2e2e, 0x050505, 0xb8b5a8, 0xcfccbf, 0xa3a094,
            ),
            Self::GameBoy => (
                0x9cad75, 0x2e3d1f, 0x8e9f68, 0x47592e, 0x1a2412, 0x7d8e57, 0xb5c48f, 0x6e7f4a,
            ),
            // The panel is 6% toward white, the selection 30% toward the regions colour, and
            // search matches 35% and 60% toward details.
            Self::ZxBlue => (
                0x050a6b, 0x2eff75, 0x141974, 0xfadb33, 0xff5cdb, 0x0d4e94, 0x5b5357, 0x988749,
            ),
            Self::AtariSt => (
                0x171a1f, 0xd6e6eb, 0x25282c, 0xfab857, 0x87ff9e, 0x29545c, 0x665133, 0x9f7941,
            ),
            Self::ModernDark => unreachable!(),
        };
        Palette {
            bg,
            text: fg,
            gutter_bg: panel,
            gutter_border: muted,
            gutter_text: muted,
            caret: accent,
            selection,
            block_selection: selection,
            search_match: found,
            search_active: active,
            panel_bg: panel,
            panel_border: muted,
            input_bg: bg,
            input_border: muted,
            input_active: accent,
            button_bg: bg,
            button_border: muted,
            status_bg: panel,
            status_border: muted,
            status_text: fg,
            status_accent: accent,
            // ShaderWallpaper's machines shadow with black; a light screen needs grey.
            shadow: match self {
                Self::ModernLight => 0xb0b0b0,
                Self::MacSystem2 => 0x1f1f1f,
                Self::GameBoy => 0x2b361f,
                _ => 0x000000,
            },
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub bg: u32,
    pub text: u32,
    pub gutter_bg: u32,
    pub gutter_border: u32,
    pub gutter_text: u32,
    pub caret: u32,
    pub selection: u32,
    pub block_selection: u32,
    pub search_match: u32,
    pub search_active: u32,
    pub panel_bg: u32,
    pub panel_border: u32,
    pub input_bg: u32,
    pub input_border: u32,
    pub input_active: u32,
    pub button_bg: u32,
    pub button_border: u32,
    pub status_bg: u32,
    pub status_border: u32,
    pub status_text: u32,
    pub status_accent: u32,
    /// Behind shadowed text and borders, as ShaderWallpaper's palette `shadow`.
    pub shadow: u32,
}
impl Default for Palette {
    fn default() -> Self {
        Self {
            bg: 0x1e1e1e,
            gutter_bg: 0x181818,
            gutter_border: 0x2b2b2b,
            gutter_text: 0x6e6e6e,
            text: 0xd4d4d4,
            caret: 0xffffff,
            selection: 0x264f78,
            block_selection: 0x1e4068,
            search_match: 0x52441c,
            search_active: 0x8f6400,
            panel_bg: 0x252526,
            panel_border: 0x3f3f46,
            input_bg: 0x1e1e1e,
            input_border: 0x3c3c3c,
            input_active: 0x0e639c,
            button_bg: 0x333333,
            button_border: 0x4a4a4a,
            status_bg: 0x141414,
            status_border: 0x282828,
            status_text: 0x888888,
            status_accent: 0x569cd6,
            shadow: 0,
        }
    }
}
impl Palette {
    fn set(&mut self, key: &str, value: u32) -> Result<(), String> {
        let slot = match key {
            "bg" => &mut self.bg,
            "text" => &mut self.text,
            "gutter_bg" => &mut self.gutter_bg,
            "gutter_border" => &mut self.gutter_border,
            "gutter_text" => &mut self.gutter_text,
            "caret" => &mut self.caret,
            "selection" => &mut self.selection,
            "block_selection" => &mut self.block_selection,
            "search_match" => &mut self.search_match,
            "search_active" => &mut self.search_active,
            "panel_bg" => &mut self.panel_bg,
            "panel_border" => &mut self.panel_border,
            "input_bg" => &mut self.input_bg,
            "input_border" => &mut self.input_border,
            "input_active" => &mut self.input_active,
            "button_bg" => &mut self.button_bg,
            "button_border" => &mut self.button_border,
            "status_bg" => &mut self.status_bg,
            "status_border" => &mut self.status_border,
            "status_text" => &mut self.status_text,
            "status_accent" => &mut self.status_accent,
            "shadow" => &mut self.shadow,
            _ => return Err(format!("Unknown appearance color: {key}")),
        };
        *slot = value;
        Ok(())
    }
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FontFamily {
    #[default]
    Vga,
    Bios,
    Ega,
    SpleenSmall,
    Spleen,
    Local(u16),
}
impl FontFamily {
    pub const ALL: [Self; 5] = [
        Self::Bios,
        Self::Ega,
        Self::Vga,
        Self::SpleenSmall,
        Self::Spleen,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Bios => "IBM BIOS 8x8",
            Self::Ega => "IBM EGA 8x14",
            Self::Vga => "IBM VGA 8x16",
            Self::SpleenSmall => "Spleen 6x12",
            Self::Spleen => "Spleen 8x16",
            Self::Local(index) => crate::font_library::get(index)
                .map_or("Шрифт недоступний", |f| f.name.as_str()),
        }
    }
    pub fn maximum_size(self) -> u16 {
        let (width, height) = self.cell();
        let scale = (64 / height)
            .max(1)
            .min(1022 / width)
            .min(1022 / height)
            .max(1);
        height * scale
    }
    pub fn cell(self) -> (u16, u16) {
        match self {
            Self::Bios => (8, 8),
            Self::Ega => (8, 14),
            Self::Vga | Self::Spleen => (8, 16),
            Self::SpleenSmall => (6, 12),
            Self::Local(index) => crate::font_library::get(index)
                .filter(|f| f.enabled())
                .map_or((8, 16), |f| (f.width, f.height)),
        }
    }
}
impl Serialize for FontFamily {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let id = match *self {
            Self::Vga => "vga_8x16",
            Self::Bios => "bios_8x8",
            Self::Ega => "ega_8x14",
            Self::SpleenSmall => "spleen_6x12",
            Self::Spleen => "spleen_8x16",
            Self::Local(index) => {
                return serializer.serialize_str(&format!(
                    "verba:{}",
                    crate::font_library::get(index)
                        .ok_or_else(|| serde::ser::Error::custom("Unknown local font"))?
                        .id
                ))
            }
        };
        serializer.serialize_str(id)
    }
}
impl<'de> Deserialize<'de> for FontFamily {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let id = String::deserialize(deserializer)?;
        Ok(match id.as_str() {
            "vga_8x16" | "courier" => Self::Vga,
            "bios_8x8" | "pixel" => Self::Bios,
            "ega_8x14" => Self::Ega,
            "spleen_6x12" | "monaco" => Self::SpleenSmall,
            "spleen_8x16" | "menlo" => Self::Spleen,
            name if name.starts_with("verba:") => crate::font_library::find(&name[6..])
                .map(Self::Local)
                .unwrap_or(Self::Vga),
            _ => return Err(serde::de::Error::custom("Unknown bitmap font family")),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Typography {
    pub family: FontFamily,
    pub size_px: u16,
    pub line_spacing: u16,
    pub zoom_percent: u16,
}
impl Default for Typography {
    fn default() -> Self {
        Self {
            family: FontFamily::Vga,
            size_px: 16,
            line_spacing: 100,
            zoom_percent: 100,
        }
    }
}
impl Typography {
    pub fn normalize(&mut self) {
        let height = self.family.cell().1;
        let maximum = self.family.maximum_size();
        self.size_px = ((self.size_px.clamp(height, maximum) + height / 2) / height * height)
            .clamp(height, maximum);
        self.line_spacing = self.line_spacing.clamp(100, 180);
        self.zoom_percent = self.zoom_percent.clamp(10, 800);
    }
    pub fn scale_percent(self) -> u16 {
        ((u32::from(self.size_px) * u32::from(self.zoom_percent)) / u32::from(self.family.cell().1))
            .min(800) as u16
    }
    pub fn resize(&mut self, delta: i32) {
        let scale = (i32::from(self.scale_percent()) + delta * 10).clamp(10, 800);
        self.size_px = self.family.cell().1;
        self.zoom_percent = scale as u16;
        self.normalize();
    }
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseCursor {
    #[default]
    System,
    Pixel,
    LargePixel,
    SmallPixel,
    DarkPixel,
    AmberPixel,
    GreenPixel,
    CyanPixel,
    Classic,
    Crosshair,
    Ring,
}
impl MouseCursor {
    pub const ALL: [Self; 11] = [
        Self::System,
        Self::SmallPixel,
        Self::Pixel,
        Self::LargePixel,
        Self::DarkPixel,
        Self::AmberPixel,
        Self::GreenPixel,
        Self::CyanPixel,
        Self::Classic,
        Self::Crosshair,
        Self::Ring,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::System => "Системний",
            Self::Pixel => "Піксельний",
            Self::LargePixel => "Великий піксельний",
            Self::SmallPixel => "Малий піксельний",
            Self::DarkPixel => "Темний піксельний",
            Self::AmberPixel => "Бурштиновий піксельний",
            Self::GreenPixel => "Зелений піксельний",
            Self::CyanPixel => "Блакитний піксельний",
            Self::Classic => "Класична стрілка",
            Self::Crosshair => "Перехрестя",
            Self::Ring => "Кільце",
        }
    }
}
/// Editor-only drop-cap layout and artwork. Page recipes are stored per document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct EditorInitialSettings {
    /// Brief native pen reveal when the initial is typed or revisited.
    pub pen: bool,
    pub lines: u8,
    pub every_paragraph: bool,
    pub art: crate::publication::InitialArt,
}
impl Default for EditorInitialSettings {
    fn default() -> Self {
        Self {
            pen: true,
            lines: 3,
            every_paragraph: true,
            art: crate::publication::InitialArt {
                pattern: crate::publication::InitialPattern::Interlaced,
                palette: crate::publication::InitialPalette::Wine,
                seed: 17,
                pixels: crate::publication::PixelSettings {
                    grid: crate::publication::PixelGrid::Fine,
                    detail: crate::publication::PixelDetail::Rich,
                    ..Default::default()
                },
            },
        }
    }
}
impl EditorInitialSettings {
    pub fn layout(self, enabled: bool, em_px: f32) -> texted_layout::initial::Settings {
        texted_layout::initial::Settings {
            lines: if enabled { self.lines.clamp(2, 4) } else { 0 },
            every_paragraph: self.every_paragraph,
            em_px,
            supports: Some(crate::publication_vector::supports),
            opening_line: None,
        }
    }
    fn normalize(&mut self) -> Result<(), String> {
        self.lines = self.lines.clamp(2, 4);
        self.art.pixels.dither = self.art.pixels.dither.min(100);
        if self.art.pixels.version != 1 {
            return Err("Unsupported editor initial pixel renderer version".into());
        }
        Ok(())
    }
}

/// What is printed on the page under handwriting.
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
    pub(crate) fn sets_rows(self) -> bool {
        self != Self::Plain
    }
    /// From one row to the next, in heights of a small letter, for a hand whose small letters
    /// take the share `x_height` of an em.
    ///
    /// A small letter is 5 mm high here. School notebooks in Ukraine have lines 6 to 9 mm
    /// apart, 9 mm for the first forms, and squares of 5 mm (ДСанПіН 5.5.6.084-02, table 5).
    /// On squares, two are for the letters and one is between the rows.
    pub(crate) fn pitch(self, x_height: f32) -> Option<f32> {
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
    fn is_plain(&self) -> bool {
        *self == Self::Plain
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Appearance {
    #[serde(skip_serializing_if = "Paper::is_plain")]
    pub paper: Paper,
    pub editor_render: EditorRender,
    pub vector_typography: VectorTypography,
    /// Show independently configured drop caps while editing.
    pub editor_initials: bool,
    pub editor_initial_style: EditorInitialSettings,
    pub typewriter: bool,
    pub writing_columns: u16,
    pub version: u32,
    pub theme: Theme,
    pub mouse_cursor: MouseCursor,
    pub typography: Typography,
    pub framebuffer: Framebuffer,
    /// The Visuals page; files without it have no screen effects.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visuals: Option<crate::visuals::Visuals>,
    /// Read from files written before the Visuals page, then folded into `visuals`.
    #[serde(skip_serializing)]
    pub crt: Option<crate::visuals::CrtEffect>,
    #[serde(skip_serializing)]
    pub effects: Option<crate::visuals::VisualEffects>,
    pub pixel_typography: Typography,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub colors: BTreeMap<String, String>,
}
impl Default for Appearance {
    fn default() -> Self {
        Self {
            version: 1,
            paper: Paper::Plain,
            editor_render: EditorRender::Pixel,
            vector_typography: VectorTypography::default(),
            editor_initials: false,
            editor_initial_style: Default::default(),
            typewriter: false,
            writing_columns: 76,
            theme: Theme::default(),
            mouse_cursor: MouseCursor::System,
            typography: Typography::default(),
            framebuffer: Framebuffer::default(),
            visuals: None,
            crt: None,
            effects: None,
            pixel_typography: Typography {
                family: FontFamily::Bios,
                size_px: 8,
                line_spacing: 100,
                zoom_percent: 100,
            },
            colors: BTreeMap::new(),
        }
    }
}
impl Appearance {
    pub fn text_scale(&self) -> u16 {
        if self.vector_editor() {
            self.vector_typography.zoom_percent
        } else {
            self.editor_typography().scale_percent()
        }
    }
    pub fn text_spacing(&self) -> u16 {
        if self.vector_editor() {
            self.vector_typography.line_spacing
        } else {
            self.editor_typography().line_spacing
        }
    }
    /// Whether the editor writes with one of the pen-drawn hands.
    pub fn handwriting(&self) -> bool {
        self.vector_editor() && self.vector_typography.family.handwritten()
    }
    pub fn vector_editor(&self) -> bool {
        self.editor_render == EditorRender::Vector
    }
    /// The Visuals page settings, including what an older `crt` key meant.
    pub fn visuals(&self) -> crate::visuals::Visuals {
        self.visuals
            .map(crate::visuals::Visuals::current)
            .or_else(|| {
                self.crt
                    .map(|crt| crt.visuals(self.effects.unwrap_or_default()))
            })
            .unwrap_or_default()
    }
    pub fn resolution(&self) -> Option<(u32, u32)> {
        self.framebuffer.resolve(self.theme)
    }
    pub fn editor_typography(&self) -> Typography {
        if self.resolution().is_some() {
            self.pixel_typography
        } else {
            self.typography
        }
    }
    pub fn editor_typography_mut(&mut self) -> &mut Typography {
        if self.resolution().is_some() {
            &mut self.pixel_typography
        } else {
            &mut self.typography
        }
    }

    pub fn normalize(&mut self) -> Result<(), String> {
        self.editor_initial_style.normalize()?;
        self.vector_typography.normalize();
        self.writing_columns = self.writing_columns.clamp(32, 120);
        if self.version != 1 {
            return Err(format!("Unsupported appearance version {}", self.version));
        }
        if self.visuals.is_some() || self.crt.is_some() {
            self.visuals = Some(self.visuals().normalized());
        }
        (self.crt, self.effects) = (None, None);
        self.typography.normalize();
        self.pixel_typography.normalize();
        self.palette()?;
        Ok(())
    }
    pub fn palette(&self) -> Result<Palette, String> {
        let mut palette = self.theme.palette();
        for (key, color) in &self.colors {
            let digits = color
                .strip_prefix('#')
                .filter(|s| s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                .ok_or_else(|| format!("Color {key} must be #RRGGBB"))?;
            let rgb = u32::from_str_radix(digits, 16)
                .map_err(|_| format!("Color {key} must be #RRGGBB"))?;
            palette.set(key, rgb)?;
        }
        Ok(palette)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditorRender {
    #[default]
    Pixel,
    Vector,
}
impl EditorRender {
    pub fn name(self) -> &'static str {
        match self {
            Self::Pixel => "Піксельний",
            Self::Vector => "Векторний",
        }
    }
    pub fn toggle(self) -> Self {
        match self {
            Self::Pixel => Self::Vector,
            Self::Vector => Self::Pixel,
        }
    }
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Flourishes {
    Off,
    #[default]
    Modest,
    Rich,
    /// Long sweeps over the word before and under the line.
    Grand,
}
impl Flourishes {
    pub const ALL: [Self; 4] = [Self::Off, Self::Modest, Self::Rich, Self::Grand];
    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "Вимк.",
            Self::Modest => "Скромні",
            Self::Rich => "Пишні",
            Self::Grand => "Розмашисті",
        }
    }
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize)]
#[serde(into = "String")]
pub enum VectorFontFamily {
    #[default]
    CormorantGaramond,
    Caveat,
    Cursive,
    Chancery,
    Bastarda,
    /// A handwriting face from the user's own folder, by its id. It may be missing.
    Own(crate::hands::library::HandId),
}
impl From<VectorFontFamily> for String {
    fn from(family: VectorFontFamily) -> Self {
        match family {
            VectorFontFamily::CormorantGaramond => "cormorant_garamond".into(),
            VectorFontFamily::Caveat => "caveat".into(),
            VectorFontFamily::Cursive => "cursive".into(),
            VectorFontFamily::Chancery => "chancery".into(),
            VectorFontFamily::Bastarda => "bastarda".into(),
            VectorFontFamily::Own(id) => format!("hand:{}", id.as_str()),
        }
    }
}
impl<'de> Deserialize<'de> for VectorFontFamily {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let name = String::deserialize(from)?;
        name.try_into().map_err(serde::de::Error::custom)
    }
}
impl TryFrom<String> for VectorFontFamily {
    type Error = String;
    fn try_from(name: String) -> Result<Self, String> {
        let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        if let Some(id) = name.strip_prefix("hand:") {
            if (1..=64).contains(&id.len()) && id.chars().all(plain) {
                return Ok(Self::Own(crate::hands::library::HandId::new(id)));
            }
        }
        let known = Self::ALL.into_iter().find(|f| String::from(*f) == name);
        known.ok_or_else(|| format!("unknown vector font family «{name}»"))
    }
}
impl VectorFontFamily {
    pub const ALL: [Self; 5] = [
        Self::CormorantGaramond,
        Self::Caveat,
        Self::Cursive,
        Self::Chancery,
        Self::Bastarda,
    ];
    /// The built-in families and the user's own faces.
    pub fn available() -> Vec<Self> {
        let own = crate::hands::library::ids().into_iter().map(Self::Own);
        Self::ALL.into_iter().chain(own).collect()
    }
    /// Whether letters are written by a pen here rather than taken from a font file.
    pub fn handwritten(self) -> bool {
        !matches!(self, Self::CormorantGaramond | Self::Caveat)
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::CormorantGaramond => "Cormorant Garamond",
            Self::Caveat => "Caveat",
            Self::Cursive => "Почерк — прототип",
            Self::Chancery => "Канцелярський — прототип",
            Self::Bastarda => "Бастарда — прототип",
            Self::Own(id) => crate::hands::library::name(id).unwrap_or_else(|| id.as_str()),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct VectorTypography {
    pub family: VectorFontFamily,
    pub size_px: u16,
    pub zoom_percent: u16,
    pub line_spacing: u16,
    pub kerning: bool,
    pub ligatures: bool,
    /// How far the handwriting nib is turned, in percent: 0 is a round point, 100 a broad
    /// edge that thickens downstrokes. Left out of files while unused.
    #[serde(skip_serializing_if = "is_zero")]
    pub nib_tilt: u8,
    /// How hurried the handwriting is, in percent: 0 is careful, 100 a doctor's scrawl.
    #[serde(skip_serializing_if = "is_zero")]
    pub writing_speed: u8,
    /// Whether letters typed faster are also written faster.
    #[serde(skip_serializing_if = "is_true")]
    pub typing_pace: bool,
    /// What the handwriting is written with.
    #[serde(skip_serializing_if = "is_own_pen")]
    pub tool: Tool,
    /// The spirals that chancery capitals grow.
    #[serde(skip_serializing_if = "Flourishes::is_default")]
    pub flourishes: Flourishes,
}
fn is_own_pen(v: &Tool) -> bool {
    *v == Tool::Pen
}
fn is_true(v: &bool) -> bool {
    *v
}
fn is_zero(v: &u8) -> bool {
    *v == 0
}
impl Default for VectorTypography {
    fn default() -> Self {
        Self {
            family: VectorFontFamily::default(),
            size_px: 32,
            zoom_percent: 100,
            line_spacing: 150,
            kerning: true,
            ligatures: true,
            nib_tilt: 0,
            writing_speed: 0,
            typing_pace: true,
            tool: Tool::default(),
            flourishes: Flourishes::default(),
        }
    }
}
impl VectorTypography {
    pub fn normalize(&mut self) {
        self.size_px = self.size_px.clamp(12, 96);
        self.zoom_percent = self.zoom_percent.clamp(10, 800);
        self.line_spacing = self.line_spacing.clamp(100, 180);
        self.nib_tilt = self.nib_tilt.min(100);
        self.writing_speed = self.writing_speed.min(100);
    }
    pub fn pixels(self) -> f32 {
        f32::from(self.size_px) * f32::from(self.zoom_percent) / 100.0
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editor_initial_preferences_migrate_roundtrip_and_normalize_independently() {
        let mut settings: Appearance = serde_json::from_str(r#"{"editor_initials":true}"#).unwrap();
        assert_eq!(
            settings.editor_initial_style,
            EditorInitialSettings::default()
        );
        assert!(settings.editor_initial_style.every_paragraph);
        settings.editor_initial_style.lines = 255;
        settings.editor_initial_style.art.pixels.dither = 255;
        settings.editor_initial_style.art.seed = 71;
        settings.normalize().unwrap();
        assert_eq!(settings.editor_initial_style.lines, 4);
        assert_eq!(settings.editor_initial_style.art.pixels.dither, 100);
        let saved = serde_json::to_string(&settings).unwrap();
        assert_eq!(
            serde_json::from_str::<Appearance>(&saved).unwrap(),
            settings
        );
        assert_eq!(settings.editor_initial_style.layout(false, 32.).lines, 0);
        assert_eq!(settings.editor_initial_style.layout(true, 32.).lines, 4);
        settings.editor_initial_style.art.pixels.version = 9;
        assert!(settings.normalize().is_err());
    }

    #[test]
    fn zoom_changes_by_ten_percent_without_changing_native_masks() {
        for family in FontFamily::ALL {
            let mut t = Typography {
                family,
                size_px: family.cell().1,
                ..Default::default()
            };
            for expected in [110, 120, 130] {
                t.resize(1);
                assert_eq!(t.scale_percent(), expected);
                assert_eq!(t.size_px, family.cell().1);
            }
            t.resize(-1);
            assert_eq!(t.scale_percent(), 120);
            t.resize(-1000);
            assert_eq!(t.scale_percent(), 10);
            t.resize(1000);
            assert_eq!(t.scale_percent(), 800);
        }
    }
    #[test]
    fn legacy_outline_preferences_migrate_to_bundled_faces_and_valid_native_sizes() {
        for (old, family) in [
            ("courier", FontFamily::Vga),
            ("menlo", FontFamily::Spleen),
            ("monaco", FontFamily::SpleenSmall),
            ("pixel", FontFamily::Bios),
        ] {
            let mut t: Typography =
                serde_json::from_value(serde_json::json!({"family":old,"size_px":18})).unwrap();
            t.normalize();
            assert_eq!(t.family, family);
            assert_eq!(t.size_px % family.cell().1, 0);
            assert_ne!(serde_json::to_value(t).unwrap()["family"], old);
        }
        for family in FontFamily::ALL {
            for size_px in 0..=u16::MAX {
                let mut t = Typography {
                    family,
                    size_px,
                    line_spacing: 100,
                    zoom_percent: 100,
                };
                t.normalize();
                assert!((family.cell().1..=64).contains(&t.size_px));
                assert_eq!(t.size_px % family.cell().1, 0);
                let before = t;
                t.normalize();
                assert_eq!(before, t);
            }
        }
    }
    #[test]
    fn existing_preferences_get_auto_resolution_and_isolated_pixel_typography() {
        let mut a: Appearance = serde_json::from_str(
            r#"{"version":1,"theme":"zx_spectrum","typography":{"family":"menlo","size_px":24}}"#,
        )
        .unwrap();
        a.normalize().unwrap();
        let native = a.typography;
        assert_eq!(a.resolution(), Some((256, 192)));
        assert_eq!(a.editor_typography().size_px, 8);
        assert_eq!(a.editor_typography().family, FontFamily::Bios);
        a.editor_typography_mut().resize(1);
        a.framebuffer = Framebuffer::Native;
        assert_eq!(a.editor_typography(), native);
        a.framebuffer = Framebuffer::Auto;
        assert_eq!(a.editor_typography().scale_percent(), 110);
        let copy: Appearance = serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
        assert_eq!(copy, a);
        assert!(serde_json::from_str::<Appearance>(r#"{"framebuffer":"4k"}"#).is_err());
    }
    #[test]
    fn settings_round_trip_preserves_custom_colors_and_normalizes_pixel_metrics() {
        let mut a = Appearance {
            theme: Theme::C64,
            typography: Typography {
                family: FontFamily::Bios,
                size_px: 19,
                ..Default::default()
            },
            ..Default::default()
        };
        a.colors.insert("text".into(), "#ABCDEF".into());
        a.normalize().unwrap();
        assert_eq!(a.typography.size_px, 16);
        assert_eq!(a.palette().unwrap().text, 0xabcdef);
        assert_eq!(
            serde_json::from_str::<Appearance>(&serde_json::to_string(&a).unwrap()).unwrap(),
            a
        );
    }
    #[test]
    fn shaderwallpaper_machines_are_themes_with_their_palettes() {
        for (theme, id, name, bg, text, shadow) in [
            (
                Theme::MacSystem2,
                "mac_system2",
                "Mac System 2.0",
                0xe3e0d1,
                0x141414,
                0x1f1f1f,
            ),
            (
                Theme::GameBoy,
                "game_boy",
                "Game Boy",
                0x9cad75,
                0x2e3d1f,
                0x2b361f,
            ),
        ] {
            let p = theme.palette();
            assert_eq!((p.bg, p.text, p.shadow), (bg, text, shadow), "{name}");
            assert_eq!(theme.name(), name);
            assert_eq!(serde_json::to_string(&theme).unwrap(), format!("\"{id}\""));
            assert!(Theme::ALL.contains(&theme));
        }
    }
    #[test]
    fn shaderwallpaper_zx_and_atari_st_palettes_join_the_themes() {
        // ShaderWallpaper's background, clock, details and accent, as Mac and Game Boy use them.
        for (theme, id, name, bg, text, muted, accent) in [
            (
                Theme::ZxBlue,
                "zx_blue",
                "ZX Blue",
                0x050a6b,
                0x2eff75,
                0xfadb33,
                0xff5cdb,
            ),
            (
                Theme::AtariSt,
                "atari_st",
                "Atari ST",
                0x171a1f,
                0xd6e6eb,
                0xfab857,
                0x87ff9e,
            ),
        ] {
            let p = theme.palette();
            assert_eq!(
                (p.bg, p.text, p.gutter_text, p.caret, p.shadow),
                (bg, text, muted, accent, 0),
                "{name}"
            );
            assert_eq!(theme.name(), name);
            assert_eq!(serde_json::to_string(&theme).unwrap(), format!("\"{id}\""));
            assert!(Theme::ALL.contains(&theme));
        }
        assert_eq!(Theme::ALL.len(), 14);
        use crate::{
            framebuffer::Framebuffer,
            visuals::{Machine, Visuals},
        };
        assert_eq!(Framebuffer::Auto.resolve(Theme::ZxBlue), Some((256, 192)));
        assert_eq!(Framebuffer::Auto.resolve(Theme::AtariSt), Some((320, 200)));
        assert_eq!(
            Visuals::for_theme(Theme::ZxBlue),
            Machine::ZxSpectrum.visuals()
        );
        assert_eq!(
            Visuals::for_theme(Theme::AtariSt),
            Machine::AtariSt.visuals()
        );
    }
    #[test]
    fn every_theme_has_a_shadow_color_and_it_can_be_overridden() {
        for theme in Theme::ALL {
            let expected = match theme {
                Theme::ModernLight => 0xb0b0b0,
                Theme::MacSystem2 => 0x1f1f1f,
                Theme::GameBoy => 0x2b361f,
                _ => 0x000000,
            };
            assert_eq!(theme.palette().shadow, expected, "{theme:?}");
        }
        let mut a = Appearance::default();
        a.colors.insert("shadow".into(), "#203040".into());
        assert_eq!(a.palette().unwrap().shadow, 0x203040);
    }
    #[test]
    fn visuals_are_saved_and_older_crt_files_migrate() {
        use crate::visuals::Machine;
        let old: Appearance =
            serde_json::from_str(r#"{"theme":"green_crt","crt":"wallpaper"}"#).unwrap();
        assert_eq!(old.visuals(), Machine::AtariSt.visuals());
        let mut migrated = old.clone();
        migrated.normalize().unwrap();
        let json = serde_json::to_string(&migrated).unwrap();
        assert!(
            json.contains(r#""visuals""#) && !json.contains(r#""crt""#),
            "{json}"
        );
        let again: Appearance = serde_json::from_str(&json).unwrap();
        assert_eq!(again.visuals(), Machine::AtariSt.visuals());
        let plain: Appearance = serde_json::from_str(r#"{"theme":"zx_spectrum"}"#).unwrap();
        assert!(plain.visuals().effects.is_neutral());
    }
    #[test]
    fn visuals_saved_for_the_wallpaper_shader_read_as_the_retuned_machine() {
        use crate::visuals::Machine;
        // The appearance.json the previous build wrote, trimmed to the visuals.
        let json = r#"{"theme":"atari","framebuffer":"mono_text","visuals":{"fps":14,"time":null,
            "effects":{"brightness":0.96,"curvature":0.014,"chromatic_aberration":0.18,
            "afterglow":0.12,"noise":0.55,"flicker":0.45,"scanlines":0.42},"shadow":true,
            "shadow_x":3,"shadow_y":1,"border":"single","corner_inset":9,"inset_x":2,"inset_y":5}}"#;
        let old: Appearance = serde_json::from_str(json).unwrap();
        assert_eq!(old.visuals().effects, Machine::AtariSt.visuals().effects);
        let mut saved = old.clone();
        saved.normalize().unwrap();
        let v = saved.visuals();
        assert_eq!(
            (v.shadow_x, v.corner_inset, v.inset_y),
            (3, 9, 5),
            "chrome kept"
        );
        let again: Appearance =
            serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        assert_eq!(again.visuals(), v);
    }
    #[test]
    fn files_from_before_lace_load_with_it_off() {
        use crate::visuals::LaceSettings;
        let json = r#"{"theme":"atari","framebuffer":"mono_text","visuals":{"fps":14,"time":null,
            "effects":{"brightness":0.96,"curvature":0.014,"chromatic_aberration":0.18,
            "afterglow":0.12,"noise":0.55,"flicker":0.45,"scanlines":0.42},"shadow":true,
            "shadow_x":3,"shadow_y":1,"border":"single","corner_inset":9,"inset_x":2,"inset_y":5}}"#;
        let old: Appearance = serde_json::from_str(json).unwrap();
        assert_eq!(old.visuals().lace, LaceSettings::default());
        assert!(!old.visuals().lace.enabled);
        let mut saved = old.clone();
        saved.normalize().unwrap();
        assert!(!saved.visuals().lace.enabled);
    }
    #[test]
    fn future_versions_unknown_colors_and_invalid_rgb_are_rejected() {
        let mut a = Appearance {
            version: 2,
            ..Default::default()
        };
        assert!(a.normalize().is_err());
        a.version = 1;
        a.colors.insert("bg".into(), "#GG0000".into());
        assert!(a.normalize().is_err());
        a.colors.insert("bg".into(), "#+12345".into());
        assert!(a.normalize().is_err());
        a.colors.clear();
        a.colors.insert("unknown".into(), "#ffffff".into());
        assert!(a.normalize().is_err());
    }
    #[test]
    fn theme_changes_do_not_select_a_font_and_every_preset_has_distinct_overlays() {
        let typography = Typography::default();
        for theme in Theme::ALL {
            let a = Appearance {
                theme,
                typography,
                ..Default::default()
            };
            let p = a.palette().unwrap();
            assert_ne!(p.text, p.bg);
            assert_ne!(p.selection, p.bg);
            assert_ne!(p.search_match, p.search_active);
            assert_eq!(a.typography, typography);
        }
    }
}

#[cfg(test)]
mod editor_vector_compatibility {
    use super::*;
    #[test]
    fn families_keep_their_names_in_files() {
        for (family, name) in VectorFontFamily::ALL.into_iter().zip([
            "cormorant_garamond",
            "caveat",
            "cursive",
            "chancery",
            "bastarda",
        ]) {
            assert_eq!(serde_json::to_value(family).unwrap(), name);
            let read: VectorFontFamily = serde_json::from_value(name.into()).unwrap();
            assert_eq!(read, family);
        }
        let own: VectorFontFamily = serde_json::from_value("hand:my-hand-2".into()).unwrap();
        assert_eq!(
            own,
            VectorFontFamily::Own(crate::hands::library::HandId::new("my-hand-2"))
        );
        assert!(own.handwritten());
        assert_eq!(serde_json::to_value(own).unwrap(), "hand:my-hand-2");
        for bad in ["hand:", "hand:../x", "hand:Я", "mine"] {
            assert!(serde_json::from_value::<VectorFontFamily>(bad.into()).is_err());
        }
    }
    #[test]
    fn old_files_remain_pixel_and_vector_settings_round_trip_with_bounds() {
        let mut value: Appearance =
            serde_json::from_str(r#"{"version":1,"typewriter":true}"#).unwrap();
        assert_eq!(value.editor_render, EditorRender::Pixel);
        let pixel = value.typography;
        value.editor_render = EditorRender::Vector;
        value.vector_typography = VectorTypography {
            family: VectorFontFamily::CormorantGaramond,
            size_px: 999,
            zoom_percent: 999,
            line_spacing: 999,
            kerning: false,
            ligatures: false,
            tool: Tool::Gel,
            nib_tilt: 200,
            writing_speed: 200,
            typing_pace: false,
            flourishes: Flourishes::Rich,
        };
        value.normalize().unwrap();
        assert_eq!(value.vector_typography.size_px, 96);
        assert_eq!(value.vector_typography.zoom_percent, 800);
        assert_eq!(value.vector_typography.line_spacing, 180);
        assert_eq!(value.vector_typography.nib_tilt, 100);
        assert_eq!(value.vector_typography.writing_speed, 100);
        assert_eq!(value.typography, pixel);
        let restored: Appearance =
            serde_json::from_str(&serde_json::to_string(&value).unwrap()).unwrap();
        assert_eq!(restored, value);
    }
}
