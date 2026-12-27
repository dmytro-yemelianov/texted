//! Typed appearance changes, independent of panel geometry and input devices.
use crate::{
    appearance::{Appearance, FontFamily, MouseCursor, Theme},
    framebuffer::Framebuffer,
    visuals::{Effect, LaceColour, LaceStyle, LaceStyles, Preset, StyleLook, Visuals},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Value {
    EditorRender(crate::appearance::EditorRender),
    Kerning(bool),
    FontLigatures(bool),
    NibTilt(u8),
    WritingSpeed(u8),
    TypingPace(bool),
    ScreenInk(bool),
    Typos(u8),
    Mistakes(u8),
    Doubts(u8),
    Mended(u8),
    Mend(crate::writing::Mend),
    Tool(crate::appearance::Tool),
    Paper(crate::appearance::Paper),
    Hand(crate::writing::Hand),
    Press(u8),
    Uneven(u8),
    Stock(crate::writing::Stock),
    Under(crate::writing::Under),
    CapitalFlourishes(crate::appearance::Flourishes),
    EditorInitials(bool),
    InitialPen(bool),
    InitialLines(u8),
    InitialScope(bool),
    InitialPattern(crate::publication::InitialPattern),
    InitialPalette(crate::publication::InitialPalette),
    InitialSeed(u32),
    InitialGrid(crate::publication::PixelGrid),
    InitialDetail(crate::publication::PixelDetail),
    InitialDither(u8),
    Design(crate::design::Design),
    Theme(Theme),
    Screen(Framebuffer),
    Font(FontFamily),
    VectorFont(crate::appearance::VectorFontFamily),
    Size(u16),
    Spacing(u16),
    Cursor(MouseCursor),
    Preset(Option<Preset>),
    /// Effects that match no preset; no list entry equals it.
    Custom,
    Fps(u8),
    Time(Option<u32>),
    BackgroundMode(crate::visuals::BackgroundMode),
    BackgroundStrength(u8),
    BackgroundSpeed(u8),
    /// An effect by its Effect::ALL index, at a step of its range.
    Effect(usize, u16),
    Shadow(bool),
    /// A shadow offset in font pixels; `true` is horizontal.
    Offset(bool, u8),
    Border(texted_app::visuals::Border),
    Corner(u8),
    /// A panel inset in font pixels; `true` is horizontal.
    Inset(bool, u8),
    Lace(bool),
    /// Whether lace styles follow letter shapes.
    ByLetter(bool),
    Dividers(bool),
    Flourishes(bool),
    FlourishShape(usize, u16),
    Flicker(bool),
    Grow(bool),
    CaretSparks(bool),
    SparkMotion(crate::lace::sparks::Motion),
    SparkColours(crate::lace::sparks::Colours),
    SparkCount(u8),
    SparkSpread(u8),
    SparkLife(u8),
    SparkTrails(bool),
    PenGuide(bool),
    SparkWind(u8),
    SparkGusts(u8),
    SparkSwirl(u8),
    Typewriter(bool),
    /// Which lace style the Ornament rows edit; not a setting.
    Editing(LaceStyle),
    /// The edited style's settings: on, mix in twentieths, colour, a shape row's step.
    OrnOn(bool),
    ArchivePattern(u16),
    ArchiveEnabled(bool),
    ArchiveStrength(u8),
    ArchiveArrangement(crate::lace::archive::Arrangement),
    ArchiveVariation(u8),
    ArchiveVaried(bool),
    ArchiveColours(crate::lace::archive::Colours),
    ArchiveSize(crate::lace::archive::Size),
    OrnMix(u8),
    OrnColour(LaceColour),
    OrnShape(usize, u16),
    /// Lace density in twentieths, 0 to 20.
    LaceDensity(u8),
    /// Lace strength in twentieths, 1 to 20.
    LaceStrength(u8),
    LaceSpacing(u8),
    LaceSerifs(bool),
    LaceSeed(u8),
}

pub(crate) enum Reset {
    Writing,
    Background,
    Text,
    Initials,
    Palette,
    PaletteLook,
    Lace,
    Ornament,
    Archive,
    Motion,
    Flourish,
}

pub(crate) struct AppearanceEdit<'a> {
    settings: &'a mut Appearance,
    editing: &'a mut LaceStyle,
}
impl<'a> AppearanceEdit<'a> {
    pub fn new(settings: &'a mut Appearance, editing: &'a mut LaceStyle) -> Self {
        Self { settings, editing }
    }
    fn visuals_mut(&mut self) -> &mut Visuals {
        let current = self.settings.visuals();
        self.settings.visuals.get_or_insert(current)
    }
    fn look_mut(&mut self) -> &mut StyleLook {
        let editing = *self.editing;
        self.visuals_mut().lace.styles.get_mut(editing)
    }
    pub fn apply(&mut self, value: Value) {
        match value {
            Value::BackgroundMode(mode) => self.visuals_mut().background.mode = mode,
            Value::BackgroundStrength(v) => self.visuals_mut().background.strength = v.min(100),
            Value::BackgroundSpeed(v) => self.visuals_mut().background.speed = v.min(100),
            Value::Kerning(on) => self.settings.vector_typography.kerning = on,
            Value::FontLigatures(on) => self.settings.vector_typography.ligatures = on,
            Value::NibTilt(v) => self.settings.vector_typography.nib_tilt = v,
            Value::WritingSpeed(v) => self.settings.vector_typography.writing_speed = v,
            Value::Tool(v) => self.settings.vector_typography.tool = v,
            Value::Paper(v) => self.settings.paper = v,
            Value::Hand(v) => self.settings.writing.hand = v,
            Value::Press(v) => self.settings.writing.press = v,
            Value::Uneven(v) => self.settings.writing.uneven = v,
            Value::Stock(v) => self.settings.writing.stock = v,
            Value::Under(v) => self.settings.writing.under = v,
            Value::Typos(v) => self.settings.writing.typos = v,
            Value::Mistakes(v) => self.settings.writing.mistakes = v,
            Value::Doubts(v) => self.settings.writing.doubts = v,
            Value::Mended(v) => self.settings.writing.mended = v,
            Value::Mend(v) => self.settings.writing.mend = v,
            Value::ScreenInk(on) => self.settings.writing.screen = on,
            Value::CapitalFlourishes(v) => self.settings.vector_typography.flourishes = v,
            Value::TypingPace(on) => self.settings.vector_typography.typing_pace = on,
            Value::InitialPen(v) => self.settings.editor_initial_style.pen = v,
            Value::InitialLines(v) => self.settings.editor_initial_style.lines = v,
            Value::InitialScope(v) => self.settings.editor_initial_style.every_paragraph = v,
            Value::InitialPattern(v) => self.settings.editor_initial_style.art.pattern = v,
            Value::InitialPalette(v) => self.settings.editor_initial_style.art.palette = v,
            Value::InitialSeed(v) => self.settings.editor_initial_style.art.seed = v,
            Value::InitialGrid(v) => self.settings.editor_initial_style.art.pixels.grid = v,
            Value::InitialDetail(v) => self.settings.editor_initial_style.art.pixels.detail = v,
            Value::InitialDither(v) => self.settings.editor_initial_style.art.pixels.dither = v,
            Value::EditorInitials(on) => self.settings.editor_initials = on,
            Value::EditorRender(mode) => self.settings.editor_render = mode,
            Value::Design(design) => design.apply(self.settings),
            // A palette changes only the colours; machines' looks live on the Screen tab.
            Value::Theme(theme) => {
                if self.settings.theme != theme {
                    self.settings.theme = theme;
                    self.settings.colors.clear();
                }
            }
            Value::Screen(screen) => self.settings.framebuffer = screen,
            Value::Preset(preset) => {
                let v = self.visuals_mut();
                *v = match preset {
                    // A machine brings its timing and chrome, as in ShaderWallpaper.
                    Some(Preset::Machine(machine)) => Visuals {
                        time: v.time,
                        lace: v.lace,
                        ..machine.visuals()
                    },
                    // Pixel SSH's presets only set the effects.
                    Some(Preset::Look(look)) => Visuals {
                        effects: look.effects(),
                        ..*v
                    },
                    None => Visuals {
                        effects: Default::default(),
                        ..*v
                    },
                };
            }
            Value::Custom => {}
            Value::Fps(fps) => self.visuals_mut().fps = fps,
            Value::Time(time) => self.visuals_mut().time = time,
            Value::Effect(index, step) => {
                let effect = Effect::ALL[index];
                effect.set(&mut self.visuals_mut().effects, effect.value_at(step));
            }
            Value::Shadow(on) => self.visuals_mut().shadow = on,
            Value::Offset(true, n) => self.visuals_mut().shadow_x = n,
            Value::Offset(false, n) => self.visuals_mut().shadow_y = n,
            Value::Border(border) => self.visuals_mut().border = border,
            Value::Corner(n) => self.visuals_mut().corner_inset = n,
            Value::Inset(true, n) => self.visuals_mut().inset_x = n,
            Value::Inset(false, n) => self.visuals_mut().inset_y = n,
            Value::Lace(on) => self.visuals_mut().lace.enabled = on,
            Value::ByLetter(on) => self.visuals_mut().lace.styles.by_letter = on,
            Value::Dividers(on) => self.visuals_mut().lace.styles.dividers = on,
            Value::Flourishes(on) => self.visuals_mut().lace.styles.flourishes = on,
            Value::Flicker(on) => self.visuals_mut().lace.styles.flicker = on,
            Value::Grow(on) => self.visuals_mut().lace.styles.grow = on,
            Value::Typewriter(on) => self.settings.typewriter = on,
            Value::SparkMotion(v) => self
                .visuals_mut()
                .lace
                .styles
                .typing_particles
                .motion
                .toggle(v),
            Value::SparkColours(v) => self.visuals_mut().lace.styles.typing_particles.colours = v,
            Value::SparkCount(v) => self.visuals_mut().lace.styles.typing_particles.count = v,
            Value::SparkSpread(v) => self.visuals_mut().lace.styles.typing_particles.spread = v,
            Value::SparkLife(v) => self.visuals_mut().lace.styles.typing_particles.lifetime = v,
            Value::SparkWind(v) => self.visuals_mut().lace.styles.typing_particles.wind = v,
            Value::SparkGusts(v) => self.visuals_mut().lace.styles.typing_particles.gusts = v,
            Value::SparkSwirl(v) => self.visuals_mut().lace.styles.typing_particles.swirl = v,
            Value::PenGuide(v) => self.visuals_mut().lace.styles.typing_particles.guide = v,
            Value::SparkTrails(v) => self.visuals_mut().lace.styles.typing_particles.trails = v,
            Value::CaretSparks(on) => self.visuals_mut().lace.styles.caret_sparks = on,
            Value::Editing(style) => *self.editing = style,
            Value::OrnOn(on) => self.look_mut().on = on,
            Value::ArchivePattern(number) => {
                let lace = &mut self.visuals_mut().lace;
                lace.styles.archive.pattern = crate::lace::archive::pattern(number).number;
                lace.styles.archive.enabled = true;
                lace.styles.dividers = true;
                lace.enabled = true;
            }
            Value::ArchiveEnabled(on) => {
                let lace = &mut self.visuals_mut().lace;
                lace.styles.archive.enabled = on;
                if on {
                    lace.enabled = true;
                    lace.styles.dividers = true;
                }
            }
            Value::ArchiveStrength(value) => {
                self.visuals_mut().lace.styles.archive.strength = f32::from(value) / 20.0
            }
            Value::ArchiveColours(colours) => {
                self.visuals_mut().lace.styles.archive.colours = colours
            }
            Value::ArchiveSize(size) => self.visuals_mut().lace.styles.archive.size = size,
            Value::ArchiveArrangement(mode) => {
                self.visuals_mut().lace.styles.archive.arrangement = mode
            }
            Value::ArchiveVaried(on) => self.visuals_mut().lace.styles.archive.varied = on,
            Value::ArchiveVariation(n) => {
                self.visuals_mut().lace.styles.archive.variation = n.clamp(1, 8)
            }
            Value::OrnMix(n) => self.look_mut().mix = f32::from(n) / 20.0,
            Value::OrnColour(colour) => self.look_mut().colour = colour,
            Value::OrnShape(i, step) => {
                if let Some(p) = self.editing.params()[i] {
                    let look = self.look_mut();
                    let value = p.value_at(step);
                    match i {
                        0 => look.size = value,
                        1 => look.spacing = value,
                        _ => look.detail = value,
                    }
                }
            }
            Value::FlourishShape(i, step) => {
                if let Some(p) = crate::visuals::FlourishSettings::PARAMS.get(i) {
                    self.visuals_mut()
                        .lace
                        .styles
                        .flourish
                        .set(i, p.value_at(step).clamp(p.low, p.high));
                }
            }
            Value::LaceDensity(n) => self.visuals_mut().lace.density = f32::from(n) / 20.0,
            Value::LaceStrength(n) => self.visuals_mut().lace.strength = f32::from(n) / 20.0,
            Value::LaceSpacing(n) => self.visuals_mut().lace.spacing = n,
            Value::LaceSerifs(on) => self.visuals_mut().lace.serifs = on,
            Value::LaceSeed(n) => self.visuals_mut().lace.seed = u32::from(n),
            Value::VectorFont(family) => self.settings.vector_typography.family = family,
            Value::Font(font) => {
                let t = self.settings.editor_typography_mut();
                let zoom = t.scale_percent();
                t.family = font;
                t.size_px = font.cell().1;
                t.zoom_percent = zoom;
            }
            Value::Size(size) if self.settings.vector_editor() => {
                self.settings.vector_typography.zoom_percent = size
            }
            Value::Spacing(spacing) if self.settings.vector_editor() => {
                self.settings.vector_typography.line_spacing = spacing
            }
            Value::Size(size) => {
                let t = self.settings.editor_typography_mut();
                t.size_px = t.family.cell().1;
                t.zoom_percent = size;
            }
            Value::Spacing(spacing) => self.settings.editor_typography_mut().line_spacing = spacing,
            Value::Cursor(cursor) => self.settings.mouse_cursor = cursor,
        }
        self.settings.editor_typography_mut().normalize();
        self.settings.vector_typography.normalize();
    }
    pub fn reset(&mut self, scope: Reset) {
        match scope {
            Reset::Background => {
                self.settings.paper = Default::default();
                self.visuals_mut().background = Default::default();
            }
            Reset::Writing => self.settings.writing = Default::default(),
            Reset::Archive => {
                let settings = &mut self.visuals_mut().lace.styles.archive;
                *settings = crate::lace::archive::Settings {
                    enabled: settings.enabled,
                    ..Default::default()
                };
            }
            Reset::Initials => self.settings.editor_initial_style = Default::default(),
            Reset::Text => {
                self.settings.editor_render = Default::default();
                self.settings.vector_typography = Default::default();
                self.settings.typography = Default::default();
                self.settings.pixel_typography = Default::default();
                self.settings.mouse_cursor = Default::default();
            }
            Reset::Flourish => self.visuals_mut().lace.styles.flourish = Default::default(),
            Reset::Motion => {
                let styles = &mut self.visuals_mut().lace.styles;
                (styles.flicker, styles.grow, styles.caret_sparks) = (false, false, false);
                styles.typing_particles = Default::default();
            }
            Reset::Ornament => {
                let defaults = LaceStyles::default_of(*self.editing);
                let look = self.look_mut();
                *look = StyleLook {
                    on: look.on,
                    ..defaults
                };
            }
            Reset::Palette => {
                self.settings.theme = Theme::default();
                self.settings.colors.clear();
            }
            Reset::Lace => {
                let lace = &mut self.visuals_mut().lace;
                let mut styles = lace.styles;
                // These two fields belong to Lace, the others to Ornament/Motion.
                styles.dividers = false;
                styles.flourishes = false;
                *lace = crate::visuals::LaceSettings {
                    enabled: lace.enabled,
                    styles,
                    ..Default::default()
                };
            }
            Reset::PaletteLook => {
                let current = self.settings.visuals();
                self.settings.visuals = Some(Visuals {
                    time: current.time,
                    background: current.background,
                    lace: current.lace,
                    ..Visuals::for_theme(self.settings.theme)
                });
            }
        }
    }
}
