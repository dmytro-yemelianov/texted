//! The Visuals page: Pixel SSH's CRT pass, ditherGL's pixel separation, vignette and bloom, and
//! ShaderWallpaper's brightness, flicker, machines, timing and chrome. Window rendering reads it;
//! terminals ignore it.
use crate::appearance::Theme;
use serde::{Deserialize, Serialize};
/// ditherGL's pixel separation modes: how each font pixel is cut out of the glass.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Separation {
    #[default]
    Off,
    LcdGrid,
    CrtDots,
    RetroSquare,
    TetrisMatrix,
    LedMatrix,
    GameboyMatrix,
}
impl Separation {
    pub const ALL: [Self; 7] = [
        Self::Off,
        Self::LcdGrid,
        Self::CrtDots,
        Self::RetroSquare,
        Self::TetrisMatrix,
        Self::LedMatrix,
        Self::GameboyMatrix,
    ];
    /// ditherGL's PIXEL_SEPARATION_MODES.
    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "Вимк.",
            Self::LcdGrid => "Сітка LCD",
            Self::CrtDots => "Точки ЕПТ",
            Self::RetroSquare => "Ретроквадрат",
            Self::TetrisMatrix => "Матриця Tetris",
            Self::LedMatrix => "Матриця LED",
            Self::GameboyMatrix => "Матриця Game Boy",
        }
    }
    /// The shader's mode number, ditherGL's `u_pixel_separation_mode`.
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|m| *m == self).unwrap()
    }
}
/// What shows between matrix pixels: ditherGL's black, or the theme's background.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatrixBackground {
    #[default]
    Black,
    Theme,
}
impl MatrixBackground {
    pub const ALL: [Self; 2] = [Self::Black, Self::Theme];
    pub fn name(self) -> &'static str {
        match self {
            Self::Black => "Чорний",
            Self::Theme => "Тема",
        }
    }
}
/// The phosphor a theme's tube glows with. Pixel SSH's monochrome tubes have no colour triads,
/// so they skip the aberration split, use a dot-pitch mask and tint their snow.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Phosphor {
    #[default]
    Color,
    Amber,
    Green,
    White,
}
impl Phosphor {
    pub fn for_theme(theme: Theme) -> Self {
        match theme {
            Theme::Amber => Self::Amber,
            Theme::GreenCrt => Self::Green,
            Theme::MacSystem2 | Theme::GameBoy => Self::White,
            _ => Self::Color,
        }
    }
    /// The shader's index: 0 colour, 1 amber, 2 green, 3 white.
    pub fn index(self) -> u8 {
        match self {
            Self::Color => 0,
            Self::Amber => 1,
            Self::Green => 2,
            Self::White => 3,
        }
    }
}
/// Screen effect amounts. Neutral values (brightness 1, every amount 0, separation off) draw the
/// exact picture.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct VisualEffects {
    pub brightness: f32,
    pub curvature: f32,
    pub chromatic_aberration: f32,
    pub afterglow: f32,
    pub scanlines: f32,
    pub pixel_grid: f32,
    pub jitter: f32,
    pub antenna_hum: f32,
    pub noise: f32,
    pub flicker: f32,
    pub vignette: f32,
    pub bloom: f32,
    pub separation: Separation,
    pub separation_strength: f32,
    pub matrix_spacing: f32,
    /// ditherGL's inner square size; 0 turns the inner square off.
    pub inner_square: f32,
    pub matrix_background: MatrixBackground,
}
impl Default for VisualEffects {
    fn default() -> Self {
        Self::NEUTRAL
    }
}
impl VisualEffects {
    /// Every amount off; the separation settings hold ditherGL's defaults for when a mode is on.
    pub const NEUTRAL: Self = Self {
        brightness: 1.0,
        curvature: 0.0,
        chromatic_aberration: 0.0,
        afterglow: 0.0,
        scanlines: 0.0,
        pixel_grid: 0.0,
        jitter: 0.0,
        antenna_hum: 0.0,
        noise: 0.0,
        flicker: 0.0,
        vignette: 0.0,
        bloom: 0.0,
        separation: Separation::Off,
        separation_strength: 0.3,
        matrix_spacing: 0.1,
        inner_square: 0.7,
        matrix_background: MatrixBackground::Black,
    };
    /// Pulls every amount into its row's range; a non-number takes the neutral value.
    pub fn normalized(self) -> Self {
        let mut out = self;
        for effect in Effect::ALL {
            let (low, high, _) = effect.range();
            let value = effect.get(&self);
            let fitted = if value.is_finite() {
                value.clamp(low as f32, high as f32)
            } else {
                effect.get(&Self::NEUTRAL)
            };
            effect.set(&mut out, fitted);
        }
        out
    }
    /// Nothing would show: matrix settings only matter once a separation mode is on.
    pub fn is_neutral(&self) -> bool {
        let n = Self::NEUTRAL;
        Self {
            separation_strength: n.separation_strength,
            matrix_spacing: n.matrix_spacing,
            inner_square: n.inner_square,
            matrix_background: n.matrix_background,
            ..*self
        } == n
    }
    /// Every effect whose shader samples the clock needs live redraws.
    pub fn animated(&self) -> bool {
        [
            self.noise,
            self.flicker,
            self.jitter,
            self.antenna_hum,
            self.curvature,
            self.chromatic_aberration,
            self.afterglow,
        ]
        .into_iter()
        .any(|amount| amount > 0.001)
    }
    /// Horizontal sampling offsets, in shader order. Keep in sync with presentation.wgsl.
    /// Integer hashes keep CPU hit testing and GPU displacement on the same scanline.
    pub(crate) fn signal_offsets(&self, v: f32, t: f32, height: f32) -> [f32; 2] {
        fn hash(a: u32, b: u32) -> f32 {
            let mut h = a.wrapping_mul(0x9e3779b9) ^ b.wrapping_mul(0x85ebca6b);
            h ^= h >> 16;
            h = h.wrapping_mul(0x7feb352d);
            h ^= h >> 15;
            (h >> 8) as f32 / 16777216.0
        }
        let row = (v.max(0.0) * height).floor() as u32;
        let frame = (t * 60.0).floor() as u32;
        let mut offsets = [0.0; 2];
        if self.antenna_hum > 0.001 {
            let slot = (t * 1.6).floor() as u32;
            let burst = if hash(slot, 83) >= 0.78 {
                (-(t * 1.6).fract() * 4.5).exp()
            } else {
                0.0
            };
            let distance = ((v - hash(slot, 39)).abs() / 0.14).clamp(0.0, 1.0);
            let band = 1.0 - distance * distance * (3.0 - 2.0 * distance);
            let rf = (hash(row, frame) - 0.5) * 2.0;
            offsets[0] = band * burst * (0.016 + 0.024 * rf) * self.antenna_hum;
        }
        if self.jitter > 0.001 {
            let wander = 1.0 + 0.35 * (t * 0.58 + (t * 0.23).sin()).sin();
            let line = (hash(row, frame.wrapping_add(1731)) - 0.5) * 2.0;
            let wave = (v * 110.0 + t * 19.0 + (t * 0.35).sin() * 4.0).sin();
            offsets[1] = (line * 0.65 + wave * 0.35) * (self.jitter * 0.0035 * wander);
        }
        offsets
    }
    /// Pixel SSH's flyback anode breathing, which scales the bent picture slightly over time.
    fn breath(time: f32) -> f32 {
        1.0 + 0.0035 * ((time * 1.7).sin() * (time * 0.43).cos())
    }
    /// The picture point shown at screen point `(u, v)`, 0..1 each, as presentation.wgsl bends it.
    pub(crate) fn bend(&self, (u, v): (f32, f32), time: f32) -> (f32, f32) {
        let b = Self::breath(time);
        let (x, y) = ((u * 2.0 - 1.0) * b, (v * 2.0 - 1.0) * b);
        let k = self.curvature * 0.28;
        let (bx, by) = (x + x * (y / 3.0).powi(2) * k, y + y * (x / 3.0).powi(2) * k);
        ((bx + 1.0) * 0.5, (by + 1.0) * 0.5)
    }
    /// The inverse of `bend` by fixed-point iteration, which converges fast for this gentle bend.
    pub(crate) fn unbend(&self, (u, v): (f32, f32), time: f32) -> (f32, f32) {
        let (tx, ty) = (u * 2.0 - 1.0, v * 2.0 - 1.0);
        let k = self.curvature * 0.28;
        let (mut x, mut y) = (tx, ty);
        for _ in 0..12 {
            (x, y) = (
                tx / (1.0 + k * (y / 3.0).powi(2)),
                ty / (1.0 + k * (x / 3.0).powi(2)),
            );
        }
        let b = Self::breath(time);
        (x / b * 0.5 + 0.5, y / b * 0.5 + 0.5)
    }
    /// What an amount saved by the ShaderWallpaper build means now: its machines become the
    /// retuned machines, and other amounts scale from the wallpaper's ranges to these.
    pub fn from_wallpaper(self) -> Self {
        if let Some(machine) = Machine::ALL
            .into_iter()
            .find(|m| m.wallpaper_effects() == self)
        {
            return machine.visuals().effects;
        }
        Self {
            brightness: self.brightness,
            curvature: self.curvature / 0.08,
            chromatic_aberration: self.chromatic_aberration / 1.5,
            afterglow: self.afterglow / 1.2,
            noise: self.noise / 2.0,
            flicker: self.flicker,
            scanlines: self.scanlines / 1.25,
            ..Self::NEUTRAL
        }
    }
}
/// The CRT effect row of older files: presets, or the `effects` block of appearance.json for Custom.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CrtEffect {
    #[default]
    Off,
    Subtle,
    Strong,
    Wallpaper,
    Custom,
}
impl CrtEffect {
    /// The legacy effect amounts, including each tube's gentle thermal drift.
    pub fn effects(self, custom: VisualEffects) -> VisualEffects {
        let neutral = VisualEffects::NEUTRAL;
        match self {
            Self::Off => neutral,
            Self::Subtle => VisualEffects {
                curvature: 0.15,
                chromatic_aberration: 0.1,
                afterglow: 0.1,
                scanlines: 0.25,
                pixel_grid: 0.15,
                ..neutral
            },
            Self::Strong => VisualEffects {
                brightness: 1.05,
                curvature: 0.5,
                chromatic_aberration: 0.35,
                afterglow: 0.35,
                scanlines: 0.6,
                pixel_grid: 0.35,
                ..neutral
            },
            Self::Wallpaper => Machine::AtariSt.visuals().effects,
            Self::Custom => custom.from_wallpaper().normalized(),
        }
    }
    /// What an appearance.json from before the Visuals page meant.
    pub fn visuals(self, custom: VisualEffects) -> Visuals {
        match self {
            Self::Wallpaper => Machine::AtariSt.visuals(),
            other => Visuals {
                effects: other.effects(custom),
                ..Visuals::default()
            },
        }
    }
}
/// The effect clock repeats every ten minutes: Pixel SSH's hashes take frame numbers that lose
/// their low bits in f32 once a whole day of seconds is multiplied in.
pub const EFFECT_PERIOD: f32 = 600.0;
/// Seconds since local midnight, the clock ShaderWallpaper animates its effects with.
pub fn local_seconds_since_midnight() -> f64 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    #[cfg(unix)]
    {
        let secs = now.as_secs() as libc::time_t;
        // SAFETY: localtime_r only writes the zeroed `tm` it is given.
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        if !unsafe { libc::localtime_r(&secs, &mut tm) }.is_null() {
            let whole = tm.tm_hour * 3600 + tm.tm_min * 60 + tm.tm_sec;
            return f64::from(whole) + f64::from(now.subsec_nanos()) * 1e-9;
        }
    }
    (now.as_secs() % 86_400) as f64 + f64::from(now.subsec_nanos()) * 1e-9
}
/// Pixel SSH's character gauge: whole cells of █, a ░▒▓ quarter, then a ░ track.
pub fn meter(fraction: f32, cells: usize) -> String {
    let quarters =
        ((fraction.clamp(0.0, 1.0) * (cells * 4) as f32).round() as usize).min(cells * 4);
    let (full, rest) = (quarters / 4, quarters % 4);
    let partial = ["", "░", "▒", "▓"][rest];
    let used = full + usize::from(rest > 0);
    format!("{}{partial}{}", "█".repeat(full), "░".repeat(cells - used))
}
/// One effect row of the Visuals page, with its range and step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Brightness,
    Curvature,
    ChromaticAberration,
    Afterglow,
    Scanlines,
    PixelGrid,
    Jitter,
    AntennaHum,
    Noise,
    Flicker,
    Vignette,
    Bloom,
    Separation,
    SeparationStrength,
    MatrixSpacing,
    InnerSquare,
    MatrixBackground,
}
impl Effect {
    pub const ALL: [Self; 17] = [
        Self::Brightness,
        Self::Curvature,
        Self::ChromaticAberration,
        Self::Afterglow,
        Self::Scanlines,
        Self::PixelGrid,
        Self::Jitter,
        Self::AntennaHum,
        Self::Noise,
        Self::Flicker,
        Self::Vignette,
        Self::Bloom,
        Self::Separation,
        Self::SeparationStrength,
        Self::MatrixSpacing,
        Self::InnerSquare,
        Self::MatrixBackground,
    ];
    pub fn title(self) -> &'static str {
        match self {
            Self::Brightness => "Яскравість",
            Self::Curvature => "Кривина",
            Self::ChromaticAberration => "Аберація",
            Self::Afterglow => "Післясвітіння",
            Self::Scanlines => "Розгортка",
            Self::PixelGrid => "Пікс. сітка",
            Self::Jitter => "Тремт. сигналу",
            Self::AntennaHum => "Гул антени",
            Self::Noise => "Сніговий шум",
            Self::Flicker => "Мерехт.",
            Self::Vignette => "Віньєтка",
            Self::Bloom => "Сяйво",
            Self::Separation => "Розділення",
            Self::SeparationStrength => "Сила поділу",
            Self::MatrixSpacing => "Крок матриці",
            Self::InnerSquare => "Внутр. квадрат",
            Self::MatrixBackground => "Крок матриці",
        }
    }
    /// Titles for compact screens, seven cells at most.
    pub fn short(self) -> &'static str {
        match self {
            Self::Brightness => "Яскрав.",
            Self::Curvature => "Кривина",
            Self::ChromaticAberration => "Аберац.",
            Self::Afterglow => "Світін.",
            Self::Scanlines => "Розгор.",
            Self::PixelGrid => "Сітка",
            Self::Jitter => "Тремт.",
            Self::AntennaHum => "Гул",
            Self::Noise => "Сніг",
            Self::Flicker => "Мерехт.",
            Self::Vignette => "Віньєт.",
            Self::Bloom => "Сяйво",
            Self::Separation => "Поділ",
            Self::SeparationStrength => "Сила",
            Self::MatrixSpacing => "Інтерв.",
            Self::InnerSquare => "Всеред.",
            Self::MatrixBackground => "Проміж.",
        }
    }
    /// Low, high and step: Pixel SSH's 0..1 in twentieths, ditherGL's ranges, the wallpaper's
    /// brightness and flicker, and list rows stepping through their entries.
    fn range(self) -> (f64, f64, f64) {
        match self {
            Self::Brightness => (0.5, 1.6, 0.05),
            Self::Flicker | Self::Bloom => (0.0, 2.0, 0.05),
            Self::Vignette => (0.0, 3.0, 0.05),
            Self::Separation => (0.0, 6.0, 1.0),
            Self::MatrixSpacing => (0.0, 0.5, 0.025),
            Self::MatrixBackground => (0.0, 1.0, 1.0),
            _ => (0.0, 1.0, 0.05),
        }
    }
    /// Values a row offers: the range divided into its steps.
    pub fn steps(self) -> u16 {
        let (low, high, step) = self.range();
        ((high - low) / step).round() as u16
    }
    pub fn value_at(self, step: u16) -> f32 {
        let (low, _, size) = self.range();
        (low + f64::from(step.min(self.steps())) * size) as f32
    }
    pub fn step_of(self, value: f32) -> u16 {
        let (low, _, size) = self.range();
        ((f64::from(value) - low) / size)
            .round()
            .clamp(0.0, f64::from(self.steps())) as u16
    }
    /// The row's amount; list rows give their entry's position.
    pub fn get(self, e: &VisualEffects) -> f32 {
        match self {
            Self::Brightness => e.brightness,
            Self::Curvature => e.curvature,
            Self::ChromaticAberration => e.chromatic_aberration,
            Self::Afterglow => e.afterglow,
            Self::Scanlines => e.scanlines,
            Self::PixelGrid => e.pixel_grid,
            Self::Jitter => e.jitter,
            Self::AntennaHum => e.antenna_hum,
            Self::Noise => e.noise,
            Self::Flicker => e.flicker,
            Self::Vignette => e.vignette,
            Self::Bloom => e.bloom,
            Self::Separation => e.separation.index() as f32,
            Self::SeparationStrength => e.separation_strength,
            Self::MatrixSpacing => e.matrix_spacing,
            Self::InnerSquare => e.inner_square,
            Self::MatrixBackground => {
                f32::from(u8::from(e.matrix_background == MatrixBackground::Theme))
            }
        }
    }
    pub fn set(self, e: &mut VisualEffects, value: f32) {
        let entry = |count: usize| (value.max(0.0).round() as usize).min(count - 1);
        let field = match self {
            Self::Separation => {
                e.separation = Separation::ALL[entry(Separation::ALL.len())];
                return;
            }
            Self::MatrixBackground => {
                e.matrix_background = MatrixBackground::ALL[entry(MatrixBackground::ALL.len())];
                return;
            }
            Self::Brightness => &mut e.brightness,
            Self::Curvature => &mut e.curvature,
            Self::ChromaticAberration => &mut e.chromatic_aberration,
            Self::Afterglow => &mut e.afterglow,
            Self::Scanlines => &mut e.scanlines,
            Self::PixelGrid => &mut e.pixel_grid,
            Self::Jitter => &mut e.jitter,
            Self::AntennaHum => &mut e.antenna_hum,
            Self::Noise => &mut e.noise,
            Self::Flicker => &mut e.flicker,
            Self::Vignette => &mut e.vignette,
            Self::Bloom => &mut e.bloom,
            Self::SeparationStrength => &mut e.separation_strength,
            Self::MatrixSpacing => &mut e.matrix_spacing,
            Self::InnerSquare => &mut e.inner_square,
        };
        *field = value;
    }
    pub fn label(self, value: f32) -> String {
        let mut e = VisualEffects::NEUTRAL;
        match self {
            Self::Separation => {
                self.set(&mut e, value);
                e.separation.name().into()
            }
            Self::MatrixBackground => {
                self.set(&mut e, value);
                e.matrix_background.name().into()
            }
            Self::InnerSquare if value <= 0.0 => "Вимк.".into(),
            Self::MatrixSpacing => format!("{value:.3}"),
            _ => format!("{value:.2}"),
        }
    }
    /// A gauge of `cells` for numeric rows; list rows have none.
    pub fn meter(self, value: f32, cells: usize) -> Option<String> {
        if matches!(self, Self::Separation | Self::MatrixBackground) {
            return None;
        }
        let (low, high, _) = self.range();
        Some(meter(
            ((f64::from(value) - low) / (high - low)) as f32,
            cells,
        ))
    }
}
/// ShaderWallpaper's machine presets with their render defaults, retuned for these effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Machine {
    ZxSpectrum,
    AtariSt,
    MacSystem2,
    GameBoy,
}
impl Machine {
    pub const ALL: [Self; 4] = [
        Self::ZxSpectrum,
        Self::AtariSt,
        Self::MacSystem2,
        Self::GameBoy,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::ZxSpectrum => "ZX Spectrum",
            Self::AtariSt => "Atari ST",
            Self::MacSystem2 => "Mac System 2.0",
            Self::GameBoy => "Game Boy",
        }
    }
    /// The amounts ShaderWallpaper's own shader used, as the previous build saved them.
    fn wallpaper_effects(self) -> VisualEffects {
        let [brightness, curvature, chromatic_aberration, afterglow, noise, flicker, scanlines] =
            match self {
                Self::ZxSpectrum => [1.0, 0.025, 0.35, 0.2, 1.0, 1.0, 1.0],
                Self::AtariSt => [0.96, 0.014, 0.18, 0.12, 0.55, 0.45, 0.42],
                Self::MacSystem2 => [0.95, 0.003, 0.0, 0.04, 0.08, 0.06, 0.0],
                Self::GameBoy => [0.92, 0.0, 0.0, 0.28, 0.18, 0.12, 0.0],
            };
        VisualEffects {
            brightness,
            curvature,
            chromatic_aberration,
            afterglow,
            noise,
            flicker,
            scanlines,
            ..VisualEffects::NEUTRAL
        }
    }
    /// ShaderWallpaper's frame rate and chrome, with each machine's look rebuilt from Pixel SSH's
    /// and ditherGL's effects: colour tubes get the grille, the Mac a mono tube, the Game Boy an LCD.
    pub fn visuals(self) -> Visuals {
        let n = VisualEffects::NEUTRAL;
        let (fps, effects) = match self {
            Self::ZxSpectrum => (
                12,
                VisualEffects {
                    curvature: 0.35,
                    chromatic_aberration: 0.35,
                    afterglow: 0.2,
                    scanlines: 0.6,
                    pixel_grid: 0.3,
                    jitter: 0.1,
                    antenna_hum: 0.15,
                    noise: 0.25,
                    flicker: 1.0,
                    ..n
                },
            ),
            Self::AtariSt => (
                14,
                VisualEffects {
                    brightness: 0.96,
                    curvature: 0.2,
                    chromatic_aberration: 0.18,
                    afterglow: 0.12,
                    scanlines: 0.35,
                    pixel_grid: 0.2,
                    jitter: 0.05,
                    noise: 0.1,
                    flicker: 0.45,
                    ..n
                },
            ),
            Self::MacSystem2 => (
                10,
                VisualEffects {
                    brightness: 0.95,
                    curvature: 0.05,
                    afterglow: 0.05,
                    pixel_grid: 0.1,
                    noise: 0.03,
                    flicker: 0.06,
                    ..n
                },
            ),
            Self::GameBoy => (
                8,
                VisualEffects {
                    brightness: 0.92,
                    afterglow: 0.28,
                    flicker: 0.12,
                    separation: Separation::GameboyMatrix,
                    matrix_background: MatrixBackground::Theme,
                    ..n
                },
            ),
        };
        Visuals {
            fps,
            effects,
            // WallpaperChromeEffectRegistry defaults: shadow 1,1, single tiles, inset 2,0.
            shadow: true,
            border: Border::Single,
            inset_x: 2,
            ..Visuals::default()
        }
    }
}
/// Pixel SSH's Visuals presets; they set the effects and leave timing and chrome alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    PixelSsh,
    Crt,
    Arcade,
    Bloom,
    Glitch,
}
impl Look {
    pub const ALL: [Self; 5] = [
        Self::PixelSsh,
        Self::Crt,
        Self::Arcade,
        Self::Bloom,
        Self::Glitch,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::PixelSsh => "Pixel SSH",
            Self::Crt => "CRT",
            Self::Arcade => "Аркада",
            Self::Bloom => "Сяйво",
            Self::Glitch => "Збій",
        }
    }
    /// Scanlines, grid, aberration, afterglow, curvature and jitter from pixel-ssh's view crate.
    pub fn effects(self) -> VisualEffects {
        let [scanlines, pixel_grid, chromatic_aberration, afterglow, curvature, jitter] = match self
        {
            Self::PixelSsh => [0.25, 0.16, 0.0, 0.15, 0.0, 0.0],
            Self::Crt => [0.35, 0.20, 0.15, 0.25, 0.20, 0.0],
            Self::Arcade => [0.55, 0.35, 0.45, 0.30, 0.35, 0.15],
            Self::Bloom => [0.65, 0.40, 0.0, 0.75, 0.20, 0.05],
            Self::Glitch => [0.75, 0.50, 0.90, 0.40, 0.40, 0.50],
        };
        VisualEffects {
            scanlines,
            pixel_grid,
            chromatic_aberration,
            afterglow,
            curvature,
            jitter,
            ..VisualEffects::NEUTRAL
        }
    }
}
/// A Preset row entry: a machine with its timing and chrome, or a look that only sets effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Machine(Machine),
    Look(Look),
}
impl Preset {
    pub fn name(self) -> &'static str {
        match self {
            Self::Machine(m) => m.name(),
            Self::Look(l) => l.name(),
        }
    }
}
/// How panels are framed: Suviy's thin lines, or ShaderWallpaper's single or double tiles.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Border {
    #[default]
    Lines,
    Single,
    Double,
}
impl Border {
    pub const ALL: [Self; 3] = [Self::Lines, Self::Single, Self::Double];
    pub fn name(self) -> &'static str {
        match self {
            Self::Lines => "Лінії",
            Self::Single => "Одинарна ─│",
            Self::Double => "Подвійна ═║",
        }
    }
}
/// The effect amounts' meaning: 1 is ShaderWallpaper's shader, 2 this one.
const EFFECTS_MODEL: u8 = 2;
fn wallpaper_model() -> u8 {
    1
}
/// How the lace draws a connection: a plain stroke, or one dressed as a plant or a spark.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaceStyle {
    #[default]
    Lines,
    /// A wavy stem with a curled tendril on longer connections.
    Vine,
    /// The vine with leaves along it.
    Leaves,
    /// A straight stem with backward spikes.
    Thorns,
    /// A jagged bolt that forks on longer connections.
    Lightning,
    /// Embroidery: cross-stitches over a running stitch.
    Stitch,
    /// A circuit trace: square turns, vias at the corners.
    Circuit,
    /// Beads on a thread.
    Beads,
    /// Two strands twisted round each other.
    Rope,
    /// A double wire with barbs.
    Barbed,
    /// A rough root with side branches.
    Roots,
    /// Little four-point stars on a dotted trail.
    Sparks,
    /// Flame tongues rising from the stroke.
    Flame,
    /// Slowly evolving branched high-voltage arcs.
    Tesla,
}
impl LaceStyle {
    pub const ALL: [Self; 14] = [
        Self::Lines,
        Self::Vine,
        Self::Leaves,
        Self::Thorns,
        Self::Lightning,
        Self::Stitch,
        Self::Circuit,
        Self::Beads,
        Self::Rope,
        Self::Barbed,
        Self::Roots,
        Self::Sparks,
        Self::Flame,
        Self::Tesla,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Lines => "Лінії",
            Self::Vine => "Лоза",
            Self::Leaves => "Листя",
            Self::Thorns => "Шипи",
            Self::Lightning => "Блискавка",
            Self::Stitch => "Стібок",
            Self::Circuit => "Схема",
            Self::Beads => "Намисто",
            Self::Rope => "Мотузка",
            Self::Barbed => "Колючки",
            Self::Roots => "Коріння",
            Self::Sparks => "Іскри",
            Self::Flame => "Полум’я",
            Self::Tesla => "Дуги Тесли",
        }
    }
    /// What the style's size, spacing and detail settings mean, in that order; Lines
    /// has none.
    pub fn params(self) -> [Option<StyleParam>; 3] {
        let p = |title, short, low, high, step, default| {
            Some(StyleParam {
                title,
                short,
                low,
                high,
                step,
                default,
            })
        };
        match self {
            Self::Lines => [None, None, None],
            Self::Vine => [
                p("Хвиля", "Хвиля", 0.0, 2.0, 0.25, 1.0),
                p("Довжина хвилі", "Хвиля", 3.0, 10.0, 0.5, 6.0),
                p("Завитки", "Завитки", 0.0, 1.0, 0.1, 1.0),
            ],
            Self::Leaves => [
                p("Розмір листка", "Листок", 1.5, 4.0, 0.25, 2.75),
                p("Крок листя", "Проміж.", 3.0, 8.0, 0.5, 4.0),
                p("Хвиля стебла", "Хвиля", 0.0, 2.0, 0.25, 1.0),
            ],
            Self::Thorns => [
                p("Довжина", "Довжина", 1.0, 3.5, 0.25, 2.0),
                p("Крок шипів", "Проміж.", 2.0, 6.0, 0.5, 3.0),
                p("Нахил", "Нахил", 0.0, 1.0, 0.1, 0.5),
            ],
            Self::Tesla => [
                p("Розмах дуги", "Розмах", 0.5, 3.0, 0.25, 1.5),
                p("Цикл, сек", "Цикл", 2.0, 8.0, 0.5, 4.0),
                p("Розгалуження", "Гілки", 0.0, 1.0, 0.1, 0.7),
            ],
            Self::Lightning => [
                p("Злам", "Злам", 0.5, 2.5, 0.25, 1.25),
                p("Крок зламів", "Злами", 2.0, 5.0, 0.5, 3.0),
                p("Розгал.", "Розгал.", 0.0, 1.0, 0.1, 1.0),
            ],
            Self::Stitch => [
                p("Хрест", "Хрест", 1.0, 3.0, 0.5, 1.5),
                p("Крок стібків", "Проміж.", 2.0, 6.0, 0.5, 3.0),
                p("Нитка", "Нитка", 0.0, 1.0, 0.1, 0.5),
            ],
            Self::Circuit => [
                p("Вузол", "Вузол", 0.0, 2.0, 0.5, 1.0),
                p("Поворот", "Поворот", 0.2, 0.8, 0.1, 0.5),
                p("Фаска", "Фаска", 0.0, 1.0, 0.1, 0.5),
            ],
            Self::Beads => [
                p("Намист.", "Намист.", 0.5, 2.0, 0.25, 1.0),
                p("Крок намиста", "Проміж.", 2.0, 6.0, 0.5, 3.0),
                p("Нитка", "Нитка", 0.0, 1.0, 0.1, 1.0),
            ],
            Self::Rope => [
                p("Скрутка", "Скрутка", 0.5, 2.0, 0.25, 1.0),
                p("Виток", "Виток", 2.0, 8.0, 0.5, 4.0),
                p("Коса", "Коса", 0.0, 1.0, 0.1, 0.0),
            ],
            Self::Barbed => [
                p("Колючка", "Колючка", 1.0, 3.0, 0.25, 1.5),
                p("Крок колючок", "Проміж.", 3.0, 8.0, 0.5, 5.0),
                p("Скрутка", "Скрутка", 0.0, 1.0, 0.25, 0.5),
            ],
            Self::Roots => [
                p("Гілки", "Гілки", 1.0, 4.0, 0.25, 2.5),
                p("Крок гілок", "Проміж.", 2.0, 6.0, 0.5, 3.5),
                p("Розгал.", "Розгал.", 0.0, 1.0, 0.1, 0.5),
            ],
            Self::Sparks => [
                p("Зірка", "Зірка", 0.5, 2.0, 0.5, 1.0),
                p("Крок зірок", "Проміж.", 3.0, 8.0, 0.5, 4.0),
                p("Риски", "Риски", 0.0, 1.0, 0.1, 0.5),
            ],
            Self::Flame => [
                p("Висота", "Висота", 1.0, 4.0, 0.25, 2.5),
                p("Крок язиків", "Проміж.", 1.5, 4.0, 0.5, 2.5),
                p("Мерехт.", "Мерехт.", 0.0, 1.0, 0.1, 0.5),
            ],
        }
    }
}
/// One shape setting of a lace style: its titles and range, in font pixels or as a chance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StyleParam {
    pub title: &'static str,
    /// A title that fits seven cells.
    pub short: &'static str,
    pub low: f32,
    pub high: f32,
    pub step: f32,
    pub default: f32,
}
impl StyleParam {
    pub fn steps(&self) -> u16 {
        ((self.high - self.low) / self.step).round() as u16
    }
    pub fn value_at(&self, step: u16) -> f32 {
        self.low + f32::from(step.min(self.steps())) * self.step
    }
    pub fn step_of(&self, value: f32) -> u16 {
        ((value - self.low) / self.step)
            .round()
            .clamp(0.0, f32::from(self.steps())) as u16
    }
    fn clamp(&self, value: f32) -> f32 {
        if value.is_finite() {
            value.clamp(self.low, self.high)
        } else {
            self.default
        }
    }
}
/// A lace style's colour: one of the palette's, or a fixed one. Strength still sets how
/// far it stands out from the background.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaceColour {
    /// The text colour, as the lace has always used.
    #[default]
    Ink,
    Accent,
    Muted,
    Highlight,
    Leaf,
    Moss,
    Gold,
    Ember,
    Rose,
    Sky,
    Violet,
    Frost,
    Bark,
}
impl LaceColour {
    pub const ALL: [Self; 13] = [
        Self::Ink,
        Self::Accent,
        Self::Muted,
        Self::Highlight,
        Self::Leaf,
        Self::Moss,
        Self::Gold,
        Self::Ember,
        Self::Rose,
        Self::Sky,
        Self::Violet,
        Self::Frost,
        Self::Bark,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Ink => "Чорнило",
            Self::Accent => "Акцент",
            Self::Muted => "Тьмяний",
            Self::Highlight => "Світлий",
            Self::Leaf => "Листок",
            Self::Moss => "Мох",
            Self::Gold => "Золото",
            Self::Ember => "Жар",
            Self::Rose => "Троянда",
            Self::Sky => "Небо",
            Self::Violet => "Фіалка",
            Self::Frost => "Іній",
            Self::Bark => "Кора",
        }
    }
    pub fn resolve(self, palette: &crate::appearance::Palette) -> u32 {
        match self {
            Self::Ink => palette.text,
            Self::Accent => palette.caret,
            Self::Muted => palette.gutter_text,
            Self::Highlight => palette.search_active,
            Self::Leaf => 0x6abf4b,
            Self::Moss => 0x8a9a5b,
            Self::Gold => 0xe8b84a,
            Self::Ember => 0xe0603a,
            Self::Rose => 0xd65a8a,
            Self::Sky => 0x5aa8e8,
            Self::Violet => 0x9a78dc,
            Self::Frost => 0xe4eefa,
            Self::Bark => 0xa0703c,
        }
    }
}
/// One lace style's settings. Size, spacing and detail mean what `LaceStyle::params` says.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StyleLook {
    pub on: bool,
    /// How often connections take this style among the styles that are on, 0.05 to 1.
    pub mix: f32,
    pub colour: LaceColour,
    pub size: f32,
    pub spacing: f32,
    pub detail: f32,
}
impl Default for StyleLook {
    /// A style object missing its shape takes the style's defaults when normalised.
    fn default() -> Self {
        Self {
            on: false,
            mix: 1.0,
            colour: LaceColour::Ink,
            size: f32::NAN,
            spacing: f32::NAN,
            detail: f32::NAN,
        }
    }
}
impl StyleLook {
    pub fn shape(&self) -> [f32; 3] {
        [self.size, self.spacing, self.detail]
    }
    fn defaults(style: LaceStyle, on: bool, colour: LaceColour) -> Self {
        let [size, spacing, detail] = style.params().map(|p| p.map_or(0.0, |p| p.default));
        Self {
            on,
            mix: 1.0,
            colour,
            size,
            spacing,
            detail,
        }
    }
    fn normalized(self, style: LaceStyle) -> Self {
        let [size, spacing, detail] = style.params();
        let fit = |p: Option<StyleParam>, v: f32| p.map_or(0.0, |p| p.clamp(v));
        Self {
            mix: if self.mix.is_finite() {
                self.mix.clamp(0.05, 1.0)
            } else {
                1.0
            },
            size: fit(size, self.size),
            spacing: fit(spacing, self.spacing),
            detail: fit(detail, self.detail),
            ..self
        }
    }
}
/// Continuous traits of a paragraph flourish. The seed samples around these
/// values; zero variation fixes the complete recipe across document positions.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FlourishSettings {
    pub reach: f32,
    pub height: f32,
    pub bend: f32,
    pub curl: f32,
    pub branching: f32,
    pub spread: f32,
    pub variation: f32,
}
impl Default for FlourishSettings {
    fn default() -> Self {
        Self {
            reach: 2.6,
            height: 0.7,
            bend: 0.0,
            curl: 0.0,
            branching: 0.4,
            spread: 0.6,
            variation: 1.0,
        }
    }
}
impl FlourishSettings {
    pub const PARAMS: [StyleParam; 7] = [
        StyleParam {
            title: "Довжина (комірки)",
            short: "Довжина",
            low: 1.0,
            high: 3.5,
            step: 0.1,
            default: 2.6,
        },
        StyleParam {
            title: "Висота (рядки)",
            short: "Висота",
            low: 0.3,
            high: 0.9,
            step: 0.05,
            default: 0.7,
        },
        StyleParam {
            title: "Вигин",
            short: "Вигин",
            low: -1.0,
            high: 1.0,
            step: 0.1,
            default: 0.0,
        },
        StyleParam {
            title: "Поворот кінця",
            short: "Поворот",
            low: -1.0,
            high: 1.0,
            step: 0.1,
            default: 0.0,
        },
        StyleParam {
            title: "Галуження",
            short: "Гілки",
            low: 0.0,
            high: 1.0,
            step: 0.1,
            default: 0.4,
        },
        StyleParam {
            title: "Розліт",
            short: "Розліт",
            low: 0.0,
            high: 1.0,
            step: 0.1,
            default: 0.6,
        },
        StyleParam {
            title: "Варіація",
            short: "Варіац.",
            low: 0.0,
            high: 1.0,
            step: 0.1,
            default: 1.0,
        },
    ];
    pub fn values(self) -> [f32; 7] {
        [
            self.reach,
            self.height,
            self.bend,
            self.curl,
            self.branching,
            self.spread,
            self.variation,
        ]
    }
    pub fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.reach = value,
            1 => self.height = value,
            2 => self.bend = value,
            3 => self.curl = value,
            4 => self.branching = value,
            5 => self.spread = value,
            6 => self.variation = value,
            _ => {}
        }
    }
    pub fn normalized(mut self) -> Self {
        for (i, p) in Self::PARAMS.into_iter().enumerate() {
            self.set(i, p.clamp(self.values()[i]));
        }
        self
    }
}
/// Every lace style's settings; several can be on at once.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LaceStyles {
    pub lines: StyleLook,
    pub vine: StyleLook,
    pub leaves: StyleLook,
    pub thorns: StyleLook,
    pub lightning: StyleLook,
    pub tesla: StyleLook,
    pub stitch: StyleLook,
    pub circuit: StyleLook,
    pub beads: StyleLook,
    pub rope: StyleLook,
    pub barbed: StyleLook,
    pub roots: StyleLook,
    pub sparks: StyleLook,
    pub flame: StyleLook,
    /// Whether connections lean to styles that suit their letters' shapes.
    pub by_letter: bool,
    /// Ornaments in empty space: a rule on the blank row between paragraphs, and a
    /// flourish rising from a paragraph's first letter.
    pub dividers: bool,
    /// Optional source-bound archive design for paragraph dividers.
    pub archive: crate::lace::archive::Settings,
    pub flourishes: bool,
    pub flourish: FlourishSettings,
    /// Motion: lightning, sparks and flames change their look four times a second; new
    /// connections on an edited line grow in; typed characters throw sparks.
    pub flicker: bool,
    pub grow: bool,
    pub caret_sparks: bool,
    pub typing_particles: crate::lace::sparks::Settings,
}
impl Default for LaceStyles {
    fn default() -> Self {
        Self {
            lines: StyleLook::defaults(LaceStyle::Lines, true, LaceColour::Ink),
            vine: StyleLook::defaults(LaceStyle::Vine, false, LaceColour::Leaf),
            leaves: StyleLook::defaults(LaceStyle::Leaves, false, LaceColour::Moss),
            thorns: StyleLook::defaults(LaceStyle::Thorns, false, LaceColour::Rose),
            tesla: StyleLook::defaults(LaceStyle::Tesla, false, LaceColour::Sky),
            lightning: StyleLook::defaults(LaceStyle::Lightning, false, LaceColour::Gold),
            stitch: StyleLook::defaults(LaceStyle::Stitch, false, LaceColour::Ember),
            circuit: StyleLook::defaults(LaceStyle::Circuit, false, LaceColour::Leaf),
            beads: StyleLook::defaults(LaceStyle::Beads, false, LaceColour::Violet),
            rope: StyleLook::defaults(LaceStyle::Rope, false, LaceColour::Gold),
            barbed: StyleLook::defaults(LaceStyle::Barbed, false, LaceColour::Frost),
            roots: StyleLook::defaults(LaceStyle::Roots, false, LaceColour::Bark),
            sparks: StyleLook::defaults(LaceStyle::Sparks, false, LaceColour::Sky),
            flame: StyleLook::defaults(LaceStyle::Flame, false, LaceColour::Ember),
            by_letter: false,
            dividers: false,
            archive: Default::default(),
            flourishes: false,
            flourish: FlourishSettings::default(),
            flicker: false,
            grow: false,
            caret_sparks: false,
            typing_particles: Default::default(),
        }
    }
}
impl LaceStyles {
    pub fn get(&self, style: LaceStyle) -> &StyleLook {
        match style {
            LaceStyle::Lines => &self.lines,
            LaceStyle::Vine => &self.vine,
            LaceStyle::Leaves => &self.leaves,
            LaceStyle::Thorns => &self.thorns,
            LaceStyle::Lightning => &self.lightning,
            LaceStyle::Tesla => &self.tesla,
            LaceStyle::Stitch => &self.stitch,
            LaceStyle::Circuit => &self.circuit,
            LaceStyle::Beads => &self.beads,
            LaceStyle::Rope => &self.rope,
            LaceStyle::Barbed => &self.barbed,
            LaceStyle::Roots => &self.roots,
            LaceStyle::Sparks => &self.sparks,
            LaceStyle::Flame => &self.flame,
        }
    }
    pub fn get_mut(&mut self, style: LaceStyle) -> &mut StyleLook {
        match style {
            LaceStyle::Lines => &mut self.lines,
            LaceStyle::Vine => &mut self.vine,
            LaceStyle::Leaves => &mut self.leaves,
            LaceStyle::Thorns => &mut self.thorns,
            LaceStyle::Lightning => &mut self.lightning,
            LaceStyle::Tesla => &mut self.tesla,
            LaceStyle::Stitch => &mut self.stitch,
            LaceStyle::Circuit => &mut self.circuit,
            LaceStyle::Beads => &mut self.beads,
            LaceStyle::Rope => &mut self.rope,
            LaceStyle::Barbed => &mut self.barbed,
            LaceStyle::Roots => &mut self.roots,
            LaceStyle::Sparks => &mut self.sparks,
            LaceStyle::Flame => &mut self.flame,
        }
    }
    /// One style's defaults, as `Default` sets them.
    pub fn default_of(style: LaceStyle) -> StyleLook {
        *Self::default().get(style)
    }
    fn normalized(mut self) -> Self {
        self.typing_particles = self.typing_particles.normalized();
        self.archive = self.archive.normalized();
        self.flourish = self.flourish.normalized();
        for style in LaceStyle::ALL {
            let look = self.get_mut(style);
            *look = look.normalized(style);
        }
        self
    }
}
/// The lace layer: connecting strokes drawn below the text, off by default.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LaceSettings {
    pub enabled: bool,
    /// How many of the possible connections are drawn, 0 to 1.
    pub density: f32,
    /// How opaque the strokes are, 0.05 to 1.
    pub strength: f32,
    /// Cells between connections, 1 to 3.
    pub spacing: u8,
    /// Whether serifs take part in connections.
    pub serifs: bool,
    /// Which pattern of connections, 1 to 32.
    pub seed: u32,
    /// How connections are drawn; each takes one of the styles that are on.
    pub styles: LaceStyles,
    /// The previous build's single style, read once and turned into `styles`.
    #[serde(skip_serializing)]
    pub style: Option<LaceStyle>,
}
impl Default for LaceSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            density: 0.6,
            strength: 0.35,
            spacing: 1,
            serifs: false,
            seed: 1,
            styles: LaceStyles::default(),
            style: None,
        }
    }
}
impl LaceSettings {
    pub fn normalized(self) -> Self {
        let d = Self::default();
        let finite = |v: f32, low: f32, high: f32, fallback: f32| {
            if v.is_finite() {
                v.clamp(low, high)
            } else {
                fallback
            }
        };
        let mut styles = self.styles;
        if let Some(only) = self.style {
            for style in LaceStyle::ALL {
                styles.get_mut(style).on = style == only;
            }
        }
        Self {
            density: finite(self.density, 0.0, 1.0, d.density),
            strength: finite(self.strength, 0.05, 1.0, d.strength),
            spacing: self.spacing.clamp(1, 3),
            seed: self.seed.clamp(1, 32),
            styles: styles.normalized(),
            style: None,
            ..self
        }
    }
}
/// Slow procedural backgrounds; independent of the CRT signal and document artwork.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundMode {
    #[default]
    Off,
    Aurora,
    Water,
    Mist,
}
impl BackgroundMode {
    pub const ALL: [Self; 4] = [Self::Off, Self::Aurora, Self::Water, Self::Mist];
    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "Вимкнено",
            Self::Aurora => "Північне сяйво",
            Self::Water => "Водяні відблиски",
            Self::Mist => "Туман",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Background {
    pub mode: BackgroundMode,
    pub strength: u8,
    pub speed: u8,
}
impl Default for Background {
    fn default() -> Self {
        Self {
            mode: BackgroundMode::Off,
            strength: 25,
            speed: 35,
        }
    }
}
impl Background {
    pub fn normalized(self) -> Self {
        Self {
            strength: self.strength.min(100),
            speed: self.speed.min(100),
            ..self
        }
    }
    pub fn enabled(self) -> bool {
        self.mode != BackgroundMode::Off && self.strength > 0
    }
}
/// Everything the Visuals page sets; saved in appearance.json.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Visuals {
    /// Which shader the effect amounts were set for; files without it predate this one.
    #[serde(default = "wallpaper_model")]
    pub effects_model: u8,
    /// Frames per second for moving effects, 4 to 30.
    pub fps: u8,
    /// A fixed time of day in seconds for every moving effect; `None` follows the clock.
    pub time: Option<u32>,
    pub effects: VisualEffects,
    pub background: Background,
    /// Chrome shadow: text drawn again behind itself, offset in font pixels (0 to 4).
    pub shadow: bool,
    pub shadow_x: u8,
    pub shadow_y: u8,
    /// Chrome border: the frame style, and how far edge tiles start from corners (0 to 32).
    pub border: Border,
    pub corner_inset: u8,
    /// Chrome panel inset: room around the document text in font pixels (0 to 8).
    pub inset_x: u8,
    pub inset_y: u8,
    /// The lace layer's settings.
    pub lace: LaceSettings,
}
impl Default for Visuals {
    fn default() -> Self {
        Self {
            effects_model: EFFECTS_MODEL,
            fps: 12,
            time: None,
            effects: VisualEffects::NEUTRAL,
            background: Background::default(),
            shadow: false,
            shadow_x: 1,
            shadow_y: 1,
            border: Border::Lines,
            corner_inset: 16,
            inset_x: 0,
            inset_y: 0,
            lace: LaceSettings::default(),
        }
    }
}
impl Visuals {
    /// The defaults a theme brings, as applying a machine does in ShaderWallpaper.
    pub fn for_theme(theme: Theme) -> Self {
        match theme {
            Theme::ZxSpectrum | Theme::ZxBlue => Machine::ZxSpectrum.visuals(),
            Theme::Atari | Theme::AtariSt => Machine::AtariSt.visuals(),
            Theme::MacSystem2 => Machine::MacSystem2.visuals(),
            Theme::GameBoy => Machine::GameBoy.visuals(),
            _ => Self::default(),
        }
    }
    /// These settings with amounts saved for ShaderWallpaper's shader moved to this one.
    pub fn current(self) -> Self {
        if self.effects_model >= EFFECTS_MODEL {
            return self;
        }
        Self {
            effects_model: EFFECTS_MODEL,
            effects: self.effects.from_wallpaper(),
            ..self
        }
    }
    pub fn normalized(self) -> Self {
        let v = self.current();
        Self {
            fps: v.fps.clamp(4, 30),
            time: v.time.map(|t| t.min(86_399)),
            effects: v.effects.normalized(),
            background: v.background.normalized(),
            shadow_x: v.shadow_x.min(4),
            shadow_y: v.shadow_y.min(4),
            corner_inset: v.corner_inset.min(32),
            inset_x: v.inset_x.min(8),
            inset_y: v.inset_y.min(8),
            lace: v.lace.normalized(),
            ..v
        }
    }
    /// The machine whose effect amounts these are, if any.
    pub fn machine(&self) -> Option<Machine> {
        Machine::ALL
            .into_iter()
            .find(|m| m.visuals().effects == self.effects)
    }
    /// The Preset row entry these amounts match: a machine first, then a look.
    pub fn preset(&self) -> Option<Preset> {
        self.machine().map(Preset::Machine).or_else(|| {
            Look::ALL
                .into_iter()
                .find(|l| l.effects() == self.effects)
                .map(Preset::Look)
        })
    }
    /// Moving effects with a live clock need a new frame at `fps`; a fixed time is still.
    pub fn animated(&self) -> bool {
        self.time.is_none()
            && (self.effects.animated() || (self.background.enabled() && self.background.speed > 0))
    }
    /// The shader's time: seconds since midnight held at whole frames, or the fixed time.
    pub fn effect_time(&self, seconds_since_midnight: f64) -> f32 {
        match self.time {
            Some(fixed) => fixed as f32,
            None => {
                let fps = f64::from(self.fps.max(1));
                (seconds_since_midnight * fps).floor() as f32 / fps as f32
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lines_alone_are_on_by_default_and_a_single_saved_style_turns_on_alone() {
        let d = LaceSettings::default();
        let on: Vec<LaceStyle> = LaceStyle::ALL
            .into_iter()
            .filter(|&s| d.styles.get(s).on)
            .collect();
        assert_eq!(on, [LaceStyle::Lines]);
        // The one-style setting of the previous build.
        let old: Visuals =
            serde_json::from_str(r#"{"lace":{"enabled":true,"style":"thorns"}}"#).unwrap();
        let lace = old.normalized().lace;
        assert!(lace.styles.thorns.on && !lace.styles.lines.on);
        let json = serde_json::to_string(&lace).unwrap();
        assert!(!json.contains("\"style\""), "{json}");
        let again: LaceSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(again, lace);
    }
    #[test]
    fn style_settings_are_clamped_to_each_style_s_ranges() {
        let mut v = Visuals::default();
        v.lace.styles.vine = StyleLook {
            on: true,
            mix: 0.0,
            colour: LaceColour::Leaf,
            size: 9.0,
            spacing: -1.0,
            detail: f32::NAN,
        };
        let vine = v.normalized().lace.styles.vine;
        let [size, spacing, detail] = LaceStyle::Vine.params();
        let (size, spacing, detail) = (size.unwrap(), spacing.unwrap(), detail.unwrap());
        assert_eq!(vine.mix, 0.05);
        assert_eq!(vine.size, size.high);
        assert_eq!(vine.spacing, spacing.low);
        assert_eq!(vine.detail, detail.default);
        // Each style's defaults sit inside its ranges, on a step.
        for style in LaceStyle::ALL {
            let look = LaceStyles::default().get(style).to_owned();
            for (param, value) in style.params().into_iter().zip(look.shape()) {
                let Some(p) = param else { continue };
                assert!((p.low..=p.high).contains(&value), "{style:?} {}", p.title);
                let steps = (value - p.low) / p.step;
                assert!(
                    (steps - steps.round()).abs() < 1e-4,
                    "{style:?} {}",
                    p.title
                );
            }
        }
        assert!(LaceStyle::Lines.params().iter().all(Option::is_none));
    }
    #[test]
    fn lace_colours_come_from_the_palette_or_are_fixed() {
        let p = Theme::Vga.palette();
        assert_eq!(LaceColour::Ink.resolve(&p), p.text);
        assert_eq!(LaceColour::Accent.resolve(&p), p.caret);
        assert_eq!(LaceColour::Muted.resolve(&p), p.gutter_text);
        assert_eq!(LaceColour::Highlight.resolve(&p), p.search_active);
        assert_eq!(
            LaceColour::Leaf.resolve(&p),
            LaceColour::Leaf.resolve(&Theme::Amber.palette())
        );
        let names: Vec<&str> = LaceColour::ALL.iter().map(|c| c.name()).collect();
        assert_eq!(
            names,
            [
                "Чорнило",
                "Акцент",
                "Тьмяний",
                "Світлий",
                "Листок",
                "Мох",
                "Золото",
                "Жар",
                "Троянда",
                "Небо",
                "Фіалка",
                "Іній",
                "Кора"
            ]
        );
        assert_eq!(
            serde_json::to_string(&LaceColour::Frost).unwrap(),
            "\"frost\""
        );
    }
    #[test]
    fn lace_styles_are_saved_by_name() {
        let names: Vec<String> = LaceStyle::ALL
            .iter()
            .map(|s| serde_json::to_string(s).unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "\"lines\"",
                "\"vine\"",
                "\"leaves\"",
                "\"thorns\"",
                "\"lightning\"",
                "\"stitch\"",
                "\"circuit\"",
                "\"beads\"",
                "\"rope\"",
                "\"barbed\"",
                "\"roots\"",
                "\"sparks\"",
                "\"flame\"",
                "\"tesla\""
            ]
        );
        let vine: LaceSettings =
            serde_json::from_str(r#"{"styles":{"vine":{"on":true,"mix":0.5}}}"#).unwrap();
        assert!(vine.styles.vine.on && vine.styles.lines.on);
        assert!(serde_json::from_str::<LaceSettings>(r#"{"style":"moss"}"#).is_err());
    }
    #[test]
    fn lace_settings_are_clamped() {
        let wild = |f: fn(&mut LaceSettings)| {
            let mut v = Visuals::default();
            f(&mut v.lace);
            v.normalized().lace
        };
        assert_eq!(wild(|l| l.density = 3.0).density, 1.0);
        assert_eq!(wild(|l| l.strength = 0.0).strength, 0.05);
        assert_eq!(wild(|l| l.spacing = 9).spacing, 3);
        assert_eq!(wild(|l| l.spacing = 0).spacing, 1);
        assert_eq!(wild(|l| l.seed = 0).seed, 1);
        assert_eq!(wild(|l| l.seed = 99).seed, 32);
        assert_eq!(wild(|l| l.density = f32::NAN).density, 0.6);
        assert_eq!(wild(|l| l.strength = f32::INFINITY).strength, 0.35);
    }
    #[test]
    fn effect_rows_use_pixel_ssh_dithergl_and_wallpaper_ranges() {
        let rows = [
            (Effect::Brightness, "Яскравість", 0.5, 1.6, 22),
            (Effect::Curvature, "Кривина", 0.0, 1.0, 20),
            (Effect::ChromaticAberration, "Аберація", 0.0, 1.0, 20),
            (Effect::Afterglow, "Післясвітіння", 0.0, 1.0, 20),
            (Effect::Scanlines, "Розгортка", 0.0, 1.0, 20),
            (Effect::PixelGrid, "Пікс. сітка", 0.0, 1.0, 20),
            (Effect::Jitter, "Тремт. сигналу", 0.0, 1.0, 20),
            (Effect::AntennaHum, "Гул антени", 0.0, 1.0, 20),
            (Effect::Noise, "Сніговий шум", 0.0, 1.0, 20),
            (Effect::Flicker, "Мерехт.", 0.0, 2.0, 40),
            (Effect::Vignette, "Віньєтка", 0.0, 3.0, 60),
            (Effect::Bloom, "Сяйво", 0.0, 2.0, 40),
            (Effect::Separation, "Розділення", 0.0, 6.0, 6),
            (Effect::SeparationStrength, "Сила поділу", 0.0, 1.0, 20),
            (Effect::MatrixSpacing, "Крок матриці", 0.0, 0.5, 20),
            (Effect::InnerSquare, "Внутр. квадрат", 0.0, 1.0, 20),
            (Effect::MatrixBackground, "Крок матриці", 0.0, 1.0, 1),
        ];
        assert_eq!(Effect::ALL.len(), rows.len());
        for ((effect, title, low, high, steps), listed) in rows.into_iter().zip(Effect::ALL) {
            assert_eq!(effect, listed);
            assert_eq!(effect.title(), title);
            assert!(effect.short().chars().count() <= 7, "{title}");
            assert!(effect.title().chars().count() <= 14, "{title}");
            assert_eq!(effect.steps(), steps, "{title}");
            assert!((effect.value_at(0) - low).abs() < 1e-6, "{title}");
            assert!((effect.value_at(steps) - high).abs() < 1e-6, "{title}");
            for step in 0..=steps {
                assert_eq!(
                    effect.step_of(effect.value_at(step)),
                    step,
                    "{title} {step}"
                );
            }
        }
        assert_eq!(Effect::Brightness.label(0.95), "0.95");
        assert_eq!(Effect::MatrixSpacing.label(0.125), "0.125");
        assert_eq!(Effect::InnerSquare.label(0.0), "Вимк.");
        assert_eq!(Effect::InnerSquare.label(0.7), "0.70");
        let names: Vec<String> = (0..=6)
            .map(|s| Effect::Separation.label(s as f32))
            .collect();
        assert_eq!(
            names,
            [
                "Вимк.",
                "Сітка LCD",
                "Точки ЕПТ",
                "Ретроквадрат",
                "Матриця Tetris",
                "Матриця LED",
                "Матриця Game Boy"
            ]
        );
        assert_eq!(Effect::MatrixBackground.label(1.0), "Тема");
        let mut e = VisualEffects::NEUTRAL;
        Effect::Separation.set(&mut e, 6.0);
        Effect::MatrixBackground.set(&mut e, 1.0);
        Effect::Jitter.set(&mut e, 0.4);
        assert_eq!(
            (e.separation, e.matrix_background, e.jitter),
            (Separation::GameboyMatrix, MatrixBackground::Theme, 0.4)
        );
        assert_eq!(Effect::Separation.get(&e), 6.0);
    }
    #[test]
    fn numeric_rows_draw_pixel_ssh_gauges() {
        assert_eq!(meter(0.0, 5), "░░░░░");
        assert_eq!(meter(0.35, 5), "█▓░░░");
        assert_eq!(meter(0.5, 4), "██░░");
        assert_eq!(meter(1.0, 5), "█████");
        assert_eq!(meter(7.0, 3), "███");
        assert_eq!(Effect::Brightness.meter(1.6, 5).as_deref(), Some("█████"));
        assert_eq!(Effect::Flicker.meter(1.0, 4).as_deref(), Some("██░░"));
        assert_eq!(Effect::Separation.meter(2.0, 5), None);
        assert_eq!(Effect::MatrixBackground.meter(1.0, 5), None);
    }
    #[test]
    fn looks_are_pixel_ssh_presets() {
        // Scanlines, grid, aberration, afterglow, curvature, jitter, as pixel-ssh's view crate sets them.
        let table = [
            (
                Look::PixelSsh,
                "Pixel SSH",
                [0.25, 0.16, 0.0, 0.15, 0.0, 0.0],
            ),
            (Look::Crt, "CRT", [0.35, 0.20, 0.15, 0.25, 0.20, 0.0]),
            (Look::Arcade, "Аркада", [0.55, 0.35, 0.45, 0.30, 0.35, 0.15]),
            (Look::Bloom, "Сяйво", [0.65, 0.40, 0.0, 0.75, 0.20, 0.05]),
            (Look::Glitch, "Збій", [0.75, 0.50, 0.90, 0.40, 0.40, 0.50]),
        ];
        assert_eq!(Look::ALL.len(), table.len());
        for (look, name, [scan, grid, aberration, glow, curve, jitter]) in table {
            let e = look.effects();
            assert_eq!(look.name(), name);
            assert_eq!(
                VisualEffects {
                    scanlines: scan,
                    pixel_grid: grid,
                    chromatic_aberration: aberration,
                    afterglow: glow,
                    curvature: curve,
                    jitter,
                    ..VisualEffects::NEUTRAL
                },
                e,
                "{name}"
            );
            let v = Visuals {
                effects: e,
                ..Visuals::default()
            };
            assert_eq!(v.preset(), Some(Preset::Look(look)));
        }
        assert!(Look::Glitch.effects().animated());
        assert!(Look::Crt.effects().animated());
    }
    #[test]
    fn machines_keep_wallpaper_render_defaults_with_retuned_effects() {
        for (machine, fps) in [
            (Machine::ZxSpectrum, 12),
            (Machine::AtariSt, 14),
            (Machine::MacSystem2, 10),
            (Machine::GameBoy, 8),
        ] {
            let v = machine.visuals();
            assert_eq!(v.fps, fps, "{machine:?}");
            assert_eq!(v.machine(), Some(machine));
            assert_eq!(v.preset(), Some(Preset::Machine(machine)));
            assert_eq!(
                v.effects,
                v.effects.normalized(),
                "{machine:?} stays in range"
            );
            assert_eq!(
                (
                    v.shadow,
                    v.shadow_x,
                    v.shadow_y,
                    v.border,
                    v.corner_inset,
                    v.inset_x,
                    v.inset_y
                ),
                (true, 1, 1, Border::Single, 16, 2, 0),
                "{machine:?}"
            );
        }
        // Colour tubes get Pixel SSH's grille; the Game Boy's LCD gets ditherGL's matrix.
        assert!(Machine::ZxSpectrum.visuals().effects.pixel_grid > 0.0);
        assert!(Machine::AtariSt.visuals().effects.chromatic_aberration > 0.0);
        let lcd = Machine::GameBoy.visuals().effects;
        assert_eq!(
            (lcd.separation, lcd.matrix_background, lcd.scanlines),
            (Separation::GameboyMatrix, MatrixBackground::Theme, 0.0)
        );
        assert_eq!(
            Visuals::for_theme(Theme::ZxSpectrum),
            Machine::ZxSpectrum.visuals()
        );
        assert_eq!(Visuals::for_theme(Theme::Atari), Machine::AtariSt.visuals());
        assert_eq!(
            Visuals::for_theme(Theme::MacSystem2),
            Machine::MacSystem2.visuals()
        );
        assert_eq!(
            Visuals::for_theme(Theme::GameBoy),
            Machine::GameBoy.visuals()
        );
        let plain = Visuals::for_theme(Theme::GreenCrt);
        assert!(plain.effects.is_neutral() && !plain.shadow);
        assert_eq!((plain.border, plain.inset_x), (Border::Lines, 0));
        assert_eq!(plain.preset(), None);
    }
    #[test]
    fn monochrome_tubes_glow_in_their_phosphor() {
        assert_eq!(Phosphor::for_theme(Theme::Amber), Phosphor::Amber);
        assert_eq!(Phosphor::for_theme(Theme::GreenCrt), Phosphor::Green);
        assert_eq!(Phosphor::for_theme(Theme::MacSystem2), Phosphor::White);
        assert_eq!(Phosphor::for_theme(Theme::GameBoy), Phosphor::White);
        assert_eq!(Phosphor::for_theme(Theme::Atari), Phosphor::Color);
        let indices: Vec<u8> = [
            Phosphor::Color,
            Phosphor::Amber,
            Phosphor::Green,
            Phosphor::White,
        ]
        .map(Phosphor::index)
        .into();
        assert_eq!(indices, [0, 1, 2, 3]);
    }
    #[test]
    fn neutral_means_nothing_visible_and_moving_effects_animate() {
        assert!(VisualEffects::NEUTRAL.is_neutral());
        // Matrix settings only matter once a separation mode is on.
        let idle = VisualEffects {
            matrix_spacing: 0.3,
            inner_square: 0.0,
            separation_strength: 1.0,
            matrix_background: MatrixBackground::Theme,
            ..VisualEffects::NEUTRAL
        };
        assert!(idle.is_neutral());
        assert!(!VisualEffects {
            separation: Separation::CrtDots,
            ..idle
        }
        .is_neutral());
        for moving in [
            VisualEffects {
                curvature: 0.1,
                ..VisualEffects::NEUTRAL
            },
            VisualEffects {
                chromatic_aberration: 0.1,
                ..VisualEffects::NEUTRAL
            },
            VisualEffects {
                afterglow: 0.1,
                ..VisualEffects::NEUTRAL
            },
            VisualEffects {
                noise: 0.1,
                ..VisualEffects::NEUTRAL
            },
            VisualEffects {
                flicker: 0.1,
                ..VisualEffects::NEUTRAL
            },
            VisualEffects {
                jitter: 0.1,
                ..VisualEffects::NEUTRAL
            },
            VisualEffects {
                antenna_hum: 0.1,
                ..VisualEffects::NEUTRAL
            },
        ] {
            assert!(moving.animated(), "{moving:?}");
        }
        assert!(!VisualEffects {
            bloom: 1.0,
            vignette: 1.0,
            pixel_grid: 1.0,
            ..VisualEffects::NEUTRAL
        }
        .animated());
    }
    #[test]
    fn curvature_bends_like_pixel_ssh_and_unbends_back() {
        let e = VisualEffects {
            curvature: 1.0,
            ..VisualEffects::NEUTRAL
        };
        assert_eq!(e.bend((0.5, 0.5), 0.0), (0.5, 0.5));
        // Pixel SSH: uv = cc + cc * (cc.yx / 3)^2 * curvature * 0.28.
        let (u, v) = e.bend((0.0, 0.0), 0.0);
        let edge = -1.0 - 0.28 / 9.0;
        assert!((u - (edge + 1.0) * 0.5).abs() < 1e-6 && (v - (edge + 1.0) * 0.5).abs() < 1e-6);
        for time in [0.0, 1.0, 1234.5] {
            for p in [(0.1, 0.2), (0.9, 0.05), (0.5, 0.97)] {
                let q = e.bend(e.unbend(p, time), time);
                assert!(
                    (p.0 - q.0).abs() < 1e-5 && (p.1 - q.1).abs() < 1e-5,
                    "{p:?} {time}"
                );
            }
        }
        // The anode breathes with time, so the mapping follows the frame it was drawn at.
        assert_ne!(e.bend((0.1, 0.1), 1.0), e.bend((0.1, 0.1), 0.0));
    }
    #[test]
    fn time_follows_the_clock_in_whole_frames_or_stays_fixed() {
        let live = Machine::AtariSt.visuals();
        assert!(live.animated());
        assert_eq!(
            live.effect_time(100.123),
            (100.123f64 * 14.0).floor() as f32 / 14.0
        );
        let fixed = Visuals {
            time: Some(3600),
            ..live
        };
        assert!(!fixed.animated());
        assert_eq!(fixed.effect_time(100.123), 3600.0);
        assert!(!Visuals::default().animated());
    }
    #[test]
    fn stored_values_are_pulled_into_range() {
        let v = Visuals {
            fps: 99,
            time: Some(999_999),
            shadow_x: 9,
            shadow_y: 7,
            corner_inset: 99,
            inset_x: 20,
            inset_y: 9,
            effects: VisualEffects {
                brightness: 9.0,
                curvature: -1.0,
                noise: f32::NAN,
                vignette: 7.0,
                matrix_spacing: 2.0,
                ..VisualEffects::NEUTRAL
            },
            ..Visuals::default()
        }
        .normalized();
        assert_eq!((v.fps, v.time), (30, Some(86_399)));
        assert_eq!(
            (v.shadow_x, v.shadow_y, v.corner_inset, v.inset_x, v.inset_y),
            (4, 4, 32, 8, 8)
        );
        let e = v.effects;
        assert_eq!(
            (
                e.brightness,
                e.curvature,
                e.noise,
                e.vignette,
                e.matrix_spacing
            ),
            (1.6, 0.0, 0.0, 3.0, 0.5)
        );
        assert_eq!(Visuals { fps: 1, ..v }.normalized().fps, 4);
    }
    #[test]
    fn wallpaper_amounts_from_older_files_move_to_the_new_scales() {
        // Saved by the previous build: no model marker, ShaderWallpaper's Atari ST amounts.
        let atari: Visuals = serde_json::from_str(
            r#"{"fps":14,"effects":{"brightness":0.96,"curvature":0.014,"chromatic_aberration":0.18,
            "afterglow":0.12,"noise":0.55,"flicker":0.45,"scanlines":0.42},"shadow":true,
            "border":"single","inset_x":2}"#,
        )
        .unwrap();
        assert_eq!(atari.current().effects, Machine::AtariSt.visuals().effects);
        assert_eq!(
            atari.normalized().preset(),
            Some(Preset::Machine(Machine::AtariSt))
        );
        let custom: Visuals = serde_json::from_str(
            r#"{"effects":{"brightness":1.1,"curvature":0.04,"chromatic_aberration":0.75,
            "afterglow":0.6,"noise":1.0,"flicker":0.3,"scanlines":0.625}}"#,
        )
        .unwrap();
        let e = custom.normalized().effects;
        assert_eq!(
            (
                e.brightness,
                e.curvature,
                e.chromatic_aberration,
                e.afterglow,
                e.noise,
                e.flicker,
                e.scanlines
            ),
            (1.1, 0.5, 0.5, 0.5, 0.5, 0.3, 0.5)
        );
        // Files from this build round-trip unchanged.
        let saved = serde_json::to_string(&Machine::GameBoy.visuals()).unwrap();
        let back: Visuals = serde_json::from_str(&saved).unwrap();
        assert_eq!(back.current(), Machine::GameBoy.visuals());
    }
    #[test]
    fn files_from_before_the_visuals_page_keep_their_effect() {
        assert_eq!(
            CrtEffect::Wallpaper.visuals(VisualEffects::NEUTRAL),
            Machine::AtariSt.visuals()
        );
        assert!(CrtEffect::Off
            .visuals(VisualEffects::NEUTRAL)
            .effects
            .is_neutral());
        for crt in [CrtEffect::Subtle, CrtEffect::Strong] {
            let e = crt.effects(VisualEffects::NEUTRAL);
            assert!(
                !e.is_neutral() && e.animated() && e == e.normalized(),
                "{crt:?}"
            );
        }
        // The old top-level `effects` block holds wallpaper amounts.
        let custom = VisualEffects {
            noise: 0.3,
            ..VisualEffects::NEUTRAL
        };
        assert_eq!(CrtEffect::Custom.visuals(custom).effects.noise, 0.15);
    }
    #[test]
    fn background_settings_migrate_clamp_and_respect_stopped_clocks() {
        let mut v: Visuals = serde_json::from_str("{}").unwrap();
        assert!(!v.background.enabled());
        v.background = Background {
            mode: BackgroundMode::Water,
            strength: 255,
            speed: 255,
        };
        v = v.normalized();
        assert_eq!((v.background.strength, v.background.speed), (100, 100));
        assert!(v.animated());
        assert_eq!(
            serde_json::from_str::<Visuals>(&serde_json::to_string(&v).unwrap()).unwrap(),
            v
        );
        v.background.speed = 0;
        assert!(!v.animated());
        v.background.speed = 50;
        v.time = Some(123);
        assert!(!v.animated());
    }
}
