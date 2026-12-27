//! Appearance panel interaction and drawing, sharing native and compact framebuffer geometry.
use crate::keys::{Key, NamedKey};
use crate::{
    appearance_edit::{AppearanceEdit, Reset, Value},
    dropdown::{Dropdown, Popup},
    graphics::{draw_box, draw_rect, DrawList, FontEngine},
};
use std::{cell::RefCell, sync::Arc};
use texted_app::{
    appearance::{Appearance, FontFamily, MouseCursor, Palette, Theme},
    framebuffer::Framebuffer,
    input::KeyInput,
    visuals::{Effect, LaceColour, LaceStyle, Look, Machine, Preset},
};
#[path = "archive_ui.rs"]
mod archive_ui;
#[path = "design_ui.rs"]
mod design_ui;
use crate::design::Design;
#[path = "initial_ui.rs"]
mod initial_ui;
#[path = "motion_ui.rs"]
mod motion_ui;
#[path = "settings_navigation.rs"]
mod navigation;
#[path = "ornament_ui.rs"]
mod ornament;
use crate::lace::archive;
use navigation::{group_of, Strip as TabStrip, GROUPS};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rect {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}
impl Rect {
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x as f32
            && y >= self.y as f32
            && x < (self.x + self.w) as f32
            && y < (self.y + self.h) as f32
    }
}

