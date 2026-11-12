//! Typed appearance changes, independent of panel geometry and input devices.
use crate::{
    appearance::{Appearance, FontFamily, MouseCursor, Theme},
    framebuffer::Framebuffer,
    visuals::{Effect, LaceColour, LaceStyle, LaceStyles, Preset, StyleLook, Visuals},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Value {
    Theme(Theme),
    Screen(Framebuffer),
    Font(FontFamily),
    Size(u16),
    Spacing(u16),
    Cursor(MouseCursor),
    Preset(Option<Preset>),
    /// Effects that match no preset; no list entry equals it.
    Custom,
    Fps(u8),
    Time(Option<u32>),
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
    Flicker(bool),
    Grow(bool),
    CaretSparks(bool),
    /// Which lace style the Ornament rows edit; not a setting.
    Editing(LaceStyle),
    /// The edited style's settings: on, mix in twentieths, colour, a shape row's step.
    OrnOn(bool),
    ArchivePattern(u16),
    ArchiveEnabled(bool),
    ArchiveStrength(u8),
    ArchiveArrangement(crate::lace::archive::Arrangement),
    ArchiveVariation(u8),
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
    Palette,
    PaletteLook,
    Lace,
    Ornament,
    Archive,
    Motion,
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
            Value::LaceDensity(n) => self.visuals_mut().lace.density = f32::from(n) / 20.0,
            Value::LaceStrength(n) => self.visuals_mut().lace.strength = f32::from(n) / 20.0,
            Value::LaceSpacing(n) => self.visuals_mut().lace.spacing = n,
            Value::LaceSerifs(on) => self.visuals_mut().lace.serifs = on,
            Value::LaceSeed(n) => self.visuals_mut().lace.seed = u32::from(n),
            Value::Font(font) => {
                let t = self.settings.editor_typography_mut();
                let zoom = t.scale_percent();
                t.family = font;
                t.size_px = font.cell().1;
                t.zoom_percent = zoom;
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
    }
    pub fn reset(&mut self, scope: Reset) {
        match scope {
            Reset::Archive => {
                let settings = &mut self.visuals_mut().lace.styles.archive;
                *settings = crate::lace::archive::Settings {
                    enabled: settings.enabled,
                    ..Default::default()
                };
            }
            Reset::Motion => {
                let styles = &mut self.visuals_mut().lace.styles;
                (styles.flicker, styles.grow, styles.caret_sparks) = (false, false, false);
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
                    lace: current.lace,
                    ..Visuals::for_theme(self.settings.theme)
                });
            }
        }
    }
}