/// Style fields: theme, screen, font, size, spacing and cursor.
const STYLE_FIELDS: usize = 6;
/// Visuals fields, as in ShaderWallpaper: machine preset, frame rate, time, then the effects.
const PRESET: usize = STYLE_FIELDS;
const FRAME_RATE: usize = STYLE_FIELDS + 1;
const TIME: usize = STYLE_FIELDS + 2;
const FIRST_EFFECT: usize = STYLE_FIELDS + 3;
/// Chrome: ShaderWallpaper's text and border shadow.
const SHADOW: usize = FIRST_EFFECT + Effect::ALL.len();
const SHADOW_X: usize = SHADOW + 1;
const SHADOW_Y: usize = SHADOW + 2;
/// Chrome: ShaderWallpaper's border tiles and panel inset.
const BORDER: usize = SHADOW + 3;
const CORNER: usize = BORDER + 1;
const INSET_X: usize = BORDER + 2;
const INSET_Y: usize = BORDER + 3;
/// The lace layer's rows.
const LACE: usize = INSET_Y + 1;
const LACE_DENSITY: usize = INSET_Y + 2;
const LACE_STRENGTH: usize = INSET_Y + 3;
const LACE_SPACING: usize = INSET_Y + 4;
const LACE_SERIFS: usize = INSET_Y + 5;
const LACE_SEED: usize = INSET_Y + 6;
/// Ornaments in empty space.
const LACE_DIVIDERS: usize = INSET_Y + 7;
const LACE_FLOURISH: usize = INSET_Y + 8;
/// The Ornament tab: whether styles follow letter shapes, which style its rows edit, then
/// that style's settings.
const ORN_MATCH: usize = INSET_Y + 9;
const ORN_EDIT: usize = INSET_Y + 10;
const ORN_ON: usize = INSET_Y + 11;
const ORN_MIX: usize = INSET_Y + 12;
const ORN_COLOUR: usize = INSET_Y + 13;
/// The edited style's size, spacing and detail rows.
const ORN_SHAPE: usize = INSET_Y + 14;
/// The Motion tab: flicker, growth and caret sparks.
const MOTION_FLICKER: usize = ORN_SHAPE + 3;
const MOTION_GROW: usize = ORN_SHAPE + 4;
const MOTION_SPARKS: usize = ORN_SHAPE + 5;
const ORN_ENABLE: usize = MOTION_SPARKS + 1;
const ARCHIVE_EDIT: usize = ORN_ENABLE + 1;
const ARCHIVE_ENABLE: usize = ARCHIVE_EDIT + 1;
const ARCHIVE_COLOURS: usize = ARCHIVE_EDIT + 2;
const ARCHIVE_SIZE: usize = ARCHIVE_EDIT + 3;
const ARCHIVE_STRENGTH: usize = ARCHIVE_EDIT + 4;
const ARCHIVE_ARRANGEMENT: usize = ARCHIVE_EDIT + 5;
const ARCHIVE_VARIATION: usize = ARCHIVE_EDIT + 6;
const DESIGN_EDIT: usize = ARCHIVE_VARIATION + 1;
const FLOURISH_ENABLE: usize = DESIGN_EDIT + 1;
const FLOURISH_SHAPE: usize = FLOURISH_ENABLE + 1;
const FLOURISH_END: usize = FLOURISH_SHAPE + 7;
const EDITOR_RENDER: usize = FLOURISH_END;
const EDITOR_KERN: usize = EDITOR_RENDER + 1;
const EDITOR_LIGA: usize = EDITOR_RENDER + 2;
const EDITOR_INITIALS: usize = EDITOR_RENDER + 3;
const TYPEWRITER: usize = EDITOR_RENDER + 4;
const SPARK_MOTION: usize = TYPEWRITER + 1;
const SPARK_COLOURS: usize = TYPEWRITER + 2;
const SPARK_COUNT: usize = TYPEWRITER + 3;
const SPARK_SPREAD: usize = TYPEWRITER + 4;
const SPARK_LIFE: usize = TYPEWRITER + 5;
const SPARK_TRAILS: usize = TYPEWRITER + 6;
const SPARK_WIND: usize = TYPEWRITER + 7;
const SPARK_GUSTS: usize = TYPEWRITER + 8;
const SPARK_SWIRL: usize = TYPEWRITER + 9;
const ARCHIVE_VARIETY: usize = TYPEWRITER + 10;
const INITIAL_LINES: usize = TYPEWRITER + 11;
const INITIAL_SCOPE: usize = TYPEWRITER + 12;
const INITIAL_PATTERN: usize = TYPEWRITER + 13;
const INITIAL_PALETTE: usize = TYPEWRITER + 14;
const INITIAL_SEED: usize = TYPEWRITER + 15;
const INITIAL_GRID: usize = TYPEWRITER + 16;
const INITIAL_DETAIL: usize = TYPEWRITER + 17;
const INITIAL_DITHER: usize = TYPEWRITER + 18;
const BACKGROUND_MODE: usize = TYPEWRITER + 19;
const BACKGROUND_STRENGTH: usize = TYPEWRITER + 20;
const BACKGROUND_SPEED: usize = TYPEWRITER + 21;
const INITIAL_PEN: usize = TYPEWRITER + 22;
const NIB_TILT: usize = TYPEWRITER + 23;
const WRITING_SPEED: usize = TYPEWRITER + 24;
const TYPING_PACE: usize = TYPEWRITER + 25;
const PEN_GUIDE: usize = TYPEWRITER + 26;
const CAPITALS: usize = TYPEWRITER + 27;
const TOOL: usize = TYPEWRITER + 28;
const PAPER: usize = TYPEWRITER + 29;
/// Who writes with real ink, and on what.
const WRITER: usize = TYPEWRITER + 30;
const PRESS: usize = TYPEWRITER + 31;
const UNEVEN: usize = TYPEWRITER + 32;
const STOCK: usize = TYPEWRITER + 33;
const UNDER: usize = TYPEWRITER + 34;
const SCREEN_INK: usize = TYPEWRITER + 35;
const TYPOS: usize = TYPEWRITER + 36;
const MISTAKES: usize = TYPEWRITER + 37;
const DOUBTS: usize = TYPEWRITER + 38;
const MENDED: usize = TYPEWRITER + 39;
const MEND: usize = TYPEWRITER + 40;
const FIELDS: usize = TYPEWRITER + 41;
/// A panel tab: its title and its rows, in order.
struct Tab {
    name: &'static str,
    fields: &'static [usize],
}
/// An effect's row.
const fn effect(e: Effect) -> usize {
    FIRST_EFFECT + e as usize
}
/// Every row sits on one tab; Tab walks the rows in this order.
const TABS: [Tab; 15] = [
    // The palette row draws as a grid of palette cards.
    Tab {
        name: "Палітра",
        fields: &[0],
    },
    Tab {
        name: "Текст",
        fields: &[
            TYPEWRITER,
            EDITOR_RENDER,
            2,
            3,
            4,
            EDITOR_KERN,
            EDITOR_LIGA,
            TOOL,
            NIB_TILT,
            WRITING_SPEED,
            TYPING_PACE,
            CAPITALS,
            PEN_GUIDE,
            5,
        ],
    },
    // The tube: presets, timing, and how the glass and its light look.
    Tab {
        name: "Вигляд",
        fields: &[
            1,
            PRESET,
            FRAME_RATE,
            TIME,
            effect(Effect::Brightness),
            effect(Effect::Curvature),
            effect(Effect::ChromaticAberration),
            effect(Effect::Afterglow),
            effect(Effect::Vignette),
            effect(Effect::Bloom),
        ],
    },
    // What the picture picks up on its way to the tube.
    Tab {
        name: "Сигнал",
        fields: &[
            effect(Effect::Scanlines),
            effect(Effect::Jitter),
            effect(Effect::AntennaHum),
            effect(Effect::Noise),
            effect(Effect::Flicker),
        ],
    },
    // The pixel grid and ditherGL's pixel separation.
    Tab {
        name: "Пікселі",
        fields: &[
            effect(Effect::PixelGrid),
            effect(Effect::Separation),
            effect(Effect::SeparationStrength),
            effect(Effect::MatrixSpacing),
            effect(Effect::InnerSquare),
            effect(Effect::MatrixBackground),
        ],
    },
    Tab {
        name: "Рамка",
        fields: &[SHADOW, SHADOW_X, SHADOW_Y, BORDER, CORNER, INSET_X, INSET_Y],
    },
    Tab {
        name: "З’єднання",
        fields: &[
            LACE,
            LACE_DENSITY,
            LACE_STRENGTH,
            LACE_SPACING,
            LACE_SERIFS,
            LACE_SEED,
            LACE_DIVIDERS,
            LACE_FLOURISH,
        ],
    },
    // The edited style's shape rows show only for styles that have a shape.
    Tab {
        name: "Стилі",
        fields: &[
            ORN_ENABLE,
            ORN_EDIT,
            ORN_MATCH,
            ORN_ON,
            ORN_MIX,
            ORN_COLOUR,
            ORN_SHAPE,
            ORN_SHAPE + 1,
            ORN_SHAPE + 2,
        ],
    },
    Tab {
        name: "Розчерк",
        fields: &[
            FLOURISH_ENABLE,
            FLOURISH_SHAPE,
            FLOURISH_SHAPE + 1,
            FLOURISH_SHAPE + 2,
            FLOURISH_SHAPE + 3,
            FLOURISH_SHAPE + 4,
            FLOURISH_SHAPE + 5,
            FLOURISH_SHAPE + 6,
        ],
    },
    Tab {
        name: "Вишивка",
        fields: &[
            ARCHIVE_EDIT,
            ARCHIVE_ENABLE,
            ARCHIVE_VARIETY,
            ARCHIVE_ARRANGEMENT,
            ARCHIVE_VARIATION,
            ARCHIVE_COLOURS,
            ARCHIVE_SIZE,
            ARCHIVE_STRENGTH,
        ],
    },
    Tab {
        name: "Рух",
        fields: &[
            MOTION_SPARKS,
            SPARK_MOTION,
            SPARK_COLOURS,
            SPARK_COUNT,
            SPARK_SPREAD,
            SPARK_LIFE,
            SPARK_TRAILS,
            SPARK_WIND,
            SPARK_GUSTS,
            SPARK_SWIRL,
            MOTION_FLICKER,
            MOTION_GROW,
        ],
    },
    Tab {
        name: "Дизайн",
        fields: &[DESIGN_EDIT],
    },
    Tab {
        name: "Буквиці",
        fields: &[
            EDITOR_INITIALS,
            INITIAL_LINES,
            INITIAL_SCOPE,
            INITIAL_PEN,
            INITIAL_PATTERN,
            INITIAL_PALETTE,
            INITIAL_SEED,
            INITIAL_GRID,
            INITIAL_DETAIL,
            INITIAL_DITHER,
        ],
    },
    Tab {
        name: "Тло",
        fields: &[
            PAPER,
            BACKGROUND_MODE,
            BACKGROUND_STRENGTH,
            BACKGROUND_SPEED,
        ],
    },
    Tab {
        name: "Рукопис",
        fields: &[
            SCREEN_INK, WRITER, PRESS, UNEVEN, STOCK, UNDER, TYPOS, MISTAKES, DOUBTS, MENDED, MEND,
        ],
    },
];
const DESIGN_TAB: usize = 11;
const WRITING_TAB: usize = 14;
const INITIAL_TAB: usize = 12;
const PALETTE_TAB: usize = 0;
const STYLE_TAB: usize = 1;
const LACE_TAB: usize = 6;
const ORN_TAB: usize = 7;
const FLOURISH_TAB: usize = 8;
const ARCHIVE_TAB: usize = 9;
const MOTION_TAB: usize = 10;
/// The tab that holds a field.
fn tab_of(field: usize) -> usize {
    TABS.iter()
        .position(|t| t.fields.contains(&field))
        .unwrap_or(0)
}
/// Whether a Visuals row only works in a window. Graphics terminals draw lace through
/// the shared raster, so only cell terminals lose the Lace rows.
fn window_only(field: usize, cell_backend: bool, terminal_graphics: bool) -> bool {
    !matches!(
        field,
        TYPEWRITER | NIB_TILT | WRITING_SPEED | TYPING_PACE | CAPITALS | TOOL | PAPER
    ) && field >= STYLE_FIELDS
        && (cell_backend
            || (terminal_graphics
                && (!(LACE..FIELDS).contains(&field)
                    || ((BACKGROUND_MODE..WRITER).contains(&field) && field != PEN_GUIDE))))
}
/// Rows whose values form an ordered scale: they show a slider and never open a list.
fn slider(field: usize) -> bool {
    matches!(
        field,
        3 | 4
            | BACKGROUND_STRENGTH
            | BACKGROUND_SPEED
            | FRAME_RATE
            | TIME
            | SHADOW_X
            | SHADOW_Y
            | CORNER
            | INSET_X
            | INSET_Y
            | LACE_DENSITY
            | LACE_STRENGTH
            | LACE_SPACING
            | LACE_SEED
            | ORN_MIX
            | ARCHIVE_STRENGTH
            | ARCHIVE_VARIATION
            | INITIAL_LINES
            | INITIAL_SEED
            | INITIAL_DITHER
            | SPARK_COUNT
            | SPARK_SPREAD
            | SPARK_LIFE
            | SPARK_WIND
            | SPARK_GUSTS
            | SPARK_SWIRL
            | NIB_TILT
            | WRITING_SPEED
            | PRESS
            | UNEVEN
            | TYPOS
            | MISTAKES
            | DOUBTS
            | MENDED
    ) || (FLOURISH_SHAPE..FLOURISH_END).contains(&field)
        || (ORN_SHAPE..ORN_SHAPE + 3).contains(&field)
        || ((FIRST_EFFECT..SHADOW).contains(&field)
            && !matches!(
                Effect::ALL[field - FIRST_EFFECT],
                Effect::Separation | Effect::MatrixBackground
            ))
}
/// Character cells kept for a slider's value text, left of its track.
const SLIDER_VALUE: usize = 7;
/// How far, in pixels, the pointer may move during a click on the title row before it drags.
const DRAG_SLOP: f32 = 4.0;
/// The most rows shown at once: the tallest tab, so a roomy window never scrolls.
/// Small screens show fewer, and tabs scroll.
const ROWS: usize = {
    let mut most = 0;
    let mut i = 0;
    while i < TABS.len() {
        if TABS[i].fields.len() > most {
            most = TABS[i].fields.len();
        }
        i += 1;
    }
    most
};
struct Panel {
    section: usize,
    help: bool,
    rect: Rect,
    input: usize,
    label_left: usize,
    row_top: usize,
    step: usize,
    row_h: usize,
    pad: usize,
    buttons: usize,
    /// Field rows that fit this screen, 1 to ROWS.
    rows: usize,
}
impl Panel {
    fn new(width: usize, height: usize, compact: bool) -> Self {
        // `tail` holds the buttons and the status line below the rows.
        let (limit, tail, margin, input, row_top, step, row_h, pad) = if compact {
            (400, 32, 8, 72, 48, 16, 16, 8)
        } else {
            (704, 80, 16, 208, 96, 32, 32, 16)
        };
        let help = compact || height >= row_top + tail + step;
        let row_top = if help { row_top } else { 72 };
        let rows = (height.saturating_sub(row_top + tail) / step).clamp(1, ROWS);
        let h = row_top + rows * step + tail;
        let w = width.saturating_sub(margin).min(limit) / 8 * 8;
        Self {
            section: PALETTE_TAB,
            help,
            rect: Rect {
                x: width.saturating_sub(w) / 2 / 8 * 8,
                y: height.saturating_sub(h) / 2 / if compact { 8 } else { 16 }
                    * if compact { 8 } else { 16 },
                w,
                h,
            },
            input,
            label_left: pad,
            row_top,
            step,
            row_h,
            pad,
            buttons: row_top + rows * step + if compact { 0 } else { 16 },
            rows,
        }
    }
    fn placed(width: usize, height: usize, compact: bool, position: Option<(f32, f32)>) -> Self {
        let mut p = Self::new(width, height, compact);
        if let Some((x, y)) = position {
            p.rect.x = x.max(0.0).min(width.saturating_sub(p.rect.w) as f32) as usize / 8 * 8;
            p.rect.y = y.max(0.0).min(height.saturating_sub(p.rect.h) as f32) as usize
                / if compact { 8 } else { 16 }
                * if compact { 8 } else { 16 };
        }
        p
    }
    fn row(&self, row: usize) -> Rect {
        Rect {
            x: self.rect.x + self.input,
            y: self.rect.y + self.row_top + row * self.step,
            w: self.rect.w.saturating_sub(self.input + self.pad),
            h: self.row_h,
        }
    }
    fn done(&self) -> Rect {
        Rect {
            x: self.rect.x + self.rect.w.saturating_sub(4 * self.pad + 48),
            y: self.rect.y + self.buttons,
            w: 48 + 3 * self.pad,
            h: self.row_h,
        }
    }
    fn reset(&self) -> Rect {
        let x = self.rect.x + self.pad;
        // Narrow screens shrink Reset so it stops a pad short of Done.
        let room = self.done().x.saturating_sub(x + self.pad);
        Rect {
            x,
            y: self.rect.y + self.buttons,
            w: (if self.pad == 8 { 96 } else { 168 }).min(room),
            h: self.row_h,
        }
    }
    /// Palette cards per row: two where both fit a name and a few swatches.
    fn palette_columns(&self) -> usize {
        let min = if self.pad == 8 { 168 } else { 300 };
        let room = self.rect.w.saturating_sub(2 * self.pad);
        if room >= 2 * min + self.pad {
            2
        } else {
            1
        }
    }
    /// Rows of palette cards: every row but the last, which holds the colour strip.
    fn card_rows(&self) -> usize {
        self.rows.saturating_sub(1).max(1)
    }
    /// A palette card's place in the grid, across the whole panel width.
    fn card(&self, row: usize, column: usize) -> Rect {
        let columns = self.palette_columns();
        let room = self.rect.w.saturating_sub(2 * self.pad);
        let w = room.saturating_sub((columns - 1) * self.pad) / columns;
        Rect {
            x: self.rect.x + self.pad + column * (w + self.pad),
            y: self.rect.y + self.row_top + row * self.step,
            w,
            h: self.row_h,
        }
    }
    /// The palette's colour strip, in the last row's value column.
    fn strip(&self) -> Option<Rect> {
        (self.rows >= 2).then(|| self.row(self.rows - 1))
    }
    fn groups(&self) -> TabStrip {
        navigation::strip(
            self.rect,
            self.pad == 8,
            true,
            &GROUPS.iter().map(|g| g.name).collect::<Vec<_>>(),
        )
    }
    fn tabs(&self) -> TabStrip {
        navigation::strip(
            self.rect,
            self.pad == 8,
            false,
            &GROUPS[group_of(self.section)]
                .sections
                .iter()
                .map(|&s| TABS[s].name)
                .collect::<Vec<_>>(),
        )
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hit {
    Close,
    Reset,
    /// A row slot; the tab and its scroll decide which field it shows.
    Field(usize),
    /// A tab's title.
    Tab(usize),
    Group(usize),
    GroupStep(bool),
    /// A narrow panel's arrow; `true` turns forward.
    TabStep(bool),
}
#[cfg(test)]
fn hit(width: usize, height: usize, x: f32, y: f32, compact: bool) -> Option<Hit> {
    hit_panel(&Panel::new(width, height, compact), x, y)
}
fn hit_panel(p: &Panel, x: f32, y: f32) -> Option<Hit> {
    if !p.rect.contains(x, y)
        || (y < (p.rect.y + if p.pad == 8 { 24 } else { 36 }) as f32
            && x > (p.rect.x + p.rect.w.saturating_sub(28)) as f32)
    {
        return Some(Hit::Close);
    }
    match p.groups() {
        TabStrip::Titles(titles) => {
            if let Some(group) = titles.iter().position(|t| t.contains(x, y)) {
                return Some(Hit::Group(group));
            }
        }
        TabStrip::Pager { back, forward, .. } => {
            if back.contains(x, y) {
                return Some(Hit::GroupStep(false));
            }
            if forward.contains(x, y) {
                return Some(Hit::GroupStep(true));
            }
        }
    }
    match p.tabs() {
        TabStrip::Titles(titles) => {
            if let Some(tab) = titles.iter().position(|t| t.contains(x, y)) {
                return Some(Hit::Tab(GROUPS[group_of(p.section)].sections[tab]));
            }
        }
        TabStrip::Pager { back, forward, .. } => {
            if back.contains(x, y) {
                return Some(Hit::TabStep(false));
            }
            if forward.contains(x, y) {
                return Some(Hit::TabStep(true));
            }
        }
    }
    for row in 0..p.rows {
        let r = p.row(row);
        if r.contains(x, y) {
            return Some(Hit::Field(row));
        }
    }
    if p.reset().contains(x, y) {
        Some(Hit::Reset)
    } else if p.done().contains(x, y) {
        Some(Hit::Close)
    } else {
        None
    }
}

/// What every face writes in the list, so that they can be compared.
const SAMPLE: &str = "Їжак, ґава і щастя";
/// Where the samples begin in a wide list, after the longest name.
const SAMPLE_X: usize = 290;
struct Choice {
    label: String,
    value: Value,
    enabled: bool,
}
impl Choice {
    fn button_label(&self, compact: bool) -> &str {
        if compact {
            if self.label == "Увімк." {
                return "Так";
            }
            if self.label == "Вимк." {
                return "Ні";
            }
            match self.value {
                Value::ArchiveVaried(false) => return "1",
                Value::ArchiveVaried(true) => return "Усі",
                Value::ArchiveColours(archive::Colours::Theme) => return "Тон",
                Value::ArchiveColours(archive::Colours::Classic) => return "УПА",
                Value::ArchiveSize(archive::Size::Small) => return "1x",
                Value::ArchiveSize(archive::Size::FitRow) => return "Ряд",
                Value::ArchiveArrangement(archive::Arrangement::Repeat) => return "=",
                Value::ArchiveArrangement(archive::Arrangement::Spaced) => return ":",
                Value::ArchiveArrangement(archive::Arrangement::Balanced) => return "<>",
                _ => {}
            }
        }
        &self.label
    }
    fn new(label: String, value: Value) -> Self {
        Self {
            label,
            value,
            enabled: true,
        }
    }
}
pub(crate) struct AppearanceUi {
    pub settings: Appearance,
    pub palette: Palette,
    pub open: bool,
    cell_backend: bool,
    terminal_graphics: bool,
    pub save_status: String,
    focus: usize,
    remembered_sections: [usize; GROUPS.len()],
    /// The first field of the current page shown in the top row.
    scroll: usize,
    /// Rows the panel showed last; small screens show fewer than ROWS.
    rows: std::cell::Cell<usize>,
    dropdown: Option<Dropdown>,
    font_query: String,
    origin: Option<Appearance>,
    accepted: bool,
    position: Option<(f32, f32)>,
    drag: Option<(f32, f32, f32, f32)>,
    previews: Vec<(FontFamily, FontEngine, u64)>,
    preview_clock: u64,
    outline_previews: Vec<(
        crate::appearance::VectorFontFamily,
        u16,
        crate::editor_typography::VectorFont,
    )>,
    font_choices: RefCell<Option<(String, Arc<Vec<Choice>>)>>,
    /// Why the current face cannot carry lace, if it cannot.
    lace_unavailable: Option<String>,
    /// The slider row a held pointer is moving.
    slide: Option<usize>,
    /// The first row of palette cards shown.
    palette_scroll: usize,
    /// The lace style the Ornament tab edits.
    editing: LaceStyle,
    ornament_previews: ornament::Previews,
    archive_previews: archive_ui::Previews,
    archive_editing: u16,
    design_editing: usize,
    design_preview: design_ui::Preview,
    motion_preview: motion_ui::Preview,
    initial_preview: initial_ui::Preview,
    motion_editing: usize,
}
impl AppearanceUi {
    /// Tells the Lace row whether the face can carry lace; `Some(reason)` blocks turning it on.
    pub fn set_lace_unavailable(&mut self, reason: Option<String>) {
        self.lace_unavailable = reason;
    }
    pub fn new(mut settings: Appearance) -> Self {
        let archive_editing =
            archive::pattern(settings.visuals().lace.styles.archive.pattern).number;
        let design_editing = Design::ALL
            .iter()
            .position(|d| d.matches(&settings))
            .unwrap_or(0);
        settings.typography.normalize();
        settings.pixel_typography.normalize();
        let palette = settings
            .palette()
            .expect("Appearance was validated at load");
        Self {
            settings,
            palette,
            open: false,
            cell_backend: false,
            terminal_graphics: false,
            save_status: "Зміни зберігаються автоматично".into(),
            focus: 0,
            remembered_sections: [PALETTE_TAB, 2, LACE_TAB],
            scroll: 0,
            rows: std::cell::Cell::new(ROWS),
            dropdown: None,
            font_query: String::new(),
            origin: None,
            accepted: false,
            position: None,
            drag: None,
            previews: Vec::new(),
            preview_clock: 0,
            outline_previews: Vec::new(),
            font_choices: RefCell::new(None),
            lace_unavailable: None,
            slide: None,
            palette_scroll: 0,
            editing: LaceStyle::Lines,
            ornament_previews: ornament::Previews::default(),
            archive_previews: archive_ui::Previews::default(),
            archive_editing,
            design_editing,
            design_preview: design_ui::Preview::default(),
            motion_preview: Default::default(),
            initial_preview: Default::default(),
            motion_editing: 0,
        }
    }
    pub fn set_terminal_graphics(&mut self, enabled: bool) {
        self.terminal_graphics = enabled;
    }
    pub fn set_cell_backend(&mut self, enabled: bool) {
        self.cell_backend = enabled;
        if enabled {
            self.settings.framebuffer = Framebuffer::Native;
            self.settings.typography = Default::default();
            self.settings.pixel_typography = Default::default();
        }
    }
    /// Opening always centres the panel; a drag moves it only until it closes.
    pub fn set_open(&mut self, open: bool) {
        self.cancel_preview();
        if open && !self.open {
            self.position = None;
        }
        self.open = open;
        self.drag = None;
    }
    fn cancel_preview(&mut self) {
        if let Some(origin) = self.origin.take() {
            self.settings = origin;
            self.palette = self.settings.palette().unwrap();
        }
        self.dropdown = None;
    }
    fn accept_preview(&mut self) {
        self.origin = None;
        self.dropdown = None;
        self.accepted = true;
    }
    pub fn take_accepted(&mut self) -> bool {
        std::mem::take(&mut self.accepted)
    }
    pub fn previewing(&self) -> bool {
        self.origin.is_some()
    }
    pub fn accept_and_close(&mut self) {
        self.accept_preview();
        self.open = false;
        self.drag = None;
    }
    /// The tab that holds the focused field.
    fn tab(&self) -> usize {
        tab_of(self.focus)
    }
    /// A tab's rows as shown: the Ornament tab hides the shape rows of a style without one.
    fn tab_fields(&self, tab: usize) -> &'static [usize] {
        let fields = TABS[tab].fields;
        if tab == MOTION_TAB
            && self.settings.visuals().lace.styles.typing_particles.motion
                == crate::lace::sparks::Motion::Pen.into()
        {
            &[
                MOTION_SPARKS,
                SPARK_MOTION,
                SPARK_LIFE,
                MOTION_FLICKER,
                MOTION_GROW,
            ]
        } else if tab == ORN_TAB && self.editing.params().iter().all(Option::is_none) {
            &fields[..fields.len() - 3]
        } else {
            fields
        }
    }
    fn fields(&self) -> &'static [usize] {
        self.tab_fields(self.tab())
    }
    /// The style gallery owns ORN_EDIT; the remaining fields use ordinary rows.
    fn row_fields(&self) -> impl Iterator<Item = usize> + '_ {
        self.fields()
            .iter()
            .copied()
            .filter(|&f| !matches!(f, ORN_EDIT | ARCHIVE_EDIT | DESIGN_EDIT | SPARK_MOTION))
    }
    /// The edited lace style's settings.
    fn look(&self) -> texted_app::visuals::StyleLook {
        *self.settings.visuals().lace.styles.get(self.editing)
    }
    fn step_ornament(&mut self, delta: isize) {
        let index = LaceStyle::ALL
            .iter()
            .position(|s| *s == self.editing)
            .unwrap();
        self.editing = LaceStyle::ALL
            [(index as isize + delta).rem_euclid(LaceStyle::ALL.len() as isize) as usize];
    }
    fn select_design(&mut self, index: usize) {
        self.design_editing = index.min(Design::ALL.len() - 1);
        if !self.cell_backend {
            self.choose(&Choice::new(
                String::new(),
                Value::Design(Design::ALL[self.design_editing]),
            ));
            self.accepted = true;
        }
    }
    fn step_design(&mut self, delta: isize) {
        self.select_design(
            (self.design_editing as isize + delta).rem_euclid(Design::ALL.len() as isize) as usize,
        );
    }
    fn select_archive(&mut self, number: u16) {
        self.archive_editing = archive::pattern(number).number;
        if !self.cell_backend && self.lace_unavailable.is_none() {
            self.choose(&Choice::new(
                String::new(),
                Value::ArchivePattern(self.archive_editing),
            ));
            self.accepted = true;
        }
    }
    fn step_archive(&mut self, delta: isize) {
        let all = archive::patterns();
        let at = all
            .iter()
            .position(|p| p.number == self.archive_editing)
            .unwrap_or(0);
        self.select_archive(
            all[(at as isize + delta).rem_euclid(all.len() as isize) as usize].number,
        );
    }
    fn archive_active(&self) -> bool {
        let lace = self.settings.visuals().lace;
        lace.enabled && lace.styles.dividers && lace.styles.archive.enabled
    }
    fn toggle_archive(&mut self) {
        if self.cell_backend {
            return;
        }
        let on = !self.archive_active();
        if on && self.lace_unavailable.is_some() {
            return;
        }
        if on {
            self.select_archive(self.archive_editing);
        } else {
            self.choose(&Choice::new(String::new(), Value::ArchiveEnabled(false)));
        }
        self.accepted = true;
    }
    fn regenerate_ornament(&mut self) {
        self.cancel_preview();
        let seed = (self.settings.visuals().lace.seed % 32 + 1) as u8;
        self.choose(&Choice::new(String::new(), Value::LaceSeed(seed)));
        self.accepted = true;
    }
    fn toggle_ornament(&mut self) {
        if self.cell_backend {
            return;
        }
        let on = !self.look().on;
        if on && self.lace_unavailable.is_some() {
            return;
        }
        self.choose(&Choice::new(String::new(), Value::OrnOn(on)));
        self.accepted = true;
    }
    /// A row's title; the Ornament shape rows take the edited style's.
    fn title(&self, field: usize, compact: bool) -> &'static str {
        if (ORN_SHAPE..ORN_SHAPE + 3).contains(&field) {
            if let Some(p) = self.editing.params()[field - ORN_SHAPE] {
                return if compact { p.short } else { p.title };
            }
        }
        if (FLOURISH_SHAPE..FLOURISH_END).contains(&field) {
            let p = crate::visuals::FlourishSettings::PARAMS[field - FLOURISH_SHAPE];
            return if compact { p.short } else { p.title };
        }
        field_title(field, compact)
    }
    /// The field a row slot shows on the current tab.
    fn field_at(&self, slot: usize) -> Option<usize> {
        if slot >= self.rows.get() {
            return None;
        }
        self.row_fields().nth(self.scroll + slot)
    }
    fn slot_of(&self, field: usize) -> Option<usize> {
        (0..self.rows.get()).find(|&slot| self.field_at(slot) == Some(field))
    }
    /// Focuses a field, turning to its tab and scrolling it into view.
    fn set_focus(&mut self, field: usize) {
        let tab = self.tab();
        self.focus = field.min(FIELDS - 1);
        self.remembered_sections[group_of(self.tab())] = self.tab();
        if tab != self.tab() {
            self.scroll = 0;
        }
        if matches!(
            self.focus,
            ORN_EDIT | ARCHIVE_EDIT | DESIGN_EDIT | SPARK_MOTION
        ) {
            return;
        }
        let rows = self.rows.get();
        let index = self.row_fields().position(|f| f == self.focus).unwrap_or(0);
        if index < self.scroll {
            self.scroll = index;
        } else if index >= self.scroll + rows {
            self.scroll = index + 1 - rows;
        }
    }
    /// Moves the focus to the next or previous row in tab order, across tabs.
    fn step_focus(&mut self, back: bool) {
        let order: Vec<usize> = navigation::order()
            .flat_map(|t| self.tab_fields(t).iter().copied())
            .collect();
        let index = order.iter().position(|&f| f == self.focus).unwrap_or(0);
        let next = (index + if back { order.len() - 1 } else { 1 }) % order.len();
        self.set_focus(order[next]);
    }
    /// Turns to a tab, focusing its first row.
    fn turn_tab(&mut self, tab: usize) {
        if tab != self.tab() {
            self.cancel_preview();
            self.set_focus(self.tab_fields(tab)[0]);
        }
    }
    fn step_tab(&mut self, back: bool) {
        let sections = GROUPS[group_of(self.tab())].sections;
        let at = sections.iter().position(|&s| s == self.tab()).unwrap();
        self.turn_tab(sections[(at + if back { sections.len() - 1 } else { 1 }) % sections.len()]);
    }
    fn turn_group(&mut self, group: usize) {
        if group != group_of(self.tab()) {
            self.remembered_sections[group_of(self.tab())] = self.tab();
            self.turn_tab(self.remembered_sections[group]);
        }
    }
    fn step_group(&mut self, back: bool) {
        self.turn_group(
            (group_of(self.tab()) + if back { GROUPS.len() - 1 } else { 1 }) % GROUPS.len(),
        );
    }
    /// What the reset button says on the current tab.
    fn reset_label(&self, compact: bool) -> &'static str {
        match (compact, self.tab()) {
            (true, _) => "Скинути",
            (false, PALETTE_TAB) => "Типова палітра",
            (false, STYLE_TAB) => "Скинути текст",
            (false, 13) => "Скинути тло",
            (false, WRITING_TAB) => "Скинути рукопис",
            (false, INITIAL_TAB) => "Скинути буквиці",
            (false, LACE_TAB) => "Скинути з’єднання",
            (false, FLOURISH_TAB) => "Скинути розчерки",
            (false, MOTION_TAB) => "Вимкнути рух",
            (false, ARCHIVE_TAB) => "Скинути УПА",
            (false, DESIGN_TAB) => "Застосувати",
            (false, ORN_TAB) => match self.editing {
                LaceStyle::Lines => "Скинути лінії",
                LaceStyle::Vine => "Скинути лозу",
                LaceStyle::Leaves => "Скинути листя",
                LaceStyle::Thorns => "Скинути шипи",
                LaceStyle::Lightning => "Скинути блискавку",
                LaceStyle::Stitch => "Скинути стібки",
                LaceStyle::Circuit => "Скинути схему",
                LaceStyle::Beads => "Скинути намисто",
                LaceStyle::Rope => "Скинути мотузку",
                LaceStyle::Barbed => "Скинути колючки",
                LaceStyle::Roots => "Скинути коріння",
                LaceStyle::Sparks => "Скинути іскри",
                LaceStyle::Flame => "Скинути полум’я",
                LaceStyle::Tesla => "Скинути дуги",
            },
            (false, _) => "Вигляд палітри",
        }
    }
    /// Reset the current settings section. Text restores typography only;
    /// Screen, Signal, Pixels and Frame share the palette's machine-look reset.
    pub fn reset(&mut self) {
        if self.tab() == DESIGN_TAB {
            self.select_design(self.design_editing);
            return;
        }
        self.cancel_preview();
        let scope = match self.tab() {
            PALETTE_TAB => Reset::Palette,
            STYLE_TAB => Reset::Text,
            INITIAL_TAB => Reset::Initials,
            13 => Reset::Background,
            WRITING_TAB => Reset::Writing,
            LACE_TAB => Reset::Lace,
            ORN_TAB => Reset::Ornament,
            ARCHIVE_TAB => Reset::Archive,
            MOTION_TAB => Reset::Motion,
            FLOURISH_TAB => Reset::Flourish,
            _ => Reset::PaletteLook,
        };
        AppearanceEdit::new(&mut self.settings, &mut self.editing).reset(scope);
        if self.tab() == ARCHIVE_TAB {
            self.archive_editing = self.settings.visuals().lace.styles.archive.pattern;
        }
        self.palette = self.settings.palette().unwrap();
        self.accepted = true;
    }
    pub fn browse(&mut self, forward: bool, width: usize, height: usize, compact: bool) {
        if self.focus == DESIGN_EDIT && self.dropdown.is_none() {
            return self.step_design(if forward { 1 } else { -1 });
        }
        if self.focus == ARCHIVE_EDIT && self.dropdown.is_none() {
            return self.step_archive(if forward { 1 } else { -1 });
        }
        if self.focus == ORN_EDIT && self.dropdown.is_none() {
            return self.step_ornament(if forward { 1 } else { -1 });
        }
        if self.dropdown.is_none()
            && (self.is_slider(self.focus)
                || self.buttons(width, height, compact, self.focus).is_some())
        {
            return self.step_slider(self.focus, if forward { 1 } else { -1 });
        }
        if self.dropdown.is_none() && self.tab() == PALETTE_TAB {
            let index = self.palette_index();
            let next = if forward {
                index + 1
            } else {
                index.saturating_sub(1)
            };
            return self.choose_palette(next, width, height, compact);
        }
        if self.dropdown.is_none() {
            self.open_dropdown(self.focus, width, height, compact);
        }
        let key = Key::Named(if forward {
            NamedKey::ArrowDown
        } else {
            NamedKey::ArrowUp
        });
        let input = KeyInput {
            physical: crate::keys::PhysicalKey::Unidentified,
            logical: &key,
            text: None,
            modifiers: crate::keys::ModifiersState::empty(),
        };
        self.key(&input, width, height, compact);
    }
    pub fn end_drag(&mut self) {
        self.drag = None;
        self.slide = None;
    }
    /// Whether a held pointer is moving a slider, so pointer motion changes settings.
    pub fn sliding(&self) -> bool {
        self.slide.is_some()
    }
    /// Forgets the samples and the list of faces, which may have changed on disk.
    pub(crate) fn forget_hands(&mut self) {
        self.outline_previews.clear();
        *self.font_choices.borrow_mut() = None;
    }
    /// Why a text row has no effect with the chosen rendering or face.
    fn idle_row(&self, row: usize) -> Option<&'static str> {
        match row {
            4 if self.settings.handwriting() && self.settings.paper.sets_rows() => {
                Some("За папером")
            }
            EDITOR_KERN | EDITOR_LIGA if !self.settings.vector_editor() => Some("Лише вектор"),
            NIB_TILT | WRITING_SPEED | TYPING_PACE | TOOL | PAPER | WRITER | PRESS | UNEVEN
            | STOCK | UNDER | SCREEN_INK | TYPOS | MISTAKES | DOUBTS | MENDED | MEND
                if !self.settings.handwriting() =>
            {
                Some("Лише рукопис")
            }
            CAPITALS
                if !self.settings.vector_editor()
                    || !crate::hands::face(self.settings.vector_typography.family)
                        .is_some_and(|f| f.flourishes()) =>
            {
                Some("Лише «Канцелярський»")
            }
            PEN_GUIDE
                if !self
                    .settings
                    .visuals()
                    .lace
                    .styles
                    .typing_particles
                    .motion
                    .contains(crate::lace::sparks::Motion::Pen) =>
            {
                Some("Лише перо")
            }
            // The other faces hold the pen their own way.
            NIB_TILT
                if !crate::hands::face(self.settings.vector_typography.family)
                    .is_some_and(|f| f.turns_the_nib()) =>
            {
                Some("Лише «Почерк»")
            }
            _ => None,
        }
    }
    /// Whether a row shows a slider here; rows a terminal manages stay plain.
    fn is_slider(&self, field: usize) -> bool {
        slider(field)
            && (self.choices(field).first().is_some_and(|c| c.enabled)
                || (field == ARCHIVE_VARIATION
                    && !window_only(field, self.cell_backend, self.terminal_graphics)))
    }
    /// A slider's stops and the one its value sits on.
    fn stops(&self, field: usize) -> (Arc<Vec<Choice>>, usize) {
        let choices = self.choices(field);
        let current = self.selected(field);
        let index = choices
            .iter()
            .position(|c| c.value == current)
            .unwrap_or(match current {
                // A fixed time between the hours sits on the nearest hour.
                Value::Time(Some(t)) => (t as usize + 1800) / 3600 % 24 + 1,
                _ => 0,
            });
        (choices, index)
    }
    /// Moves a slider to a stop; the value applies and saves at once.
    fn set_stop(&mut self, field: usize, index: usize) {
        let (choices, current) = self.stops(field);
        let index = index.min(choices.len().saturating_sub(1));
        if index != current {
            self.cancel_preview();
            self.choose(&choices[index]);
            self.accepted = true;
        }
    }
    fn step_slider(&mut self, field: usize, steps: isize) {
        let (_, current) = self.stops(field);
        self.set_stop(field, current.saturating_add_signed(steps));
    }
    /// A slider row's track: right of the value text, or the whole row when that leaves no room.
    fn track(&self, p: &Panel, slot: usize) -> Rect {
        let row = p.row(slot);
        let compact = p.pad == 8;
        let (cell, inner, gap, end) = if compact {
            (8, 4, 8, 8)
        } else {
            (9, 10, 16, 14)
        };
        let text = row.x + inner;
        let x = text + SLIDER_VALUE * cell + gap;
        let end = row.x + row.w.saturating_sub(end);
        let (x, w) = if end >= x + 16 {
            (x, end - x)
        } else {
            (text, end.saturating_sub(text).max(1))
        };
        Rect {
            x,
            y: row.y,
            w,
            h: row.h,
        }
    }
    /// The knob's width and where a stop's knob starts on a track.
    fn knob(track: Rect, compact: bool, index: usize, stops: usize) -> (usize, usize) {
        let knob = if compact { 4 } else { 6 };
        let run = track.w.saturating_sub(knob);
        let x =
            track.x + (run * index + stops.saturating_sub(1) / 2) / stops.saturating_sub(1).max(1);
        (knob, x)
    }
    /// Moves the held slider to the stop nearest the pointer.
    fn slide_to(&mut self, field: usize, x: f32, width: usize, height: usize, compact: bool) {
        let p = self.panel(width, height, compact);
        let Some(slot) = self.slot_of(field) else {
            return;
        };
        let track = self.track(&p, slot);
        let (choices, _) = self.stops(field);
        let (knob, _) = Self::knob(track, compact, 0, choices.len());
        let run = track.w.saturating_sub(knob).max(1) as f32;
        let at = ((x - track.x as f32 - knob as f32 / 2.0) / run).clamp(0.0, 1.0);
        let last = choices.len().saturating_sub(1);
        self.set_stop(field, (at * last as f32).round() as usize);
    }
    /// The palette cards shown, with their places.
    fn cards(&self, p: &Panel) -> Vec<(Theme, Rect)> {
        let columns = p.palette_columns();
        let first = self.palette_scroll * columns;
        (0..p.card_rows() * columns)
            .filter_map(|i| {
                let theme = *Theme::ALL.get(first + i)?;
                Some((theme, p.card(i / columns, i % columns)))
            })
            .collect()
    }
    fn palette_index(&self) -> usize {
        Theme::ALL
            .iter()
            .position(|t| *t == self.settings.theme)
            .unwrap_or(0)
    }
    /// Chooses a palette at once and scrolls its card into view.
    fn choose_palette(&mut self, index: usize, width: usize, height: usize, compact: bool) {
        let theme = Theme::ALL[index.min(Theme::ALL.len() - 1)];
        self.cancel_preview();
        if theme != self.settings.theme {
            self.choose(&Choice::new(theme.name().into(), Value::Theme(theme)));
            self.accepted = true;
        }
        let p = self.panel(width, height, compact);
        let (columns, rows) = (p.palette_columns(), p.card_rows());
        let row = self.palette_index() / columns;
        if row < self.palette_scroll {
            self.palette_scroll = row;
        } else if row >= self.palette_scroll + rows {
            self.palette_scroll = row + 1 - rows;
        }
    }
    /// The palette's colours for the strip: each role's colour once, in role order, at most 16.
    fn strip_colours(&self) -> Vec<u32> {
        let p = self.palette;
        let mut colours = Vec::new();
        for colour in [
            p.bg,
            p.text,
            p.caret,
            p.selection,
            p.block_selection,
            p.search_match,
            p.search_active,
            p.gutter_bg,
            p.gutter_border,
            p.gutter_text,
            p.panel_bg,
            p.panel_border,
            p.input_bg,
            p.input_border,
            p.input_active,
            p.button_bg,
            p.button_border,
            p.status_bg,
            p.status_border,
            p.status_text,
            p.status_accent,
            p.shadow,
        ] {
            if colours.len() < 16 && !colours.contains(&colour) {
                colours.push(colour);
            }
        }
        colours
    }
    /// Choice buttons for a row: two to five labelled buttons across it when every label
    /// fits, or the colour row's swatches right of its name. `None` keeps the list.
    fn segments(&self, p: &Panel, slot: usize, field: usize) -> Option<Vec<Rect>> {
        if self.is_slider(field) {
            return None;
        }
        let choices = self.choices(field);
        let n = choices.len();
        let compact = p.pad == 8;
        let inset = if compact { 1 } else { 3 };
        if field == ORN_COLOUR {
            let track = self.track(p, slot);
            let w = track.w / n.max(1);
            if w < 6 {
                return None;
            }
            let gap = if compact { 1 } else { 3 };
            return Some(
                (0..n)
                    .map(|i| Rect {
                        x: track.x + i * w,
                        y: track.y + inset,
                        w: w - gap,
                        h: track.h - 2 * inset,
                    })
                    .collect(),
            );
        }
        if !(2..=5).contains(&n) {
            return None;
        }
        let row = p.row(slot);
        let cell = if compact { 8 } else { 9 };
        let inner = row.w.saturating_sub(2 * inset);
        let w = inner / n;
        let widest = choices
            .iter()
            .map(|c| c.button_label(compact).chars().count())
            .max()
            .unwrap_or(0);
        if widest * cell + if compact { 4 } else { 12 } > w {
            return None;
        }
        Some(
            (0..n)
                .map(|i| Rect {
                    x: row.x + inset + i * w,
                    y: row.y + inset,
                    w,
                    h: row.h - 2 * inset,
                })
                .collect(),
        )
    }
    /// The focused row's buttons on this screen.
    fn buttons(
        &self,
        width: usize,
        height: usize,
        compact: bool,
        field: usize,
    ) -> Option<Vec<Rect>> {
        let p = self.panel(width, height, compact);
        self.segments(&p, self.slot_of(field)?, field)
    }
    /// A press on a row: sliders take the pointer's value and follow it, buttons choose
    /// at once, and lists open.
    fn press_field(&mut self, field: usize, x: f32, width: usize, height: usize, compact: bool) {
        if matches!(field, ORN_EDIT | ARCHIVE_EDIT | DESIGN_EDIT | SPARK_MOTION) {
            self.set_focus(field);
            return;
        }
        if let Some(buttons) = self.buttons(width, height, compact, field) {
            self.cancel_preview();
            self.set_focus(field);
            let hit = buttons
                .iter()
                .position(|r| x >= r.x as f32 && x < (r.x + r.w) as f32);
            if let Some(index) = hit.filter(|&i| self.choices(field)[i].enabled) {
                self.set_stop(field, index);
            }
            return;
        }
        if self.is_slider(field) {
            self.cancel_preview();
            self.set_focus(field);
            self.slide = Some(field);
            self.slide_to(field, x, width, height, compact);
        } else {
            self.open_dropdown(field, width, height, compact);
        }
    }
    pub fn dismiss_dropdown(&mut self) -> bool {
        let had = self.dropdown.is_some();
        self.cancel_preview();
        had
    }
    pub(crate) fn background_exclusion(
        &self,
        width: usize,
        height: usize,
        compact: bool,
    ) -> [f32; 4] {
        if !self.open {
            return [0.; 4];
        }
        let r = self.panel(width, height, compact).rect;
        [r.x as f32, r.y as f32, r.w as f32, r.h as f32]
    }
    fn panel(&self, width: usize, height: usize, compact: bool) -> Panel {
        let mut p = if self.tab() == DESIGN_TAB {
            design_ui::layout(width, height, compact, self.position).panel
        } else if self.tab() == ORN_TAB {
            ornament::Layout::new(width, height, compact, self.position).panel
        } else if self.tab() == FLOURISH_TAB {
            ornament::flourish_layout(width, height, compact, self.position).panel
        } else if self.tab() == ARCHIVE_TAB {
            archive_ui::layout(width, height, compact, self.position).panel
        } else {
            Panel::placed(width, height, compact, self.position)
        };
        if !matches!(
            self.tab(),
            DESIGN_TAB | ORN_TAB | FLOURISH_TAB | ARCHIVE_TAB
        ) {
            let needed = if self.tab() == PALETTE_TAB {
                Theme::ALL.len().div_ceil(p.palette_columns()) + 1
            } else {
                self.row_fields().count()
            };
            if matches!(self.tab(), MOTION_TAB | INITIAL_TAB) {
                let extra = if self.tab() == INITIAL_TAB {
                    initial_ui::reserved(compact, height)
                } else {
                    motion_ui::reserved(p.rect.w, compact, height)
                };
                p.row_top += extra;
                p.rows = height
                    .saturating_sub(p.row_top + if compact { 32 } else { 80 })
                    .div_euclid(p.step)
                    .max(1);
            }
            p.rows = p.rows.min(needed.max(1));
            let tail = if compact { 32 } else { 80 };
            p.buttons = p.row_top + p.rows * p.step + if compact { 0 } else { 16 };
            p.rect.h = p.row_top + p.rows * p.step + tail;
            let unit = if compact { 8 } else { 16 };
            p.rect.y = if let Some((_, y)) = self.position {
                y.max(0.0).min(height.saturating_sub(p.rect.h) as f32) as usize / unit * unit
            } else {
                height.saturating_sub(p.rect.h) / 2 / unit * unit
            };
        }
        p.section = self.tab();
        self.rows.set(p.rows);
        p
    }
    fn toggle_motion(&mut self, index: usize) {
        if self.cell_backend {
            return;
        }
        self.cancel_preview();
        self.motion_editing = index;
        self.scroll = 0;
        self.set_focus(SPARK_MOTION);
        self.choose(&Choice::new(
            String::new(),
            Value::SparkMotion(crate::lace::sparks::Motion::ALL[index]),
        ));
        self.accepted = true;
    }
    pub fn motion_preview_active(&self) -> bool {
        self.open
            && !self.cell_backend
            && (self.tab() == MOTION_TAB
                || (self.tab() == INITIAL_TAB && self.settings.editor_initial_style.pen)
                || (self.tab() == ORN_TAB && self.editing == LaceStyle::Tesla))
    }
    pub fn cursor(
        &self,
        width: usize,
        height: usize,
        compact: bool,
        x: f32,
        y: f32,
    ) -> crate::cursor_ui::Shape {
        use crate::cursor_ui::Shape;
        if self.drag.is_some() || self.slide.is_some() {
            return Shape::Grabbing;
        }
        let p = self.panel(width, height, compact);
        if self.tab() == MOTION_TAB
            && motion_ui::hit(&p, compact, height, self.motion_editing, x, y).is_some()
        {
            return Shape::Pointer;
        }
        if self.tab() == DESIGN_TAB
            && design_ui::hit(
                &design_ui::layout(width, height, compact, self.position),
                x,
                y,
                self.design_editing,
            )
            .is_some()
        {
            return Shape::Pointer;
        }
        if self.tab() == ORN_TAB
            && ornament::Layout::new(width, height, compact, self.position)
                .hit(x, y, self.editing)
                .is_some()
        {
            return Shape::Pointer;
        }
        if self.tab() == FLOURISH_TAB
            && ornament::flourish_layout(width, height, compact, self.position)
                .button
                .contains(x, y)
        {
            return Shape::Pointer;
        }
        if self.tab() == ARCHIVE_TAB
            && archive_ui::hit(
                &archive_ui::layout(width, height, compact, self.position),
                x,
                y,
                self.archive_editing,
            )
            .is_some()
        {
            return Shape::Pointer;
        }
        if self.dropdown.is_some_and(|d| {
            self.popup(d, width, height, compact, &self.choices(d.field))
                .rect
                .contains(x, y)
        }) {
            return Shape::Pointer;
        }
        let on_tab = matches!(
            hit_panel(&p, x, y),
            Some(Hit::Tab(_) | Hit::TabStep(_) | Hit::Group(_) | Hit::GroupStep(_))
        );
        if self.tab() == PALETTE_TAB && self.cards(&p).iter().any(|(_, r)| r.contains(x, y)) {
            return Shape::Pointer;
        }
        if y < (p.rect.y + if compact { 24 } else { 36 }) as f32
            && p.rect.contains(x, y)
            && x < (p.rect.x + p.rect.w.saturating_sub(28)) as f32
            && !on_tab
        {
            return Shape::Grab;
        }
        let in_popup = self.dropdown.is_some_and(|d| {
            self.popup(d, width, height, compact, &self.choices(d.field))
                .rect
                .contains(x, y)
        });
        if in_popup || (p.rect.contains(x, y) && hit_panel(&p, x, y).is_some()) {
            Shape::Pointer
        } else {
            Shape::Arrow
        }
    }
    fn selected(&self, row: usize) -> Value {
        let t = self.settings.editor_typography();
        match row {
            TYPEWRITER => Value::Typewriter(self.settings.typewriter),
            SPARK_MOTION => {
                Value::SparkMotion(crate::lace::sparks::Motion::ALL[self.motion_editing])
            }
            SPARK_COLOURS => {
                Value::SparkColours(self.settings.visuals().lace.styles.typing_particles.colours)
            }
            SPARK_COUNT => {
                Value::SparkCount(self.settings.visuals().lace.styles.typing_particles.count)
            }
            SPARK_SPREAD => {
                Value::SparkSpread(self.settings.visuals().lace.styles.typing_particles.spread)
            }
            SPARK_LIFE => Value::SparkLife(
                self.settings
                    .visuals()
                    .lace
                    .styles
                    .typing_particles
                    .lifetime,
            ),
            SPARK_WIND => {
                Value::SparkWind(self.settings.visuals().lace.styles.typing_particles.wind)
            }
            SPARK_GUSTS => {
                Value::SparkGusts(self.settings.visuals().lace.styles.typing_particles.gusts)
            }
            SPARK_SWIRL => {
                Value::SparkSwirl(self.settings.visuals().lace.styles.typing_particles.swirl)
            }
            PEN_GUIDE => {
                Value::PenGuide(self.settings.visuals().lace.styles.typing_particles.guide)
            }
            SPARK_TRAILS => {
                Value::SparkTrails(self.settings.visuals().lace.styles.typing_particles.trails)
            }
            EDITOR_RENDER => Value::EditorRender(self.settings.editor_render),
            EDITOR_KERN => Value::Kerning(self.settings.vector_typography.kerning),
            EDITOR_LIGA => Value::FontLigatures(self.settings.vector_typography.ligatures),
            NIB_TILT => Value::NibTilt(self.settings.vector_typography.nib_tilt),
            WRITING_SPEED => Value::WritingSpeed(self.settings.vector_typography.writing_speed),
            TOOL => Value::Tool(self.settings.vector_typography.tool),
            PAPER => Value::Paper(self.settings.paper),
            WRITER => Value::Hand(self.settings.writing.hand),
            PRESS => Value::Press(self.settings.writing.press),
            UNEVEN => Value::Uneven(self.settings.writing.uneven),
            STOCK => Value::Stock(self.settings.writing.stock),
            UNDER => Value::Under(self.settings.writing.under),
            SCREEN_INK => Value::ScreenInk(self.settings.writing.screen),
            TYPOS => Value::Typos(self.settings.writing.typos),
            MISTAKES => Value::Mistakes(self.settings.writing.mistakes),
            DOUBTS => Value::Doubts(self.settings.writing.doubts),
            MENDED => Value::Mended(self.settings.writing.mended),
            MEND => Value::Mend(self.settings.writing.mend),

            CAPITALS => Value::CapitalFlourishes(self.settings.vector_typography.flourishes),
            TYPING_PACE => Value::TypingPace(self.settings.vector_typography.typing_pace),
            INITIAL_PEN => Value::InitialPen(self.settings.editor_initial_style.pen),
            INITIAL_LINES => Value::InitialLines(self.settings.editor_initial_style.lines),
            INITIAL_SCOPE => {
                Value::InitialScope(self.settings.editor_initial_style.every_paragraph)
            }
            INITIAL_PATTERN => {
                Value::InitialPattern(self.settings.editor_initial_style.art.pattern)
            }
            INITIAL_PALETTE => {
                Value::InitialPalette(self.settings.editor_initial_style.art.palette)
            }
            INITIAL_SEED => Value::InitialSeed(self.settings.editor_initial_style.art.seed),
            INITIAL_GRID => Value::InitialGrid(self.settings.editor_initial_style.art.pixels.grid),
            INITIAL_DETAIL => {
                Value::InitialDetail(self.settings.editor_initial_style.art.pixels.detail)
            }
            INITIAL_DITHER => {
                Value::InitialDither(self.settings.editor_initial_style.art.pixels.dither)
            }
            EDITOR_INITIALS => Value::EditorInitials(self.settings.editor_initials),
            0 => Value::Theme(self.settings.theme),
            1 => Value::Screen(self.settings.framebuffer),
            2 if self.settings.vector_editor() => {
                Value::VectorFont(self.settings.vector_typography.family)
            }
            2 => Value::Font(t.family),
            3 => Value::Size(self.settings.text_scale()),
            4 => Value::Spacing(self.settings.text_spacing()),
            5 => Value::Cursor(self.settings.mouse_cursor),
            PRESET => {
                let v = self.settings.visuals();
                match v.preset() {
                    Some(preset) => Value::Preset(Some(preset)),
                    None if v.effects.is_neutral() => Value::Preset(None),
                    None => Value::Custom,
                }
            }
            BACKGROUND_MODE => Value::BackgroundMode(self.settings.visuals().background.mode),
            BACKGROUND_STRENGTH => {
                Value::BackgroundStrength(self.settings.visuals().background.strength)
            }
            BACKGROUND_SPEED => Value::BackgroundSpeed(self.settings.visuals().background.speed),
            FRAME_RATE => Value::Fps(self.settings.visuals().fps),
            TIME => Value::Time(self.settings.visuals().time),
            SHADOW => Value::Shadow(self.settings.visuals().shadow),
            SHADOW_X => Value::Offset(true, self.settings.visuals().shadow_x),
            SHADOW_Y => Value::Offset(false, self.settings.visuals().shadow_y),
            BORDER => Value::Border(self.settings.visuals().border),
            CORNER => Value::Corner(self.settings.visuals().corner_inset),
            INSET_X => Value::Inset(true, self.settings.visuals().inset_x),
            INSET_Y => Value::Inset(false, self.settings.visuals().inset_y),
            LACE | ORN_ENABLE => Value::Lace(self.settings.visuals().lace.enabled),
            ORN_MATCH => Value::ByLetter(self.settings.visuals().lace.styles.by_letter),
            LACE_DIVIDERS => Value::Dividers(self.settings.visuals().lace.styles.dividers),
            LACE_FLOURISH => Value::Flourishes(self.settings.visuals().lace.styles.flourishes),
            MOTION_FLICKER => Value::Flicker(self.settings.visuals().lace.styles.flicker),
            MOTION_GROW => Value::Grow(self.settings.visuals().lace.styles.grow),
            MOTION_SPARKS => Value::CaretSparks(self.settings.visuals().lace.styles.caret_sparks),
            DESIGN_EDIT => Value::Design(Design::ALL[self.design_editing]),
            ORN_EDIT => Value::Editing(self.editing),
            ARCHIVE_VARIETY => {
                Value::ArchiveVaried(self.settings.visuals().lace.styles.archive.varied)
            }
            ARCHIVE_EDIT => Value::ArchivePattern(self.archive_editing),
            ARCHIVE_ENABLE => Value::ArchiveEnabled(self.archive_active()),
            ARCHIVE_COLOURS => {
                Value::ArchiveColours(self.settings.visuals().lace.styles.archive.colours)
            }
            ARCHIVE_SIZE => Value::ArchiveSize(self.settings.visuals().lace.styles.archive.size),
            ARCHIVE_ARRANGEMENT => {
                Value::ArchiveArrangement(self.settings.visuals().lace.styles.archive.arrangement)
            }
            ARCHIVE_VARIATION => {
                Value::ArchiveVariation(self.settings.visuals().lace.styles.archive.variation)
            }
            ORN_ON => Value::OrnOn(self.look().on),
            ORN_MIX => Value::OrnMix(twentieths(self.look().mix).max(1)),
            ORN_COLOUR => Value::OrnColour(self.look().colour),
            field @ ORN_SHAPE..MOTION_FLICKER => {
                let i = field - ORN_SHAPE;
                let step =
                    self.editing.params()[i].map_or(0, |p| p.step_of(self.look().shape()[i]));
                Value::OrnShape(i, step)
            }
            LACE_DENSITY => Value::LaceDensity(twentieths(self.settings.visuals().lace.density)),
            ARCHIVE_STRENGTH => Value::ArchiveStrength(
                twentieths(self.settings.visuals().lace.styles.archive.strength).max(1),
            ),
            LACE_STRENGTH => {
                Value::LaceStrength(twentieths(self.settings.visuals().lace.strength).max(1))
            }
            LACE_SPACING => Value::LaceSpacing(self.settings.visuals().lace.spacing),
            LACE_SERIFS => Value::LaceSerifs(self.settings.visuals().lace.serifs),
            LACE_SEED => Value::LaceSeed(self.settings.visuals().lace.seed as u8),
            FLOURISH_ENABLE => Value::Flourishes(self.settings.visuals().lace.styles.flourishes),
            field @ FLOURISH_SHAPE..FLOURISH_END => {
                let i = field - FLOURISH_SHAPE;
                Value::FlourishShape(
                    i,
                    crate::visuals::FlourishSettings::PARAMS[i]
                        .step_of(self.settings.visuals().lace.styles.flourish.values()[i]),
                )
            }
            field => {
                let index = field - FIRST_EFFECT;
                let effect = Effect::ALL[index];
                let amount = effect.get(&self.settings.visuals().effects);
                Value::Effect(index, effect.step_of(amount))
            }
        }
    }
    /// A row's value text, including what terminals manage themselves.
    fn field_text(&self, field: usize) -> String {
        if window_only(field, self.cell_backend, self.terminal_graphics) {
            return "Лише у вікні".into();
        }
        if self.cell_backend && field != 0 && field != TYPEWRITER {
            return "Параметр термінала".into();
        }
        if self.terminal_graphics && field == 5 {
            return "Курсор термінала".into();
        }
        let t = self.settings.editor_typography();
        match field {
            0 => self.settings.theme.name().into(),
            4 if self.idle_row(4).is_some() => "За папером".into(),
            1 if self.settings.framebuffer == Framebuffer::Auto => self
                .settings
                .resolution()
                .map_or("Авто: рідна".into(), |(w, h)| {
                    format!("Авто: {w}×{h}")
                }),
            1 => self.settings.framebuffer.name().into(),
            2 if self.settings.vector_editor() => {
                self.settings.vector_typography.family.name().into()
            }
            2 => t.family.name().into(),
            3 => format!("{}%", self.settings.text_scale()),
            4 => format!("{}%", self.settings.text_spacing()),
            5 => self.settings.mouse_cursor.name().into(),
            field => self.value_text(field),
        }
    }
    /// What a Visuals row shows for its current value.
    fn value_text(&self, field: usize) -> String {
        let v = self.settings.visuals();
        match self.selected(field) {
            Value::BackgroundMode(v) => v.name().into(),
            Value::BackgroundStrength(v) | Value::BackgroundSpeed(v) => format!("{v}%"),
            Value::InitialPen(v) => if v { "Увімк." } else { "Вимк." }.into(),
            Value::InitialLines(v) => format!("{v} рядки"),
            Value::InitialScope(v) => if v { "Усі" } else { "Перший" }.into(),
            Value::InitialPattern(v) => v.name().into(),
            Value::InitialPalette(v) => v.name().into(),
            Value::InitialSeed(v) => v.to_string(),
            Value::InitialGrid(v) => v.name().into(),
            Value::InitialDetail(v) => v.name().into(),
            Value::InitialDither(v) => format!("{v}%"),
            Value::SparkMotion(_) => self
                .settings
                .visuals()
                .lace
                .styles
                .typing_particles
                .motion
                .name(),
            Value::SparkColours(v) => v.name().into(),
            Value::SparkCount(v) => v.to_string(),
            Value::SparkWind(v)
            | Value::SparkGusts(v)
            | Value::SparkSwirl(v)
            | Value::SparkSpread(v)
            | Value::SparkLife(v) => format!("{v}%"),
            Value::Typewriter(on) | Value::SparkTrails(on) | Value::PenGuide(on) => {
                if on { "Увімк." } else { "Вимк." }.into()
            }
            Value::VectorFont(family) => family.name().into(),
            Value::EditorRender(mode) => mode.name().into(),
            Value::EditorInitials(on) => if on { "Увімк." } else { "Вимк." }.into(),
            Value::Tool(v) => self.idle_row(field).unwrap_or(v.name()).into(),
            Value::Paper(v) => self.idle_row(field).unwrap_or(v.name()).into(),
            Value::Hand(v) => self.idle_row(field).unwrap_or(v.name()).into(),
            Value::Stock(v) => self.idle_row(field).unwrap_or(v.name()).into(),
            Value::Under(v) => self.idle_row(field).unwrap_or(v.name()).into(),
            Value::Mend(v) => self.idle_row(field).unwrap_or(v.name()).into(),
            Value::CapitalFlourishes(v) => self.idle_row(field).unwrap_or(v.name()).into(),
            Value::TypingPace(on) | Value::ScreenInk(on) => self
                .idle_row(field)
                .unwrap_or(if on { "Увімк." } else { "Вимк." })
                .into(),
            Value::NibTilt(v)
            | Value::WritingSpeed(v)
            | Value::Press(v)
            | Value::Uneven(v)
            | Value::Typos(v)
            | Value::Mistakes(v)
            | Value::Doubts(v)
            | Value::Mended(v) => self.idle_row(field).map_or(format!("{v}%"), Into::into),
            Value::Kerning(on) | Value::FontLigatures(on) => if self.settings.vector_editor() {
                if on {
                    "Увімк."
                } else {
                    "Вимк."
                }
            } else {
                "Лише вектор"
            }
            .into(),
            Value::Preset(preset) => preset.map_or("Вимк.", Preset::name).into(),
            Value::Custom => "Власний".into(),
            Value::Fps(fps) => format!("{fps} FPS"),
            Value::Time(None) => "Наживо".into(),
            Value::Time(Some(t)) => format!("{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60),
            Value::Effect(index, _) => {
                let effect = Effect::ALL[index];
                effect.label(effect.get(&v.effects))
            }
            Value::Shadow(on) => if on { "Увімк." } else { "Вимк." }.into(),
            Value::Offset(_, pixels) | Value::Inset(_, pixels) | Value::Corner(pixels) => {
                pixels.to_string()
            }
            Value::Border(border) => border.name().into(),
            Value::Lace(_) => match &self.lace_unavailable {
                Some(reason) => format!("Недоступно: {reason}"),
                None => if v.lace.enabled {
                    "Увімк."
                } else {
                    "Вимк."
                }
                .into(),
            },
            Value::LaceDensity(n) | Value::LaceStrength(n) | Value::ArchiveStrength(n) => {
                format!("{:.2}", f32::from(n) / 20.0)
            }
            Value::LaceSpacing(n) => format!(
                "{n} {}",
                if n == 1 {
                    "комірка"
                } else {
                    "комірок"
                }
            ),
            Value::LaceSerifs(on) => if on {
                "Штрихи"
            } else {
                "Ігнорувати"
            }
            .into(),
            Value::ByLetter(on)
            | Value::Dividers(on)
            | Value::Flourishes(on)
            | Value::Flicker(on)
            | Value::Grow(on)
            | Value::CaretSparks(on) => if on { "Увімк." } else { "Вимк." }.into(),
            Value::Editing(style) => style.name().into(),
            Value::ArchivePattern(number) => archive::pattern(number).name(),
            Value::ArchiveEnabled(on) => if on { "Увімк." } else { "Вимк." }.into(),
            Value::ArchiveColours(colours) => colours.name().into(),
            Value::ArchiveSize(size) => size.name().into(),
            Value::ArchiveArrangement(mode) => mode.name().into(),
            Value::ArchiveVariation(n) => n.to_string(),
            Value::ArchiveVaried(on) => if on { "Різні" } else { "Один" }.into(),
            Value::OrnOn(on) => if on { "Увімк." } else { "Вимк." }.into(),
            Value::OrnMix(n) => format!("{:.2}", f32::from(n) / 20.0),
            Value::OrnColour(colour) => colour.name().into(),
            Value::OrnShape(i, step) => match self.editing.params()[i] {
                Some(p) => shape_label(&p, p.value_at(step)),
                None => String::new(),
            },
            Value::LaceSeed(n) => n.to_string(),
            Value::FlourishShape(i, step) => format!(
                "{:.2}",
                crate::visuals::FlourishSettings::PARAMS[i].value_at(step)
            ),
            _ => String::new(),
        }
    }
    fn choices(&self, row: usize) -> Arc<Vec<Choice>> {
        // Terminals draw their own pointer, and their pictures skip the effect pass.
        if (self.cell_backend && row != 0 && row != TYPEWRITER)
            || (self.terminal_graphics && row == 5)
            || window_only(row, self.cell_backend, self.terminal_graphics)
        {
            return Arc::new(vec![Choice {
                label: if row >= STYLE_FIELDS {
                    "Лише у вікні".into()
                } else {
                    "Керується емулятором термінала".into()
                },
                value: self.selected(row),
                enabled: false,
            }]);
        }
        if let Some(reason) = self.idle_row(row) {
            return Arc::new(vec![Choice {
                label: reason.into(),
                value: self.selected(row),
                enabled: false,
            }]);
        }
        if row == 2 && !self.settings.vector_editor() {
            if let Some((query, choices)) = &*self.font_choices.borrow() {
                if query == &self.font_query {
                    return choices.clone();
                }
            }
        }
        let choices = match row {
            SPARK_MOTION => crate::lace::sparks::Motion::ALL
                .into_iter()
                .map(|v| Choice::new(v.name().into(), Value::SparkMotion(v)))
                .collect(),
            SPARK_COLOURS => crate::lace::sparks::Colours::ALL
                .into_iter()
                .map(|v| Choice::new(v.name().into(), Value::SparkColours(v)))
                .collect(),
            SPARK_COUNT => (1..=16)
                .map(|v| Choice::new(v.to_string(), Value::SparkCount(v)))
                .collect(),
            SPARK_WIND | SPARK_GUSTS | SPARK_SWIRL => (0..=100)
                .step_by(5)
                .map(|v| {
                    Choice::new(
                        format!("{v}%"),
                        match row {
                            SPARK_WIND => Value::SparkWind(v),
                            SPARK_GUSTS => Value::SparkGusts(v),
                            _ => Value::SparkSwirl(v),
                        },
                    )
                })
                .collect(),
            SPARK_SPREAD | SPARK_LIFE => (25..=200)
                .step_by(25)
                .map(|v| {
                    Choice::new(
                        format!("{v}%"),
                        if row == SPARK_SPREAD {
                            Value::SparkSpread(v)
                        } else {
                            Value::SparkLife(v)
                        },
                    )
                })
                .collect(),
            TYPEWRITER | SPARK_TRAILS => [false, true]
                .into_iter()
                .map(|v| {
                    Choice::new(
                        if v { "Увімк." } else { "Вимк." }.into(),
                        if row == TYPEWRITER {
                            Value::Typewriter(v)
                        } else {
                            Value::SparkTrails(v)
                        },
                    )
                })
                .collect(),
            INITIAL_PEN => [false, true]
                .into_iter()
                .map(|v| {
                    Choice::new(
                        if v { "Увімк." } else { "Вимк." }.into(),
                        Value::InitialPen(v),
                    )
                })
                .collect(),
            INITIAL_LINES => (2..=4)
                .map(|v| Choice::new(format!("{v} рядки"), Value::InitialLines(v)))
                .collect(),
            INITIAL_SCOPE => [false, true]
                .into_iter()
                .map(|v| {
                    Choice::new(
                        if v { "Усі" } else { "Перший" }.into(),
                        Value::InitialScope(v),
                    )
                })
                .collect(),
            INITIAL_PATTERN => crate::publication::InitialPattern::ALL
                .into_iter()
                .map(|v| Choice::new(v.name().into(), Value::InitialPattern(v)))
                .collect(),
            INITIAL_PALETTE => crate::publication::InitialPalette::ALL
                .into_iter()
                .map(|v| Choice::new(v.name().into(), Value::InitialPalette(v)))
                .collect(),
            INITIAL_SEED => (0..=255)
                .map(|v| Choice::new(v.to_string(), Value::InitialSeed(v)))
                .collect(),
            INITIAL_GRID => crate::publication::PixelGrid::ALL
                .into_iter()
                .map(|v| Choice::new(v.name().into(), Value::InitialGrid(v)))
                .collect(),
            INITIAL_DETAIL => crate::publication::PixelDetail::ALL
                .into_iter()
                .map(|v| Choice::new(v.name().into(), Value::InitialDetail(v)))
                .collect(),
            INITIAL_DITHER => (0..=100)
                .step_by(5)
                .map(|v| Choice::new(format!("{v}%"), Value::InitialDither(v)))
                .collect(),
            EDITOR_INITIALS => [false, true]
                .into_iter()
                .map(|on| {
                    Choice::new(
                        if on { "Увімк." } else { "Вимк." }.into(),
                        Value::EditorInitials(on),
                    )
                })
                .collect(),
            EDITOR_KERN | EDITOR_LIGA => [false, true]
                .into_iter()
                .map(|v| {
                    Choice::new(
                        if v { "Увімк." } else { "Вимк." }.into(),
                        if row == EDITOR_KERN {
                            Value::Kerning(v)
                        } else {
                            Value::FontLigatures(v)
                        },
                    )
                })
                .collect(),
            PEN_GUIDE => [false, true]
                .map(|on| {
                    Choice::new(
                        if on { "Увімк." } else { "Вимк." }.into(),
                        Value::PenGuide(on),
                    )
                })
                .into_iter()
                .collect(),
            TOOL => crate::appearance::Tool::ALL
                .map(|v| Choice::new(v.name().into(), Value::Tool(v)))
                .into(),
            PAPER => crate::appearance::Paper::ALL
                .map(|v| Choice::new(v.name().into(), Value::Paper(v)))
                .into(),
            WRITER => crate::writing::Hand::ALL
                .iter()
                .map(|&v| Choice::new(v.name().into(), Value::Hand(v)))
                .collect(),
            STOCK => crate::writing::Stock::ALL
                .iter()
                .map(|&v| Choice::new(v.name().into(), Value::Stock(v)))
                .collect(),
            UNDER => crate::writing::Under::ALL
                .iter()
                .map(|&v| Choice::new(v.name().into(), Value::Under(v)))
                .collect(),
            PRESS => crate::writing::Writing::PRESS
                .step_by(10)
                .map(|v| Choice::new(format!("{v}%"), Value::Press(v)))
                .collect(),
            TYPOS | MISTAKES | DOUBTS => (0..=crate::writing::Writing::SLIPS)
                .step_by(5)
                .map(|v| {
                    Choice::new(
                        format!("{v}%"),
                        match row {
                            TYPOS => Value::Typos(v),
                            MISTAKES => Value::Mistakes(v),
                            _ => Value::Doubts(v),
                        },
                    )
                })
                .collect(),
            MENDED => (0..=100)
                .step_by(5)
                .map(|v| Choice::new(format!("{v}%"), Value::Mended(v)))
                .collect(),
            MEND => crate::writing::Mend::ALL
                .iter()
                .map(|&v| Choice::new(v.name().into(), Value::Mend(v)))
                .collect(),
            UNEVEN => (0..=100)
                .step_by(5)
                .map(|v| Choice::new(format!("{v}%"), Value::Uneven(v)))
                .collect(),
            CAPITALS => crate::appearance::Flourishes::ALL
                .map(|v| Choice::new(v.name().into(), Value::CapitalFlourishes(v)))
                .into(),
            SCREEN_INK => [false, true]
                .map(|on| {
                    Choice::new(
                        if on { "Увімк." } else { "Вимк." }.into(),
                        Value::ScreenInk(on),
                    )
                })
                .into(),
            TYPING_PACE => [false, true]
                .map(|on| {
                    Choice::new(
                        if on { "Увімк." } else { "Вимк." }.into(),
                        Value::TypingPace(on),
                    )
                })
                .into(),
            NIB_TILT => (0..=100)
                .step_by(5)
                .map(|v| Choice::new(format!("{v}%"), Value::NibTilt(v)))
                .collect(),
            WRITING_SPEED => (0..=100)
                .step_by(5)
                .map(|v| Choice::new(format!("{v}%"), Value::WritingSpeed(v)))
                .collect(),
            EDITOR_RENDER => [
                crate::appearance::EditorRender::Pixel,
                crate::appearance::EditorRender::Vector,
            ]
            .into_iter()
            .map(|v| Choice::new(v.name().into(), Value::EditorRender(v)))
            .collect(),
            0 => Theme::ALL
                .into_iter()
                .map(|v| Choice::new(v.name().into(), Value::Theme(v)))
                .collect(),
            1 => Framebuffer::ALL
                .into_iter()
                .map(|v| Choice::new(v.name().into(), Value::Screen(v)))
                .collect(),
            2 if self.settings.vector_editor() => {
                let query = self.font_query.to_lowercase();
                let mut choices: Vec<_> = crate::appearance::VectorFontFamily::available()
                    .into_iter()
                    .filter(|v| v.name().to_lowercase().contains(&query))
                    .map(|v| Choice::new(v.name().into(), Value::VectorFont(v)))
                    .collect();
                if choices.is_empty() {
                    choices.push(Choice {
                        label: "Шрифтів не знайдено".into(),
                        value: self.selected(2),
                        enabled: false,
                    });
                }
                choices
            }
            2 => {
                let mut choices: Vec<Choice> = FontFamily::ALL
                    .into_iter()
                    .map(|v| Choice::new(v.name().into(), Value::Font(v)))
                    .chain(
                        texted_app::font_library::catalog()
                            .fonts
                            .iter()
                            .enumerate()
                            .map(|(i, f)| Choice {
                                label: format!(
                                    "{} · {}x{} · {}",
                                    f.name,
                                    f.width,
                                    f.height,
                                    f.disabled_reason
                                        .as_deref()
                                        .map(str::to_owned)
                                        .unwrap_or_else(|| format!("Укр. {}/66", f.ukrainian))
                                ),
                                value: Value::Font(FontFamily::Local(i as u16)),
                                enabled: f.enabled(),
                            }),
                    )
                    .collect();
                if !self.font_query.is_empty() {
                    let query = self.font_query.to_lowercase();
                    choices.retain(|c| c.label.to_lowercase().contains(&query));
                }
                if choices.is_empty() {
                    choices.push(Choice {
                        label: format!("Шрифтів не знайдено: {}", self.font_query),
                        value: self.selected(2),
                        enabled: false,
                    });
                }
                let choices = Arc::new(choices);
                *self.font_choices.borrow_mut() = Some((self.font_query.clone(), choices.clone()));
                return choices;
            }
            5 => MouseCursor::ALL
                .into_iter()
                .map(|c| Choice::new(c.name().into(), Value::Cursor(c)))
                .collect(),
            PRESET => std::iter::once(Choice::new("Вимк.".into(), Value::Preset(None)))
                .chain(
                    Machine::ALL
                        .into_iter()
                        .map(Preset::Machine)
                        .chain(Look::ALL.into_iter().map(Preset::Look))
                        .map(|p| Choice::new(p.name().into(), Value::Preset(Some(p)))),
                )
                .collect(),
            BACKGROUND_MODE => crate::visuals::BackgroundMode::ALL
                .into_iter()
                .map(|v| Choice::new(v.name().into(), Value::BackgroundMode(v)))
                .collect(),
            BACKGROUND_STRENGTH => (0..=100)
                .step_by(5)
                .map(|v| Choice::new(format!("{v}%"), Value::BackgroundStrength(v)))
                .collect(),
            BACKGROUND_SPEED => (0..=100)
                .step_by(5)
                .map(|v| Choice::new(format!("{v}%"), Value::BackgroundSpeed(v)))
                .collect(),
            FRAME_RATE => (4..=30)
                .map(|fps| Choice::new(format!("{fps} FPS"), Value::Fps(fps)))
                .collect(),
            TIME => std::iter::once(Choice::new("Наживо".into(), Value::Time(None)))
                .chain((0..24).map(|hour| {
                    Choice::new(format!("{hour:02}:00"), Value::Time(Some(hour * 3600)))
                }))
                .collect(),
            SHADOW => [false, true]
                .into_iter()
                .map(|on| {
                    Choice::new(
                        if on { "Увімк." } else { "Вимк." }.into(),
                        Value::Shadow(on),
                    )
                })
                .collect(),
            BORDER => texted_app::visuals::Border::ALL
                .into_iter()
                .map(|b| Choice::new(b.name().into(), Value::Border(b)))
                .collect(),
            CORNER => (0..=32)
                .map(|n| Choice::new(n.to_string(), Value::Corner(n)))
                .collect(),
            INSET_X | INSET_Y => (0..=8)
                .map(|n| Choice::new(n.to_string(), Value::Inset(row == INSET_X, n)))
                .collect(),
            // A face that cannot carry lace shows On disabled.
            LACE | ORN_ENABLE => [false, true]
                .into_iter()
                .map(|on| Choice {
                    enabled: !on || self.lace_unavailable.is_none(),
                    ..Choice::new(if on { "Увімк." } else { "Вимк." }.into(), Value::Lace(on))
                })
                .collect(),
            ORN_MATCH | LACE_DIVIDERS | LACE_FLOURISH | FLOURISH_ENABLE | MOTION_FLICKER
            | MOTION_GROW | MOTION_SPARKS => [false, true]
                .into_iter()
                .map(|on| {
                    let value = match row {
                        ORN_MATCH => Value::ByLetter(on),
                        LACE_DIVIDERS => Value::Dividers(on),
                        LACE_FLOURISH | FLOURISH_ENABLE => Value::Flourishes(on),
                        MOTION_FLICKER => Value::Flicker(on),
                        MOTION_GROW => Value::Grow(on),
                        _ => Value::CaretSparks(on),
                    };
                    Choice::new(if on { "Увімк." } else { "Вимк." }.into(), value)
                })
                .collect(),
            // Styles that are on say so in the list.
            DESIGN_EDIT => Design::ALL
                .into_iter()
                .map(|d| Choice::new(d.name().into(), Value::Design(d)))
                .collect(),
            ORN_EDIT => {
                let styles = self.settings.visuals().lace.styles;
                LaceStyle::ALL
                    .into_iter()
                    .map(|style| {
                        let label = if styles.get(style).on {
                            format!("{} (увімк.)", style.name())
                        } else {
                            style.name().into()
                        };
                        Choice::new(label, Value::Editing(style))
                    })
                    .collect()
            }
            ARCHIVE_EDIT => archive::patterns()
                .iter()
                .map(|p| Choice::new(p.name(), Value::ArchivePattern(p.number)))
                .collect(),
            ARCHIVE_VARIETY => [false, true]
                .into_iter()
                .map(|on| {
                    Choice::new(
                        if on { "Різні" } else { "Один" }.into(),
                        Value::ArchiveVaried(on),
                    )
                })
                .collect(),
            ARCHIVE_ENABLE => [false, true]
                .into_iter()
                .map(|on| Choice {
                    enabled: !on || self.lace_unavailable.is_none(),
                    ..Choice::new(
                        if on { "Увімк." } else { "Вимк." }.into(),
                        Value::ArchiveEnabled(on),
                    )
                })
                .collect(),
            ARCHIVE_COLOURS => [archive::Colours::Theme, archive::Colours::Classic]
                .into_iter()
                .map(|c| Choice::new(c.name().into(), Value::ArchiveColours(c)))
                .collect(),
            ARCHIVE_ARRANGEMENT => archive::Arrangement::ALL
                .into_iter()
                .map(|mode| Choice::new(mode.name().into(), Value::ArchiveArrangement(mode)))
                .collect(),
            ARCHIVE_VARIATION => (1..=8)
                .map(|n| Choice {
                    enabled: self.settings.visuals().lace.styles.archive.arrangement
                        != archive::Arrangement::Repeat,
                    ..Choice::new(n.to_string(), Value::ArchiveVariation(n))
                })
                .collect(),
            ARCHIVE_SIZE => [archive::Size::Small, archive::Size::FitRow]
                .into_iter()
                .map(|s| Choice::new(s.name().into(), Value::ArchiveSize(s)))
                .collect(),
            ORN_ON => [false, true]
                .into_iter()
                .map(|on| Choice {
                    enabled: !on || self.lace_unavailable.is_none(),
                    ..Choice::new(if on { "Увімк." } else { "Вимк." }.into(), Value::OrnOn(on))
                })
                .collect(),
            ORN_MIX => (1..=20)
                .map(|n| Choice::new(format!("{:.2}", f32::from(n) / 20.0), Value::OrnMix(n)))
                .collect(),
            ORN_COLOUR => LaceColour::ALL
                .into_iter()
                .map(|colour| Choice::new(colour.name().into(), Value::OrnColour(colour)))
                .collect(),
            field @ ORN_SHAPE..MOTION_FLICKER => {
                let i = field - ORN_SHAPE;
                match self.editing.params()[i] {
                    Some(p) => (0..=p.steps())
                        .map(|step| {
                            Choice::new(shape_label(&p, p.value_at(step)), Value::OrnShape(i, step))
                        })
                        .collect(),
                    None => vec![Choice {
                        label: "Немає".into(),
                        value: Value::OrnShape(i, 0),
                        enabled: false,
                    }],
                }
            }
            LACE_DENSITY => (0..=20)
                .map(|n| Choice::new(format!("{:.2}", f32::from(n) / 20.0), Value::LaceDensity(n)))
                .collect(),
            ARCHIVE_STRENGTH => (1..=20)
                .map(|n| {
                    Choice::new(
                        format!("{:.2}", f32::from(n) / 20.0),
                        Value::ArchiveStrength(n),
                    )
                })
                .collect(),
            LACE_STRENGTH => (1..=20)
                .map(|n| {
                    Choice::new(
                        format!("{:.2}", f32::from(n) / 20.0),
                        Value::LaceStrength(n),
                    )
                })
                .collect(),
            LACE_SPACING => (1..=3)
                .map(|n| {
                    let label = format!(
                        "{n} {}",
                        if n == 1 {
                            "комірка"
                        } else {
                            "комірок"
                        }
                    );
                    Choice::new(label, Value::LaceSpacing(n))
                })
                .collect(),
            LACE_SERIFS => [false, true]
                .into_iter()
                .map(|on| {
                    let label = if on {
                        "Штрихи"
                    } else {
                        "Ігнорувати"
                    };
                    Choice::new(label.into(), Value::LaceSerifs(on))
                })
                .collect(),
            field @ FLOURISH_SHAPE..FLOURISH_END => {
                let i = field - FLOURISH_SHAPE;
                let p = crate::visuals::FlourishSettings::PARAMS[i];
                (0..=p.steps())
                    .map(|step| {
                        Choice::new(
                            format!("{:.2}", p.value_at(step)),
                            Value::FlourishShape(i, step),
                        )
                    })
                    .collect()
            }
            LACE_SEED => (1..=32)
                .map(|n| Choice::new(n.to_string(), Value::LaceSeed(n)))
                .collect(),
            SHADOW_X | SHADOW_Y => (0..=4)
                .map(|n| Choice::new(n.to_string(), Value::Offset(row == SHADOW_X, n)))
                .collect(),
            field if field >= FIRST_EFFECT => {
                let index = field - FIRST_EFFECT;
                let effect = Effect::ALL[index];
                (0..=effect.steps())
                    .map(|step| {
                        Choice::new(
                            effect.label(effect.value_at(step)),
                            Value::Effect(index, step),
                        )
                    })
                    .collect()
            }
            row => {
                let mut numbers: Vec<u16> = if row == 3 {
                    (10..=800).step_by(10).collect()
                } else {
                    (100..=180).step_by(10).collect()
                };
                let selected = if row == 3 {
                    self.settings.text_scale()
                } else {
                    self.settings.text_spacing()
                };
                if !numbers.contains(&selected) {
                    numbers.push(selected);
                    numbers.sort_unstable();
                }
                numbers
                    .into_iter()
                    .map(|v| {
                        if row == 3 {
                            Choice::new(format!("{v}%"), Value::Size(v))
                        } else {
                            Choice::new(format!("{v}%"), Value::Spacing(v))
                        }
                    })
                    .collect()
            }
        };
        Arc::new(choices)
    }
    fn choose(&mut self, choice: &Choice) {
        if !choice.enabled
            || (matches!(
                choice.value,
                Value::Lace(true)
                    | Value::OrnOn(true)
                    | Value::ArchiveEnabled(true)
                    | Value::ArchivePattern(_)
            ) && self.lace_unavailable.is_some())
        {
            return;
        }
        let mut edit = AppearanceEdit::new(&mut self.settings, &mut self.editing);
        edit.apply(choice.value);
        if choice.value == Value::OrnOn(true) {
            edit.apply(Value::Lace(true));
        }
        self.palette = self.settings.palette().unwrap();
    }
    fn popup(
        &self,
        d: Dropdown,
        width: usize,
        height: usize,
        compact: bool,
        choices: &[Choice],
    ) -> Popup {
        let cell = if compact { 8 } else { 11 };
        let label_width = if d.field == 2 {
            width.saturating_sub(16)
        } else {
            choices
                .iter()
                .map(|c| c.label.chars().count() * cell)
                .max()
                .unwrap_or(0)
        };
        let anchor = self
            .panel(width, height, compact)
            .row(self.slot_of(d.field).unwrap_or(0));
        let size = (width, height);
        if d.field == 2 {
            // Every face shows itself, large enough to judge.
            let row = if compact { 40 } else { 56 };
            Popup::with_rows(anchor, size, compact, choices.len(), label_width, row)
        } else {
            Popup::new(anchor, size, compact, choices.len(), label_width)
        }
    }
    fn open_dropdown(&mut self, row: usize, width: usize, height: usize, compact: bool) {
        self.cancel_preview();
        if self.idle_row(row).is_some() {
            return;
        }
        if row == SPARK_MOTION {
            self.set_focus(row);
            return;
        }
        self.origin = Some(self.settings.clone());
        self.font_query.clear();
        let choices = self.choices(row);
        let selected = choices
            .iter()
            .position(|c| c.value == self.selected(row))
            .unwrap_or(0);
        self.set_focus(row);
        let mut d = Dropdown::new(row, selected);
        let popup = self.popup(d, width, height, compact, &choices);
        d.reveal(popup.visible, choices.len());
        self.dropdown = Some(d);
    }
    pub fn hover(&mut self, width: usize, height: usize, x: f32, y: f32, compact: bool) -> bool {
        if let Some(field) = self.slide {
            self.slide_to(field, x, width, height, compact);
            return true;
        }
        if let Some((sx, sy, px, py)) = self.drag {
            // A pointer that trembles during a click leaves the panel where it was.
            let (dx, dy) = (x - sx, y - sy);
            let (dx, dy) = if dx.abs().max(dy.abs()) <= DRAG_SLOP {
                (0.0, 0.0)
            } else {
                (dx, dy)
            };
            self.position = Some((px + dx, py + dy));
            let p = self.panel(width, height, compact);
            self.position = Some((p.rect.x as f32, p.rect.y as f32));
            return true;
        }

        let Some(mut d) = self.dropdown else {
            return false;
        };
        let choices = self.choices(d.field);
        let popup = self.popup(d, width, height, compact, &choices);
        if let Some(index) = popup.item_at(x, y, d.first, choices.len()) {
            if choices[index].enabled && d.highlighted != index {
                d.highlighted = index;
                self.dropdown = Some(d);
                return true;
            }
        }
        false
    }
    pub fn wheel(&mut self, rows: f64, width: usize, height: usize, compact: bool) -> bool {
        let Some(mut d) = self.dropdown else {
            if self.tab() == PALETTE_TAB {
                let p = self.panel(width, height, compact);
                let lines = Theme::ALL.len().div_ceil(p.palette_columns());
                let most = lines.saturating_sub(p.card_rows());
                let before = self.palette_scroll;
                if rows > 0.0 {
                    self.palette_scroll = self.palette_scroll.saturating_sub(1);
                } else if rows < 0.0 {
                    self.palette_scroll = (self.palette_scroll + 1).min(most);
                }
                return self.palette_scroll != before;
            }
            let visible = self.panel(width, height, compact).rows;
            let count = self.row_fields().count();
            if rows == 0.0 || count <= visible {
                return false;
            }
            let before = self.scroll;
            let most = count - visible;
            self.scroll = if rows > 0.0 {
                self.scroll.saturating_sub(1)
            } else {
                (self.scroll + 1).min(most)
            };
            // Keep the focus on a row that is still shown.
            if !matches!(
                self.focus,
                ORN_EDIT | ARCHIVE_EDIT | DESIGN_EDIT | SPARK_MOTION
            ) && self.slot_of(self.focus).is_none()
            {
                let edge = if rows > 0.0 { visible - 1 } else { 0 };
                self.focus = self.field_at(edge).unwrap_or(self.focus);
            }
            return self.scroll != before;
        };
        let choices = self.choices(d.field);
        let popup = self.popup(d, width, height, compact, &choices);
        let before = d.first;
        let relative = d.highlighted.saturating_sub(d.first).min(popup.visible - 1);
        d.wheel(rows, popup.visible, choices.len());
        if d.first != before {
            d.highlighted = (d.first + relative).min(choices.len() - 1);
            if !choices[d.highlighted].enabled {
                let enabled: Vec<_> = choices.iter().map(|c| c.enabled).collect();
                d.navigate(if rows < 0.0 { -1 } else { 1 }, &enabled);
            }
        }
        self.dropdown = Some(d);
        d.first != before
    }
    pub fn zoom(&mut self, delta: i32) {
        self.cancel_preview();
        if self.settings.vector_editor() {
            let t = &mut self.settings.vector_typography;
            t.zoom_percent = (i32::from(t.zoom_percent) + delta * 10).clamp(10, 800) as u16;
        } else {
            self.settings.editor_typography_mut().resize(delta);
        }
    }
    pub fn reset_size(&mut self) {
        self.cancel_preview();
        if self.settings.vector_editor() {
            self.settings.vector_typography.zoom_percent = 100;
            return;
        }
        let size = self.settings.editor_typography().family.cell().1;
        let t = self.settings.editor_typography_mut();
        t.size_px = size;
        t.zoom_percent = 100;
        t.normalize();
    }
    pub fn click(&mut self, width: usize, height: usize, x: f32, y: f32, compact: bool) {
        let panel = self.panel(width, height, compact);
        let over_popup = self.dropdown.is_some_and(|d| {
            self.popup(d, width, height, compact, &self.choices(d.field))
                .rect
                .contains(x, y)
        });
        if panel.done().contains(x, y) && !over_popup {
            self.accept_preview();
            self.open = false;
            return;
        }
        // A tab title turns the tab and does not drag; the rest of the title row drags.
        if !over_popup {
            match hit_panel(&panel, x, y) {
                Some(Hit::Tab(tab)) => return self.turn_tab(tab),
                Some(Hit::TabStep(forward)) => return self.step_tab(!forward),
                Some(Hit::Group(group)) => return self.turn_group(group),
                Some(Hit::GroupStep(forward)) => return self.step_group(!forward),
                _ => {}
            }
        }
        if !over_popup
            && panel.rect.contains(x, y)
            && y < (panel.rect.y + if compact { 24 } else { 36 }) as f32
            && x < (panel.rect.x + panel.rect.w.saturating_sub(28)) as f32
        {
            self.drag = Some((x, y, panel.rect.x as f32, panel.rect.y as f32));
            return;
        }

        if let Some(d) = self.dropdown {
            let choices = self.choices(d.field);
            let popup = self.popup(d, width, height, compact, &choices);
            if let Some(index) = popup.item_at(x, y, d.first, choices.len()) {
                if choices[index].enabled {
                    self.choose(&choices[index]);
                    self.accept_preview();
                }
                return;
            }
            if popup.rect.contains(x, y) {
                if popup.scrollbar > 0 {
                    let direction = if y < (popup.rect.y + popup.rect.h / 2) as f32 {
                        -1.0
                    } else {
                        1.0
                    };
                    self.wheel(direction * popup.visible as f64, width, height, compact);
                }
                return;
            }
            self.cancel_preview();
            if let Some(Hit::Field(slot)) = hit_panel(&self.panel(width, height, compact), x, y) {
                if let Some(field) = self.field_at(slot).filter(|&f| f != d.field) {
                    self.press_field(field, x, width, height, compact);
                }
            }
            return;
        }
        if self.tab() == MOTION_TAB {
            if let Some(index) = motion_ui::hit(&panel, compact, height, self.motion_editing, x, y)
            {
                self.toggle_motion(index);
                return;
            }
        }
        if self.tab() == PALETTE_TAB {
            let p = self.panel(width, height, compact);
            if let Some((theme, _)) = self.cards(&p).into_iter().find(|(_, r)| r.contains(x, y)) {
                let index = Theme::ALL.iter().position(|t| *t == theme).unwrap_or(0);
                return self.choose_palette(index, width, height, compact);
            }
            // The card grid covers the rows; between cards nothing opens a list.
            if matches!(hit_panel(&p, x, y), Some(Hit::Field(_))) {
                return;
            }
        }
        if self.tab() == DESIGN_TAB {
            let layout = design_ui::layout(width, height, compact, self.position);
            if let Some(index) = design_ui::hit(&layout, x, y, self.design_editing) {
                self.cancel_preview();
                self.select_design(index);
                return;
            }
        }
        if self.tab() == FLOURISH_TAB
            && ornament::flourish_layout(width, height, compact, self.position)
                .button
                .contains(x, y)
        {
            self.regenerate_ornament();
            return;
        }
        if self.tab() == ORN_TAB {
            let layout = ornament::Layout::new(width, height, compact, self.position);
            if let Some(action) = layout.hit(x, y, self.editing) {
                self.cancel_preview();
                self.set_focus(ORN_EDIT);
                match action {
                    ornament::Action::Select(style) => {
                        self.editing = style;
                        self.scroll = 0;
                    }
                    ornament::Action::Toggle(style) => {
                        self.editing = style;
                        self.toggle_ornament();
                    }
                    ornament::Action::Step(delta) => self.step_ornament(delta),
                    ornament::Action::Regenerate => self.regenerate_ornament(),
                }
                return;
            }
        }
        if self.tab() == ARCHIVE_TAB {
            let layout = archive_ui::layout(width, height, compact, self.position);
            if let Some(action) = archive_ui::hit(&layout, x, y, self.archive_editing) {
                self.cancel_preview();
                self.set_focus(ARCHIVE_EDIT);
                match action {
                    archive_ui::Action::Select(number) => self.select_archive(number),
                    archive_ui::Action::Step(delta) => self.step_archive(delta),
                }
                return;
            }
        }
        match hit_panel(&self.panel(width, height, compact), x, y) {
            Some(Hit::Close) => self.set_open(false),
            Some(Hit::Reset) => self.reset(),
            Some(Hit::Field(slot)) => {
                if let Some(field) = self.field_at(slot) {
                    self.press_field(field, x, width, height, compact);
                }
            }
            Some(Hit::Tab(_) | Hit::TabStep(_) | Hit::Group(_) | Hit::GroupStep(_)) | None => {}
        }
    }
    pub fn key(&mut self, input: &KeyInput<'_>, width: usize, height: usize, compact: bool) {
        self.panel(width, height, compact);
        let activate = matches!(input.logical, Key::Named(NamedKey::Enter))
            || matches!(input.logical,Key::Character(s) if s==" ");
        if let Some(mut d) = self.dropdown {
            let mut searched = false;
            if d.field == 2
                && !input.modifiers.super_key()
                && !input.modifiers.control_key()
                && !input.modifiers.alt_key()
            {
                match input.logical {
                    Key::Named(NamedKey::Backspace) => {
                        self.font_query.pop();
                        searched = true;
                    }
                    Key::Character(text)
                        if (text != " " || !self.font_query.is_empty())
                            && !text.chars().any(char::is_control) =>
                    {
                        let remaining = 64usize.saturating_sub(self.font_query.chars().count());
                        self.font_query.extend(text.chars().take(remaining));
                        searched = true;
                    }
                    _ => {}
                }
            }
            let choices = self.choices(d.field);
            if searched {
                let selected = choices
                    .iter()
                    .position(|c| c.enabled && c.value == self.selected(2))
                    .or_else(|| choices.iter().position(|c| c.enabled))
                    .unwrap_or(0);
                d = Dropdown::new(2, selected);
                let popup = self.popup(d, width, height, compact, &choices);
                d.reveal(popup.visible, choices.len());
                self.dropdown = Some(d);
                return;
            }
            d.highlighted = d.highlighted.min(choices.len() - 1);
            let enabled: Vec<_> = choices.iter().map(|c| c.enabled).collect();
            let popup = self.popup(d, width, height, compact, &choices);
            match input.logical {
                Key::Named(NamedKey::Escape) => {
                    self.cancel_preview();
                    return;
                }
                Key::Named(NamedKey::Tab) => {
                    self.cancel_preview();
                    if input.modifiers.control_key() {
                        self.step_group(input.modifiers.shift_key());
                    } else {
                        self.step_focus(input.modifiers.shift_key());
                    }
                    return;
                }
                Key::Named(NamedKey::ArrowUp) => d.navigate(-1, &enabled),
                Key::Named(NamedKey::ArrowDown) => d.navigate(1, &enabled),
                Key::Named(NamedKey::Home) => {
                    d.highlighted = 0;
                    if !enabled[0] {
                        d.navigate(1, &enabled);
                    }
                }
                Key::Named(NamedKey::End) => {
                    d.highlighted = choices.len() - 1;
                    if !enabled[d.highlighted] {
                        d.navigate(-1, &enabled);
                    }
                }
                Key::Named(NamedKey::PageUp) => {
                    d.highlighted = d.highlighted.saturating_sub(popup.visible);
                    if !enabled[d.highlighted] {
                        d.navigate(-1, &enabled);
                    }
                }
                Key::Named(NamedKey::PageDown) => {
                    d.highlighted = (d.highlighted + popup.visible).min(choices.len() - 1);
                    if !enabled[d.highlighted] {
                        d.navigate(1, &enabled);
                    }
                }
                _ if activate => {
                    if choices[d.highlighted].enabled {
                        self.choose(&choices[d.highlighted]);
                        self.accept_preview();
                    }
                    return;
                }
                _ => return,
            }
            d.reveal(popup.visible, choices.len());
            self.choose(&choices[d.highlighted]);
            self.dropdown = Some(d);
            return;
        }
        if self.focus == SPARK_MOTION {
            if activate {
                self.toggle_motion(self.motion_editing);
                return;
            }
            let len = crate::lace::sparks::Motion::ALL.len();
            match input.logical {
                Key::Named(NamedKey::ArrowRight | NamedKey::ArrowDown) => {
                    self.motion_editing = (self.motion_editing + 1) % len;
                    return;
                }
                Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowUp) => {
                    self.motion_editing = (self.motion_editing + len - 1) % len;
                    return;
                }
                _ => {}
            }
        }
        match input.logical {
            Key::Named(NamedKey::Escape) => self.set_open(false),
            Key::Named(NamedKey::Tab) if input.modifiers.control_key() => {
                self.step_group(input.modifiers.shift_key())
            }
            Key::Named(NamedKey::Tab) => self.step_focus(input.modifiers.shift_key()),
            Key::Named(NamedKey::PageUp) => self.step_tab(true),
            Key::Named(NamedKey::PageDown) => self.step_tab(false),
            _ if activate && self.focus == DESIGN_EDIT => self.select_design(self.design_editing),
            Key::Named(key) if self.focus == DESIGN_EDIT => match key {
                NamedKey::ArrowLeft | NamedKey::ArrowUp => self.step_design(-1),
                NamedKey::ArrowRight | NamedKey::ArrowDown => self.step_design(1),
                NamedKey::Home => self.select_design(0),
                NamedKey::End => self.select_design(Design::ALL.len() - 1),
                _ => {}
            },
            _ if activate && self.focus == ARCHIVE_EDIT => self.toggle_archive(),
            Key::Named(key) if self.focus == ARCHIVE_EDIT => match key {
                NamedKey::ArrowLeft | NamedKey::ArrowUp => self.step_archive(-1),
                NamedKey::ArrowRight | NamedKey::ArrowDown => self.step_archive(1),
                NamedKey::Home => self.select_archive(archive::patterns()[0].number),
                NamedKey::End => self.select_archive(archive::patterns().last().unwrap().number),
                _ => {}
            },
            Key::Character(ch)
                if (self.focus == ORN_EDIT || self.tab() == FLOURISH_TAB)
                    && ch.eq_ignore_ascii_case("n")
                    && !input.modifiers.super_key()
                    && !input.modifiers.control_key()
                    && !input.modifiers.alt_key() =>
            {
                self.regenerate_ornament()
            }
            _ if activate && self.focus == ORN_EDIT => self.toggle_ornament(),
            Key::Named(key) if self.focus == ORN_EDIT => match key {
                NamedKey::ArrowLeft | NamedKey::ArrowUp => self.step_ornament(-1),
                NamedKey::ArrowRight | NamedKey::ArrowDown => self.step_ornament(1),
                NamedKey::Home => self.editing = LaceStyle::Lines,
                NamedKey::End => self.editing = LaceStyle::Flame,
                _ => {}
            },
            // Arrows walk the palette cards, which apply at once.
            Key::Named(
                key @ (NamedKey::ArrowLeft
                | NamedKey::ArrowRight
                | NamedKey::ArrowUp
                | NamedKey::ArrowDown
                | NamedKey::Home
                | NamedKey::End),
            ) if self.tab() == PALETTE_TAB => {
                let columns = self.panel(width, height, compact).palette_columns();
                let (index, last) = (self.palette_index(), Theme::ALL.len() - 1);
                let next = match key {
                    NamedKey::ArrowLeft => index.saturating_sub(1),
                    NamedKey::ArrowRight => (index + 1).min(last),
                    NamedKey::ArrowUp => index.checked_sub(columns).unwrap_or(index),
                    NamedKey::ArrowDown if index + columns <= last => index + columns,
                    NamedKey::Home => 0,
                    NamedKey::End => last,
                    _ => index,
                };
                self.choose_palette(next, width, height, compact);
            }
            _ if activate && self.tab() == PALETTE_TAB => {}
            // Buttons move to the next or previous choice; Enter and Space to the next one.
            _ if activate && self.buttons(width, height, compact, self.focus).is_some() => {
                let (choices, current) = self.stops(self.focus);
                self.set_stop(self.focus, (current + 1) % choices.len());
            }
            Key::Named(
                key @ (NamedKey::ArrowLeft
                | NamedKey::ArrowRight
                | NamedKey::ArrowUp
                | NamedKey::ArrowDown
                | NamedKey::Home
                | NamedKey::End),
            ) if self.buttons(width, height, compact, self.focus).is_some() => match key {
                NamedKey::ArrowRight | NamedKey::ArrowUp => self.step_slider(self.focus, 1),
                NamedKey::ArrowLeft | NamedKey::ArrowDown => self.step_slider(self.focus, -1),
                NamedKey::Home => self.set_stop(self.focus, 0),
                _ => self.set_stop(self.focus, usize::MAX),
            },
            // A slider moves by one stop, a tenth of its scale with Shift, or to an end.
            Key::Named(key) if self.is_slider(self.focus) => {
                let (choices, _) = self.stops(self.focus);
                let step = if input.modifiers.shift_key() {
                    choices.len().div_ceil(10) as isize
                } else {
                    1
                };
                match key {
                    NamedKey::ArrowRight | NamedKey::ArrowUp => self.step_slider(self.focus, step),
                    NamedKey::ArrowLeft | NamedKey::ArrowDown => {
                        self.step_slider(self.focus, -step)
                    }
                    NamedKey::Home => self.set_stop(self.focus, 0),
                    NamedKey::End => self.set_stop(self.focus, usize::MAX),
                    _ => {}
                }
            }
            _ if activate && self.is_slider(self.focus) => {}
            Key::Named(
                NamedKey::ArrowUp
                | NamedKey::ArrowDown
                | NamedKey::ArrowLeft
                | NamedKey::ArrowRight,
            ) => self.open_dropdown(self.focus, width, height, compact),
            _ if activate => self.open_dropdown(self.focus, width, height, compact),
            _ => {}
        }
    }
    pub fn paint(
        &mut self,
        draws: &mut DrawList,
        font: &mut FontEngine,
        width: usize,
        height: usize,
        compact: bool,
    ) {
        if !self.open {
            return;
        }
        draws
            .cells
            .push(texted_app::cell_grid::CellCommand::HideCursor);
        let p = self.panel(width, height, compact);
        let r = p.rect;
        let c = self.palette;
        draw_box(
            draws,
            width,
            height,
            r.x,
            r.y,
            r.w,
            r.h,
            c.panel_bg,
            c.panel_border,
        );
        let top = if compact { 4 } else { 16 };
        let current = self.tab();
        let group = group_of(current);
        let mut title =
            |draws: &mut DrawList, at: Rect, text: &str, color: u32, active: bool, root: bool| {
                if root && active {
                    draw_box(
                        draws,
                        width,
                        height,
                        at.x.saturating_sub(3),
                        at.y,
                        at.w,
                        at.h,
                        c.input_bg,
                        c.input_border,
                    );
                }
                label(
                    draws,
                    font,
                    (width, height),
                    (at.x, at.y + if compact { 1 } else { 6 }),
                    text,
                    color,
                    at.w,
                );
                if active {
                    draw_rect(
                        draws,
                        width,
                        height,
                        at.x,
                        at.y + at.h - 1,
                        (text.chars().count() * if compact { 8 } else { 9 }).min(at.w),
                        1,
                        c.status_accent,
                    );
                }
            };
        for root in [true, false] {
            let strip = if root { p.groups() } else { p.tabs() };
            match strip {
                TabStrip::Titles(titles) => {
                    for (i, at) in titles.into_iter().enumerate() {
                        let (name, active) = if root {
                            (GROUPS[i].name, i == group)
                        } else {
                            let section = GROUPS[group].sections[i];
                            (TABS[section].name, section == current)
                        };
                        title(
                            draws,
                            at,
                            name,
                            if active { c.text } else { c.status_text },
                            active,
                            root,
                        );
                    }
                }
                TabStrip::Pager {
                    back,
                    title: at,
                    forward,
                } => {
                    title(draws, back, "<", c.status_accent, false, root);
                    title(
                        draws,
                        at,
                        if root {
                            GROUPS[group].name
                        } else {
                            TABS[current].name
                        },
                        c.text,
                        true,
                        root,
                    );
                    title(draws, forward, ">", c.status_accent, false, root);
                }
            }
        }
        label(
            draws,
            font,
            (width, height),
            (r.x + r.w.saturating_sub(20), r.y + top),
            "X",
            c.text,
            16,
        );
        if p.help {
            label(
                draws,
                font,
                (width, height),
                (r.x + p.pad, r.y + if compact { 36 } else { 80 }),
                &if self.dropdown.is_some_and(|d| d.field == 2) {
                    format!(
                        "Шрифт: {}",
                        if self.font_query.is_empty() {
                            "введіть назву"
                        } else {
                            &self.font_query
                        }
                    )
                } else if self.row_fields().count() > p.rows {
                    let total = self.row_fields().count();
                    let first = self.scroll + 1;
                    let last = (self.scroll + p.rows).min(total);
                    format!(
                        "Рядки {first}–{last} із {total}{}",
                        if compact {
                            ""
                        } else if matches!(current, ARCHIVE_TAB | ORN_TAB) {
                            "  Tab: поле  Стрілки: зміна"
                        } else {
                            "  Tab: поле  PgUp/PgDn: розділ"
                        }
                    )
                } else if current == DESIGN_TAB {
                    if compact {
                        "Стрілки: дизайн".into()
                    } else {
                        "Клік або стрілки: шрифт, палітра й орнаменти".into()
                    }
                } else if current == ARCHIVE_TAB {
                    if compact {
                        "Стрілки: візерунок".into()
                    } else {
                        "Клік або стрілки: візерунок   Пробіл: увімк.   Tab: поля".into()
                    }
                } else if current == ORN_TAB {
                    if compact {
                        "Стрілки: стиль  Пробіл: увімк.".into()
                    } else {
                        "Клік: стиль   Прапорець: увімк.   Стрілки: стиль   Пробіл: увімк.".into()
                    }
                } else if current == PALETTE_TAB && compact {
                    "Стрілки: палітра".into()
                } else if current == PALETTE_TAB {
                    "Ctrl+Tab: група  PgUp/PgDn: розділ  Стрілки: палітра".into()
                } else if current == WRITING_TAB {
                    if compact {
                        "Для PDF рукопису".into()
                    } else {
                        "Діє у «Зберегти рукопис як PDF…», не на екрані".into()
                    }
                } else if compact {
                    "Tab: поле  Enter: список".into()
                } else {
                    "Ctrl+Tab: група  PgUp/PgDn: розділ  Tab: поле".into()
                },
                c.status_text,
                r.w.saturating_sub(2 * p.pad),
            );
        }
        if current == INITIAL_TAB {
            self.initial_preview.paint(
                draws,
                font,
                &p,
                (width, height),
                compact,
                self.settings.editor_initial_style,
                self.settings.editor_render == crate::appearance::EditorRender::Vector,
                &c,
                self.cell_backend,
            );
        }
        if current == MOTION_TAB {
            let settings = self.settings.visuals().lace.styles.typing_particles;
            self.motion_preview.paint(
                draws,
                font,
                &p,
                (width, height),
                compact,
                settings,
                crate::typing_effects::colour(self.settings.visuals().lace.styles, &c),
                &c,
                self.focus == SPARK_MOTION,
                self.motion_editing,
                self.cell_backend,
            );
        }
        if current == PALETTE_TAB {
            self.paint_palettes(draws, font, &p, (width, height), compact);
        }
        if current == DESIGN_TAB {
            self.design_preview.paint(
                draws,
                font,
                &design_ui::layout(width, height, compact, self.position),
                (width, height),
                self.design_editing,
                Design::ALL[self.design_editing].matches(&self.settings),
                &c,
                self.cell_backend,
            );
        }
        if current == ARCHIVE_TAB {
            let active = self.archive_active();
            self.archive_previews.paint(
                draws,
                font,
                &archive_ui::layout(width, height, compact, self.position),
                (width, height),
                self.settings.visuals().lace.styles.archive,
                self.archive_editing,
                self.settings.editor_typography().family.cell().1,
                &c,
                self.focus == ARCHIVE_EDIT,
                active,
                self.cell_backend,
                self.lace_unavailable.as_deref(),
            );
        }
        if current == FLOURISH_TAB {
            self.ornament_previews.paint_flourishes(
                draws,
                font,
                &ornament::flourish_layout(width, height, compact, self.position),
                (width, height),
                &self.settings.visuals().lace.styles,
                self.settings.visuals().lace.seed,
                self.editing,
                &c,
                self.cell_backend,
            );
        }
        if current == ORN_TAB {
            self.ornament_previews.paint(
                draws,
                font,
                &ornament::Layout::new(width, height, compact, self.position),
                (width, height),
                &self.settings.visuals().lace.styles,
                self.settings.visuals().lace.seed,
                self.editing,
                &c,
                self.focus == ORN_EDIT,
                self.cell_backend,
                self.lace_unavailable.as_deref(),
            );
        }
        for slot in 0..p.rows {
            if current == PALETTE_TAB {
                break;
            }
            let Some(field) = self.field_at(slot) else {
                break;
            };
            let field_rect = p.row(slot);
            let text_y = field_rect.y + if compact { 4 } else { 5 };
            label(
                draws,
                font,
                (width, height),
                (r.x + p.label_left, text_y),
                self.title(field, compact),
                c.text,
                p.input.saturating_sub(p.label_left + p.pad),
            );
            draw_box(
                draws,
                width,
                height,
                field_rect.x,
                field_rect.y,
                field_rect.w,
                field_rect.h,
                c.input_bg,
                if self.focus == field {
                    c.input_active
                } else {
                    c.input_border
                },
            );
            let text_x = field_rect.x + if compact { 4 } else { 10 };
            if let Some(buttons) = self.segments(&p, slot, field) {
                if field == ORN_COLOUR {
                    let room = buttons[0].x.saturating_sub(text_x);
                    let text = self.field_text(field);
                    label(
                        draws,
                        font,
                        (width, height),
                        (text_x, text_y),
                        &text,
                        c.text,
                        room,
                    );
                }
                self.paint_buttons(
                    draws,
                    font,
                    (width, height),
                    compact,
                    field,
                    &buttons,
                    text_y,
                );
                continue;
            }
            if self.is_slider(field) {
                let track = self.track(&p, slot);
                // The value text keeps the cells left of the track; a narrow row has none.
                let room = track.x.saturating_sub(text_x);
                if room > 0 {
                    let text = self.field_text(field);
                    label(
                        draws,
                        font,
                        (width, height),
                        (text_x, text_y),
                        &text,
                        if self.choices(field).first().is_some_and(|c| c.enabled) {
                            c.text
                        } else {
                            c.status_text
                        },
                        room,
                    );
                }
                self.paint_slider(draws, (width, height), compact, field, track);
                continue;
            }
            let room = field_rect.w.saturating_sub(if compact { 20 } else { 38 });
            label(
                draws,
                font,
                (width, height),
                (text_x, text_y),
                &self.field_text(field),
                c.text,
                room,
            );
            if self.idle_row(field).is_none() {
                label(
                    draws,
                    font,
                    (width, height),
                    (
                        field_rect.x + field_rect.w.saturating_sub(if compact { 12 } else { 24 }),
                        text_y,
                    ),
                    "v",
                    c.status_accent,
                    16,
                );
            }
        }
        for (rect, text) in [(p.reset(), self.reset_label(compact)), (p.done(), "Готово")] {
            draw_box(
                draws,
                width,
                height,
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                c.button_bg,
                c.button_border,
            );
            label(
                draws,
                font,
                (width, height),
                (rect.x + 5, rect.y + if compact { 4 } else { 5 }),
                text,
                c.text,
                rect.w.saturating_sub(10),
            );
        }
        label(
            draws,
            font,
            (width, height),
            (r.x + p.pad, r.y + p.buttons + p.row_h + 4),
            if self.previewing() {
                "Перегляд: Enter — прийняти, Esc — відновити"
            } else {
                &self.save_status
            },
            c.status_text,
            r.w.saturating_sub(2 * p.pad),
        );
        if let Some(d) = self.dropdown {
            self.paint_dropdown(draws, font, width, height, compact, d);
        }
    }
    /// Palette cards, each drawn in its own colours with swatches, and the current palette's
    /// colour strip below them.
    fn paint_palettes(
        &self,
        draws: &mut DrawList,
        font: &mut FontEngine,
        p: &Panel,
        (width, height): (usize, usize),
        compact: bool,
    ) {
        let c = self.palette;
        let (inner, text_dy, swatch, gap) = if compact {
            (4, 4, 8, 2)
        } else {
            (10, 5, 16, 4)
        };
        let cell = if compact { 8 } else { 9 };
        // Room for the longest name, then as many swatches as fit, up to eight.
        let name_w = Theme::ALL
            .iter()
            .map(|t| t.name().chars().count())
            .max()
            .unwrap_or(0)
            * cell;
        for (theme, card) in self.cards(p) {
            let own = theme.palette();
            let chosen = theme == self.settings.theme;
            let border = if chosen {
                c.input_active
            } else {
                own.panel_border
            };
            draw_box(
                draws, width, height, card.x, card.y, card.w, card.h, own.bg, border,
            );
            if chosen {
                draw_box(
                    draws,
                    width,
                    height,
                    card.x + 1,
                    card.y + 1,
                    card.w - 2,
                    card.h - 2,
                    own.bg,
                    c.input_active,
                );
            }
            let room = card.w.saturating_sub(2 * inner);
            let fits = room.saturating_sub(name_w + inner) / (swatch + gap);
            let swatches = fits.min(8);
            let name_room = room.saturating_sub(swatches * (swatch + gap));
            label(
                draws,
                font,
                (width, height),
                (card.x + inner, card.y + text_dy),
                theme.name(),
                own.text,
                name_room,
            );
            let colours = [
                own.text,
                own.caret,
                own.selection,
                own.search_match,
                own.search_active,
                own.gutter_text,
                own.panel_bg,
                own.shadow,
            ];
            let top = card.y + (card.h - swatch) / 2;
            for (i, colour) in colours.into_iter().take(swatches).enumerate() {
                let x = card.x + card.w - inner - (swatches - i) * (swatch + gap) + gap;
                draw_box(
                    draws,
                    width,
                    height,
                    x,
                    top,
                    swatch,
                    swatch,
                    colour,
                    own.panel_border,
                );
            }
        }
        let Some(strip) = p.strip() else {
            return;
        };
        let title_y = strip.y + if compact { 4 } else { 5 };
        let title = "Кольори";
        label(
            draws,
            font,
            (width, height),
            (p.rect.x + p.pad, title_y),
            title,
            c.text,
            p.input.saturating_sub(2 * p.pad),
        );
        let colours = self.strip_colours();
        let block = strip.w / colours.len().max(1);
        for (i, colour) in colours.into_iter().enumerate() {
            let x = strip.x + i * block;
            draw_box(
                draws,
                width,
                height,
                x,
                strip.y,
                block.saturating_sub(gap / 2).max(1),
                strip.h,
                colour,
                c.input_border,
            );
        }
    }
    /// Choice buttons: the chosen one filled; the colour row's swatches in their colours,
    /// and the Ornament style buttons underlined for styles that are on.
    #[allow(clippy::too_many_arguments)]
    fn paint_buttons(
        &self,
        draws: &mut DrawList,
        font: &mut FontEngine,
        (width, height): (usize, usize),
        compact: bool,
        field: usize,
        buttons: &[Rect],
        text_y: usize,
    ) {
        let c = self.palette;
        let (choices, current) = self.stops(field);
        if field == ORN_COLOUR {
            for (i, r) in buttons.iter().enumerate() {
                let colour = LaceColour::ALL[i].resolve(&self.palette);
                let ring = if i == current {
                    c.input_active
                } else {
                    c.input_border
                };
                draw_box(draws, width, height, r.x, r.y, r.w, r.h, colour, ring);
                if i == current && r.w > 4 && r.h > 4 {
                    draw_box(
                        draws,
                        width,
                        height,
                        r.x + 1,
                        r.y + 1,
                        r.w - 2,
                        r.h - 2,
                        colour,
                        ring,
                    );
                }
            }
            return;
        }
        let cell = font.char_width_px.max(1.0);
        for (i, (r, choice)) in buttons.iter().zip(choices.iter()).enumerate() {
            let chosen = i == current;
            if chosen {
                draw_box(
                    draws,
                    width,
                    height,
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    c.selection,
                    c.input_active,
                );
            } else if i > 0 && i != current + 1 {
                draw_rect(
                    draws,
                    width,
                    height,
                    r.x,
                    r.y + 3,
                    1,
                    r.h.saturating_sub(6),
                    c.input_border,
                );
            }
            let text = choice.button_label(compact);
            let text_w = (text.chars().count() as f32 * cell) as usize;
            let x = r.x + r.w.saturating_sub(text_w) / 2;
            let colour = if !choice.enabled {
                c.input_border
            } else if chosen {
                c.text
            } else {
                c.status_text
            };
            label(draws, font, (width, height), (x, text_y), text, colour, r.w);
            let on = field == ORN_EDIT
                && self
                    .settings
                    .visuals()
                    .lace
                    .styles
                    .get(LaceStyle::ALL[i])
                    .on;
            if on {
                let y = text_y + if compact { 9 } else { 18 };
                draw_rect(draws, width, height, x, y, text_w, 1, c.status_accent);
            }
        }
    }
    /// A slider: the track filled up to the knob, a tick per stop when there are few, the knob.
    fn paint_slider(
        &self,
        draws: &mut DrawList,
        (width, height): (usize, usize),
        compact: bool,
        field: usize,
        track: Rect,
    ) {
        let mut c = self.palette;
        if self.choices(field).first().is_some_and(|c| !c.enabled) {
            c.status_accent = c.input_border;
            c.text = c.status_text;
        }
        let (choices, index) = self.stops(field);
        let stops = choices.len();
        let (knob, knob_x) = Self::knob(track, compact, index, stops);
        let line = if compact { 1 } else { 2 };
        let mid = track.y + track.h / 2;
        let line_y = mid - line / 2 - usize::from(!compact);
        let filled = knob_x + knob / 2;
        draw_rect(
            draws,
            width,
            height,
            track.x,
            line_y,
            filled.saturating_sub(track.x),
            line,
            c.status_accent,
        );
        let rest = (track.x + track.w).saturating_sub(filled);
        draw_rect(
            draws,
            width,
            height,
            filled,
            line_y,
            rest,
            line,
            c.input_border,
        );
        if (2..=12).contains(&stops) {
            let tick = if compact { 2 } else { 4 };
            for stop in 0..stops {
                let (_, x) = Self::knob(track, compact, stop, stops);
                draw_rect(
                    draws,
                    width,
                    height,
                    x + knob / 2,
                    line_y + line + 1,
                    1,
                    tick,
                    c.input_border,
                );
            }
        }
        let knob_h = track.h.saturating_sub(if compact { 6 } else { 12 });
        let color = if self.focus == field {
            c.input_active
        } else {
            c.text
        };
        draw_rect(
            draws,
            width,
            height,
            knob_x,
            mid - knob_h / 2,
            knob,
            knob_h,
            color,
        );
    }
    fn preview_font(&mut self, family: FontFamily) -> &mut FontEngine {
        self.preview_clock += 1;
        let clock = self.preview_clock;
        let index = if let Some(index) = self.previews.iter().position(|(f, _, _)| *f == family) {
            index
        } else {
            if self.previews.len() >= 20 {
                let oldest = self
                    .previews
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, p)| p.2)
                    .unwrap()
                    .0;
                self.previews.swap_remove(oldest);
            }
            self.previews.push((
                family,
                FontEngine::with_typography(texted_app::appearance::Typography {
                    family,
                    size_px: family.cell().1,
                    line_spacing: 100,
                    zoom_percent: 100,
                }),
                clock,
            ));
            self.previews.len() - 1
        };
        self.previews[index].2 = clock;
        &mut self.previews[index].1
    }
    fn paint_dropdown(
        &mut self,
        draws: &mut DrawList,
        font: &mut FontEngine,
        width: usize,
        height: usize,
        compact: bool,
        d: Dropdown,
    ) {
        let choices = self.choices(d.field);
        let popup = self.popup(d, width, height, compact, &choices);
        let r = popup.rect;
        let c = self.palette;
        draw_box(
            draws,
            width,
            height,
            r.x,
            r.y,
            r.w,
            r.h,
            c.panel_bg,
            c.input_active,
        );
        let selected = self.selected(d.field);
        for (index, choice) in choices.iter().enumerate().skip(d.first).take(popup.visible) {
            let row = popup.row(index, d.first).unwrap();
            if index == d.highlighted && choice.enabled {
                draw_rect(
                    draws,
                    width,
                    height,
                    row.x,
                    row.y,
                    row.w,
                    row.h,
                    c.selection,
                );
            }
            let sampled = d.field == 2 && choice.enabled;
            let y = row.y
                + match (compact, sampled) {
                    (true, _) => 3,
                    (false, true) => (row.h - 16) / 2,
                    (false, false) => 4,
                };
            if choice.value == selected {
                label(
                    draws,
                    font,
                    (width, height),
                    (row.x + 2, y),
                    "*",
                    c.status_accent,
                    if compact { 10 } else { 16 },
                );
            }
            label(
                draws,
                font,
                (width, height),
                (row.x + if compact { 12 } else { 20 }, y),
                &choice.label,
                if choice.enabled {
                    c.text
                } else {
                    c.gutter_text
                },
                row.w.saturating_sub(if sampled && !compact {
                    row.w.saturating_sub(SAMPLE_X) + 28
                } else if compact {
                    16
                } else {
                    24
                }),
            );
            if sampled {
                // Beside the name, or under it where the window is narrow.
                let (dx, dy) = if compact { (12, 14) } else { (SAMPLE_X, 4) };
                let sample = Rect {
                    x: row.x + dx,
                    y: row.y + dy,
                    w: row.w.saturating_sub(dx + 4),
                    h: row.h - dy - 2,
                };
                if let Value::VectorFont(family) = choice.value {
                    let size = sample.h.clamp(12, 96) as u16;
                    let index = self
                        .outline_previews
                        .iter()
                        .position(|(f, s, _)| *f == family && *s == size)
                        .unwrap_or_else(|| {
                            if self.outline_previews.len() == 8 {
                                self.outline_previews.remove(0);
                            }
                            self.outline_previews.push((
                                family,
                                size,
                                crate::editor_typography::VectorFont::new(
                                    crate::appearance::VectorTypography {
                                        family,
                                        size_px: size,
                                        ..Default::default()
                                    },
                                ),
                            ));
                            self.outline_previews.len() - 1
                        });
                    self.outline_previews[index].2.draw(
                        draws,
                        SAMPLE,
                        [sample.x as f32 + 4., sample.y as f32],
                        [
                            sample.x as f32,
                            row.y as f32,
                            (row.x + row.w - 4) as f32,
                            (row.y + row.h) as f32,
                        ],
                        c.text,
                    );
                }
                if let Value::Font(family) = choice.value {
                    self.preview_font(family).draw_preview(
                        draws,
                        [width as f32, height as f32],
                        [sample.x as f32, sample.y as f32],
                        [sample.w as f32, sample.h as f32],
                        SAMPLE,
                        c.text,
                    );
                }
            }
        }
        if popup.scrollbar > 0 {
            let x = r.x + r.w - popup.scrollbar;
            let track = r.h.saturating_sub(2);
            draw_rect(
                draws,
                width,
                height,
                x,
                r.y + 1,
                popup.scrollbar.saturating_sub(1),
                track,
                c.input_bg,
            );
            let thumb = (track * popup.visible / choices.len()).max(4).min(track);
            let y = r.y
                + 1
                + (track - thumb) * d.first / choices.len().saturating_sub(popup.visible).max(1);
            draw_rect(
                draws,
                width,
                height,
                x + 1,
                y,
                popup.scrollbar.saturating_sub(3),
                thumb,
                c.gutter_text,
            );
        }
    }
}
/// A 0 to 1 amount as whole twentieths, the step of the lace rows.
fn twentieths(amount: f32) -> u8 {
    (amount * 20.0).round().clamp(0.0, 20.0) as u8
}
/// A shape setting's value: a chance as a percentage, a size in font pixels.
fn shape_label(p: &texted_app::visuals::StyleParam, value: f32) -> String {
    if p.title == "Цикл, сек" {
        return format!("{value:.1} с");
    }
    if p.high <= 1.0 {
        format!("{:.0}%", value * 100.0)
    } else if p.step < 0.5 {
        format!("{value:.2} px")
    } else {
        format!("{value:.1} px")
    }
}
/// Row titles; compact ones fit seven 8-pixel cells.
fn field_title(field: usize, compact: bool) -> &'static str {
    match (field, compact) {
        (BACKGROUND_MODE, _) => return "Шейдер",
        (BACKGROUND_STRENGTH, _) => return "Сила",
        (BACKGROUND_SPEED, _) => return "Темп",
        (TYPEWRITER, true) => return "Машинка",
        (NIB_TILT, true) => return "Нахил",
        (NIB_TILT, false) => return "Нахил пера",
        (TOOL, true) => return "Чим",
        (TOOL, false) => return "Чим писати",
        (PAPER, _) => return "Папір",
        (WRITER, _) => return "Рука",
        (PRESS, _) => return "Нажим",
        (UNEVEN, true) => return "Нерівн.",
        (UNEVEN, false) => return "Нерівність нажиму",
        (STOCK, true) => return "Гатунок",
        (STOCK, false) => return "Гатунок паперу",
        (SCREEN_INK, true) => return "Екран",
        (SCREEN_INK, false) => return "Чорнило на екрані",
        (TYPOS, true) => return "Одрук.",
        (TYPOS, false) => return "Одруківки",
        (MISTAKES, _) => return "Помилки",
        (DOUBTS, _) => return "Вагання",
        (MENDED, true) => return "Виправ.",
        (MENDED, false) => return "Скільки виправлено",
        (MEND, true) => return "Як",
        (MEND, false) => return "Як виправляти",
        (UNDER, true) => return "Під ним",
        (UNDER, false) => return "Під аркушем",
        (CAPITALS, true) => return "Розч.",
        (CAPITALS, false) => return "Розчерки",
        (TYPING_PACE, true) => return "Темп",
        (TYPING_PACE, false) => return "Швидкість від друку",
        (WRITING_SPEED, true) => return "Швидк.",
        (WRITING_SPEED, false) => return "Швидкість письма",
        (INITIAL_LINES, true) => return "Висота",
        (INITIAL_LINES, false) => return "Висота буквиці",
        (INITIAL_SCOPE, true) => return "Абзаци",
        (INITIAL_SCOPE, false) => return "Абзаци",
        (INITIAL_PATTERN, true) => return "Візер.",
        (INITIAL_PATTERN, false) => return "Орнамент буквиці",
        (INITIAL_PALETTE, true) => return "Колір",
        (INITIAL_PALETTE, false) => return "Палітра буквиці",
        (INITIAL_SEED, true) => return "Варіант",
        (INITIAL_SEED, false) => return "Варіант",
        (INITIAL_GRID, true) => return "Сітка",
        (INITIAL_GRID, false) => return "Піксельна сітка",
        (INITIAL_DETAIL, true) => return "Деталі",
        (INITIAL_DETAIL, false) => return "Деталі",
        (INITIAL_PEN, true) => return "Перо",
        (INITIAL_PEN, false) => return "Промальовування пером",
        (INITIAL_DITHER, true) => return "Дизер",
        (INITIAL_DITHER, false) => return "Дизеринг",
        (TYPEWRITER, false) => return "Друкарська машинка",
        (ARCHIVE_VARIETY, true) => return "Набір",
        (ARCHIVE_VARIETY, false) => return "Візерунки",
        (SPARK_MOTION, _) => return "Рух",
        (SPARK_COLOURS, _) => return "Кольори",
        (SPARK_COUNT, _) => return "Частки",
        (SPARK_SPREAD, _) => return "Розліт",
        (SPARK_LIFE, _) => return "Час",
        (PEN_GUIDE, true) => return "Ескіз",
        (PEN_GUIDE, false) => return "Ескіз літер наперед",
        (SPARK_TRAILS, _) => return "Шлейфи",
        (SPARK_WIND, _) => return "Вітер",
        (SPARK_GUSTS, _) => return "Пориви",
        (SPARK_SWIRL, true) => return "Вихори",
        (SPARK_SWIRL, false) => return "Завихрення",
        _ => {}
    }
    if (FIRST_EFFECT..SHADOW).contains(&field) {
        let effect = Effect::ALL[field - FIRST_EFFECT];
        return if compact {
            effect.short()
        } else {
            effect.title()
        };
    }
    const COMPACT: [&str; TYPEWRITER - Effect::ALL.len()] = [
        "Палітра",
        "Екран",
        "Шрифт",
        "Розмір",
        "Інтерв.",
        "Курсор",
        "Набір",
        "FPS",
        "Час",
        "Тінь",
        "Тінь X",
        "Тінь Y",
        "Межа",
        "Кут",
        "Відст X",
        "Відст Y",
        // The Lace tab's rows.
        "Плетиво",
        "Густота",
        "Сила",
        "Інтерв.",
        "Зарубки",
        "Візер.",
        "Розділ.",
        "Розчерк",
        // The Ornament tab's rows; the shape rows take the edited style's titles.
        "Літери",
        "Змінити",
        "Увімк.",
        "Суміш",
        "Колір",
        "Розмір",
        "Інтерв.",
        "Деталі",
        // The Motion tab's rows.
        "Мерехт.",
        "Ріст",
        "Набір",
        "Плетиво",
        "Візер.",
        "УПА",
        "Колір",
        "Розмір",
        "Сила",
        "Схема",
        "Варіант",
        "Дизайн",
        "Розчерк",
        "Довжина",
        "Висота",
        "Вигин",
        "Поворот",
        "Гілки",
        "Розліт",
        "Варіац.",
        "Рендер",
        "Кернінг",
        "Лігат.",
        "Буквиця",
    ];
    const FULL: [&str; TYPEWRITER - Effect::ALL.len()] = [
        "Палітра",
        "Роздільність",
        "Шрифт редактора",
        "Масштаб тексту",
        "Висота рядка",
        "Курсор миші",
        "Набір",
        "Частота кадрів",
        "Час доби",
        "Тінь",
        "Тінь X",
        "Тінь Y",
        "Межа",
        "Відступ кута",
        "Відст X",
        "Відст Y",
        "Плетиво",
        "Густота",
        "Сила",
        "Інтерв.",
        "Зарубки",
        "Візер.",
        "Розділювачі",
        "Розчерки",
        "За літерою",
        "Редагувати стиль",
        "Увімкнути стиль",
        "Суміш",
        "Колір",
        "Розмір",
        "Інтерв.",
        "Деталі",
        "Мерехт.",
        "Ріст",
        "Ефекти набору",
        "Орнаменти",
        "Візерунок УПА",
        "Розділювачі УПА",
        "Колір",
        "Розмір",
        "Сила",
        "Схема",
        "Варіація",
        "Дизайн",
        "Розчерки",
        "Довжина",
        "Висота",
        "Вигин",
        "Поворот кінця",
        "Галуження",
        "Розліт",
        "Варіація",
        "Відображення",
        "Кернінг",
        "Лігатури шрифту",
        "Буквиці в тексті",
    ];
    let index = if field >= SHADOW {
        field - Effect::ALL.len()
    } else {
        field
    };
    if compact {
        COMPACT[index]
    } else {
        FULL[index]
    }
}
fn label(
    draws: &mut DrawList,
    font: &mut FontEngine,
    size: (usize, usize),
    at: (usize, usize),
    text: &str,
    color: u32,
    available: usize,
) {
    let limit = size.0.min(at.0.saturating_add(available));
    font.draw_string(draws, limit, size.1, at.0, at.1, text, color);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::{KeyCode, ModifiersState, PhysicalKey};
    use texted_app::{appearance::Theme, visuals::Visuals};
    #[test]
    fn cursive_font_picker_roundtrips_the_prototype() {
        let mut ui = AppearanceUi::new(Appearance::default());
        pick(&mut ui, EDITOR_RENDER, "Векторний");
        pick(&mut ui, 2, "Почерк — прототип");
        assert_eq!(
            ui.settings.vector_typography.family,
            crate::appearance::VectorFontFamily::Cursive
        );
        let saved = serde_json::to_string(&ui.settings).unwrap();
        let restored: Appearance = serde_json::from_str(&saved).unwrap();
        assert_eq!(
            restored.vector_typography.family,
            crate::appearance::VectorFontFamily::Cursive
        );
        assert_eq!(crate::publication_vector::FONT_NAME, "Cormorant Garamond");
    }
    #[test]
    fn caveat_font_picker_persists_independently_of_bitmap_and_publication() {
        let mut ui = AppearanceUi::new(Appearance::default());
        let bitmap = ui.settings.editor_typography();
        pick(&mut ui, EDITOR_RENDER, "Векторний");
        pick(&mut ui, 2, "Caveat");
        assert_eq!(ui.field_text(2), "Caveat");
        assert_eq!(
            ui.settings.vector_typography.family,
            crate::appearance::VectorFontFamily::Caveat
        );
        assert_eq!(ui.settings.editor_typography(), bitmap);
        let saved = serde_json::to_string(&ui.settings).unwrap();
        let restored: Appearance = serde_json::from_str(&saved).unwrap();
        assert_eq!(
            restored.vector_typography.family,
            crate::appearance::VectorFontFamily::Caveat
        );
        let legacy: Appearance = serde_json::from_str(
            r#"{"editor_render":"vector","vector_typography":{"size_px":40}}"#,
        )
        .unwrap();
        assert_eq!(
            legacy.vector_typography.family,
            crate::appearance::VectorFontFamily::CormorantGaramond
        );
        pick(&mut ui, EDITOR_RENDER, "Піксельний");
        pick(&mut ui, EDITOR_RENDER, "Векторний");
        assert_eq!(ui.field_text(2), "Caveat");
        assert_eq!(crate::publication_vector::FONT_NAME, "Cormorant Garamond");
        ui.set_open(true);
        for (w, h, compact) in [(980, 700, false), (320, 200, true)] {
            ui.open_dropdown(2, w, h, compact);
            let mut font = FontEngine::new(if compact { 8. } else { 16. });
            let mut draws = DrawList::default();
            ui.paint(&mut draws, &mut font, w, h, compact);
            assert!(ui.outline_previews.len() >= 2);
            if let Some(dir) = std::env::var_os("SUVIY_CAVEAT_REVIEW") {
                std::fs::create_dir_all(&dir).unwrap();
                let mut raster = crate::raster::Rasterizer::default();
                let pixels = raster
                    .render(
                        &draws,
                        w as u32,
                        h as u32,
                        crate::framebuffer::ScreenMapping::new((w as u32, h as u32), None),
                    )
                    .unwrap();
                let mut image = format!("P6\n{w} {h}\n255\n").into_bytes();
                image.extend_from_slice(pixels);
                std::fs::write(
                    std::path::PathBuf::from(dir).join(format!("caveat-picker-{w}.ppm")),
                    image,
                )
                .unwrap();
            }
        }
    }
    #[test]
    fn designs_apply_without_lists_and_preview_fits_each_canvas() {
        use crate::{framebuffer::ScreenMapping, raster::Rasterizer};
        for (w, h, compact) in [
            (980, 700, false),
            (700, 500, false),
            (320, 200, true),
            (160, 144, true),
        ] {
            let mut ui = AppearanceUi::new(Appearance::default());
            ui.set_open(true);
            ui.set_focus(DESIGN_EDIT);
            let mut font = FontEngine::new(if compact { 8.0 } else { 16.0 });
            for index in 0..Design::ALL.len() {
                ui.design_editing = index;
                let l = design_ui::layout(w, h, compact, None);
                let (_, r) = design_ui::cards(&l, index)
                    .into_iter()
                    .find(|(i, _)| *i == index)
                    .unwrap();
                ui.click(w, h, (r.x + r.w / 2) as f32, (r.y + 4) as f32, compact);
                assert!(Design::ALL[index].matches(&ui.settings));
                assert!(ui.take_accepted() && ui.dropdown.is_none());
                let settings = ui.settings.clone();
                let mut draws = DrawList::default();
                ui.paint(&mut draws, &mut font, w, h, compact);
                assert_eq!(ui.settings, settings, "painting cannot apply a preset");
                assert!(
                    l.panel.rect.x + l.panel.rect.w <= w && l.panel.rect.y + l.panel.rect.h <= h
                );
                assert!(l.preview.y + l.preview.h <= l.panel.done().y);
                for d in &draws.draws {
                    assert!(d.rect[0] >= 0.0 && d.rect[1] >= 0.0);
                    assert!(d.rect[0] + d.rect[2] <= w as f32 && d.rect[1] + d.rect[3] <= h as f32);
                }
                if let Some(dir) = std::env::var_os("TEXTED_DESIGN_EVIDENCE") {
                    use std::io::Write;
                    std::fs::create_dir_all(&dir).unwrap();
                    let mut raster = Rasterizer::default();
                    let pixels = raster
                        .render(
                            &draws,
                            w as u32,
                            h as u32,
                            ScreenMapping::new((w as u32, h as u32), None),
                        )
                        .unwrap();
                    let mut file = std::fs::File::create(
                        std::path::PathBuf::from(dir).join(format!("design-{index}-{w}.ppm")),
                    )
                    .unwrap();
                    write!(file, "P6\n{w} {h}\n255\n").unwrap();
                    file.write_all(pixels).unwrap();
                }
            }
            ui.key(&key_input(NamedKey::Home, false), w, h, compact);
            assert!(Design::Herbarium.matches(&ui.settings));
            ui.key(&key_input(NamedKey::ArrowRight, false), w, h, compact);
            assert!(Design::Willow.matches(&ui.settings));
            ui.set_cell_backend(true);
            let settings = ui.settings.clone();
            ui.select_design(2);
            assert_eq!(
                ui.settings, settings,
                "cell terminals cannot apply graphic presets"
            );
        }
    }
    #[test]
    fn archive_gallery_applies_directly_persists_and_keeps_other_styles() {
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        ui.set_focus(ARCHIVE_EDIT);
        let before = ui.settings.visuals().lace.styles.vine;
        for (w, h, compact) in [(980, 700, false), (160, 144, true)] {
            let layout = archive_ui::layout(w, h, compact, None);
            let (number, r) = archive_ui::cards(&layout, ui.archive_editing)[0];
            ui.click(w, h, (r.x + r.w / 2) as f32, (r.y + 4) as f32, compact);
            assert_eq!(ui.settings.visuals().lace.styles.archive.pattern, number);
            assert!(ui.archive_active() && ui.take_accepted());
            ui.key(&key_input(NamedKey::ArrowRight, false), w, h, compact);
            assert_ne!(ui.archive_editing, number);
            ui.key(&key_input(NamedKey::Enter, false), w, h, compact);
            assert!(!ui.archive_active() && ui.dropdown.is_none());
            ui.key(&key_input(NamedKey::Enter, false), w, h, compact);
            assert!(ui.archive_active());
            for field in [
                ARCHIVE_ENABLE,
                ARCHIVE_VARIETY,
                ARCHIVE_COLOURS,
                ARCHIVE_SIZE,
                ARCHIVE_ARRANGEMENT,
            ] {
                ui.set_focus(field);
                ui.panel(w, h, compact);
                assert!(
                    ui.buttons(w, h, compact, field).is_some(),
                    "field {field} must be direct buttons"
                );
            }
            ui.set_focus(ARCHIVE_EDIT);
        }
        assert_eq!(ui.settings.visuals().lace.styles.vine, before);
        pick(&mut ui, ARCHIVE_VARIETY, "Один");
        assert!(!ui.settings.visuals().lace.styles.archive.varied);
        pick(&mut ui, ARCHIVE_VARIETY, "Різні");
        assert!(ui.settings.visuals().lace.styles.archive.varied);
        let letter_strength = ui.settings.visuals().lace.strength;
        ui.choose(&Choice::new(String::new(), Value::ArchiveStrength(18)));
        assert_eq!(ui.settings.visuals().lace.strength, letter_strength);
        assert_eq!(ui.settings.visuals().lace.styles.archive.strength, 0.9);
        let encoded = serde_json::to_string(&ui.settings).unwrap();
        let restored: Appearance = serde_json::from_str(&encoded).unwrap();
        assert_eq!(
            restored.visuals().lace.styles.archive,
            ui.settings.visuals().lace.styles.archive
        );
        ui.set_lace_unavailable(Some("unsupported face".into()));
        ui.choose(&Choice::new(String::new(), Value::ArchiveEnabled(false)));
        ui.step_archive(1);
        assert!(!ui.archive_active());
        ui.set_lace_unavailable(None);
        ui.set_cell_backend(true);
        ui.select_archive(70);
        assert!(!ui.archive_active());
    }
    #[test]
    fn archive_composition_controls_apply_without_lists_and_preserve_original() {
        for (w, h, compact) in [(980, 700, false), (160, 144, true)] {
            let mut ui = AppearanceUi::new(Appearance::default());
            ui.set_open(true);
            ui.select_archive(70);
            ui.set_focus(ARCHIVE_VARIATION);
            ui.panel(w, h, compact);
            ui.key(&key_input(NamedKey::Enter, false), w, h, compact);
            assert!(ui.dropdown.is_none());
            assert_eq!(ui.settings.visuals().lace.styles.archive.variation, 1);
            ui.set_focus(ARCHIVE_ARRANGEMENT);
            ui.panel(w, h, compact);
            let r = ui.buttons(w, h, compact, ARCHIVE_ARRANGEMENT).unwrap()[2];
            ui.click(
                w,
                h,
                (r.x + r.w / 2) as f32,
                (r.y + r.h / 2) as f32,
                compact,
            );
            assert!(ui.dropdown.is_none());
            assert_eq!(
                ui.settings.visuals().lace.styles.archive.arrangement,
                archive::Arrangement::Balanced
            );
            ui.set_focus(ARCHIVE_VARIATION);
            ui.panel(w, h, compact);
            ui.key(&key_input(NamedKey::ArrowRight, false), w, h, compact);
            assert_eq!(ui.settings.visuals().lace.styles.archive.variation, 2);
            assert!(ui.dropdown.is_none());
            let encoded = serde_json::to_string(&ui.settings).unwrap();
            let restored: Appearance = serde_json::from_str(&encoded).unwrap();
            assert_eq!(
                restored.visuals().lace.styles.archive,
                ui.settings.visuals().lace.styles.archive
            );
        }
    }
    #[test]
    fn archive_preview_uses_live_settings_and_renders_responsive_layouts() {
        use crate::{framebuffer::ScreenMapping, raster::Rasterizer};
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        ui.set_focus(ARCHIVE_EDIT);
        ui.select_archive(70);
        let render = |ui: &mut AppearanceUi, w: usize, h: usize, compact: bool| {
            let mut font = FontEngine::new(if compact { 8.0 } else { 18.0 });
            let mut draws = DrawList::default();
            ui.paint(&mut draws, &mut font, w, h, compact);
            Rasterizer::default()
                .render(
                    &draws,
                    w as u32,
                    h as u32,
                    ScreenMapping::new((w as u32, h as u32), None),
                )
                .unwrap()
                .to_vec()
        };
        let first = render(&mut ui, 980, 700, false);
        assert_eq!(first, render(&mut ui, 980, 700, false));
        ui.choose(&Choice::new(
            String::new(),
            Value::ArchiveColours(archive::Colours::Classic),
        ));
        let coloured = render(&mut ui, 980, 700, false);
        assert_ne!(first, coloured);
        ui.choose(&Choice::new(
            String::new(),
            Value::ArchiveSize(archive::Size::FitRow),
        ));
        let fitted = render(&mut ui, 980, 700, false);
        assert_ne!(coloured, fitted);
        ui.choose(&Choice::new(String::new(), Value::ArchiveStrength(18)));
        assert_ne!(fitted, render(&mut ui, 980, 700, false));
        ui.choose(&Choice::new(
            String::new(),
            Value::ArchiveArrangement(archive::Arrangement::Balanced),
        ));
        let balanced = render(&mut ui, 980, 700, false);
        assert_ne!(fitted, balanced);
        ui.choose(&Choice::new(String::new(), Value::ArchiveVariation(5)));
        assert_ne!(balanced, render(&mut ui, 980, 700, false));
        for (w, h, compact) in [
            (980, 700, false),
            (760, 500, false),
            (320, 200, true),
            (160, 144, true),
        ] {
            let pixels = render(&mut ui, w, h, compact);
            let layout = archive_ui::layout(w, h, compact, None);
            assert!(layout.panel.rect.x + layout.panel.rect.w <= w);
            assert!(layout.panel.rect.y + layout.panel.rect.h <= h);
            assert!(layout.preview.y + layout.preview.h <= layout.panel.row(0).y);
            if let Some(dir) = std::env::var_os("TEXTED_PREVIEW_EVIDENCE") {
                use std::io::Write;
                std::fs::create_dir_all(&dir).unwrap();
                let mut file = std::fs::File::create(
                    std::path::PathBuf::from(dir).join(format!("upa-{w}x{h}.ppm")),
                )
                .unwrap();
                write!(file, "P6\n{w} {h}\n255\n").unwrap();
                file.write_all(&pixels).unwrap();
            }
        }
    }
    #[test]
    fn ornament_gallery_selects_toggles_and_steps_without_dropdowns() {
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        ui.set_focus(ORN_EDIT);
        for (w, h, compact) in [(980, 700, false), (160, 144, true)] {
            let layout = ornament::Layout::new(w, h, compact, None);
            let (style, card) = if layout.wide {
                layout.cards(ui.editing)[1]
            } else {
                layout.cards(ui.editing)[0]
            };
            ui.click(
                w,
                h,
                (card.x + card.w / 2) as f32,
                (card.y + 4) as f32,
                compact,
            );
            assert_eq!(ui.editing, style);
            assert!(ui.dropdown.is_none() && ui.open);
            let before = ui.look().on;
            ui.click(w, h, (card.x + 4) as f32, (card.y + 4) as f32, compact);
            assert_ne!(ui.look().on, before);
            assert!(ui.settings.visuals().lace.enabled && ui.take_accepted());
            ui.key(&key_input(NamedKey::ArrowRight, false), w, h, compact);
            assert_ne!(ui.editing, style);
            let before = ui.look().on;
            ui.key(&key_input(NamedKey::Enter, false), w, h, compact);
            assert_ne!(ui.look().on, before);
            assert!(ui.dropdown.is_none());
        }
    }
    #[test]
    fn new_pattern_button_saves_a_seed_without_changing_style_controls() {
        for compact in [false, true] {
            let (w, h) = if compact { (640, 350) } else { (980, 700) };
            let mut ui = AppearanceUi::new(Appearance::default());
            ui.set_open(true);
            ui.set_focus(ORN_EDIT);
            ui.editing = LaceStyle::Vine;
            let before = ui.settings.visuals();
            let button = ornament::Layout::new(w, h, compact, None).variant_button();
            assert!(button.w > 0);
            ui.click(
                w,
                h,
                (button.x + button.w / 2) as f32,
                (button.y + button.h / 2) as f32,
                compact,
            );
            assert_eq!(ui.settings.visuals().lace.seed, before.lace.seed + 1);
            assert_eq!(ui.settings.visuals().lace.styles, before.lace.styles);
            assert_eq!(ui.settings.visuals().lace.enabled, before.lace.enabled);
            assert_eq!(ui.editing, LaceStyle::Vine);
            assert!(ui.take_accepted() && ui.dropdown.is_none() && !ui.previewing());
            let logical = Key::Character("n".into());
            let input = KeyInput {
                physical: PhysicalKey::Code(KeyCode::KeyN),
                logical: &logical,
                text: None,
                modifiers: ModifiersState::empty(),
            };
            ui.key(&input, w, h, compact);
            assert_eq!(ui.settings.visuals().lace.seed, before.lace.seed + 2);
            assert!(ui.take_accepted());
            ui.choose(&Choice::new(String::new(), Value::LaceSeed(32)));
            ui.regenerate_ornament();
            assert_eq!(ui.settings.visuals().lace.seed, 1);
        }
    }
    #[test]
    fn flourish_sliders_save_traits_and_preview_changes_in_small_and_large_panels() {
        use crate::{framebuffer::ScreenMapping, raster::Rasterizer};
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        ui.editing = LaceStyle::Vine;
        ui.set_focus(FLOURISH_ENABLE);
        assert_eq!(ui.tab(), FLOURISH_TAB);
        for i in 0..7 {
            let field = FLOURISH_SHAPE + i;
            assert!(ui.is_slider(field));
            ui.set_focus(field);
            ui.key(&key_input(NamedKey::Home, false), 980, 700, false);
            assert_eq!(
                ui.settings.visuals().lace.styles.flourish.values()[i],
                crate::visuals::FlourishSettings::PARAMS[i].low
            );
            assert!(ui.take_accepted() && ui.dropdown.is_none());
            ui.key(&key_input(NamedKey::End, false), 980, 700, false);
            assert_eq!(
                ui.settings.visuals().lace.styles.flourish.values()[i],
                crate::visuals::FlourishSettings::PARAMS[i].high
            );
        }
        let serialized = serde_json::to_string(&ui.settings).unwrap();
        let restored: Appearance = serde_json::from_str(&serialized).unwrap();
        assert_eq!(
            restored.visuals().lace.styles.flourish,
            ui.settings.visuals().lace.styles.flourish
        );
        ui.reset();
        assert_eq!(
            ui.settings.visuals().lace.styles.flourish,
            Default::default()
        );
        for (w, h, compact) in [
            (980, 700, false),
            (760, 500, false),
            (320, 200, true),
            (160, 144, true),
        ] {
            let mut font = FontEngine::new(if compact { 8.0 } else { 18.0 });
            let mut draws = DrawList::default();
            ui.paint(&mut draws, &mut font, w, h, compact);
            let mut raster = Rasterizer::default();
            let first = raster
                .render(
                    &draws,
                    w as u32,
                    h as u32,
                    ScreenMapping::new((w as u32, h as u32), None),
                )
                .unwrap()
                .to_vec();
            if let Some(dir) = std::env::var_os("TEXTED_PREVIEW_EVIDENCE") {
                use std::io::Write;
                let dir = std::path::PathBuf::from(dir);
                std::fs::create_dir_all(&dir).unwrap();
                let mut file =
                    std::fs::File::create(dir.join(format!("flourish-{w}x{h}.ppm"))).unwrap();
                write!(file, "P6\n{w} {h}\n255\n").unwrap();
                file.write_all(&first).unwrap();
            }
            let p = ui.panel(w, h, compact);
            assert!(p.rect.x + p.rect.w <= w && p.rect.y + p.rect.h <= h);
            let b = ornament::flourish_layout(w, h, compact, None).button;
            if b.w > 0 {
                let seed = ui.settings.visuals().lace.seed;
                ui.click(
                    w,
                    h,
                    (b.x + b.w / 2) as f32,
                    (b.y + b.h / 2) as f32,
                    compact,
                );
                assert_eq!(ui.settings.visuals().lace.seed, seed + 1);
                assert!(ui.take_accepted());
            }
        }
    }
    #[test]
    fn ornament_gallery_respects_unavailable_faces_and_cell_terminals() {
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_focus(ORN_EDIT);
        ui.editing = LaceStyle::Leaves;
        ui.set_lace_unavailable(Some("No compatible strokes".into()));
        ui.toggle_ornament();
        assert!(!ui.look().on && !ui.settings.visuals().lace.enabled);
        ui.set_lace_unavailable(None);
        ui.set_cell_backend(true);
        ui.toggle_ornament();
        assert!(!ui.look().on && !ui.settings.visuals().lace.enabled);
        ui.set_cell_backend(false);
        ui.toggle_ornament();
        assert!(ui.look().on && ui.settings.visuals().lace.enabled);
    }
    #[test]
    fn ornament_preview_renders_live_changes_without_editing_settings() {
        use crate::{framebuffer::ScreenMapping, raster::Rasterizer};
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        ui.set_focus(ORN_EDIT);
        ui.editing = LaceStyle::Vine;
        let mut font = FontEngine::new(18.0);
        let render = |ui: &mut AppearanceUi, font: &mut FontEngine| {
            let mut draws = DrawList::default();
            ui.paint(&mut draws, font, 980, 700, false);
            Rasterizer::default()
                .render(&draws, 980, 700, ScreenMapping::new((980, 700), None))
                .unwrap()
                .to_vec()
        };
        let before = ui.settings.clone();
        let first = render(&mut ui, &mut font);
        assert_eq!(render(&mut ui, &mut font), first);
        assert_eq!(ui.settings, before);
        ui.choose(&Choice::new(
            String::new(),
            Value::OrnColour(LaceColour::Gold),
        ));
        let coloured = render(&mut ui, &mut font);
        assert_ne!(coloured, first);
        ui.choose(&Choice::new(String::new(), Value::OrnShape(0, 20)));
        assert_ne!(render(&mut ui, &mut font), coloured);
        // An explicit destination also makes these real renderings easy to inspect locally.
        if let Some(directory) = std::env::var_os("TEXTED_PREVIEW_EVIDENCE") {
            use std::io::Write;
            let directory = std::path::PathBuf::from(directory);
            std::fs::create_dir_all(&directory).unwrap();
            for (w, h, compact) in [
                (980, 700, false),
                (760, 500, false),
                (320, 200, true),
                (160, 144, true),
            ] {
                let mut font = if compact {
                    FontEngine::new(8.0)
                } else {
                    FontEngine::new(18.0)
                };
                let mut draws = DrawList::default();
                ui.paint(&mut draws, &mut font, w, h, compact);
                let mut raster = Rasterizer::default();
                let bytes = raster
                    .render(
                        &draws,
                        w as u32,
                        h as u32,
                        ScreenMapping::new((w as u32, h as u32), None),
                    )
                    .unwrap();
                let mut file =
                    std::fs::File::create(directory.join(format!("ornaments-{w}x{h}.ppm")))
                        .unwrap();
                write!(file, "P6\n{w} {h}\n255\n").unwrap();
                file.write_all(bytes).unwrap();
            }
        }
    }
    fn press(ui: &mut AppearanceUi, key: NamedKey, compact: bool) {
        let logical = Key::Named(key);
        let (w, h) = if compact { (256, 192) } else { (980, 700) };
        ui.key(
            &KeyInput {
                physical: PhysicalKey::Code(KeyCode::Enter),
                logical: &logical,
                text: None,
                modifiers: ModifiersState::empty(),
            },
            w,
            h,
            compact,
        );
    }
    #[test]
    #[ignore = "CPU profile; run explicitly on the target machine"]
    fn profile_font_picker() {
        use std::{hint::black_box, time::Instant};
        let started = Instant::now();
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        ui.open_dropdown(2, 980, 700, false);
        let entries = ui.choices(2).len();
        let cold = started.elapsed();
        let started = Instant::now();
        for _ in 0..10_000 {
            let choices = ui.choices(2);
            black_box(ui.popup(ui.dropdown.unwrap(), 980, 700, false, &choices));
        }
        let hot = started.elapsed();
        let mut font = FontEngine::new(16.0);
        let mut draws = DrawList::default();
        ui.paint(&mut draws, &mut font, 980, 700, false);
        let started = Instant::now();
        for _ in 0..1_000 {
            draws.reset(0);
            ui.paint(&mut draws, &mut font, 980, 700, false);
            black_box(&draws);
        }
        println!("font picker: {entries} entries; cold {cold:?}; cached choices+geometry {:?}/call; drawing preparation {:?}/frame; cached faces {}",hot/10_000,started.elapsed()/1_000,ui.previews.len());
    }
    #[test]
    fn font_catalog_choices_are_reused_until_the_search_changes() {
        let mut ui = AppearanceUi::new(Appearance::default());
        let first = ui.choices(2);
        assert!(Arc::ptr_eq(&first, &ui.choices(2)));
        ui.font_query = "Arial".into();
        let filtered = ui.choices(2);
        assert!(!Arc::ptr_eq(&first, &filtered));
        assert!(Arc::ptr_eq(&filtered, &ui.choices(2)));
    }
    #[test]
    fn cursor_popup_items_take_priority_over_the_header_and_done_button() {
        for index in 0..MouseCursor::ALL.len() {
            let mut ui = AppearanceUi::new(Appearance::default());
            ui.set_open(true);
            ui.open_dropdown(5, 980, 700, false);
            let d = ui.dropdown.unwrap();
            let choices = ui.choices(5);
            let popup = ui.popup(d, 980, 700, false, &choices);
            if let Some(row) = popup.row(index, d.first) {
                let (x, y) = ((row.x + row.w / 2) as f32, (row.y + row.h / 2) as f32);
                assert_eq!(
                    ui.cursor(980, 700, false, x, y),
                    crate::cursor_ui::Shape::Pointer
                );
                ui.click(980, 700, x, y, false);
                assert!(ui.settings.mouse_cursor == MouseCursor::ALL[index]);
                assert!(ui.drag.is_none());
            }
        }
    }
    #[test]
    fn dragging_keeps_values_and_moves_the_panel_and_its_hit_regions() {
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        let before = ui.settings.clone();
        let p = ui.panel(980, 700, false);
        // The title row above the tab titles.
        let grab = p.rect.x + p.rect.w - 60;
        ui.click(980, 700, grab as f32, (p.rect.y + 3) as f32, false);
        ui.hover(980, 700, (grab + 80) as f32, (p.rect.y + 63) as f32, false);
        ui.end_drag();
        let moved = ui.panel(980, 700, false);
        assert_eq!(moved.rect.x, p.rect.x + 80);
        assert_eq!(moved.rect.y, (p.rect.y + 60).min(700 - p.rect.h) / 16 * 16);
        ui.set_focus(2);
        let moved = ui.panel(980, 700, false);
        let row = moved.row(ui.slot_of(2).unwrap());
        ui.click(980, 700, (row.x + 3) as f32, (row.y + 3) as f32, false);
        assert_eq!(ui.dropdown.unwrap().field, 2);
        assert_eq!(ui.settings, before);
    }
    #[test]
    fn font_search_filters_without_changing_settings_and_enter_commits() {
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.open_dropdown(2, 980, 700, false);
        let before = ui.settings.clone();
        let logical = Key::Character("ega".into());
        ui.key(
            &KeyInput {
                physical: PhysicalKey::Code(KeyCode::KeyA),
                logical: &logical,
                text: Some("ega"),
                modifiers: ModifiersState::empty(),
            },
            980,
            700,
            false,
        );
        assert_eq!(ui.settings, before);
        assert!(ui
            .choices(2)
            .iter()
            .all(|c| c.label.to_lowercase().contains("ega")));
        press(&mut ui, NamedKey::Enter, false);
        assert_eq!(ui.settings.typography.family, FontFamily::Ega);
    }
    #[test]
    fn empty_font_search_is_disabled_and_backspace_recovers_the_list() {
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.open_dropdown(2, 980, 700, false);
        ui.font_query = "no_such_font_4fbea7".into();
        let before = ui.settings.clone();
        assert!(ui.choices(2).iter().all(|c| !c.enabled));
        press(&mut ui, NamedKey::Enter, false);
        assert_eq!(ui.settings, before);
        ui.open_dropdown(2, 980, 700, false);
        ui.font_query = "q".into();
        press(&mut ui, NamedKey::Backspace, false);
        assert!(ui.font_query.is_empty());
        assert!(ui.choices(2).iter().any(|c| c.enabled));
    }
    #[test]
    fn browsing_and_cancelling_a_list_preserves_values_and_custom_colors() {
        let (w, h) = (980, 700);
        let mut settings = Appearance::default();
        settings.colors.insert("text".into(), "#ABCDEF".into());
        let mut ui = AppearanceUi::new(settings);
        ui.set_open(true);
        let original = ui.settings.clone();
        ui.set_focus(1);
        let p = ui.panel(w, h, false);
        let r = p.row(ui.slot_of(1).unwrap());
        ui.click(w, h, (r.x + 20) as f32, (r.y + 10) as f32, false);
        assert!(ui.dropdown.is_some());
        assert_eq!(ui.settings, original);
        press(&mut ui, NamedKey::End, false);
        assert_eq!(ui.dropdown.unwrap().highlighted, Framebuffer::ALL.len() - 1);
        assert_ne!(ui.settings, original); // Arrow navigation previews immediately.
        press(&mut ui, NamedKey::Escape, false);
        assert!(ui.open && ui.dropdown.is_none());
        assert_eq!(ui.settings, original);
        // Choosing the palette already chosen keeps custom colors; another clears them.
        ui.set_focus(0);
        let p = ui.panel(w, h, false);
        let (_, same) = ui
            .cards(&p)
            .into_iter()
            .find(|(t, _)| *t == original.theme)
            .unwrap();
        ui.click(w, h, (same.x + 4) as f32, (same.y + 4) as f32, false);
        assert_eq!(ui.settings, original);
        press(&mut ui, NamedKey::End, false);
        assert_eq!(Some(&ui.settings.theme), Theme::ALL.last());
        assert!(ui.settings.colors.is_empty());
        assert!(ui.dropdown.is_none());
    }
    #[test]
    fn every_available_face_is_selectable_and_zoom_has_ten_percent_steps() {
        let mut ui = AppearanceUi::new(Appearance::default());
        let choices = ui.choices(2);
        assert_eq!(
            choices.len(),
            5 + texted_app::font_library::catalog().fonts.len()
        );
        for choice in choices.iter() {
            if !choice.enabled {
                let before = ui.settings.clone();
                ui.choose(choice);
                assert_eq!(ui.settings, before);
                continue;
            }
            ui.choose(choice);
            let sizes = ui.choices(3);
            assert!(sizes.iter().all(
                |c| matches!(c.value,Value::Size(v) if v % 10 == 0 && (10..=800).contains(&v))
            ));
        }
    }
    fn key_input(key: NamedKey, shift: bool) -> KeyInput<'static> {
        let logical: &'static Key = Box::leak(Box::new(Key::Named(key)));
        KeyInput {
            physical: crate::keys::PhysicalKey::Unidentified,
            logical,
            text: None,
            modifiers: if shift {
                crate::keys::ModifiersState::SHIFT
            } else {
                crate::keys::ModifiersState::empty()
            },
        }
    }
    fn pick(ui: &mut AppearanceUi, field: usize, label: &str) {
        let (w, h) = (320, 200);
        ui.open_dropdown(field, w, h, true);
        let d = ui.dropdown.unwrap();
        let choices = ui.choices(field);
        let index = choices.iter().position(|c| c.label == label).unwrap();
        let mut d = d;
        d.highlighted = index;
        let popup = ui.popup(d, w, h, true, &choices);
        d.reveal(popup.visible, choices.len());
        ui.dropdown = Some(d);
        let row = popup.row(index, d.first).unwrap();
        ui.click(w, h, (row.x + 10) as f32, (row.y + 4) as f32, true);
        assert!(ui.dropdown.is_none(), "{label} was not chosen");
    }
    #[test]
    fn group_navigation_remembers_sections_and_cancels_unaccepted_previews() {
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        ui.set_focus(FLOURISH_SHAPE + 3);
        ui.turn_group(0);
        assert_eq!(ui.tab(), PALETTE_TAB);
        ui.turn_tab(STYLE_TAB);
        let before = ui.settings.clone();
        ui.open_dropdown(2, 980, 700, false);
        ui.choose(&Choice::new(String::new(), Value::Font(FontFamily::Vga)));
        assert!(ui.previewing());
        ui.turn_group(1);
        assert_eq!(ui.settings, before);
        assert!(!ui.previewing() && ui.dropdown.is_none());
        ui.set_focus(effect(Effect::Scanlines));
        for (group, section) in [(2, FLOURISH_TAB), (0, STYLE_TAB), (1, 3)] {
            let p = ui.panel(980, 700, false);
            let TabStrip::Titles(roots) = p.groups() else {
                panic!("three groups fit");
            };
            let r = roots[group];
            ui.click(980, 700, (r.x + 4) as f32, (r.y + 4) as f32, false);
            assert_eq!(ui.tab(), section);
            assert_eq!(ui.settings, before);
            assert!(!ui.take_accepted());
            if let Some(dir) = std::env::var_os("TEXTED_PREVIEW_EVIDENCE") {
                use std::io::Write;
                let mut draws = DrawList::default();
                let mut font = FontEngine::new(18.0);
                ui.paint(&mut draws, &mut font, 980, 700, false);
                let mut raster = crate::raster::Rasterizer::default();
                let bytes = raster
                    .render(
                        &draws,
                        980,
                        700,
                        crate::framebuffer::ScreenMapping::new((980, 700), None),
                    )
                    .unwrap();
                std::fs::create_dir_all(&dir).unwrap();
                let mut file = std::fs::File::create(
                    std::path::PathBuf::from(dir).join(format!("group-{group}.ppm")),
                )
                .unwrap();
                write!(file, "P6\n980 700\n255\n").unwrap();
                file.write_all(bytes).unwrap();
            }
        }
    }
    #[test]
    fn text_reset_changes_only_typography_and_saves_immediately() {
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.choose(&Choice::new(
            String::new(),
            Value::Theme(Theme::ModernLight),
        ));
        ui.choose(&Choice::new(String::new(), Value::Font(FontFamily::Vga)));
        ui.choose(&Choice::new(String::new(), Value::Size(180)));
        ui.choose(&Choice::new(String::new(), Value::Lace(true)));
        let mut expected = ui.settings.clone();
        expected.typography = Default::default();
        expected.pixel_typography = Default::default();
        expected.mouse_cursor = Default::default();
        ui.set_focus(2);
        ui.reset();
        assert_eq!(ui.settings, expected);
        assert!(ui.take_accepted());
        assert_eq!(ui.tab(), STYLE_TAB);
    }
    #[test]
    fn every_field_sits_on_one_tab_and_the_tallest_tab_sets_the_panel_height() {
        let names: Vec<&str> = TABS.iter().map(|t| t.name).collect();
        assert_eq!(
            names,
            [
                "Палітра",
                "Текст",
                "Вигляд",
                "Сигнал",
                "Пікселі",
                "Рамка",
                "З’єднання",
                "Стилі",
                "Розчерк",
                "Вишивка",
                "Рух",
                "Дизайн",
                "Буквиці",
                "Тло",
                "Рукопис"
            ]
        );
        let mut fields: Vec<usize> = TABS.iter().flat_map(|t| t.fields.iter().copied()).collect();
        fields.sort_unstable();
        assert_eq!(fields, (0..FIELDS).collect::<Vec<_>>());
        assert_eq!(TABS[PALETTE_TAB].fields, &[0]);
        assert_eq!(
            TABS[STYLE_TAB].fields,
            &[
                TYPEWRITER,
                EDITOR_RENDER,
                2,
                3,
                4,
                EDITOR_KERN,
                EDITOR_LIGA,
                TOOL,
                NIB_TILT,
                WRITING_SPEED,
                TYPING_PACE,
                CAPITALS,
                PEN_GUIDE,
                5
            ]
        );
        assert_eq!(TABS[5].fields, (SHADOW..=INSET_Y).collect::<Vec<_>>());
        assert_eq!(TABS[INITIAL_TAB].name, "Буквиці");
        assert_eq!(TABS[ORN_TAB].name, "Стилі");
        assert_eq!(
            TABS[ORN_TAB].fields,
            [
                ORN_ENABLE,
                ORN_EDIT,
                ORN_MATCH,
                ORN_ON,
                ORN_MIX,
                ORN_COLOUR,
                ORN_SHAPE,
                ORN_SHAPE + 1,
                ORN_SHAPE + 2
            ]
        );
        assert_eq!(
            TABS[MOTION_TAB].fields,
            vec![
                MOTION_SPARKS,
                SPARK_MOTION,
                SPARK_COLOURS,
                SPARK_COUNT,
                SPARK_SPREAD,
                SPARK_LIFE,
                SPARK_TRAILS,
                SPARK_WIND,
                SPARK_GUSTS,
                SPARK_SWIRL,
                MOTION_FLICKER,
                MOTION_GROW
            ]
        );
        assert_eq!(
            TABS[LACE_TAB].fields,
            (LACE..=LACE_FLOURISH).collect::<Vec<_>>()
        );
        for (index, e) in Effect::ALL.into_iter().enumerate() {
            assert_eq!(effect(e), FIRST_EFFECT + index, "{}", e.title());
        }
        assert_eq!(ROWS, TABS.iter().map(|t| t.fields.len()).max().unwrap());
        assert_eq!(ROWS, 14, "Text includes the handwriting controls");
    }
    #[test]
    fn a_window_shows_every_tab_without_scrolling() {
        let (w, h) = (980, 700);
        assert_eq!(Panel::new(w, h, false).rows, ROWS);
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        ui.panel(w, h, false);
        for (index, tab) in TABS.iter().enumerate() {
            ui.set_focus(tab.fields[0]);
            ui.panel(w, h, false);
            for &field in ui.tab_fields(index) {
                assert!(
                    matches!(field, ORN_EDIT | ARCHIVE_EDIT | DESIGN_EDIT | SPARK_MOTION)
                        || ui.slot_of(field).is_some(),
                    "{} hides field {field}",
                    tab.name
                );
            }
            assert!(!ui.wheel(-1.0, w, h, false), "{} scrolls", tab.name);
        }
    }
    #[test]
    fn tab_walks_every_field_through_the_tabs_in_order_and_back() {
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        assert_eq!((ui.focus, ui.tab()), (0, PALETTE_TAB));
        // The Ornament tab shows its shape rows only for styles that have them.
        let order: Vec<usize> = navigation::order()
            .flat_map(|t| TABS[t].fields.iter().copied())
            .filter(|&f| !(ORN_SHAPE..ORN_SHAPE + 3).contains(&f))
            .collect();
        for &expected in &order[1..] {
            ui.key(&key_input(NamedKey::Tab, false), 320, 200, true);
            assert_eq!(ui.focus, expected);
            assert!(
                matches!(
                    ui.focus,
                    ORN_EDIT | ARCHIVE_EDIT | DESIGN_EDIT | SPARK_MOTION
                ) || ui.slot_of(ui.focus).is_some(),
                "field {} is off screen",
                ui.focus
            );
        }
        assert_eq!((ui.focus, ui.tab()), (MOTION_GROW, MOTION_TAB));
        ui.key(&key_input(NamedKey::Tab, false), 320, 200, true);
        assert_eq!((ui.focus, ui.tab()), (0, PALETTE_TAB));
        ui.key(&key_input(NamedKey::Tab, true), 320, 200, true);
        assert_eq!((ui.focus, ui.tab()), (MOTION_GROW, MOTION_TAB));
        ui.set_focus(5);
        ui.key(&key_input(NamedKey::Tab, false), 320, 200, true);
        assert_eq!((ui.focus, ui.tab()), (SCREEN_INK, WRITING_TAB));
    }
    #[test]
    fn editor_initial_controls_save_their_own_recipe_and_reset_only_that_section() {
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        let typography = ui.settings.vector_typography;
        pick(&mut ui, EDITOR_INITIALS, "Увімк.");
        pick(&mut ui, INITIAL_LINES, "2 рядки");
        pick(&mut ui, INITIAL_SCOPE, "Перший");
        pick(&mut ui, INITIAL_PATTERN, "Вишитий");
        pick(&mut ui, INITIAL_PALETTE, "Лісовий");
        pick(&mut ui, INITIAL_SEED, "17");
        pick(&mut ui, INITIAL_GRID, "Дрібний");
        pick(&mut ui, INITIAL_DETAIL, "Насичений");
        pick(&mut ui, INITIAL_DITHER, "70%");
        let restored: Appearance =
            serde_json::from_str(&serde_json::to_string(&ui.settings).unwrap()).unwrap();
        assert!(restored.editor_initials);
        let initials = restored.editor_initial_style;
        assert_eq!(initials.lines, 2);
        assert!(!initials.every_paragraph);
        assert_eq!(
            initials.art.pattern,
            crate::publication::InitialPattern::Embroidered
        );
        assert_eq!(
            initials.art.palette,
            crate::publication::InitialPalette::Forest
        );
        assert_eq!(initials.art.seed, 17);
        assert_eq!(
            initials.art.pixels.grid,
            crate::publication::PixelGrid::Fine
        );
        assert_eq!(
            initials.art.pixels.detail,
            crate::publication::PixelDetail::Rich
        );
        assert_eq!(initials.art.pixels.dither, 70);
        assert_eq!(ui.tab(), INITIAL_TAB);
        for (w, h, compact) in [(980, 700, false), (320, 200, true)] {
            let mut font = FontEngine::new(if compact { 8. } else { 18. });
            let mut draws = DrawList::default();
            ui.set_focus(EDITOR_INITIALS);
            ui.paint(&mut draws, &mut font, w, h, compact);
            if let Some(dir) = std::env::var_os("TEXTED_PREVIEW_EVIDENCE") {
                let mut raster = crate::raster::Rasterizer::default();
                let pixels = raster
                    .render(
                        &draws,
                        w as u32,
                        h as u32,
                        crate::framebuffer::ScreenMapping::new((w as u32, h as u32), None),
                    )
                    .unwrap();
                std::fs::create_dir_all(&dir).unwrap();
                let mut image = format!("P6\n{w} {h}\n255\n").into_bytes();
                image.extend_from_slice(pixels);
                std::fs::write(
                    std::path::PathBuf::from(dir).join(format!("editor-initials-{w}x{h}.ppm")),
                    image,
                )
                .unwrap();
            }
        }
        ui.reset();
        assert!(ui.settings.editor_initials);
        assert_eq!(ui.settings.editor_initial_style, Default::default());
        assert_eq!(ui.settings.vector_typography, typography);
    }

    #[test]
    fn handwriting_sliders_work_only_for_the_handwriting_face() {
        let mut ui = AppearanceUi::new(Appearance::default());
        for field in [NIB_TILT, WRITING_SPEED] {
            assert!(!ui.is_slider(field));
            assert_eq!(ui.field_text(field), "Лише рукопис");
        }
        ui.settings.editor_render = crate::appearance::EditorRender::Vector;
        assert!(!ui.is_slider(NIB_TILT), "other vector faces have no nib");
        ui.settings.vector_typography.family = crate::appearance::VectorFontFamily::Chancery;
        assert_eq!(ui.idle_row(NIB_TILT), Some("Лише «Почерк»"));
        assert_eq!(ui.idle_row(WRITING_SPEED), None);
        pick(&mut ui, CAPITALS, "Пишні");
        assert_eq!(
            ui.settings.vector_typography.flourishes,
            crate::appearance::Flourishes::Rich
        );
        pick(&mut ui, CAPITALS, "Скромні");
        ui.settings.vector_typography.family = crate::appearance::VectorFontFamily::Bastarda;
        assert_eq!(ui.idle_row(CAPITALS), Some("Лише «Канцелярський»"));
        assert_eq!(ui.idle_row(NIB_TILT), Some("Лише «Почерк»"));
        ui.settings.vector_typography.family = crate::appearance::VectorFontFamily::Cursive;
        // Older versions reject unknown settings, so an unused one is not written.
        let json = serde_json::to_string(&ui.settings).unwrap();
        assert!(!json.contains("\"writing\""));
        assert!(!json.contains("nib_tilt") && !json.contains("writing_speed"));
        assert!(!json.contains("\"modest\"") && !json.contains("\"tool\""));
        assert!(!json.contains("\"paper\""));
        pick(&mut ui, TOOL, "Олівець 2B");
        pick(&mut ui, PAPER, "У клітинку");
        pick(&mut ui, WRITER, "Ліва, за пером");
        pick(&mut ui, UNDER, "Скло");
        pick(&mut ui, SCREEN_INK, "Вимк.");
        ui.step_slider(TYPOS, 2);
        ui.step_slider(MENDED, -3);
        pick(&mut ui, MEND, "Надписати");
        assert_eq!(
            (ui.settings.writing.typos, ui.settings.writing.mended),
            (10, 65)
        );
        assert!(!ui.settings.writing.screen);
        ui.step_slider(PRESS, 3);
        assert_eq!(ui.field_text(PRESS), "130%");
        assert_eq!(ui.field_text(4), "За папером");
        assert!(ui.is_slider(NIB_TILT) && ui.is_slider(WRITING_SPEED));
        ui.step_slider(NIB_TILT, 8);
        ui.step_slider(WRITING_SPEED, 12);
        assert_eq!(ui.field_text(WRITING_SPEED), "60%");
        assert!(ui.settings.vector_typography.typing_pace);
        pick(&mut ui, TYPING_PACE, "Вимк.");
        let restored: Appearance =
            serde_json::from_str(&serde_json::to_string(&ui.settings).unwrap()).unwrap();
        assert!(!restored.vector_typography.typing_pace);
        assert_eq!(restored.vector_typography.nib_tilt, 40);
        assert_eq!(
            (restored.vector_typography.tool, restored.paper),
            (
                crate::appearance::Tool::Pencil2B,
                crate::appearance::Paper::Grid
            )
        );
        assert_eq!(restored.vector_typography.writing_speed, 60);
        assert_eq!(restored.writing, ui.settings.writing);
        ui.turn_tab(WRITING_TAB);
        ui.reset();
        assert!(ui.settings.writing.is_default() && ui.settings.paper == restored.paper);
    }
    #[test]
    fn editor_render_buttons_keep_pixel_and_vector_preferences_independent() {
        let mut ui = AppearanceUi::new(Appearance::default());
        let pixel = ui.settings.typography;
        pick(&mut ui, EDITOR_RENDER, "Векторний");
        assert!(ui.settings.vector_editor());
        assert_eq!(ui.field_text(2), crate::publication_vector::FONT_NAME);
        assert!(ui.choices(2).iter().all(|c| c.enabled));
        ui.open_dropdown(2, 980, 700, false);
        assert!(ui.dropdown.is_some());
        pick(&mut ui, EDITOR_KERN, "Вимк.");
        pick(&mut ui, EDITOR_LIGA, "Вимк.");
        assert!(!ui.settings.vector_typography.kerning && !ui.settings.vector_typography.ligatures);
        pick(&mut ui, 3, "150%");
        pick(&mut ui, 4, "180%");
        assert_eq!(ui.settings.typography, pixel);
        assert_eq!(ui.settings.vector_typography.zoom_percent, 150);
        assert_eq!(ui.settings.vector_typography.line_spacing, 180);
        ui.zoom(1);
        assert_eq!(ui.settings.vector_typography.zoom_percent, 160);
        ui.reset_size();
        assert_eq!(ui.settings.vector_typography.zoom_percent, 100);
        pick(&mut ui, EDITOR_RENDER, "Піксельний");
        assert_eq!(ui.settings.typography, pixel);
        assert!(ui.choices(2).iter().any(|c| c.enabled));
    }
    #[test]
    fn page_keys_and_ctrl_tab_turn_the_tabs() {
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        ui.key(&key_input(NamedKey::PageDown, false), 980, 700, false);
        assert_eq!((ui.tab(), ui.focus), (STYLE_TAB, TYPEWRITER));
        assert!(ui.dropdown.is_none());
        ui.key(&key_input(NamedKey::PageUp, false), 980, 700, false);
        assert_eq!((ui.tab(), ui.focus), (PALETTE_TAB, 0));
        ui.key(&key_input(NamedKey::PageUp, false), 980, 700, false);
        assert_eq!((ui.tab(), ui.focus), (DESIGN_TAB, DESIGN_EDIT));
        let mut ctrl = key_input(NamedKey::Tab, false);
        ctrl.modifiers = crate::keys::ModifiersState::CONTROL;
        ui.key(&ctrl, 980, 700, false);
        assert_eq!((ui.tab(), ui.focus), (2, 1));
        ctrl.modifiers |= crate::keys::ModifiersState::SHIFT;
        ui.key(&ctrl, 980, 700, false);
        assert_eq!(ui.tab(), DESIGN_TAB);
    }
    #[test]
    fn clicking_a_tab_title_turns_to_it() {
        for (w, h, compact) in [(980, 700, false), (760, 500, false)] {
            let mut ui = AppearanceUi::new(Appearance::default());
            ui.set_open(true);
            for index in (0..TABS.len()).rev() {
                ui.turn_group(group_of(index));
                let p = ui.panel(w, h, compact);
                let TabStrip::Titles(titles) = p.tabs() else {
                    panic!("{w}x{h} pages its tabs");
                };
                let title = titles[GROUPS[group_of(index)]
                    .sections
                    .iter()
                    .position(|&s| s == index)
                    .unwrap()];
                let close = p.rect.x + p.rect.w - p.pad;
                assert!(
                    title.x + title.w <= close,
                    "{} runs into X",
                    TABS[index].name
                );
                ui.click(w, h, (title.x + 4) as f32, (title.y + 4) as f32, compact);
                ui.end_drag();
                assert_eq!(ui.tab(), index);
                assert_eq!(ui.focus, TABS[index].fields[0]);
            }
        }
    }
    #[test]
    fn a_shaky_click_on_a_tab_or_the_title_keeps_the_panel_centred() {
        let (w, h) = (980, 700);
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        let centred = ui.panel(w, h, false).rect;
        // A pointer trembles a pixel or two while pressed.
        let shaky = |ui: &mut AppearanceUi, x: usize, y: usize| {
            let (x, y) = (x as f32, y as f32);
            ui.click(w, h, x, y, false);
            ui.hover(w, h, x - 1.0, y - 1.0, false);
            ui.hover(w, h, x + 2.0, y - 2.0, false);
            ui.end_drag();
        };
        for index in (0..TABS.len()).rev() {
            ui.turn_group(group_of(index));
            let TabStrip::Titles(titles) = ui.panel(w, h, false).tabs() else {
                unreachable!()
            };
            let title = titles[GROUPS[group_of(index)]
                .sections
                .iter()
                .position(|&s| s == index)
                .unwrap()];
            shaky(&mut ui, title.x + 4, title.y + 4);
            assert_eq!(ui.tab(), index);
            assert!(
                ui.position.is_none(),
                "{} dragged the panel",
                TABS[index].name
            );
        }
        let free = (centred.x + centred.w - 60, centred.y + 3);
        shaky(&mut ui, free.0, free.1);
        assert_eq!(ui.panel(w, h, false).rect, centred, "title row");
        // A real drag still moves it, and opening the panel again centres it.
        ui.click(w, h, free.0 as f32, free.1 as f32, false);
        ui.hover(w, h, free.0 as f32 - 80.0, free.1 as f32 + 64.0, false);
        ui.end_drag();
        assert_ne!(ui.panel(w, h, false).rect, centred);
        ui.set_open(false);
        ui.set_open(true);
        assert_eq!(ui.panel(w, h, false).rect, centred, "reopened");
    }
    #[test]
    fn narrow_panels_keep_group_and_section_navigation_reachable() {
        for (w, h) in [(160, 144), (256, 176), (320, 200), (640, 350)] {
            let mut ui = AppearanceUi::new(Appearance::default());
            ui.set_open(true);
            for group in 0..GROUPS.len() {
                ui.turn_group(group);
                let p = ui.panel(w, h, true);
                for root in [true, false] {
                    let strip = if root { p.groups() } else { p.tabs() };
                    match strip {
                        TabStrip::Pager {
                            back,
                            title,
                            forward,
                        } => {
                            assert!(back.x + back.w <= title.x && title.x + title.w <= forward.x);
                            assert!(
                                forward.x + forward.w
                                    <= p.rect.x + p.rect.w - if root { 28 } else { p.pad }
                            );
                            let before = ui.tab();
                            ui.click(w, h, (forward.x + 2) as f32, (forward.y + 4) as f32, true);
                            assert_ne!(ui.tab(), before);
                            assert!(ui.dropdown.is_none());
                            if root {
                                ui.turn_group(group);
                            } else {
                                ui.turn_tab(before);
                            }
                        }
                        TabStrip::Titles(titles) => {
                            assert!(titles.iter().all(|r| r.x + r.w <= p.rect.x + p.rect.w));
                            assert!(titles.len() <= if root { 3 } else { 5 });
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn the_lace_tab_resets_only_the_lace_and_keeps_it_on() {
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        pick(&mut ui, LACE, "Увімк.");
        pick(&mut ui, LACE_DENSITY, "0.85");
        pick(&mut ui, LACE_SEED, "9");
        pick(&mut ui, SHADOW, "Увімк.");
        ui.set_focus(LACE_DENSITY);
        assert_eq!(ui.reset_label(false), "Скинути з’єднання");
        ui.reset();
        let v = ui.settings.visuals();
        assert_eq!(
            v.lace,
            texted_app::visuals::LaceSettings {
                enabled: true,
                ..Default::default()
            }
        );
        assert!(v.shadow, "the lace reset left the frame alone");
        ui.set_focus(SHADOW);
        assert_eq!(ui.reset_label(false), "Вигляд палітри");
        ui.set_focus(2);
        assert_eq!(ui.reset_label(false), "Скинути текст");
        ui.set_focus(0);
        assert_eq!(ui.reset_label(false), "Типова палітра");
        assert_eq!(ui.reset_label(true), "Скинути");
    }
    #[test]
    fn a_machine_preset_fills_frame_rate_and_every_effect_and_rows_set_exact_steps() {
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        pick(&mut ui, PRESET, "Atari ST");
        assert_eq!(ui.settings.visuals(), Machine::AtariSt.visuals());
        assert_eq!(ui.field_text(PRESET), "Atari ST");
        pick(&mut ui, FIRST_EFFECT, "0.95");
        assert_eq!(
            ui.settings.visuals().effects.brightness,
            Effect::Brightness.value_at(9)
        );
        assert_eq!(ui.field_text(PRESET), "Власний");
        pick(&mut ui, FRAME_RATE, "30 FPS");
        pick(&mut ui, TIME, "13:00");
        assert_eq!(
            (ui.settings.visuals().fps, ui.settings.visuals().time),
            (30, Some(13 * 3600))
        );
        assert_eq!(ui.field_text(TIME), "13:00:00");
    }
    #[test]
    fn pixel_ssh_looks_set_only_the_effects_and_show_in_the_preset_row() {
        use texted_app::visuals::Look;
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        let names: Vec<String> = ui.choices(PRESET).iter().map(|c| c.label.clone()).collect();
        assert_eq!(
            names,
            [
                "Вимк.",
                "ZX Spectrum",
                "Atari ST",
                "Mac System 2.0",
                "Game Boy",
                "Pixel SSH",
                "CRT",
                "Аркада",
                "Сяйво",
                "Збій"
            ]
        );
        pick(&mut ui, PRESET, "Atari ST");
        pick(&mut ui, TIME, "13:00");
        pick(&mut ui, PRESET, "Аркада");
        let v = ui.settings.visuals();
        assert_eq!(v.effects, Look::Arcade.effects());
        assert_eq!(
            (v.fps, v.time, v.shadow, v.inset_x),
            (14, Some(13 * 3600), true, 2),
            "timing and chrome stay"
        );
        assert_eq!(ui.field_text(PRESET), "Аркада");
        pick(&mut ui, PRESET, "Вимк.");
        assert!(ui.settings.visuals().effects.is_neutral());
        assert_eq!(ui.field_text(PRESET), "Вимк.");
    }
    #[test]
    fn separation_rows_offer_dithergl_modes_and_matrix_settings() {
        use texted_app::visuals::{MatrixBackground, Separation};
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        let separation = FIRST_EFFECT + Effect::Separation as usize;
        let names: Vec<String> = ui
            .choices(separation)
            .iter()
            .map(|c| c.label.clone())
            .collect();
        assert_eq!(names, Separation::ALL.map(|m| m.name().to_string()));
        pick(&mut ui, separation, "Матриця LED");
        pick(
            &mut ui,
            FIRST_EFFECT + Effect::MatrixSpacing as usize,
            "0.250",
        );
        pick(
            &mut ui,
            FIRST_EFFECT + Effect::InnerSquare as usize,
            "Вимк.",
        );
        pick(
            &mut ui,
            FIRST_EFFECT + Effect::MatrixBackground as usize,
            "Тема",
        );
        let e = ui.settings.visuals().effects;
        assert_eq!(
            (
                e.separation,
                e.matrix_spacing,
                e.inner_square,
                e.matrix_background
            ),
            (Separation::LedMatrix, 0.25, 0.0, MatrixBackground::Theme)
        );
        assert_eq!(ui.field_text(separation), "Матриця LED");
    }
    #[test]
    fn numeric_rows_are_sliders_and_choices_stay_lists() {
        let ui = AppearanceUi::new(Appearance::default());
        let sliders = [
            3,
            4,
            FRAME_RATE,
            TIME,
            effect(Effect::Brightness),
            effect(Effect::Scanlines),
            effect(Effect::MatrixSpacing),
            effect(Effect::InnerSquare),
            SHADOW_X,
            SHADOW_Y,
            CORNER,
            INSET_X,
            INSET_Y,
            LACE_DENSITY,
            LACE_STRENGTH,
            LACE_SPACING,
            LACE_SEED,
        ];
        for field in sliders {
            assert!(
                ui.is_slider(field),
                "{} is a list",
                field_title(field, false)
            );
        }
        let lists = [
            0,
            1,
            2,
            5,
            PRESET,
            effect(Effect::Separation),
            effect(Effect::MatrixBackground),
            SHADOW,
            BORDER,
            LACE,
            LACE_SERIFS,
        ];
        for field in lists {
            assert!(
                !ui.is_slider(field),
                "{} is a slider",
                field_title(field, false)
            );
        }
        // A slider row shows its value as text; the track draws the amount.
        let scan = effect(Effect::Scanlines);
        assert_eq!(ui.field_text(scan), "0.00");
        // Terminals that manage a row show it as a plain, disabled row.
        let mut cells = AppearanceUi::new(Appearance::default());
        cells.set_cell_backend(true);
        assert!(!cells.is_slider(3) && !cells.is_slider(LACE_DENSITY));
    }
    #[test]
    fn a_slider_takes_the_value_under_the_pointer_and_follows_a_drag() {
        let (w, h) = (980, 700);
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        ui.set_focus(LACE_DENSITY);
        let p = ui.panel(w, h, false);
        let slot = ui.slot_of(LACE_DENSITY).unwrap();
        let track = ui.track(&p, slot);
        assert!(track.w > 200, "a window gives the track room");
        let y = (track.y + track.h / 2) as f32;
        let density = |ui: &AppearanceUi| twentieths(ui.settings.visuals().lace.density);
        ui.click(w, h, track.x as f32, y, false);
        assert_eq!(density(&ui), 0);
        assert!(ui.dropdown.is_none(), "a slider never opens a list");
        assert!(
            ui.take_accepted() && !ui.previewing(),
            "slider values save at once"
        );
        ui.hover(w, h, (track.x + track.w / 2) as f32, y + 40.0, false);
        assert_eq!(density(&ui), 10, "dragging follows the pointer off the row");
        ui.hover(w, h, (track.x + track.w + 50) as f32, y, false);
        assert_eq!(density(&ui), 20);
        ui.end_drag();
        ui.hover(w, h, track.x as f32, y, false);
        assert_eq!(density(&ui), 20, "the drag ended");
        assert!(ui.dropdown.is_none());
        // Pressing another slider moves focus to it.
        let seed = ui.slot_of(LACE_SEED).unwrap();
        let t = ui.track(&p, seed);
        ui.click(w, h, (t.x + t.w - 1) as f32, (t.y + 4) as f32, false);
        ui.end_drag();
        assert_eq!((ui.focus, ui.settings.visuals().lace.seed), (LACE_SEED, 32));
    }
    #[test]
    fn keys_step_a_focused_slider() {
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        ui.set_focus(FRAME_RATE);
        let fps = |ui: &AppearanceUi| ui.settings.visuals().fps;
        let start = fps(&ui);
        ui.key(&key_input(NamedKey::ArrowRight, false), 980, 700, false);
        assert_eq!(fps(&ui), start + 1);
        ui.key(&key_input(NamedKey::ArrowDown, false), 980, 700, false);
        ui.key(&key_input(NamedKey::ArrowLeft, false), 980, 700, false);
        assert_eq!(fps(&ui), start - 1);
        ui.key(&key_input(NamedKey::ArrowUp, false), 980, 700, false);
        assert_eq!(fps(&ui), start);
        ui.key(&key_input(NamedKey::End, false), 980, 700, false);
        assert_eq!(fps(&ui), 30);
        ui.key(&key_input(NamedKey::Home, false), 980, 700, false);
        assert_eq!(fps(&ui), 4);
        // Shift moves a tenth of the scale (27 stops: three).
        ui.key(&key_input(NamedKey::ArrowRight, true), 980, 700, false);
        assert_eq!(fps(&ui), 7);
        ui.key(&key_input(NamedKey::Enter, false), 980, 700, false);
        assert!(
            ui.dropdown.is_none(),
            "Enter does not open a list on a slider"
        );
        // F3/F4 browse a slider too.
        ui.browse(true, 980, 700, false);
        assert_eq!(fps(&ui), 8);
        assert!(ui.dropdown.is_none());
        // Time of day starts at Live and steps through the hours.
        ui.set_focus(TIME);
        ui.key(&key_input(NamedKey::ArrowRight, false), 980, 700, false);
        assert_eq!(ui.settings.visuals().time, Some(0));
        assert_eq!(ui.field_text(TIME), "00:00:00");
    }
    #[test]
    fn a_palette_keeps_the_visuals_and_palette_look_brings_its_machine() {
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        let before = ui.settings.visuals();
        pick(&mut ui, 0, Theme::ZxSpectrum.name());
        assert_eq!(
            ui.settings.visuals(),
            before,
            "the Screen tab owns the effects"
        );
        pick(&mut ui, FIRST_EFFECT + Effect::Noise as usize, "0.10");
        ui.set_focus(FIRST_EFFECT + Effect::Noise as usize);
        ui.reset();
        assert_eq!(ui.settings.visuals(), Machine::ZxSpectrum.visuals());
        assert_eq!(ui.settings.theme, Theme::ZxSpectrum);
        // The Palette tab's reset brings back the default colours and leaves the look.
        ui.settings.colors.insert("text".into(), "#123456".into());
        ui.set_focus(0);
        ui.reset();
        assert_eq!(ui.settings.theme, Theme::default());
        assert!(ui.settings.colors.is_empty());
        assert_eq!(ui.settings.visuals(), Machine::ZxSpectrum.visuals());
    }
    #[test]
    fn the_palette_tab_comes_first_and_shows_every_palette_as_a_card() {
        let (w, h) = (980, 700);
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        assert_eq!(ui.tab(), PALETTE_TAB);
        let p = ui.panel(w, h, false);
        assert_eq!(p.palette_columns(), 2);
        let cards = ui.cards(&p);
        let themes: Vec<Theme> = cards.iter().map(|(t, _)| *t).collect();
        assert_eq!(themes, Theme::ALL, "a window shows every palette at once");
        let strip = p.strip().expect("a colour strip below the cards");
        for (i, (theme, card)) in cards.iter().enumerate() {
            assert!(card.x >= p.rect.x + p.pad && card.x + card.w <= p.rect.x + p.rect.w - p.pad);
            assert!(
                card.y + card.h <= strip.y,
                "{} runs into the strip",
                theme.name()
            );
            for (_, other) in &cards[i + 1..] {
                let apart = card.x + card.w <= other.x
                    || other.x + other.w <= card.x
                    || card.y + card.h <= other.y
                    || other.y + other.h <= card.y;
                assert!(apart, "{} overlaps another card", theme.name());
            }
        }
        assert!(!ui.wheel(-1.0, w, h, false), "nothing to scroll");
    }
    #[test]
    fn a_palette_card_changes_only_the_colours() {
        let (w, h) = (980, 700);
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        pick(&mut ui, PRESET, Preset::Machine(Machine::AtariSt).name());
        ui.settings.colors.insert("text".into(), "#123456".into());
        let visuals = ui.settings.visuals();
        ui.set_focus(0);
        let p = ui.panel(w, h, false);
        let (_, card) = ui
            .cards(&p)
            .into_iter()
            .find(|(t, _)| *t == Theme::ZxBlue)
            .unwrap();
        ui.take_accepted();
        ui.click(w, h, (card.x + 4) as f32, (card.y + 4) as f32, false);
        assert_eq!(ui.settings.theme, Theme::ZxBlue);
        assert_eq!(ui.settings.visuals(), visuals, "effects stay as they were");
        assert!(ui.settings.colors.is_empty());
        assert_eq!(ui.palette.bg, 0x050a6b);
        assert!(ui.take_accepted() && !ui.previewing() && ui.dropdown.is_none());
    }
    #[test]
    fn arrows_walk_the_palette_grid_and_apply_at_once() {
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        let at = |ui: &AppearanceUi| {
            Theme::ALL
                .iter()
                .position(|t| *t == ui.settings.theme)
                .unwrap()
        };
        let press = |ui: &mut AppearanceUi, key| ui.key(&key_input(key, false), 980, 700, false);
        press(&mut ui, NamedKey::ArrowRight);
        assert_eq!(at(&ui), 1);
        press(&mut ui, NamedKey::ArrowDown);
        assert_eq!(at(&ui), 3, "two columns");
        press(&mut ui, NamedKey::ArrowLeft);
        assert_eq!(at(&ui), 2);
        press(&mut ui, NamedKey::ArrowUp);
        assert_eq!(at(&ui), 0);
        press(&mut ui, NamedKey::ArrowUp);
        assert_eq!(at(&ui), 0, "the top row stays");
        press(&mut ui, NamedKey::End);
        assert_eq!(at(&ui), Theme::ALL.len() - 1);
        press(&mut ui, NamedKey::ArrowRight);
        assert_eq!(at(&ui), Theme::ALL.len() - 1, "the last card stays");
        press(&mut ui, NamedKey::Home);
        assert_eq!(at(&ui), 0);
        ui.browse(true, 980, 700, false);
        assert_eq!(at(&ui), 1);
        press(&mut ui, NamedKey::Enter);
        assert!(ui.dropdown.is_none(), "the cards replace the list");
        assert!(!ui.previewing());
    }
    #[test]
    fn narrow_screens_list_the_palettes_in_one_scrolling_column() {
        let (w, h) = (160, 144);
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        let p = ui.panel(w, h, true);
        assert_eq!(p.palette_columns(), 1);
        assert!(ui.cards(&p).len() < Theme::ALL.len());
        for (_, card) in ui.cards(&p) {
            assert!(
                card.x + card.w <= p.rect.x + p.rect.w && card.y + card.h <= p.rect.y + p.buttons
            );
        }
        ui.key(&key_input(NamedKey::End, false), w, h, true);
        let p = ui.panel(w, h, true);
        assert!(
            ui.cards(&p).iter().any(|(t, _)| *t == Theme::AtariSt),
            "the chosen palette scrolls into view"
        );
        assert!(
            ui.wheel(1.0, w, h, true),
            "the wheel scrolls the cards back"
        );
    }
    #[test]
    fn the_strip_shows_the_palette_s_distinct_colours() {
        let mut ui = AppearanceUi::new(Appearance::default());
        let colours = ui.strip_colours();
        assert_eq!(&colours[..2], &[ui.palette.bg, ui.palette.text]);
        assert!(colours.len() <= 16);
        let unique: std::collections::BTreeSet<u32> = colours.iter().copied().collect();
        assert_eq!(unique.len(), colours.len());
        ui.settings.colors.insert("caret".into(), "#ff0000".into());
        ui.palette = ui.settings.palette().unwrap();
        assert!(ui.strip_colours().contains(&0xff0000));
    }
    #[test]
    fn shadow_rows_switch_it_and_set_its_offsets() {
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        pick(&mut ui, SHADOW, "Увімк.");
        pick(&mut ui, SHADOW_X, "2");
        pick(&mut ui, SHADOW_Y, "0");
        let v = ui.settings.visuals();
        assert_eq!((v.shadow, v.shadow_x, v.shadow_y), (true, 2, 0));
        assert_eq!(ui.field_text(SHADOW), "Увімк.");
        assert_eq!(ui.field_text(SHADOW_X), "2");
    }
    #[test]
    fn border_and_inset_rows_set_the_chrome() {
        use texted_app::visuals::Border;
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        pick(&mut ui, BORDER, Border::Double.name());
        pick(&mut ui, CORNER, "24");
        pick(&mut ui, INSET_X, "3");
        pick(&mut ui, INSET_Y, "1");
        let v = ui.settings.visuals();
        assert_eq!(
            (v.border, v.corner_inset, v.inset_x, v.inset_y),
            (Border::Double, 24, 3, 1)
        );
        assert_eq!(ui.field_text(BORDER), "Подвійна ═║");
    }
    #[test]
    fn the_lace_tab_lists_the_lace_rows() {
        let titles: Vec<&str> = TABS[LACE_TAB]
            .fields
            .iter()
            .map(|&f| field_title(f, false))
            .collect();
        assert_eq!(
            titles,
            [
                "Плетиво",
                "Густота",
                "Сила",
                "Інтерв.",
                "Зарубки",
                "Візер.",
                "Розділювачі",
                "Розчерки"
            ]
        );
        assert_eq!(FIELDS, INSET_Y + 82);
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        assert_eq!(ui.field_text(LACE), "Вимк.");
        pick(&mut ui, LACE, "Увімк.");
        pick(&mut ui, LACE_DENSITY, "0.85");
        pick(&mut ui, LACE_STRENGTH, "0.50");
        pick(&mut ui, LACE_SPACING, "2 комірок");
        pick(&mut ui, LACE_SERIFS, "Штрихи");
        pick(&mut ui, LACE_SEED, "17");
        let l = ui.settings.visuals().lace;
        assert!(l.enabled && l.serifs);
        assert_eq!((l.spacing, l.seed), (2, 17));
        assert!((l.density - 0.85).abs() < 1e-6 && (l.strength - 0.5).abs() < 1e-6);
        assert_eq!(ui.field_text(LACE), "Увімк.");
        assert_eq!(ui.field_text(LACE_DENSITY), "0.85");
        assert_eq!(ui.field_text(LACE_SPACING), "2 комірок");
        assert_eq!(ui.field_text(LACE_SERIFS), "Штрихи");
        assert_eq!(ui.choices(LACE_DENSITY).len(), 21);
        assert_eq!(ui.choices(LACE_STRENGTH).len(), 20);
        assert_eq!(ui.choices(LACE_SEED).len(), 32);
    }
    #[test]
    fn the_ornament_tab_edits_one_style_at_a_time_and_several_can_be_on() {
        use texted_app::visuals::{LaceColour, LaceStyles, StyleLook};
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        ui.set_focus(ORN_EDIT);
        assert_eq!(ui.tab(), ORN_TAB);
        assert_eq!(
            ui.fields(),
            &[ORN_ENABLE, ORN_EDIT, ORN_MATCH, ORN_ON, ORN_MIX, ORN_COLOUR],
            "Lines has no shape"
        );
        assert_eq!(ui.field_text(ORN_EDIT), "Лінії");
        assert_eq!(ui.field_text(ORN_MATCH), "Вимк.");
        pick(&mut ui, ORN_MATCH, "Увімк.");
        assert!(ui.settings.visuals().lace.styles.by_letter);
        assert_eq!(ui.field_text(ORN_ON), "Увімк.");
        pick(&mut ui, ORN_EDIT, "Лоза");
        assert_eq!(ui.fields().len(), 9);
        let titles: Vec<&str> = ui.fields()[6..]
            .iter()
            .map(|&f| ui.title(f, false))
            .collect();
        assert_eq!(titles, ["Хвиля", "Довжина хвилі", "Завитки"]);
        assert_eq!(ui.field_text(ORN_ON), "Вимк.");
        assert_eq!(ui.field_text(ORN_SHAPE), "1.00 px");
        assert_eq!(ui.field_text(ORN_SHAPE + 2), "100%");
        pick(&mut ui, ORN_ON, "Увімк.");
        pick(&mut ui, ORN_MIX, "0.50");
        pick(&mut ui, ORN_COLOUR, "Золото");
        pick(&mut ui, ORN_SHAPE, "2.00 px");
        let styles = ui.settings.visuals().lace.styles;
        assert!(styles.lines.on && styles.vine.on, "two styles on");
        assert_eq!(
            (styles.vine.mix, styles.vine.colour, styles.vine.size),
            (0.5, LaceColour::Gold, 2.0)
        );
        // The reset button restores the edited style and leaves it on.
        assert_eq!(ui.reset_label(false), "Скинути лозу");
        ui.reset();
        let vine = ui.settings.visuals().lace.styles.vine;
        assert_eq!(
            vine,
            StyleLook {
                on: true,
                ..LaceStyles::default_of(LaceStyle::Vine)
            }
        );
        assert!(ui.settings.visuals().lace.styles.lines.on);
        // Thorns' shape rows have their own titles.
        pick(&mut ui, ORN_EDIT, "Шипи");
        let titles: Vec<&str> = ui.fields()[6..]
            .iter()
            .map(|&f| ui.title(f, true))
            .collect();
        assert_eq!(titles, ["Довжина", "Проміж.", "Нахил"]);
    }
    #[test]
    fn small_choice_rows_are_buttons_and_lists_stay_lists() {
        let (w, h) = (980, 700);
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        ui.set_focus(LACE);
        let segments = |ui: &AppearanceUi, field| {
            let slot = ui.slot_of(field).unwrap();
            ui.segments(&ui.panel(w, h, false), slot, field)
        };
        let on_off = segments(&ui, LACE).expect("Off and On are buttons");
        assert_eq!(on_off.len(), 2);
        ui.click(
            w,
            h,
            (on_off[1].x + 4) as f32,
            (on_off[1].y + 4) as f32,
            false,
        );
        assert!(ui.settings.visuals().lace.enabled);
        assert!(ui.dropdown.is_none() && ui.take_accepted());
        // Keys step the buttons; Enter and Space move to the next one.
        ui.key(&key_input(NamedKey::ArrowLeft, false), w, h, false);
        assert!(!ui.settings.visuals().lace.enabled);
        ui.key(&key_input(NamedKey::Enter, false), w, h, false);
        assert!(ui.settings.visuals().lace.enabled);
        assert!(ui.dropdown.is_none());
        // Three borders fit a window's row; long lists stay lists.
        ui.set_focus(BORDER);
        assert_eq!(segments(&ui, BORDER).map(|s| s.len()), Some(3));
        ui.set_focus(1);
        assert!(segments(&ui, 1).is_none(), "eleven resolutions stay a list");
        ui.set_focus(ORN_EDIT);
        assert!(
            ui.slot_of(ORN_EDIT).is_none(),
            "styles have their own gallery"
        );
        // A narrow row falls back to the list when the labels do not fit.
        let (cw, ch) = (256, 192);
        ui.set_focus(BORDER);
        let narrow = ui.panel(cw, ch, true);
        let slot = ui.slot_of(BORDER).unwrap();
        assert!(ui.segments(&narrow, slot, BORDER).is_none());
        ui.set_focus(ORN_ON);
        let slot = ui.slot_of(ORN_ON).unwrap();
        assert!(ui.segments(&narrow, slot, ORN_ON).is_some());
    }
    #[test]
    fn colour_swatches_pick_a_style_s_colour() {
        use texted_app::visuals::LaceColour;
        let (w, h) = (980, 700);
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        ui.set_focus(ORN_COLOUR);
        let p = ui.panel(w, h, false);
        let slot = ui.slot_of(ORN_COLOUR).unwrap();
        let swatches = ui
            .segments(&p, slot, ORN_COLOUR)
            .expect("swatches fit a window");
        assert_eq!(swatches.len(), LaceColour::ALL.len());
        let gold = LaceColour::ALL
            .iter()
            .position(|c| *c == LaceColour::Gold)
            .unwrap();
        let at = swatches[gold];
        ui.click(
            w,
            h,
            (at.x + at.w / 2) as f32,
            (at.y + at.h / 2) as f32,
            false,
        );
        assert_eq!(
            ui.settings.visuals().lace.styles.lines.colour,
            LaceColour::Gold
        );
        assert_eq!(ui.field_text(ORN_COLOUR), "Золото");
    }
    #[test]
    fn animation_cards_toggle_independently_with_mouse_and_keyboard() {
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        ui.set_focus(SPARK_MOTION);
        let p = ui.panel(980, 700, false);
        let y = p.rect.y + p.row_top - motion_ui::reserved(p.rect.w, false, 700) + 10;
        let x = p.rect.x + p.pad + 10;
        ui.click(980, 700, x as f32, y as f32, false);
        assert!(ui.take_accepted() && ui.dropdown.is_none());
        ui.key(&key_input(NamedKey::ArrowRight, false), 980, 700, false);
        ui.key(&key_input(NamedKey::Enter, false), 980, 700, false);
        let active = ui.settings.visuals().lace.styles.typing_particles.motion;
        assert!(active.contains(crate::lace::sparks::Motion::Fountain));
        assert!(active.contains(crate::lace::sparks::Motion::Burst));
        assert!(active.contains(crate::lace::sparks::Motion::Generative));
        ui.key(&key_input(NamedKey::Enter, false), 980, 700, false);
        assert!(!ui
            .settings
            .visuals()
            .lace
            .styles
            .typing_particles
            .motion
            .contains(crate::lace::sparks::Motion::Burst));
        assert!(ui.motion_preview_active());
        ui.set_focus(0);
        assert!(!ui.motion_preview_active());
        ui.set_focus(SPARK_MOTION);
        ui.set_open(false);
        assert!(!ui.motion_preview_active());
    }
    #[test]
    fn typing_controls_roundtrip_without_enabling_ornaments() {
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        pick(&mut ui, TYPEWRITER, "Увімк.");
        pick(&mut ui, MOTION_SPARKS, "Увімк.");
        ui.toggle_motion(4);
        ui.toggle_motion(2);
        pick(&mut ui, SPARK_COLOURS, "Синьо-жовті");
        pick(&mut ui, SPARK_COUNT, "12");
        pick(&mut ui, SPARK_SPREAD, "150%");
        pick(&mut ui, SPARK_LIFE, "75%");
        pick(&mut ui, SPARK_TRAILS, "Вимк.");
        // Older versions reject unknown settings, so the usual value is not written.
        assert!(!serde_json::to_string(&ui.settings)
            .unwrap()
            .contains("\"guide\""));
        assert_eq!(ui.idle_row(PEN_GUIDE), Some("Лише перо"));
        let pen = crate::lace::sparks::Motion::ALL
            .iter()
            .position(|m| *m == crate::lace::sparks::Motion::Pen)
            .unwrap();
        ui.toggle_motion(pen);
        pick(&mut ui, PEN_GUIDE, "Вимк.");
        ui.toggle_motion(pen);
        pick(&mut ui, SPARK_WIND, "80%");
        pick(&mut ui, SPARK_GUSTS, "45%");
        pick(&mut ui, SPARK_SWIRL, "90%");
        let saved: Appearance =
            serde_json::from_str(&serde_json::to_string(&ui.settings).unwrap()).unwrap();
        assert!(saved.typewriter);
        let lace = saved.visuals().lace;
        assert!(!lace.enabled && lace.styles.caret_sparks);
        assert_eq!(
            lace.styles.typing_particles,
            crate::lace::sparks::Settings {
                motion: crate::lace::sparks::Motion::Orbit.into(),
                colours: crate::lace::sparks::Colours::Ukraine,
                count: 12,
                spread: 150,
                lifetime: 75,
                trails: false,
                wind: 80,
                gusts: 45,
                swirl: 90,
                guide: false,
            }
        );
        ui.reset();
        assert!(!ui.settings.visuals().lace.styles.caret_sparks);
        assert!(
            ui.settings.typewriter,
            "motion reset preserves writing mode"
        );
    }
    #[test]
    fn ukrainian_typing_panels_render_at_native_and_compact_sizes() {
        use crate::{framebuffer::ScreenMapping, raster::Rasterizer};
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        for (section, focus) in [("motion", MOTION_SPARKS), ("text", TYPEWRITER)] {
            ui.set_focus(focus);
            for (w, h, compact) in [(980, 700, false), (320, 200, true)] {
                let mut font = FontEngine::new(if compact { 8.0 } else { 18.0 });
                let mut draws = DrawList::default();
                ui.paint(&mut draws, &mut font, w, h, compact);
                let mut raster = Rasterizer::default();
                let pixels = raster
                    .render(
                        &draws,
                        w as u32,
                        h as u32,
                        ScreenMapping::new((w as u32, h as u32), None),
                    )
                    .unwrap();
                assert!(pixels.windows(3).any(|p| p != &pixels[..3]));
                if let Some(dir) = std::env::var_os("TEXTED_PREVIEW_EVIDENCE") {
                    use std::io::Write;
                    std::fs::create_dir_all(&dir).unwrap();
                    let path =
                        std::path::PathBuf::from(dir).join(format!("uk-{section}-{w}x{h}.ppm"));
                    let mut file = std::fs::File::create(path).unwrap();
                    write!(file, "P6\n{w} {h}\n255\n").unwrap();
                    file.write_all(pixels).unwrap();
                }
            }
        }
    }
    #[test]
    fn the_motion_tab_switches_flicker_growth_and_caret_sparks() {
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        ui.set_focus(MOTION_FLICKER);
        assert_eq!(ui.tab(), MOTION_TAB);
        let titles: Vec<&str> = ui.fields().iter().map(|&f| ui.title(f, false)).collect();
        assert_eq!(
            titles,
            [
                "Ефекти набору",
                "Рух",
                "Кольори",
                "Частки",
                "Розліт",
                "Час",
                "Шлейфи",
                "Вітер",
                "Пориви",
                "Завихрення",
                "Мерехт.",
                "Ріст"
            ]
        );
        for field in [MOTION_FLICKER, MOTION_GROW, MOTION_SPARKS] {
            assert_eq!(ui.field_text(field), "Вимк.");
            pick(&mut ui, field, "Увімк.");
        }
        let s = ui.settings.visuals().lace.styles;
        assert!(s.flicker && s.grow && s.caret_sparks);
        assert_eq!(ui.reset_label(false), "Вимкнути рух");
        ui.reset();
        let s = ui.settings.visuals().lace.styles;
        assert!(!s.flicker && !s.grow && !s.caret_sparks);
    }
    #[test]
    fn compact_titles_fit_seven_cells_and_differ_on_each_tab() {
        for tab in &TABS {
            let titles: Vec<&str> = tab.fields.iter().map(|&f| field_title(f, true)).collect();
            for t in &titles {
                assert!(t.chars().count() <= 7, "{t:?} is wider than seven cells");
            }
            let unique: std::collections::BTreeSet<&str> = titles.iter().copied().collect();
            assert_eq!(unique.len(), titles.len(), "{titles:?}");
        }
    }
    #[test]
    fn an_unavailable_face_blocks_the_lace_row() {
        let reason = "cell 4×6 is outside 6–32 × 8–64";
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        ui.set_lace_unavailable(Some(reason.into()));
        assert_eq!(ui.field_text(LACE), format!("Недоступно: {reason}"));
        // On is listed but disabled; Off stays selectable.
        let enabled = |ui: &AppearanceUi| -> Vec<(String, bool)> {
            let choices = ui.choices(LACE);
            choices
                .iter()
                .map(|c| (c.label.clone(), c.enabled))
                .collect()
        };
        assert_eq!(
            enabled(&ui),
            [("Вимк.".to_string(), true), ("Увімк.".to_string(), false)]
        );
        let on = Choice::new("Увімк.".into(), Value::Lace(true));
        ui.choose(&on);
        assert!(!ui.settings.visuals().lace.enabled);
        ui.set_lace_unavailable(None);
        assert_eq!(ui.field_text(LACE), "Вимк.");
        assert!(enabled(&ui).iter().all(|c| c.1));
        ui.choose(&on);
        assert!(ui.settings.visuals().lace.enabled);
    }
    #[test]
    fn theme_and_machine_changes_keep_the_lace_settings() {
        use crate::visuals::Machine;
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        pick(&mut ui, LACE, "Увімк.");
        pick(&mut ui, LACE_DENSITY, "0.85");
        pick(&mut ui, LACE_SPACING, "3 комірок");
        pick(&mut ui, LACE_SEED, "9");
        let lace = ui.settings.visuals().lace;
        assert!(lace.enabled);
        let other = Theme::ALL
            .into_iter()
            .find(|t| *t != ui.settings.theme)
            .unwrap();
        pick(&mut ui, 0, other.name());
        assert_eq!(ui.settings.visuals().lace, lace);
        pick(&mut ui, PRESET, Preset::Machine(Machine::AtariSt).name());
        assert_eq!(ui.settings.visuals().lace, lace);
        ui.reset();
        assert_eq!(ui.settings.visuals().lace, lace);
    }
    #[test]
    fn terminals_show_visuals_as_window_only() {
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_cell_backend(true);
        assert!(ui.choices(PRESET).iter().all(|c| !c.enabled));
        assert_eq!(ui.field_text(FIRST_EFFECT), "Лише у вікні");
    }
    #[test]
    fn graphics_terminals_keep_the_lace_rows_and_cell_terminals_do_not() {
        let lace_rows = LACE..=LACE_SEED;
        let mut cells = AppearanceUi::new(Appearance::default());
        cells.set_cell_backend(true);
        for row in lace_rows.clone() {
            assert_eq!(cells.field_text(row), "Лише у вікні", "row {row}");
            assert!(cells.choices(row).iter().all(|c| !c.enabled), "row {row}");
        }
        // Kitty terminals draw lace through the shared raster; the effect rows stay gated.
        let mut kitty = AppearanceUi::new(Appearance::default());
        kitty.set_terminal_graphics(true);
        kitty.set_open(true);
        assert_eq!(kitty.field_text(FIRST_EFFECT), "Лише у вікні");
        assert!(kitty.choices(PRESET).iter().all(|c| !c.enabled));
        for row in lace_rows {
            assert_ne!(kitty.field_text(row), "Лише у вікні", "row {row}");
            assert!(kitty.choices(row).iter().any(|c| c.enabled), "row {row}");
        }
        pick(&mut kitty, LACE, "Увімк.");
        assert!(kitty.settings.visuals().lace.enabled);
        assert!(kitty.is_slider(LACE_DENSITY), "Kitty slides the lace rows");
    }
    #[test]
    fn compact_lists_commit_clicked_values_and_outside_clicks_dismiss_only_the_list() {
        let mut ui = AppearanceUi::new(Appearance {
            theme: Theme::C64,
            ..Default::default()
        });
        ui.set_open(true);
        ui.open_dropdown(1, 256, 192, true);
        let d = ui.dropdown.unwrap();
        let choices = ui.choices(1);
        let popup = ui.popup(d, 256, 192, true, &choices);
        let row = popup.row(7, d.first).unwrap();
        ui.click(256, 192, (row.x + 10) as f32, (row.y + 4) as f32, true);
        assert_eq!(ui.settings.framebuffer, Framebuffer::ZxSpectrum);
        assert!(ui.dropdown.is_none());
        ui.open_dropdown(0, 256, 192, true);
        let before = ui.settings.clone();
        // The panel fills this screen's height, so click the strip beside it.
        let p = Panel::new(256, 192, true);
        let outside = (p.rect.x + p.rect.w + 2) as f32;
        assert!(outside < 256.0);
        ui.click(256, 192, outside, 100.0, true);
        assert!(ui.open && ui.dropdown.is_none());
        assert_eq!(ui.settings, before);
        ui.set_open(false);
        ui.set_open(true);
        assert!(ui.dropdown.is_none());
    }
    #[test]
    fn font_size_list_commits_a_valid_native_scale() {
        let mut ui = AppearanceUi::new(Appearance {
            theme: Theme::C64,
            ..Default::default()
        });
        ui.open_dropdown(3, 256, 192, true);
        press(&mut ui, NamedKey::End, true);
        press(&mut ui, NamedKey::Enter, true);
        assert_eq!(ui.settings.pixel_typography.scale_percent(), 800);
        assert!(ui.dropdown.is_none());
    }
    #[test]
    fn the_panel_fits_a_game_boy_screen_and_scrolls_every_page() {
        let (w, h) = (160, 144);
        let p = Panel::new(w, h, true);
        assert!(p.rect.y + p.rect.h <= h && p.rect.x + p.rect.w <= w);
        assert!(p.rows >= 1 && p.rows < ROWS);
        assert!(p.buttons + p.row_h + 4 + 8 <= p.rect.h);
        assert!(
            p.reset().x + p.reset().w < p.done().x,
            "Reset runs into Done"
        );
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        for _ in 0..FIELDS {
            ui.key(&key_input(NamedKey::Tab, false), w, h, true);
            let panel = ui.panel(w, h, true);
            assert!(panel.rect.y + panel.rect.h <= h);
            if !matches!(
                ui.focus,
                ORN_EDIT | ARCHIVE_EDIT | DESIGN_EDIT | SPARK_MOTION
            ) {
                let slot = ui.slot_of(ui.focus).expect("focused field is shown");
                assert!(panel.row(slot).y + panel.row(slot).h <= panel.rect.y + panel.buttons);
            }
        }
    }
    #[test]
    fn the_status_line_stays_inside_the_panel_below_seven_rows() {
        for (w, h, compact, text_h) in [(256, 176, true, 8), (980, 700, false, 16)] {
            let p = Panel::new(w, h, compact);
            let status_bottom = p.buttons + p.row_h + 4 + text_h;
            assert!(status_bottom <= p.rect.h, "{status_bottom} > {}", p.rect.h);
            assert!(p.rect.y + p.rect.h <= h);
        }
    }
    #[test]
    fn compact_panel_controls_fit_the_smallest_canvas_and_share_hit_geometry() {
        for (w, h) in [(256, 176), (256, 192), (320, 200), (640, 350), (720, 400)] {
            let p = Panel::new(w, h, true);
            assert!(p.rect.x + p.rect.w <= w && p.rect.y + p.rect.h <= h);
            for row in 0..p.rows {
                let r = p.row(row);
                assert!(r.x + r.w <= w && r.y + r.h <= h);
                assert_eq!(
                    hit(w, h, (r.x + 4) as f32, (r.y + 4) as f32, true),
                    Some(Hit::Field(row))
                );
                assert_eq!(
                    hit(w, h, (r.x + r.w - 4) as f32, (r.y + 4) as f32, true),
                    Some(Hit::Field(row))
                );
            }
            for (r, action) in [(p.done(), Hit::Close), (p.reset(), Hit::Reset)] {
                assert!(r.x + r.w <= w && r.y + r.h <= h);
                assert_eq!(
                    hit(w, h, (r.x + 4) as f32, (r.y + 4) as f32, true),
                    Some(action)
                );
            }
        }
    }
    #[test]
    fn palette_and_typography_controls_are_independent_and_pixel_sizes_are_integral() {
        let mut ui = AppearanceUi::new(Appearance::default());
        let typography = ui.settings.typography;
        ui.choose(&Choice::new("C64".into(), Value::Theme(Theme::C64)));
        assert_eq!(ui.settings.theme, Theme::C64);
        assert_eq!(ui.settings.typography, typography);
        assert_eq!(ui.settings.editor_typography().family, FontFamily::Bios);
        assert_eq!(ui.settings.editor_typography().size_px, 8);
        ui.zoom(1);
        assert_eq!(ui.settings.editor_typography().scale_percent(), 110);
        assert_eq!(ui.settings.typography, typography);
        assert_eq!(ui.settings.theme, Theme::C64);
    }
    #[test]
    fn keyboard_panel_consumes_text_without_touching_settings() {
        let mut ui = AppearanceUi::new(Appearance::default());
        let expected = ui
            .choices(2)
            .iter()
            .rev()
            .find(|c| c.enabled)
            .unwrap()
            .value;
        ui.open_dropdown(2, 980, 700, false);
        press(&mut ui, NamedKey::End, false);
        press(&mut ui, NamedKey::Enter, false);
        assert!(Value::Font(ui.settings.typography.family) == expected);
        let old = ui.settings.clone();
        ui.key(
            &KeyInput {
                physical: PhysicalKey::Code(KeyCode::KeyA),
                logical: &Key::Character("a".into()),
                text: Some("a"),
                modifiers: ModifiersState::empty(),
            },
            980,
            700,
            false,
        );
        assert_eq!(ui.settings, old);
        assert_eq!(hit(980, 700, 600.0, 700.0, false), Some(Hit::Close));
    }

    #[test]
    fn lace_reset_preserves_ornament_and_motion_but_resets_its_own_fields() {
        let mut ui = AppearanceUi::new(Appearance::default());
        let lace = &mut ui
            .settings
            .visuals
            .get_or_insert_with(Visuals::default)
            .lace;
        lace.enabled = true;
        lace.density = 0.9;
        lace.spacing = 3;
        lace.styles.vine.on = true;
        lace.styles.vine.mix = 0.75;
        lace.styles.grow = true;
        lace.styles.caret_sparks = true;
        lace.styles.dividers = true;
        lace.styles.flourishes = true;
        let mut expected = lace.styles;
        expected.dividers = false;
        expected.flourishes = false;
        ui.focus = LACE;
        ui.reset();
        let lace = ui.settings.visuals().lace;
        assert_eq!(lace.styles, expected);
        assert!(lace.enabled);
        assert_eq!((lace.density, lace.spacing), (0.6, 1));
    }
    #[test]
    fn background_controls_preview_save_and_reset_independently() {
        let mut ui = AppearanceUi::new(Appearance::default());
        pick(&mut ui, BACKGROUND_MODE, "Північне сяйво");
        pick(&mut ui, BACKGROUND_STRENGTH, "50%");
        pick(&mut ui, BACKGROUND_SPEED, "20%");
        let v = ui.settings.visuals();
        assert_eq!(
            v.background,
            crate::visuals::Background {
                mode: crate::visuals::BackgroundMode::Aurora,
                strength: 50,
                speed: 20
            }
        );
        assert!(v.animated());
        ui.reset();
        assert_eq!(ui.settings.visuals().background, Default::default());
        assert_eq!(ui.settings.visuals().effects, v.effects);
        assert_eq!(ui.settings.visuals().lace, v.lace);
        assert!(window_only(BACKGROUND_MODE, false, true));
    }
}
