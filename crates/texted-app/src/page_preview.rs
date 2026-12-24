//! Per-document paginated preview. Physical layout is cached independently of
//! the viewing transform; paragraph-role actions use the buffer command queue.
use crate::page_worker::{Key as LayoutKey, Worker};
use crate::{
    appearance::{FontFamily, Typography},
    appearance_ui::Rect,
    dropdown::{Dropdown, Popup},
    graphics::{draw_box, draw_rect, CachedGlyph, DrawList, FontEngine},
    initials,
    input::KeyInput,
    page_decoration,
    publication::{FrameStyle, InitialArt, InitialPalette, InitialPattern},
};
use std::{collections::VecDeque, sync::Arc};
use texted_buffer::{
    paragraphs::{ParagraphRole, ParagraphStyle},
    BufferSnapshot,
};
use texted_layout::page::{self, PageScene, PageSpec};
use winit::keyboard::{Key, NamedKey};

const PAPER: u32 = 0xfffdf6;
const INK: u32 = 0x292821;
const DECOR: u32 = 0x65725a;
const CONTROLS: usize = 30;
const CONTROL_ORDER: [usize; CONTROLS] = [
    19, 14, 25, 26, 27, 28, 29, 22, 23, 24, 20, 21, 15, 6, 7, 8, 5, 0, 1, 2, 3, 9, 4, 10, 11, 12,
    13, 16, 17, 18,
];
const KEPT_PAGES: usize = 6;

pub(crate) enum Action {
    None,
    Close,
    SetParagraphStyle {
        document: u64,
        revision: u64,
        scalar: usize,
        style: Option<ParagraphStyle>,
    },
    History {
        redo: bool,
    },
    SaveComposition {
        settings: crate::publication::Settings,
        name: String,
    },
    Jump {
        document: u64,
        revision: u64,
        scalar: usize,
    },
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Zoom {
    #[default]
    Fit,
    Width,
}
#[derive(Clone, Copy)]
struct Transform {
    at: [f32; 2],
    scale: f32,
    clip: [f32; 4],
}
impl Transform {
    fn rect(self, r: page::Rect) -> [f32; 4] {
        [
            self.at[0] + r.x * self.scale,
            self.at[1] + r.y * self.scale,
            r.w * self.scale,
            r.h * self.scale,
        ]
    }
    fn point(self, x: f32, y: f32) -> Option<[f32; 2]> {
        (x >= self.clip[0] && x < self.clip[2] && y >= self.clip[1] && y < self.clip[3])
            .then_some([(x - self.at[0]) / self.scale, (y - self.at[1]) / self.scale])
    }
}
struct Geometry {
    controls: Vec<Rect>,
    area: Rect,
    footer: usize,
    detail: Option<Rect>,
}
impl Geometry {
    fn new(w: usize, h: usize, manuscript: bool) -> Self {
        let order: Vec<_> = CONTROL_ORDER
            .into_iter()
            .filter(|f| manuscript || *f < 16 || *f >= 19)
            .collect();
        let count = order.len();
        if (w < 400 || h < 260 || 40 + count.div_ceil((w / 144).max(1)) * 28 > h)
            && w >= 240
            && h >= 176
        {
            let columns = (w / 80).clamp(4, CONTROLS);
            let step = if count > 28 { 18 } else { 20 };
            let cell = w.saturating_sub(16) / columns;
            let mut controls = vec![
                Rect {
                    x: 0,
                    y: 0,
                    w: 0,
                    h: 0
                };
                CONTROLS
            ];
            for (slot, field) in order.iter().copied().enumerate() {
                controls[field] = Rect {
                    x: 8 + slot % columns * cell,
                    y: 32 + slot / columns * step,
                    w: cell.saturating_sub(4),
                    h: step - 4,
                };
            }
            let top = 40 + count.div_ceil(columns) * step;
            let footer = h.saturating_sub(40).max(top).min(h);
            return Self {
                controls,
                area: Rect {
                    x: 8,
                    y: top,
                    w: w.saturating_sub(16),
                    h: footer.saturating_sub(top + 8),
                },
                footer,
                detail: None,
            };
        }
        if w < 400 || h < 260 {
            let mut controls = vec![
                Rect {
                    x: 0,
                    y: 0,
                    w: 0,
                    h: 0
                };
                CONTROLS
            ];
            controls[6] = Rect {
                x: 8,
                y: 34,
                w: 128.min(w.saturating_sub(16)),
                h: 24,
            };
            controls[9] = Rect {
                x: 8,
                y: 62,
                w: 128.min(w.saturating_sub(16)),
                h: 24,
            };
            return Self {
                controls,
                area: Rect {
                    x: 8,
                    y: 98,
                    w: w.saturating_sub(16),
                    h: 0,
                },
                footer: h.saturating_sub(40),
                detail: None,
            };
        }
        let columns = (w / 144).clamp(1, CONTROLS);
        let rows = count.div_ceil(columns);
        let step = 28;
        let mut controls = vec![
            Rect {
                x: 0,
                y: 0,
                w: 0,
                h: 0
            };
            CONTROLS
        ];
        for (slot, field) in order.iter().copied().enumerate() {
            controls[field] = Rect {
                x: 8 + (slot % columns) * w.saturating_sub(16) / columns,
                y: 32 + (slot / columns) * step,
                w: (w.saturating_sub(16) / columns).saturating_sub(4),
                h: 24,
            };
        }
        let top = (40 + rows * step).min(h);
        let footer = h.saturating_sub(40).max(top).min(h);
        let side = if w >= 900 && footer.saturating_sub(top) >= 300 {
            188
        } else {
            0
        };
        Self {
            controls,
            area: Rect {
                x: 8,
                y: top,
                w: w.saturating_sub(16 + side),
                h: footer.saturating_sub(top + 8),
            },
            detail: (side > 0).then_some(Rect {
                x: w.saturating_sub(side),
                y: top,
                w: side.saturating_sub(8),
                h: 284,
            }),
            footer,
        }
    }
    fn transform(&self, zoom: Zoom, scroll: f32) -> Transform {
        let width = self.area.w as f32 / page::A4[0];
        let scale = match zoom {
            Zoom::Fit => width.min(self.area.h as f32 / page::A4[1]),
            Zoom::Width => width,
        }
        .max(0.01);
        let max_scroll = (page::A4[1] * scale - self.area.h as f32).max(0.0);
        Transform {
            at: [
                self.area.x as f32 + (self.area.w as f32 - page::A4[0] * scale) / 2.0,
                self.area.y as f32 - scroll.clamp(0.0, max_scroll),
            ],
            scale,
            clip: [
                self.area.x as f32,
                self.area.y as f32,
                (self.area.x + self.area.w) as f32,
                (self.area.y + self.area.h) as f32,
            ],
        }
    }
}
struct Cached {
    key: LayoutKey,
    index: usize,
    scene: Arc<PageScene>,
    font: FontEngine,
    decoration: page_decoration::Cached,
    frame_style: FrameStyle,
    frame_enabled: bool,
    initial_art: Vec<CachedInitial>,
    recipe: InitialArt,
    manuscript_scale: u32,
    full_initial: Option<InitialLayers>,
    vector_text: Vec<Option<(page::Rect, Arc<CachedGlyph>)>>,
}
type InitialLayers = Vec<(u32, Arc<CachedGlyph>)>;
type CachedInitial = (usize, InitialLayers);
struct ParagraphTarget {
    document: u64,
    revision: u64,
    scalar: usize,
    id: Option<u64>,
    style: Option<ParagraphStyle>,
    range: Option<std::ops::Range<usize>>,
    label: String,
}
#[derive(Default)]
pub(crate) struct PagePreview {
    pub open: bool,
    spec: PageSpec,
    recipe: InitialArt,
    frame_style: FrameStyle,
    family: Option<FontFamily>,
    saved_styles: Vec<crate::publication_styles::Style>,
    style_message: Option<String>,
    zoom: Zoom,
    scroll: f32,
    focus: usize,
    selector: Option<Dropdown>,
    target: Option<ParagraphTarget>,
    target_snapshot: Option<BufferSnapshot>,
    pending_action: Option<Action>,
    viewport: (usize, usize),
    cached: Option<Cached>,
    transform: Option<Transform>,
    ui_font: Option<FontEngine>,
    wake: Option<crate::Wake>,
    worker: Option<Worker>,
    layout_key: Option<LayoutKey>,
    requested: Option<(LayoutKey, usize)>,
    checkpoints: Vec<page::PageCursor>,
    scenes: VecDeque<(usize, Arc<PageScene>)>,
    index: usize,
    last: Option<usize>,
    seek_scalar: Option<usize>,
    error: Option<String>,
}
impl PagePreview {
    pub fn new(wake: crate::Wake) -> Self {
        Self {
            wake: Some(wake),
            ..Default::default()
        }
    }
    fn geometry(&self, size: (usize, usize)) -> Geometry {
        Geometry::new(
            size.0,
            size.1,
            self.recipe.pattern == InitialPattern::Manuscript && !self.spec.vector,
        )
    }
    pub fn settings(&self) -> crate::publication::Settings {
        crate::publication::Settings {
            initial_art: self.recipe,
            frame_style: self.frame_style,
            ..crate::publication::Settings::new(self.spec, self.family)
        }
    }
    pub fn restore(&mut self, settings: crate::publication::Settings) {
        self.close();
        self.spec = settings.spec();
        self.family = settings.font;
        self.recipe = settings.initial_art;
        self.frame_style = settings.frame_style;
        self.layout_key = None;
        self.selector = None;
    }
    pub fn style_status(&mut self, message: String) {
        self.style_message = Some(message);
    }
    pub fn set_styles(&mut self, styles: &[crate::publication_styles::Style]) {
        self.saved_styles = styles.iter().filter(|s| !s.builtin).cloned().collect();
        // A refreshed library must not change the meaning of an open selector index.
        if self.selector.is_some_and(|s| s.field == 14) {
            self.selector = None;
        }
    }
    fn styles(&self) -> Vec<crate::publication_styles::Style> {
        crate::publication_styles::builtins()
            .into_iter()
            .chain(self.saved_styles.iter().cloned())
            .collect()
    }
    fn matched_style(&self) -> Option<crate::publication_styles::Style> {
        self.styles()
            .into_iter()
            .find(|s| s.settings == self.settings())
    }
    fn apply_style(&mut self, settings: crate::publication::Settings) {
        self.spec = settings.spec();
        self.family = settings.font;
        self.recipe = settings.initial_art;
        self.frame_style = settings.frame_style;
        self.scroll = 0.0;
        self.index = 0;
        self.transform = None;
    }
    pub fn close(&mut self) {
        self.target = None;
        self.target_snapshot = None;
        self.pending_action = None;
        self.open = false;
        self.transform = None;
        self.selector = None;
        self.worker = None;
        self.requested = None;
        self.error = None;
    }
    pub fn toggle(&mut self) {
        if self.open {
            self.close();
            return;
        }
        self.open = true;
        self.focus = 19;
        self.scroll = 0.0;
        self.transform = None;
    }
    fn typography_values(&self, field: usize) -> Vec<u16> {
        let (mut values, current) = if field == 25 {
            (
                vec![120, 140, 150, 160, 180, 200],
                self.spec.typography.leading_percent,
            )
        } else {
            (
                vec![0, 35, 70, 100, 140, 200],
                self.spec.typography.paragraph_gap_percent,
            )
        };
        if !values.contains(&current) {
            values.push(current);
            values.sort_unstable();
        }
        values
    }
    fn selector_options(&self, field: usize) -> Vec<String> {
        match field {
            25 => self
                .typography_values(field)
                .into_iter()
                .map(|v| format!("Висота рядка {v}%"))
                .collect(),
            26 => self
                .typography_values(field)
                .into_iter()
                .map(|v| format!("Інтервал абзаців {v}%"))
                .collect(),
            27 => (0..=4)
                .map(|v| format!("Відступ першого рядка {v} em"))
                .collect(),
            28 | 29 if self.spec.vector => {
                ["Вимк.", "Увімк."].into_iter().map(str::to_owned).collect()
            }
            28 | 29 => Vec::new(),
            22 => ["Автоматично", "Основний текст", "Заголовок", "Розділ"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            23 => ["Без розриву", "Нова сторінка"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            20 => crate::publication::Opening::ALL
                .into_iter()
                .map(|v| v.name().into())
                .collect(),
            21 => ["Вимк.", "Кінцівка"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            19 => crate::publication::RenderMode::ALL
                .into_iter()
                .map(|v| v.name().into())
                .collect(),
            2 if self.spec.vector => vec![crate::publication_vector::FONT_NAME.into()],
            16 => crate::publication::PixelGrid::ALL
                .into_iter()
                .map(|v| v.name().into())
                .collect(),
            17 => crate::publication::PixelDetail::ALL
                .into_iter()
                .map(|v| v.name().into())
                .collect(),
            18 => ["Вимк.", "Ледь помітно", "Помірно", "Виразно"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            14 => std::iter::once("Власні налаштування".into())
                .chain(self.styles().into_iter().map(|s| s.name))
                .collect(),
            0 => (0..=9).map(|i| format!("{} мм", 18 + i * 2)).collect(),
            1 => (8..=20).map(|n| format!("{n} пт")).collect(),
            2 => FontFamily::ALL
                .iter()
                .map(|f| f.name().to_string())
                .collect(),
            3 => ["Вимк.", "2 рядки", "3 рядки", "4 рядки"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            4 => std::iter::once("Вимк.".to_owned())
                .chain(FrameStyle::ALL.into_iter().map(|v| v.name().to_owned()))
                .collect(),
            5 => ["Уся сторінка", "За шириною"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            13 => ["Вимк.", "Після початку"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            9 => ["Перший абзац", "Кожний абзац"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            10 => InitialPattern::ALL
                .into_iter()
                .map(|v| v.name().to_owned())
                .collect(),
            11 => InitialPalette::ALL
                .into_iter()
                .map(|v| v.name().to_owned())
                .collect(),
            _ => Vec::new(),
        }
    }
    fn selector_selected(&self, field: usize) -> usize {
        match field {
            25 => self
                .typography_values(field)
                .iter()
                .position(|v| *v == self.spec.typography.leading_percent)
                .unwrap_or(0),
            26 => self
                .typography_values(field)
                .iter()
                .position(|v| *v == self.spec.typography.paragraph_gap_percent)
                .unwrap_or(0),
            27 => usize::from(self.spec.typography.indent_em),
            28 => usize::from(self.spec.typography.kerning),
            29 => usize::from(self.spec.typography.ligatures),
            22 => self
                .target
                .as_ref()
                .and_then(|t| t.style)
                .map_or(0, |s| match s.role {
                    ParagraphRole::Body => 1,
                    ParagraphRole::Heading => 2,
                    ParagraphRole::Section => 3,
                }),
            23 => usize::from(
                self.target
                    .as_ref()
                    .and_then(|t| t.style)
                    .is_some_and(|s| s.new_page),
            ),
            20 => crate::publication::Opening::ALL
                .iter()
                .position(|v| *v == self.spec.opening)
                .unwrap_or(0),
            21 => usize::from(self.spec.closing_ornament),
            19 => usize::from(!self.spec.vector),
            2 if self.spec.vector => 0,
            16 => crate::publication::PixelGrid::ALL
                .iter()
                .position(|v| *v == self.recipe.pixels.grid)
                .unwrap_or(1),
            17 => crate::publication::PixelDetail::ALL
                .iter()
                .position(|v| *v == self.recipe.pixels.detail)
                .unwrap_or(1),
            18 => [0, 25, 50, 100]
                .iter()
                .position(|v| *v == self.recipe.pixels.dither)
                .unwrap_or(1),
            14 => self
                .styles()
                .iter()
                .position(|s| s.settings == self.settings())
                .map_or(0, |i| i + 1),
            0 => usize::from(self.spec.margin_mm.saturating_sub(18) / 2).min(9),
            1 => usize::from(self.spec.font_points.saturating_sub(8)).min(12),
            2 => FontFamily::ALL
                .iter()
                .position(|f| Some(*f) == self.family)
                .unwrap_or(0),
            3 => [0, 2, 3, 4]
                .iter()
                .position(|n| *n == self.spec.initial_lines)
                .unwrap_or(0),
            4 => {
                if self.spec.border {
                    FrameStyle::ALL
                        .iter()
                        .position(|v| *v == self.frame_style)
                        .unwrap_or(0)
                        + 1
                } else {
                    0
                }
            }
            5 => usize::from(self.zoom == Zoom::Width),
            13 => usize::from(self.spec.opening_divider),
            9 => usize::from(self.spec.initial_every_paragraph),
            10 => InitialPattern::ALL
                .iter()
                .position(|v| *v == self.recipe.pattern)
                .unwrap_or(0),
            11 => InitialPalette::ALL
                .iter()
                .position(|v| *v == self.recipe.palette)
                .unwrap_or(0),
            _ => 0,
        }
    }
    fn apply_selection(&mut self, field: usize, selected: usize) {
        self.style_message = None;
        match field {
            25 => {
                if let Some(value) = self.typography_values(field).get(selected) {
                    self.spec.typography.leading_percent = *value;
                }
            }
            26 => {
                if let Some(value) = self.typography_values(field).get(selected) {
                    self.spec.typography.paragraph_gap_percent = *value;
                }
            }
            27 => self.spec.typography.indent_em = selected.min(4) as u8,
            28 => self.spec.typography.kerning = selected != 0,
            29 => self.spec.typography.ligatures = selected != 0,
            22 | 23 => {
                let previous = self.target.as_ref().and_then(|t| t.style);
                let style = if field == 22 {
                    let role = [
                        ParagraphRole::Body,
                        ParagraphRole::Heading,
                        ParagraphRole::Section,
                    ];
                    selected
                        .checked_sub(1)
                        .and_then(|i| role.get(i))
                        .map(|role| ParagraphStyle {
                            role: *role,
                            new_page: if previous.is_some_and(|p| p.role == *role) {
                                previous.unwrap().new_page
                            } else {
                                *role == ParagraphRole::Section
                            },
                            seed: previous.and_then(|p| p.seed),
                        })
                } else {
                    Some(ParagraphStyle {
                        new_page: selected != 0,
                        ..previous.unwrap_or(ParagraphStyle {
                            role: ParagraphRole::Body,
                            new_page: false,
                            seed: None,
                        })
                    })
                };
                self.pending_action = Some(self.paragraph_action(style));
            }
            20 => self.spec.opening = crate::publication::Opening::ALL[selected.min(3)],
            21 => self.spec.closing_ornament = selected != 0,
            19 => self.spec.vector = selected == 0,
            14 => {
                if let Some(style) = selected
                    .checked_sub(1)
                    .and_then(|i| self.styles().get(i).cloned())
                {
                    self.apply_style(style.settings);
                }
            }
            0 => self.spec.margin_mm = 18 + selected.min(9) as u16 * 2,
            1 => self.spec.font_points = 8 + selected.min(12) as u16,
            2 => {
                if !self.spec.vector {
                    self.family = FontFamily::ALL.get(selected).copied();
                }
            }
            3 => self.spec.initial_lines = [0, 2, 3, 4][selected.min(3)],
            4 => {
                self.spec.border = selected != 0;
                if selected > 0 {
                    self.frame_style =
                        FrameStyle::ALL[(selected - 1).min(FrameStyle::ALL.len() - 1)];
                }
            }
            5 => {
                self.zoom = if selected == 0 {
                    Zoom::Fit
                } else {
                    Zoom::Width
                };
                self.scroll = 0.0;
            }
            13 => self.spec.opening_divider = selected != 0,
            9 => self.spec.initial_every_paragraph = selected != 0,
            10 => {
                self.recipe.pattern =
                    InitialPattern::ALL[selected.min(InitialPattern::ALL.len() - 1)]
            }
            11 => {
                self.recipe.palette =
                    InitialPalette::ALL[selected.min(InitialPalette::ALL.len() - 1)]
            }
            16 => self.recipe.pixels.grid = crate::publication::PixelGrid::ALL[selected.min(2)],
            17 => self.recipe.pixels.detail = crate::publication::PixelDetail::ALL[selected.min(2)],
            18 => self.recipe.pixels.dither = [0, 25, 50, 100][selected.min(3)],
            _ => return,
        }
        self.selector = None;
        self.focus = field;
        self.transform = None;
    }
    fn paragraph_action(&self, style: Option<ParagraphStyle>) -> Action {
        self.target
            .as_ref()
            .map_or(Action::None, |t| Action::SetParagraphStyle {
                document: t.document,
                revision: t.revision,
                scalar: t.scalar,
                style,
            })
    }
    fn select_paragraph(&mut self, document: u64, snapshot: &BufferSnapshot, scalar: usize) {
        let mark = snapshot
            .paragraphs
            .iter()
            .find(|p| p.range.contains(&scalar));
        self.target = Some(ParagraphTarget {
            document,
            revision: snapshot.revision,
            scalar,
            id: mark.map(|p| p.id),
            style: mark.map(|p| p.style),
            range: mark.map(|p| p.range.clone()),
            label: snapshot
                .content
                .line(
                    snapshot
                        .content
                        .char_to_line(scalar.min(snapshot.content.len_chars())),
                )
                .chars()
                .take(32)
                .filter(|c| !matches!(c, '\r' | '\n'))
                .collect(),
        });
    }
    fn selector_popup(&self, size: (usize, usize), geometry: &Geometry, field: usize) -> Popup {
        let options = self.selector_options(field);
        let label_width = options.iter().map(String::len).max().unwrap_or(0) * 8;
        Popup::new(
            geometry.controls[field],
            size,
            size.0 < 400 || size.1 < 260,
            options.len(),
            label_width,
        )
    }
    fn open_selector(&mut self, field: usize, size: (usize, usize)) {
        let geometry = self.geometry(size);
        let options = self.selector_options(field);
        if options.is_empty() {
            return;
        }
        let popup = self.selector_popup(size, &geometry, field);
        let mut selector = Dropdown::new(field, self.selector_selected(field));
        selector.reveal(popup.visible, options.len());
        self.selector = Some(selector);
        self.focus = field;
    }
    fn activate(&mut self, field: usize, size: (usize, usize)) -> Action {
        match field {
            24 => {
                let style = self
                    .target
                    .as_ref()
                    .and_then(|t| t.style)
                    .filter(|s| s.role == ParagraphRole::Section);
                style.map_or(Action::None, |s| {
                    self.paragraph_action(Some(ParagraphStyle {
                        seed: Some(s.seed.unwrap_or(0).wrapping_add(1)),
                        ..s
                    }))
                })
            }
            15 => {
                self.selector = None;
                let name = self
                    .matched_style()
                    .filter(|s| !s.builtin)
                    .map(|s| s.name)
                    .unwrap_or_default();
                Action::SaveComposition {
                    settings: self.settings(),
                    name,
                }
            }
            12 => {
                self.recipe.seed = self.recipe.seed.wrapping_add(1);
                self.selector = None;
                self.focus = 12;
                self.transform = None;
                Action::None
            }
            6 => Action::Close,
            7 => {
                self.turn(-1);
                Action::None
            }
            8 => {
                self.turn(1);
                Action::None
            }
            _ => {
                self.open_selector(field, size);
                Action::None
            }
        }
    }
    fn paint_selector(
        selector: Dropdown,
        options: &[String],
        popup: &Popup,
        draws: &mut DrawList,
        size: (usize, usize),
        font: &mut FontEngine,
    ) {
        draw_box(
            draws,
            size.0,
            size.1,
            popup.rect.x,
            popup.rect.y,
            popup.rect.w,
            popup.rect.h,
            0x202624,
            0xa0b788,
        );
        for (index, label) in options
            .iter()
            .enumerate()
            .take((selector.first + popup.visible).min(options.len()))
            .skip(selector.first)
        {
            let Some(row) = popup.row(index, selector.first) else {
                continue;
            };
            let selected = index == selector.highlighted;
            draw_rect(
                draws,
                size.0,
                size.1,
                row.x,
                row.y,
                row.w,
                row.h,
                if selected { 0x596b5b } else { 0x202624 },
            );
            font.draw_string(
                draws,
                (row.x + row.w).min(size.0),
                size.1,
                row.x + 4,
                row.y + (row.h.saturating_sub(16)) / 2,
                label,
                0xf0eee5,
            );
        }
    }
    fn paint_detail(
        draws: &mut DrawList,
        size: (usize, usize),
        rect: Rect,
        ui: &mut FontEngine,
        cached: &Cached,
    ) {
        draw_box(
            draws, size.0, size.1, rect.x, rect.y, rect.w, rect.h, 0x343a38, 0x59635d,
        );
        ui.draw_string(
            draws,
            size.0,
            size.1,
            rect.x + 8,
            rect.y + 8,
            "Деталі буквиці",
            0xf0eee5,
        );
        let paper = [
            rect.x as f32 + 8.0,
            rect.y as f32 + 32.0,
            rect.w as f32 - 16.0,
            176.0,
        ];
        let clip = [paper[0], paper[1], paper[0] + paper[2], paper[1] + paper[3]];
        draws.push_within(paper, clip, PAPER, None);
        if let Some(layers) = cached
            .full_initial
            .as_ref()
            .or_else(|| cached.initial_art.first().map(|(_, layers)| layers))
        {
            if let Some((_, glyph)) = layers.first() {
                let scale = ((paper[2] - 16.0) / glyph.width as f32)
                    .min((paper[3] - 16.0) / glyph.height as f32);
                let (w, h) = (glyph.width as f32 * scale, glyph.height as f32 * scale);
                let at = [
                    paper[0] + (paper[2] - w) / 2.0,
                    paper[1] + (paper[3] - h) / 2.0,
                    w,
                    h,
                ];
                for (color, glyph) in layers {
                    draws.push_within(at, clip, *color, Some(glyph.clone()));
                }
            }
        } else {
            ui.draw_string(
                draws,
                size.0,
                size.1,
                rect.x + 16,
                rect.y + 104,
                "Тут немає буквиці",
                INK,
            );
        }
        for (row, text) in [
            cached.recipe.pattern.name().to_string(),
            cached.recipe.palette.name().to_string(),
            format!("Варіант {}", cached.recipe.seed),
        ]
        .iter()
        .enumerate()
        {
            ui.draw_string(
                draws,
                (rect.x + rect.w - 4).min(size.0),
                size.1,
                rect.x + 8,
                rect.y + 220 + row * 18,
                text,
                0xf0eee5,
            );
        }
    }
    fn turn(&mut self, delta: isize) {
        let index = self.index.saturating_add_signed(delta);
        if index < self.checkpoints.len() && index != self.index {
            self.index = index;
            self.scroll = 0.0;
            self.transform = None;
        }
    }
    fn advance_focus(&mut self, backwards: bool) {
        let order: Vec<_> = CONTROL_ORDER
            .into_iter()
            .filter(|f| {
                (self.recipe.pattern == InitialPattern::Manuscript && !self.spec.vector)
                    || *f < 16
                    || *f >= 19
            })
            .collect();
        let slot = order.iter().position(|f| *f == self.focus).unwrap_or(0);
        self.focus = order[(slot + if backwards { order.len() - 1 } else { 1 }) % order.len()];
    }
    pub fn key(&mut self, input: &KeyInput<'_>) -> Action {
        if let Some(mut selector) = self.selector {
            let options = self.selector_options(selector.field);
            let geometry = self.geometry(self.viewport);
            let popup = self.selector_popup(self.viewport, &geometry, selector.field);
            match input.logical {
                Key::Named(NamedKey::Escape) => self.selector = None,
                Key::Named(NamedKey::Enter) => {
                    self.apply_selection(selector.field, selector.highlighted);
                }
                Key::Named(NamedKey::Tab) => {
                    self.selector = None;
                    self.advance_focus(input.modifiers.shift_key());
                }
                Key::Named(NamedKey::Home) => {
                    selector.highlighted = 0;
                    selector.reveal(popup.visible, options.len());
                    self.selector = Some(selector);
                }
                Key::Named(NamedKey::End) => {
                    selector.highlighted = options.len() - 1;
                    selector.reveal(popup.visible, options.len());
                    self.selector = Some(selector);
                }
                Key::Named(NamedKey::ArrowUp | NamedKey::ArrowLeft) => {
                    selector.navigate(-1, &vec![true; options.len()]);
                    selector.reveal(popup.visible, options.len());
                    self.selector = Some(selector);
                }
                Key::Named(NamedKey::ArrowDown | NamedKey::ArrowRight) => {
                    selector.navigate(1, &vec![true; options.len()]);
                    selector.reveal(popup.visible, options.len());
                    self.selector = Some(selector);
                }
                _ => self.selector = Some(selector),
            }
            return self.pending_action.take().unwrap_or(Action::None);
        }
        match crate::input::decode(input, Default::default()) {
            Some(crate::input::Intent::Edit(crate::commands::EditorCommand::Undo)) => {
                return Action::History { redo: false }
            }
            Some(crate::input::Intent::Edit(crate::commands::EditorCommand::Redo)) => {
                return Action::History { redo: true }
            }
            _ => {}
        }
        if input.modifiers.super_key() || input.modifiers.control_key() || input.modifiers.alt_key()
        {
            return Action::None;
        }
        match input.logical {
            Key::Named(NamedKey::Escape) => Action::Close,
            Key::Named(NamedKey::Tab) => {
                self.advance_focus(input.modifiers.shift_key());
                Action::None
            }
            Key::Named(NamedKey::Enter) => self.activate(self.focus, self.viewport),
            Key::Named(NamedKey::ArrowUp) => {
                self.wheel(-120.0);
                Action::None
            }
            Key::Named(NamedKey::ArrowDown) => {
                self.wheel(120.0);
                Action::None
            }
            Key::Named(NamedKey::PageUp) => {
                self.turn(-1);
                Action::None
            }
            Key::Named(NamedKey::PageDown) => {
                self.turn(1);
                Action::None
            }
            Key::Character(s) if s.eq_ignore_ascii_case("z") => {
                self.apply_selection(5, usize::from(self.zoom == Zoom::Fit));
                Action::None
            }
            _ => Action::None,
        }
    }
    pub fn wheel(&mut self, delta: f32) {
        if !delta.is_finite() || delta == 0.0 {
            return;
        }
        if let Some(mut selector) = self.selector {
            let geometry = self.geometry(self.viewport);
            let popup = self.selector_popup(self.viewport, &geometry, selector.field);
            let options = self.selector_options(selector.field);
            selector.wheel(f64::from(delta.signum()), popup.visible, options.len());
            selector.highlighted = selector
                .highlighted
                .clamp(selector.first, selector.first + popup.visible - 1)
                .min(options.len() - 1);
            self.selector = Some(selector);
            return;
        }
        if self.zoom == Zoom::Width {
            self.scroll = (self.scroll + delta).max(0.0);
        }
    }
    #[cfg(test)]
    pub fn click(&mut self, size: (usize, usize), x: f32, y: f32) -> Action {
        self.click_select(size, x, y, false)
    }
    pub fn click_select(&mut self, size: (usize, usize), x: f32, y: f32, select: bool) -> Action {
        let geometry = self.geometry(size);
        if let Some(selector) = self.selector {
            let popup = self.selector_popup(size, &geometry, selector.field);
            let options = self.selector_options(selector.field);
            if let Some(selected) = popup.item_at(x, y, selector.first, options.len()) {
                self.apply_selection(selector.field, selected);
                return self.pending_action.take().unwrap_or(Action::None);
            }
            if popup.rect.contains(x, y) {
                return Action::None;
            }
            self.selector = None;
            if let Some(i) = geometry.controls.iter().position(|r| r.contains(x, y)) {
                self.focus = i;
                return self.activate(i, size);
            }
            return Action::None;
        }
        if let Some(i) = geometry.controls.iter().position(|r| r.contains(x, y)) {
            self.focus = i;
            return self.activate(i, size);
        }
        if let (Some(cached), Some(transform)) = (&self.cached, self.transform) {
            if let Some(scalar) = transform.point(x, y).and_then(|p| cached.scene.hit(p)) {
                if select {
                    let document = cached.key.0;
                    if let Some(snapshot) = self.target_snapshot.clone() {
                        self.select_paragraph(document, &snapshot, scalar);
                    }
                    return Action::None;
                }
                return Action::Jump {
                    document: cached.key.0,
                    revision: cached.key.1,
                    scalar,
                };
            }
        }
        Action::None
    }
    fn prepare(&mut self, document: u64, snapshot: &BufferSnapshot, family: FontFamily) {
        let same_source = self
            .target_snapshot
            .as_ref()
            .is_some_and(|s| s.content.is_instance(&snapshot.content));
        let at = self
            .target
            .as_ref()
            .filter(|t| t.document == document)
            .and_then(|t| {
                t.id.and_then(|id| {
                    snapshot
                        .paragraphs
                        .iter()
                        .find(|p| p.id == id)
                        .map(|p| p.range.start)
                })
                .or_else(|| same_source.then_some(t.scalar))
            })
            .unwrap_or_else(|| snapshot.content.byte_to_char(snapshot.cursor_offset));
        self.select_paragraph(document, snapshot, at);
        self.target_snapshot = Some(snapshot.clone());
        let family = self.family.unwrap_or(family);
        self.family = Some(family);
        let manuscript_scale = if self.spec.vector {
            ((f32::from(self.spec.font_points)
                * self
                    .geometry(self.viewport)
                    .transform(self.zoom, self.scroll)
                    .scale
                * 2.0)
                .ceil() as u32)
                .clamp(16, 128)
                .next_power_of_two()
        } else if self.recipe.pattern == InitialPattern::Manuscript {
            let pixels = f32::from(self.spec.font_points)
                * f32::from(self.spec.initial_lines)
                * 1.5
                * self
                    .geometry(self.viewport)
                    .transform(self.zoom, self.scroll)
                    .scale;
            [1, 2, 4, 8]
                .into_iter()
                .filter(|s| {
                    *s <= self.recipe.pixels.grid.scale()
                        && u32::from(family.cell().1) * s <= pixels.max(1.0) as u32
                })
                .max()
                .unwrap_or(1)
        } else {
            8
        };
        // Border visibility is a paint choice; it does not change text composition.
        let layout_spec = PageSpec {
            border: true,
            ..self.spec
        };
        let key = (document, snapshot.revision, layout_spec, family);
        if self.layout_key != Some(key) {
            self.seek_scalar = self
                .layout_key
                .filter(|old| old.0 == document)
                .and_then(|old| {
                    if same_source && old.1 != snapshot.revision {
                        self.target.as_ref().map(|t| t.scalar)
                    } else {
                        self.cached
                            .as_ref()
                            .and_then(|c| c.scene.glyphs.first().map(|g| g.source.start))
                    }
                });
            self.layout_key = Some(key);
            self.cached = None;
            self.transform = None;
            self.scenes.clear();
            self.checkpoints = vec![page::PageCursor::default()];
            self.index = 0;
            self.scroll = 0.0;
            self.last = None;
            self.error = None;
        }
        if let Some(done) = self.worker.as_ref().and_then(Worker::poll) {
            if done.key == key {
                if let Some(next) = done.scene.next {
                    if self.checkpoints.len() == done.index + 1 {
                        self.checkpoints.push(next);
                    }
                } else {
                    self.last = Some(done.index);
                }
                if let Some(at) = self.seek_scalar {
                    if done.scene.next.is_some_and(|next| next.scalar <= at) {
                        self.index = done.index + 1;
                        self.scroll = 0.0;
                    } else {
                        self.seek_scalar = None;
                    }
                }
                self.scenes.retain(|(index, _)| *index != done.index);
                self.scenes.push_back((done.index, done.scene));
                while self.scenes.len() > KEPT_PAGES {
                    self.scenes.pop_front();
                }
            }
            self.requested = None;
        }
        if self.cached.as_ref().is_some_and(|c| {
            c.key == key
                && c.index == self.index
                && c.recipe == self.recipe
                && c.frame_style == self.frame_style
                && c.frame_enabled == self.spec.border
                && c.manuscript_scale == manuscript_scale
        }) {
            return;
        }
        self.cached = None;
        self.transform = None;
        let Some(scene) = self
            .scenes
            .iter()
            .find(|(index, _)| *index == self.index)
            .map(|(_, scene)| scene.clone())
        else {
            if self.requested != Some((key, self.index)) && self.error.is_none() {
                if self.worker.is_none() {
                    match Worker::new(self.wake.clone().unwrap_or_else(|| Arc::new(|| {}))) {
                        Ok(worker) => self.worker = Some(worker),
                        Err(error) => {
                            self.error = Some(error);
                            return;
                        }
                    }
                }
                self.worker.as_ref().unwrap().request(
                    key,
                    self.index,
                    self.checkpoints[self.index],
                    snapshot.clone(),
                );
                self.requested = Some((key, self.index));
            }
            return;
        };
        let mut font = FontEngine::with_typography(Typography {
            family,
            size_px: family.cell().1,
            ..Default::default()
        });
        let decoration = page_decoration::prepare(
            &scene,
            self.spec.border,
            self.frame_style,
            self.recipe,
            &mut font,
            self.spec.vector,
        );
        let initial_art = scene
            .glyphs
            .iter()
            .filter(|glyph| glyph.initial)
            .map(|glyph| {
                let generated = if self.spec.vector {
                    let height = (manuscript_scale * u32::from(self.spec.initial_lines) * 3 / 2)
                        .clamp(64, 512);
                    let width = (height as f32 * glyph.hit.w / glyph.hit.h)
                        .ceil()
                        .clamp(1.0, 1024.0) as u32;
                    crate::publication_vector::raster(
                        &crate::publication_vector::initial(glyph.ch, self.recipe),
                        width,
                        height,
                        self.recipe.colors(),
                    )
                } else {
                    let bitmap = font.glyph(glyph.ch);
                    initials::generate_at(
                        &bitmap,
                        glyph.ch,
                        self.recipe,
                        Some(u32::from(family.cell().1) * manuscript_scale),
                    )
                };
                let layers = generated
                    .iter()
                    .map(|(color, sprite)| {
                        (
                            *color,
                            if self.spec.vector {
                                font.smooth_sprite_glyph(sprite)
                            } else {
                                font.sprite_glyph(sprite)
                            },
                        )
                    })
                    .collect();
                (glyph.source.start, layers)
            })
            .collect();
        let full_initial = scene.glyphs.iter().find(|g| g.initial).and_then(|g| {
            let layers = if self.spec.vector {
                let width = (256.0 * g.hit.w / g.hit.h).ceil().clamp(1.0, 1024.0) as u32;
                crate::publication_vector::raster(
                    &crate::publication_vector::initial(g.ch, self.recipe),
                    width,
                    256,
                    self.recipe.colors(),
                )
            } else if self.recipe.pattern == InitialPattern::Manuscript {
                let bitmap = font.glyph(g.ch);
                initials::generate(&bitmap, g.ch, self.recipe)
            } else {
                return None;
            };
            Some(
                layers
                    .iter()
                    .map(|(color, sprite)| {
                        (
                            *color,
                            if self.spec.vector {
                                font.smooth_sprite_glyph(sprite)
                            } else {
                                font.sprite_glyph(sprite)
                            },
                        )
                    })
                    .collect(),
            )
        });
        let mut unique = std::collections::BTreeMap::new();
        let vector_text = scene
            .glyphs
            .iter()
            .map(|g| {
                if !self.spec.vector || g.initial || g.ch.is_whitespace() {
                    return None;
                }
                let key = crate::publication_vector::glyph_key(g);
                Some(
                    unique
                        .entry(key)
                        .or_insert_with(|| {
                            let (body, bounds) = crate::publication_vector::body_preview(g);
                            let advance = g.shaped.as_ref().map_or_else(
                                || crate::publication_vector::advance(g.ch),
                                |s| s.advance,
                            );
                            let width = (manuscript_scale as f32 * advance * bounds.w)
                                .ceil()
                                .max(1.0) as u32;
                            let height =
                                (manuscript_scale as f32 * bounds.h).ceil().max(1.0) as u32;
                            let layers =
                                crate::publication_vector::raster(&body, width, height, [INK; 4]);
                            (
                                bounds,
                                layers
                                    .first()
                                    .map(|(_, sprite)| font.smooth_sprite_glyph(sprite))
                                    .unwrap_or_else(|| font.glyph(g.ch)),
                            )
                        })
                        .clone(),
                )
            })
            .collect();
        self.cached = Some(Cached {
            manuscript_scale,
            full_initial,
            vector_text,
            key,
            index: self.index,
            scene,
            font,
            decoration,
            frame_style: self.frame_style,
            frame_enabled: self.spec.border,
            initial_art,
            recipe: self.recipe,
        });
    }
    pub fn paint(
        &mut self,
        draws: &mut DrawList,
        size: (usize, usize),
        document: u64,
        snapshot: &BufferSnapshot,
        family: FontFamily,
    ) {
        self.viewport = size;
        self.prepare(document, snapshot, family);
        let (w, h) = size;
        let g = self.geometry((w, h));
        if let Some(mut selector) = self.selector {
            let options = self.selector_options(selector.field);
            let popup = self.selector_popup(size, &g, selector.field);
            selector.reveal(popup.visible, options.len());
            self.selector = Some(selector);
        }
        let selector_data = self.selector.map(|selector| {
            (
                selector,
                self.selector_options(selector.field),
                self.selector_popup(size, &g, selector.field),
            )
        });
        let transform = g.transform(self.zoom, self.scroll);
        self.scroll = (g.area.y as f32 - transform.at[1]).max(0.0);
        self.transform = self.cached.is_some().then_some(transform);
        draws.reset(0x282b2b);
        draws.shadow = None;
        draws.frame = None;

        let style_label = self
            .matched_style()
            .map_or_else(|| "Власний".into(), |s| s.name);
        let paragraph_role = self.selector_selected(22);
        let paragraph_break = self.selector_selected(23);
        let ui = self.ui_font.get_or_insert_with(|| FontEngine::new(16.0));
        ui.draw_string(
            draws,
            w,
            h,
            12,
            8,
            &format!(
                "A4 / сторінка {} / вибрано: {}",
                self.index + 1,
                self.target.as_ref().map_or("", |t| t.label.as_str())
            ),
            0xf0eee5,
        );
        let mut labels = [
            format!("Поля {} мм >", self.spec.margin_mm),
            format!("Шрифт {} пт >", self.spec.font_points),
            format!(
                "{} >",
                if self.spec.vector {
                    "Cormorant"
                } else {
                    self.family.unwrap_or(family).name()
                }
            ),
            format!(
                "Буквиця {} >",
                if self.spec.initial_lines == 0 {
                    "вимк.".into()
                } else {
                    format!("{} рядків", self.spec.initial_lines)
                }
            ),
            format!(
                "Рамка {} >",
                if !self.spec.border {
                    "Вимк."
                } else if self.frame_style == FrameStyle::MatchInitial {
                    "Буквиця"
                } else {
                    match self.frame_style {
                        FrameStyle::Botanical => "Листя",
                        FrameStyle::Geometric => "Геом.",
                        FrameStyle::Embroidered => "Стібок",
                        _ => self.frame_style.name(),
                    }
                }
            ),
            format!(
                "Масштаб {} >",
                if self.zoom == Zoom::Fit {
                    "стор."
                } else {
                    "ширина"
                }
            ),
            "До тексту".into(),
            "Попередня сторінка".into(),
            "Наступна сторінка".into(),
            format!(
                "Буквиці: {} >",
                if self.spec.initial_every_paragraph {
                    "усі"
                } else {
                    "перша"
                }
            ),
            format!("Орнамент {} >", self.recipe.pattern.name()),
            format!("Колір {} >", self.recipe.palette.name()),
            "Новий варіант".into(),
            format!(
                "Розділювач {} >",
                if self.spec.opening_divider {
                    "увімк."
                } else {
                    "вимк."
                }
            ),
            format!("Стиль {style_label} >"),
            "Зберегти композицію".into(),
            format!("Пікселі {} >", self.recipe.pixels.grid.name()),
            format!("Деталі {} >", self.recipe.pixels.detail.name()),
            format!("Дизеринг {}% >", self.recipe.pixels.dither),
            format!(
                "Рендер {} >",
                if self.spec.vector {
                    "Векторний"
                } else {
                    "Піксельний"
                }
            ),
            format!(
                "Початок {} >",
                match self.spec.opening {
                    crate::publication::Opening::Body => "Основний текст",
                    crate::publication::Opening::Title => "Назва",
                    crate::publication::Opening::Rubric => "Рубрика",
                    crate::publication::Opening::Illuminated => "Орнамент",
                }
            ),
            format!(
                "Кінцівка {} >",
                if self.spec.closing_ornament {
                    "кінцівка"
                } else {
                    "вимк."
                }
            ),
            format!(
                "Роль {} >",
                ["Авто", "Основний текст", "Заголовок", "Розділ"][paragraph_role]
            ),
            format!(
                "Розрив {} >",
                if paragraph_break == 0 {
                    "потік"
                } else {
                    "стор."
                }
            ),
            "Варіант розділу".into(),
            format!("Інтерліньяж {}% >", self.spec.typography.leading_percent),
            format!("Інтервал {}% >", self.spec.typography.paragraph_gap_percent),
            format!("Відступ {} em >", self.spec.typography.indent_em),
            format!(
                "Кернінг {} >",
                if self.spec.typography.kerning {
                    "увімк."
                } else {
                    "вимк."
                }
            ),
            format!(
                "Лігатури {} >",
                if self.spec.typography.ligatures {
                    "увімк."
                } else {
                    "вимк."
                }
            ),
        ];
        if w < 400 || h < 260 {
            labels = [
                format!("{} мм >", self.spec.margin_mm),
                format!("{} пт >", self.spec.font_points),
                "Шрифт >".into(),
                format!("Букв. {} >", self.spec.initial_lines),
                "Рамка >".into(),
                "Масшт. >".into(),
                "Назад".into(),
                "Назад".into(),
                "Далі".into(),
                "Обсяг >".into(),
                "Візер. >".into(),
                "Палітра >".into(),
                "Варіант".into(),
                "Лінія >".into(),
                "Стиль >".into(),
                "Збер. стиль".into(),
                "Пікселі >".into(),
                "Деталі >".into(),
                "Дизер. >".into(),
                "Режим >".into(),
                "Початок >".into(),
                "Кінець >".into(),
                "Роль >".into(),
                "Розрив >".into(),
                "Зерно".into(),
                "Висота >".into(),
                "Інтерв. >".into(),
                "Відступ >".into(),
                "Кернінг >".into(),
                "Лігат. >".into(),
            ];
        }
        for (i, r) in g.controls.iter().enumerate() {
            if r.w == 0 || r.h == 0 {
                continue;
            }
            let available = match i {
                7 => self.index > 0,
                8 => self.index + 1 < self.checkpoints.len(),
                28 | 29 => self.spec.vector,
                24 => self
                    .target
                    .as_ref()
                    .and_then(|t| t.style)
                    .is_some_and(|s| s.role == ParagraphRole::Section),
                _ => true,
            };
            draw_box(
                draws,
                w,
                h,
                r.x,
                r.y,
                r.w,
                r.h,
                0x343a38,
                if i == self.focus { 0xa0b788 } else { 0x59635d },
            );
            ui.draw_string(
                draws,
                (r.x + r.w.saturating_sub(4)).min(w),
                h,
                r.x + 4,
                r.y + 4,
                &labels[i],
                if available { 0xf0eee5 } else { 0x7c827d },
            );
        }
        let Some(c) = self.cached.as_mut() else {
            ui.draw_string(
                draws,
                w,
                h,
                12,
                g.area.y + 12,
                self.error
                    .as_deref()
                    .unwrap_or("Верстання сторінки… Esc: назад"),
                0xf0eee5,
            );
            if let Some((selector, options, popup)) = &selector_data {
                Self::paint_selector(*selector, options, popup, draws, size, ui);
            }
            return;
        };
        if g.area.h >= 64 && g.area.w >= 80 {
            draws.push_within(
                transform.rect(page::Rect {
                    x: 0.0,
                    y: 0.0,
                    w: page::A4[0],
                    h: page::A4[1],
                }),
                transform.clip,
                PAPER,
                None,
            );
            for (color, ring) in &c.decoration.rings {
                let [x, y, w, h] = transform.rect(ring.rect).map(f32::round);
                let t = (ring.weight * transform.scale).round().max(1.0);
                for edge in [
                    [x, y, w, t],
                    [x, y + h - t, w, t],
                    [x, y, t, h],
                    [x + w - t, y, t, h],
                ] {
                    draws.push_within(edge, transform.clip, *color, None);
                }
            }
            for (color, rect, sprite) in &c.decoration.paths {
                draws.push_within(
                    transform.rect(*rect),
                    transform.clip,
                    *color,
                    Some(sprite.clone()),
                );
            }
            for (glyph_index, glyph) in c.scene.glyphs.iter().enumerate() {
                if self.target.as_ref().is_some_and(|t| {
                    t.range.as_ref().map_or_else(
                        || glyph.source.contains(&t.scalar),
                        |r| r.contains(&glyph.source.start),
                    )
                }) {
                    draws.push_within(
                        transform.rect(page::Rect {
                            x: c.scene.text.x - 5.0,
                            y: glyph.hit.y,
                            w: 1.5,
                            h: glyph.hit.h,
                        }),
                        transform.clip,
                        0xa0b788,
                        None,
                    );
                }
                if glyph.ch == ' ' {
                    continue;
                }
                if glyph.initial {
                    if let Some((_, layers)) = c
                        .initial_art
                        .iter()
                        .find(|(source, _)| *source == glyph.source.start)
                    {
                        if !layers.is_empty() {
                            for (color, sprite) in layers {
                                draws.push_within(
                                    transform.rect(if self.spec.vector {
                                        glyph.hit
                                    } else {
                                        initials::placement(glyph, c.recipe)
                                    }),
                                    transform.clip,
                                    *color,
                                    Some(sprite.clone()),
                                );
                            }
                            continue;
                        }
                    }
                }
                let (rect, sprite) = if let Some((ink, sprite)) =
                    c.vector_text.get(glyph_index).and_then(Option::as_ref)
                {
                    (
                        page::Rect {
                            x: glyph.rect.x + ink.x * glyph.rect.w,
                            y: glyph.rect.y + ink.y * glyph.rect.h,
                            w: ink.w * glyph.rect.w,
                            h: ink.h * glyph.rect.h,
                        },
                        sprite.clone(),
                    )
                } else {
                    (glyph.rect, c.font.glyph(glyph.ch))
                };
                draws.push_within(
                    transform.rect(rect),
                    transform.clip,
                    if glyph.role == page::GlyphRole::Rubric {
                        crate::publication::rubric_color(c.recipe)
                    } else if glyph.initial {
                        DECOR
                    } else {
                        INK
                    },
                    Some(sprite),
                );
            }
        } else {
            ui.draw_string(
                draws,
                w,
                h,
                8,
                g.area.y,
                "Збільште вікно для перегляду",
                0xf0eee5,
            );
        }
        if let Some(rect) = g.detail {
            Self::paint_detail(draws, size, rect, ui, c);
        }
        draw_rect(
            draws,
            w,
            h,
            0,
            g.footer,
            w,
            h.saturating_sub(g.footer),
            0x282b2b,
        );
        let status = if c.scene.glyphs.is_empty() && self.index == 0 {
            "Документ порожній / спершу введіть текст".into()
        } else if let Some(last) = self.last {
            format!(
                "Сторінка {} з {} / PgUp PgDn: гортати",
                self.index + 1,
                last + 1
            )
        } else {
            format!("Сторінка {} / далі є ще / PgUp PgDn", self.index + 1)
        };
        ui.draw_string(draws, w, h, 8, g.footer + 2, &status, 0xf0eee5);
        let hint = if let Some(message) = self.style_message.as_deref() {
            message
        } else if self.selector.is_some() {
            "Вибір: стрілки / Enter / Esc або натисніть потрібний варіант"
        } else if c.scene.unsupported_clusters > 0 {
            "Складні символи показано квадратами / клік по тексту: редагувати"
        } else {
            "Alt-клік: абзац  Tab: поля  Cmd+Z: скасувати  F8: закрити"
        };
        ui.draw_string(draws, w, h, 8, g.footer + 20, hint, 0xb5bdb3);
        if let Some((selector, options, popup)) = &selector_data {
            Self::paint_selector(*selector, options, popup, draws, size, ui);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use texted_buffer::TextBuffer;
    #[test]
    fn shaped_typography_and_interlaced_initials_share_preview_and_pdf() {
        let text = include_str!("../../../examples/publication/typography.txt");
        let snapshot = TextBuffer::from_string(text.into()).create_snapshot();
        let mut ui = PagePreview::default();
        let mut draws = DrawList::default();
        let size = (1600, 1800);
        ui.spec.vector = true;
        ui.spec.opening = crate::publication::Opening::Illuminated;
        ui.spec.closing_ornament = true;
        ui.spec.initial_every_paragraph = true;
        ui.spec.opening_divider = false;
        ui.spec.typography.leading_percent = 160;
        ui.spec.typography.paragraph_gap_percent = 35;
        ui.spec.typography.indent_em = 1;
        ui.recipe.pattern = InitialPattern::Interlaced;
        ui.recipe.palette = InitialPalette::Forest;
        ui.recipe.seed = 31;
        ui.frame_style = FrameStyle::Botanical;
        paint_ready(&mut ui, &mut draws, size, 1, &snapshot, FontFamily::Spleen);
        let scene = &ui.cached.as_ref().unwrap().scene;
        assert_eq!(scene.unsupported_clusters, 0);
        assert!(scene
            .glyphs
            .iter()
            .any(|g| g.shaped.is_some() && g.source.len() > 1));
        assert!(scene.glyphs.iter().filter(|g| g.initial).count() >= 3);
        let ligature = scene
            .glyphs
            .iter()
            .find(|g| g.shaped.is_some() && g.source.len() > 1)
            .unwrap();
        assert_eq!(
            scene.hit([
                ligature.hit.x + ligature.hit.w * 0.5,
                ligature.hit.y + ligature.hit.h * 0.5
            ]),
            Some(ligature.source.start)
        );
        evidence(&draws, size.0, size.1, "typography-interlaced");
        if let Some(dir) = std::env::var_os("TEXTED_PAGE_EVIDENCE") {
            let path = std::path::PathBuf::from(dir).join("typography.textedpub");
            crate::publication_project::save(&path, text, ui.settings()).unwrap();
            let restored = crate::publication_project::load(&path).unwrap();
            assert_eq!(restored.settings, ui.settings());
            let report = crate::publication_pdf::export_snapshot(
                &path.with_extension("pdf"),
                &snapshot,
                ui.settings(),
                &|| false,
            )
            .unwrap();
            assert_eq!(report.unsupported_clusters, 0);
        }
        // Actual selectors alter the physical layout and preserve the document.
        for (field, selected) in [(25, 4), (26, 3), (27, 2), (28, 0), (29, 0)] {
            ui.open_selector(field, size);
            ui.apply_selection(field, selected);
        }
        let altered = ui.settings();
        assert!(!altered.typography.kerning && !altered.typography.ligatures);
        assert_eq!(altered.typography.leading_percent, 180);
        assert_eq!(altered.typography.indent_em, 2);
        paint_ready(&mut ui, &mut draws, size, 1, &snapshot, FontFamily::Spleen);
        assert_eq!(snapshot.content.to_string(), text);
        assert!(!ui
            .cached
            .as_ref()
            .unwrap()
            .scene
            .glyphs
            .iter()
            .any(|g| g.source.len() > 1 && snapshot.content.slice(g.source.clone()) == "ff"));
    }
    #[test]
    fn paragraph_selection_roundtrips_source_roles_history_and_three_sections() {
        let text = include_str!("../../../examples/publication/sections.txt");
        for vector in [false, true] {
            let mut buffer = TextBuffer::from_string(text.into());
            let mut ui = PagePreview::default();
            ui.spec.vector = vector;
            ui.spec.opening_divider = false;
            ui.spec.closing_ornament = true;
            ui.recipe.pattern = InitialPattern::Manuscript;
            let mut draws = DrawList::default();
            let size = (1600, 1800);
            paint_ready(
                &mut ui,
                &mut draws,
                size,
                7,
                &buffer.create_snapshot(),
                FontFamily::Spleen,
            );
            // Select via the actual page hit transform, without leaving preview.
            let glyph = ui.cached.as_ref().unwrap().scene.glyphs[0].clone();
            let rect = ui.transform.unwrap().rect(glyph.hit);
            assert!(matches!(
                ui.click_select(size, rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0, true),
                Action::None
            ));
            ui.open_selector(22, size);
            ui.apply_selection(22, 3);
            let action = ui.pending_action.take().unwrap();
            let Action::SetParagraphStyle {
                document,
                revision,
                scalar,
                style,
            } = action
            else {
                panic!("role action")
            };
            assert_eq!(document, 7);
            assert_eq!(revision, buffer.create_snapshot().revision);
            assert_eq!(scalar, 0);
            buffer.set_paragraph_style(scalar, style).unwrap();
            for (title, seed) in [("Полудень", 31), ("Вечір", 97)] {
                let at = text[..text.find(title).unwrap()].chars().count();
                buffer
                    .set_paragraph_style(
                        at,
                        Some(ParagraphStyle {
                            role: ParagraphRole::Section,
                            new_page: true,
                            seed: Some(seed),
                        }),
                    )
                    .unwrap();
            }
            let snapshot = buffer.create_snapshot();
            for redo in [false, true] {
                let key = Key::Character("я".into());
                let action = ui.key(&KeyInput {
                    physical: winit::keyboard::PhysicalKey::Code(winit::keyboard::KeyCode::KeyZ),
                    logical: &key,
                    text: None,
                    modifiers: winit::keyboard::ModifiersState::SUPER
                        | if redo {
                            winit::keyboard::ModifiersState::SHIFT
                        } else {
                            winit::keyboard::ModifiersState::empty()
                        },
                });
                assert!(matches!(action,Action::History {redo:actual} if actual==redo));
            }
            let mut seeds = Vec::new();
            paint_ready(&mut ui, &mut draws, size, 7, &snapshot, FontFamily::Spleen);
            for i in 0..3 {
                assert_eq!(ui.index, i);
                let scene = &ui.cached.as_ref().unwrap().scene;
                assert!(scene.glyphs.iter().any(|g| g.initial));
                seeds.push(
                    scene
                        .section_ornaments
                        .iter()
                        .find(|o| !o.closing)
                        .unwrap()
                        .seed,
                );
                evidence(
                    &draws,
                    size.0,
                    size.1,
                    &format!(
                        "sections-{}-{}",
                        if vector { "vector" } else { "pixel" },
                        i + 1
                    ),
                );
                if i < 2 {
                    ui.turn(1);
                    paint_ready(&mut ui, &mut draws, size, 7, &snapshot, FontFamily::Spleen);
                }
            }
            assert_ne!(seeds[0], seeds[1]);
            assert_ne!(seeds[1], seeds[2]);
            assert!(ui.cached.as_ref().unwrap().scene.next.is_none());
            // A selected section follows its stable ID after prefix editing.
            ui.select_paragraph(7, &snapshot, snapshot.paragraphs[2].range.start);
            let id = ui.target.as_ref().unwrap().id;
            buffer.insert(0, "Передмова\n\n");
            paint_ready(
                &mut ui,
                &mut draws,
                size,
                7,
                &buffer.create_snapshot(),
                FontFamily::Spleen,
            );
            assert_eq!(ui.target.as_ref().unwrap().id, id);
            assert_eq!(
                ui.target.as_ref().unwrap().scalar,
                snapshot.paragraphs[2].range.start + 11
            );
            buffer.undo();
            paint_ready(
                &mut ui,
                &mut draws,
                size,
                7,
                &buffer.create_snapshot(),
                FontFamily::Spleen,
            );
            assert_eq!(ui.target.as_ref().unwrap().id, id);
            ui.apply_selection(23, 0);
            let Action::SetParagraphStyle { scalar, style, .. } = ui.pending_action.take().unwrap()
            else {
                panic!("break action")
            };
            assert!(!style.unwrap().new_page);
            buffer.set_paragraph_style(scalar, style).unwrap();
            buffer.undo();
            if let Some(dir) = std::env::var_os("TEXTED_PAGE_EVIDENCE") {
                let path = std::path::PathBuf::from(dir).join(format!(
                    "sections-{}.textedpub",
                    if vector { "vector" } else { "pixel" }
                ));
                crate::publication_project::save_annotated(
                    &path,
                    text,
                    ui.settings(),
                    &snapshot.paragraphs,
                )
                .unwrap();
                crate::publication_pdf::export_snapshot(
                    &path.with_extension("pdf"),
                    &snapshot,
                    ui.settings(),
                    &|| false,
                )
                .unwrap();
                let restored = crate::publication_project::load(&path).unwrap();
                assert_eq!(restored.paragraphs, *snapshot.paragraphs);
            }
        }
    }
    #[test]
    fn chapter_selectors_preview_and_restore_both_renderers_without_editing_source() {
        let text = include_str!("../../../examples/publication/manuscript.txt");
        let mut buffer = TextBuffer::from_string(text.into());
        let size = (1600, 1800);
        for vector in [false, true] {
            let mut ui = PagePreview::default();
            let mut draws = DrawList::default();
            ui.apply_style(crate::publication_styles::builtins()[1].settings);
            ui.apply_selection(19, usize::from(!vector));
            ui.apply_selection(1, 3); // Book-text size for the sample.
            ui.apply_selection(13, 0);
            ui.open_selector(20, size);
            assert_eq!(ui.selector_options(20).len(), 4);
            assert_eq!(ui.settings().opening, crate::publication::Opening::Body);
            ui.apply_selection(20, 3);
            ui.apply_selection(21, 1);
            let snapshot = buffer.create_snapshot();
            paint_ready(&mut ui, &mut draws, size, 1, &snapshot, FontFamily::Spleen);
            let first = ui.cached.as_ref().unwrap().scene.clone();
            assert!(first.headpiece.is_some());
            assert_eq!(first.glyphs[0].role, page::GlyphRole::Rubric);
            let cap = first.glyphs.iter().find(|g| g.initial).unwrap();
            assert!(cap.source.start > text[..text.find("\n\n").unwrap()].chars().count());
            assert!(draws
                .draws
                .iter()
                .any(|d| d.color == crate::publication::rubric_color(ui.recipe)));
            evidence(
                &draws,
                size.0,
                size.1,
                if vector {
                    "chapter-vector"
                } else {
                    "chapter-pixel"
                },
            );
            while ui.cached.as_ref().unwrap().scene.next.is_some() {
                ui.turn(1);
                paint_ready(&mut ui, &mut draws, size, 1, &snapshot, FontFamily::Spleen);
                assert!(ui.index < 10);
            }
            assert!(ui.cached.as_ref().unwrap().scene.closing.is_some());
            evidence(
                &draws,
                size.0,
                size.1,
                if vector {
                    "chapter-vector-end"
                } else {
                    "chapter-pixel-end"
                },
            );
            let saved = ui.settings();
            let mut restored = PagePreview::default();
            restored
                .restore(serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap());
            assert_eq!(restored.settings(), saved);
            if let Some(dir) = std::env::var_os("TEXTED_PAGE_EVIDENCE") {
                crate::publication_project::save(
                    &std::path::PathBuf::from(dir).join(if vector {
                        "chapter-vector.textedpub"
                    } else {
                        "chapter-pixel.textedpub"
                    }),
                    text,
                    saved,
                )
                .unwrap();
            }
            for size in [(240, 176), (256, 192), (980, 700)] {
                let geometry = ui.geometry(size);
                for field in [20, 21] {
                    let r = geometry.controls[field];
                    assert!(r.w > 0 && r.h > 0 && r.x + r.w <= size.0 && r.y + r.h <= size.1);
                }
            }
            buffer.insert(0, "\n\n");
            let edited = buffer.create_snapshot();
            paint_ready(&mut ui, &mut draws, size, 1, &edited, FontFamily::Spleen);
            assert_eq!(
                ui.cached.as_ref().unwrap().scene.glyphs[0].role,
                page::GlyphRole::Rubric
            );
            buffer.undo();
            assert_eq!(buffer.create_snapshot().content.to_string(), text);
        }
    }
    #[test]
    fn vector_pixel_switch_reflows_without_editing_text_and_zoom_keeps_the_scene() {
        let text = include_str!("../../../examples/publication/essay.txt");
        let snapshot = TextBuffer::from_string(text.into()).create_snapshot();
        let mut ui = PagePreview::default();
        let mut draws = DrawList::default();
        let size = (1600, 1800);
        ui.apply_style(crate::publication_styles::builtins()[1].settings);
        paint_ready(&mut ui, &mut draws, size, 1, &snapshot, FontFamily::Spleen);
        let pixel = ui.cached.as_ref().unwrap().scene.clone();
        evidence(&draws, size.0, size.1, "pixel-mode");
        ui.open_selector(19, size);
        assert!(!ui.settings().spec().vector);
        ui.apply_selection(19, 0);
        paint_ready(&mut ui, &mut draws, size, 1, &snapshot, FontFamily::Spleen);
        assert_eq!(
            ui.settings().render_mode,
            crate::publication::RenderMode::Vector
        );
        assert_eq!(
            ui.selector_options(2),
            vec![crate::publication_vector::FONT_NAME]
        );
        assert_eq!(ui.geometry(size).controls[16].w, 0);
        let vector = ui.cached.as_ref().unwrap().scene.clone();
        assert_ne!(pixel.glyphs, vector.glyphs);
        assert!(ui
            .cached
            .as_ref()
            .unwrap()
            .vector_text
            .iter()
            .flatten()
            .any(|(_, g)| g.coverage.iter().any(|p| *p > 0 && *p < 255)));
        assert_eq!(vector.unsupported_clusters, 0);
        evidence(&draws, size.0, size.1, "vector-mode");
        if let Some(dir) = std::env::var_os("TEXTED_PAGE_EVIDENCE") {
            crate::publication_project::save(
                &std::path::PathBuf::from(dir).join("vector.textedpub"),
                text,
                ui.settings(),
            )
            .unwrap();
        }
        ui.apply_selection(5, 1);
        paint_ready(&mut ui, &mut draws, size, 1, &snapshot, FontFamily::Spleen);
        assert!(Arc::ptr_eq(&vector, &ui.cached.as_ref().unwrap().scene));
        let restored: crate::publication::Settings =
            serde_json::from_str(&serde_json::to_string(&ui.settings()).unwrap()).unwrap();
        assert!(restored.validated().unwrap().spec().vector);
        ui.apply_selection(19, 1);
        paint_ready(&mut ui, &mut draws, size, 1, &snapshot, FontFamily::Spleen);
        assert_eq!(pixel, ui.cached.as_ref().unwrap().scene);
        assert_eq!(snapshot.content.to_string(), text);
    }
    #[test]
    fn manuscript_controls_and_screen_detail_leave_physical_pagination_unchanged() {
        use crate::publication::{PixelDetail, PixelGrid};
        let snapshot = fixture().create_snapshot();
        let mut ui = PagePreview::default();
        let mut draws = DrawList::default();
        let size = (980, 700);
        ui.apply_selection(
            10,
            InitialPattern::ALL
                .iter()
                .position(|p| *p == InitialPattern::Manuscript)
                .unwrap(),
        );
        ui.apply_selection(16, 2);
        assert_eq!(ui.recipe.pattern, InitialPattern::Manuscript);
        assert_eq!(ui.recipe.pixels.grid, PixelGrid::Fine);
        paint_ready(&mut ui, &mut draws, size, 1, &snapshot, FontFamily::Spleen);
        let physical = ui.cached.as_ref().unwrap().scene.clone();
        let initial = physical.glyphs.iter().find(|g| g.initial).unwrap();
        let expected = ui.transform.unwrap().rect(initial.hit);
        for (_, layer) in &ui.cached.as_ref().unwrap().initial_art[0].1 {
            let draw = draws
                .draws
                .iter()
                .find(|d| d.glyph.as_ref().is_some_and(|g| g.key == layer.key))
                .unwrap();
            assert!(
                draw.rect
                    .iter()
                    .zip(expected)
                    .all(|(a, b)| (a - b).abs() < 0.001),
                "vine must use reserved ink bounds, not glyph bearings"
            );
        }
        let small_scale = ui.cached.as_ref().unwrap().manuscript_scale;
        let signature = |layers: &InitialLayers| {
            layers
                .iter()
                .map(|(color, g)| (*color, g.width, g.height, g.coverage.clone()))
                .collect::<Vec<_>>()
        };
        let full = signature(ui.cached.as_ref().unwrap().full_initial.as_ref().unwrap());
        evidence(&draws, size.0, size.1, "manuscript-fit");
        ui.apply_selection(5, 1);
        paint_ready(&mut ui, &mut draws, size, 1, &snapshot, FontFamily::Spleen);
        assert!(ui.cached.as_ref().unwrap().manuscript_scale > small_scale);
        assert!(Arc::ptr_eq(&physical, &ui.cached.as_ref().unwrap().scene));
        assert_eq!(
            signature(ui.cached.as_ref().unwrap().full_initial.as_ref().unwrap()),
            full
        );
        evidence(&draws, size.0, size.1, "manuscript-width");
        ui.apply_selection(17, 0);
        ui.apply_selection(18, 0);
        paint_ready(&mut ui, &mut draws, size, 1, &snapshot, FontFamily::Spleen);
        assert_eq!(ui.recipe.pixels.detail, PixelDetail::Simple);
        assert!(Arc::ptr_eq(&physical, &ui.cached.as_ref().unwrap().scene));
        assert_ne!(
            signature(ui.cached.as_ref().unwrap().full_initial.as_ref().unwrap()),
            full
        );
        let saved = ui.settings();
        let restored: crate::publication::Settings =
            serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        assert_eq!(saved, restored.validated().unwrap());
        for size in [(256, 192), (400, 260), (980, 700)] {
            ui.viewport = size;
            let geometry = ui.geometry(size);
            for field in [10, 11, 16, 17, 18] {
                let r = geometry.controls[field];
                assert!(
                    r.w > 0 && r.h > 0 && r.x + r.w <= size.0 && r.y + r.h <= size.1,
                    "{size:?} / {field}"
                );
                ui.open_selector(field, size);
                assert_eq!(ui.selector.unwrap().field, field);
                ui.selector = None;
            }
        }
        ui.apply_selection(10, 0);
        assert_eq!(ui.geometry(size).controls[16].w, 0);
    }
    #[test]
    fn compositions_apply_as_a_whole_and_custom_recipes_survive_other_documents() {
        let snapshot = fixture().create_snapshot();
        let original = snapshot.content.to_string();
        let size = (980, 700);
        let mut ui = PagePreview {
            viewport: size,
            ..Default::default()
        };
        let mut draws = DrawList::default();
        let styles = crate::publication_styles::builtins();
        for (i, style) in styles.iter().enumerate() {
            let before = ui.settings();
            ui.open_selector(14, size);
            assert_eq!(ui.settings(), before);
            ui.apply_selection(14, i + 1);
            paint_ready(&mut ui, &mut draws, size, 1, &snapshot, FontFamily::Vga);
            assert_eq!(ui.settings(), style.settings);
            assert_eq!(ui.index, 0);
            assert_eq!(snapshot.content.to_string(), original);
            evidence(&draws, size.0, size.1, &format!("composition-{}", style.id));
        }
        let mut recipe = styles[1].settings;
        recipe.initial_art.seed = 42;
        let custom = crate::publication_styles::Style {
            id: "custom-test".into(),
            name: "Мій сад".into(),
            builtin: false,
            settings: recipe,
        };
        ui.set_styles(std::slice::from_ref(&custom));
        ui.apply_selection(14, styles.len() + 1);
        paint_ready(&mut ui, &mut draws, size, 1, &snapshot, FontFamily::Vga);
        ui.open_selector(14, size);
        ui.paint(&mut draws, size, 1, &snapshot, FontFamily::Vga);
        evidence(&draws, size.0, size.1, "composition-selector");
        assert_eq!(ui.settings(), recipe);
        assert!(
            matches!(ui.activate(15,size), Action::SaveComposition { settings, name } if settings == recipe && name == "Мій сад")
        );
        let mut other = PagePreview::default();
        other.set_styles(&[custom]);
        other.apply_selection(14, styles.len() + 1);
        assert_eq!(other.settings(), recipe);
        other.restore(serde_json::from_str(&serde_json::to_string(&recipe).unwrap()).unwrap());
        assert_eq!(other.settings(), recipe);
        // A change becomes Custom; choosing its placeholder preserves all values.
        other.apply_selection(0, 4);
        assert!(other.matched_style().is_none());
        let changed = other.settings();
        other.apply_selection(14, 0);
        assert_eq!(other.settings(), changed);
        other.open_selector(14, size);
        other.set_styles(&styles);
        assert!(other.selector.is_none());
    }
    #[test]
    fn opening_divider_selector_reflows_and_restores_without_editing_text() {
        let buffer = fixture();
        let snapshot = buffer.create_snapshot();
        let mut ui = PagePreview::default();
        let mut draws = DrawList::default();
        let size = (980, 700);
        paint_ready(&mut ui, &mut draws, size, 1, &snapshot, FontFamily::Spleen);
        assert!(ui.cached.as_ref().unwrap().scene.divider.is_some());
        ui.open_selector(13, size);
        let geometry = Geometry::new(size.0, size.1, false);
        let selector = ui.selector.unwrap();
        let popup = ui.selector_popup(size, &geometry, 13);
        let option = popup.row(0, selector.first).unwrap();
        ui.click(size, (option.x + 4) as f32, (option.y + 4) as f32);
        paint_ready(&mut ui, &mut draws, size, 1, &snapshot, FontFamily::Spleen);
        assert!(ui.cached.as_ref().unwrap().scene.divider.is_none());
        let saved = ui.settings();
        assert!(!saved.opening_divider);
        let mut restored = PagePreview::default();
        restored.restore(saved.validated().unwrap());
        assert!(!restored.settings().opening_divider);
        assert_eq!(
            snapshot.content.to_string(),
            buffer.create_snapshot().content.to_string()
        );
    }

    #[test]
    fn composition_samples_preserve_text_and_keep_ink_and_decoration_clear() {
        let cases = [
            (
                "verse",
                include_str!("../../../examples/publication/verse.txt"),
                PageSpec {
                    margin_mm: 30,
                    initial_lines: 0,
                    opening_divider: false,
                    ..Default::default()
                },
                FrameStyle::Geometric,
                InitialPattern::Geometric,
            ),
            (
                "essay",
                include_str!("../../../examples/publication/essay.txt"),
                PageSpec::default(),
                FrameStyle::Botanical,
                InitialPattern::Botanical,
            ),
            (
                "journal",
                include_str!("../../../examples/publication/journal.txt"),
                PageSpec {
                    margin_mm: 24,
                    font_points: 11,
                    initial_lines: 2,
                    initial_every_paragraph: true,
                    opening_divider: false,
                    ..Default::default()
                },
                FrameStyle::Embroidered,
                InitialPattern::Embroidered,
            ),
        ];
        for (name, text, spec, frame_style, pattern) in cases {
            let snapshot = TextBuffer::from_string(text.into()).create_snapshot();
            let mut ui = PagePreview {
                spec,
                frame_style,
                recipe: InitialArt {
                    pattern,
                    palette: InitialPalette::Forest,
                    seed: 17,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut draws = DrawList::default();
            let size = (1600, 1800);
            let mut source = Vec::new();
            for index in 0..20 {
                paint_ready(&mut ui, &mut draws, size, 1, &snapshot, FontFamily::Spleen);
                let scene = &ui.cached.as_ref().unwrap().scene;
                assert_eq!(ui.index, index);
                if !spec.opening_divider {
                    assert!(scene.divider.is_none());
                }
                for (i, glyph) in scene.glyphs.iter().enumerate() {
                    let r = glyph.hit;
                    assert!(
                        r.x >= scene.text.x - 0.01
                            && r.y >= scene.text.y - 0.01
                            && r.x + r.w <= scene.text.x + scene.text.w + 0.01
                            && r.y + r.h <= scene.text.y + scene.text.h + 0.01,
                        "{name} / {index}: ink outside text bounds"
                    );
                    for other in &scene.glyphs[..i] {
                        let q = other.hit;
                        assert!(
                            (r.x + r.w <= q.x + 0.01)
                                || (q.x + q.w <= r.x + 0.01)
                                || (r.y + r.h <= q.y + 0.01)
                                || (q.y + q.h <= r.y + 0.01),
                            "{name} / {index}: overlapping {glyph:?} / {other:?}"
                        );
                    }
                    if !glyph.ch.is_whitespace() {
                        source.extend(snapshot.content.slice(glyph.source.clone()).chars());
                    }
                }
                let decor = page::decoration::compose(
                    scene.border,
                    scene.divider,
                    frame_style.kind(ui.recipe),
                    ui.recipe.seed,
                );
                for p in decor.paths.iter().flat_map(|p| &p.points) {
                    assert!(
                        !scene.glyphs.iter().any(|g| g.hit.contains(*p)),
                        "{name} / {index}: ornament hits text"
                    );
                }
                evidence(&draws, size.0, size.1, &format!("{name}-{}", index + 1));
                if !scene.has_more {
                    break;
                }
                assert!(index < 19);
                ui.turn(1);
            }
            assert_eq!(
                source,
                text.chars()
                    .filter(|ch| !ch.is_whitespace())
                    .collect::<Vec<_>>(),
                "{name}: lost or repeated source text"
            );
            if name == "essay" {
                assert!(ui.index >= 1, "review an actual page transition");
            }
            if let Some(dir) = std::env::var_os("TEXTED_PAGE_EVIDENCE") {
                crate::publication_project::save(
                    &std::path::PathBuf::from(dir).join(format!("{name}.textedpub")),
                    text,
                    ui.settings(),
                )
                .unwrap();
            }
        }
    }
    #[test]
    fn selector_clicks_commit_only_the_chosen_option_and_outside_clicks_only_dismiss() {
        let snapshot = fixture().create_snapshot();
        let mut ui = PagePreview::default();
        let mut draws = DrawList::default();
        let size = (980, 700);
        paint_ready(&mut ui, &mut draws, size, 1, &snapshot, FontFamily::Spleen);
        let before = ui.settings();
        let geometry = Geometry::new(size.0, size.1, false);
        let field = geometry.controls[0];
        ui.click(size, (field.x + 4) as f32, (field.y + 4) as f32);
        assert_eq!(ui.settings(), before);
        ui.paint(&mut draws, size, 1, &snapshot, FontFamily::Spleen);
        evidence(&draws, size.0, size.1, "margin-selector");
        let selector = ui.selector.unwrap();
        let popup = ui.selector_popup(size, &geometry, selector.field);
        let option = popup.row(7, selector.first).unwrap();
        ui.click(size, (option.x + 4) as f32, (option.y + 4) as f32);
        assert_eq!(ui.settings().margin_mm, 32);
        assert!(ui.selector.is_none());
        paint_ready(&mut ui, &mut draws, size, 1, &snapshot, FontFamily::Spleen);
        let glyph = ui.cached.as_ref().unwrap().scene.glyphs.last().unwrap();
        let hit = ui.transform.unwrap().rect(glyph.hit);
        let point = (hit[0] + hit[2] / 2.0, hit[1] + hit[3] / 2.0);
        // The font selector fits above this last text row.
        ui.open_selector(4, size);
        let popup = ui.selector_popup(size, &geometry, 4);
        assert!(!popup.rect.contains(point.0, point.1));
        assert!(matches!(ui.click(size, point.0, point.1), Action::None));
        assert!(ui.selector.is_none());
        assert!(matches!(
            ui.click(size, point.0, point.1),
            Action::Jump { .. }
        ));
    }
    #[test]
    fn keyboard_selection_can_be_cancelled_or_confirmed_without_changing_text() {
        let mut ui = PagePreview {
            viewport: (980, 700),
            ..Default::default()
        };
        let before = ui.settings();
        let press = |ui: &mut PagePreview, key| {
            ui.key(&KeyInput {
                physical: winit::keyboard::PhysicalKey::Unidentified(
                    winit::keyboard::NativeKeyCode::Unidentified,
                ),
                logical: &Key::Named(key),
                text: None,
                modifiers: Default::default(),
            })
        };
        press(&mut ui, NamedKey::Enter);
        press(&mut ui, NamedKey::End);
        assert_eq!(ui.settings(), before);
        assert!(matches!(press(&mut ui, NamedKey::Escape), Action::None));
        assert!(ui.selector.is_none());
        assert_eq!(ui.settings(), before);
        press(&mut ui, NamedKey::Enter);
        press(&mut ui, NamedKey::Home);
        press(&mut ui, NamedKey::ArrowDown);
        press(&mut ui, NamedKey::Enter);
        assert_eq!(ui.settings().margin_mm, 20);
        assert!(ui.selector.is_none());
    }
    #[test]
    fn compact_preview_keeps_all_settings_selectable_and_zero_wheel_is_inert() {
        let size = (256, 192);
        let geometry = Geometry::new(size.0, size.1, false);
        let mut ui = PagePreview {
            viewport: size,
            ..Default::default()
        };
        for field in [0, 1, 2, 3, 4, 5, 9, 10, 11, 13, 14] {
            let rect = geometry.controls[field];
            assert!(rect.w > 0 && rect.h > 0);
            assert!(rect.x + rect.w <= size.0 && rect.y + rect.h <= size.1);
            ui.click(size, (rect.x + 2) as f32, (rect.y + 2) as f32);
            assert_eq!(ui.selector.unwrap().field, field);
            let before = ui.selector;
            ui.wheel(0.0);
            ui.wheel(f32::NAN);
            assert_eq!(ui.selector, before);
            ui.selector = None;
        }
    }
    #[test]
    fn artwork_controls_preserve_pagination_and_edits_above_preserve_the_initial() {
        let mut buffer = fixture();
        let snapshot = buffer.create_snapshot();
        let mut ui = PagePreview::default();
        let mut draws = DrawList::default();
        let size = (980, 700);
        paint_ready(&mut ui, &mut draws, size, 7, &snapshot, FontFamily::Spleen);
        let scene = ui.cached.as_ref().unwrap().scene.clone();
        ui.apply_selection(10, 1);
        ui.apply_selection(11, 3);
        ui.activate(12, size);
        paint_ready(&mut ui, &mut draws, size, 7, &snapshot, FontFamily::Spleen);
        assert!(Arc::ptr_eq(&scene, &ui.cached.as_ref().unwrap().scene));
        assert_eq!(ui.index, 0);
        let art = ui.cached.as_ref().unwrap().initial_art[0]
            .1
            .iter()
            .map(|(color, g)| (*color, g.coverage.clone()))
            .collect::<Vec<_>>();
        let before = ui.settings();
        buffer.insert(0, "\n\n");
        paint_ready(
            &mut ui,
            &mut draws,
            size,
            7,
            &buffer.create_snapshot(),
            FontFamily::Spleen,
        );
        let after = ui.cached.as_ref().unwrap().initial_art[0]
            .1
            .iter()
            .map(|(color, g)| (*color, g.coverage.clone()))
            .collect::<Vec<_>>();
        assert_eq!(art, after);
        assert_eq!(ui.settings(), before);
        assert_eq!(ui.cached.as_ref().unwrap().initial_art[0].0, 2);
        let mut restored = PagePreview::default();
        restored.restore(before.validated().unwrap());
        assert_eq!(restored.settings(), before);
        evidence(&draws, size.0, size.1, "botanical-detail");
        for (i, name) in [(2, "geometric-detail"), (3, "embroidered-detail")] {
            ui.apply_selection(10, i);
            paint_ready(
                &mut ui,
                &mut draws,
                size,
                7,
                &buffer.create_snapshot(),
                FontFamily::Spleen,
            );
            evidence(&draws, size.0, size.1, name);
        }
    }
    #[test]
    fn changing_artwork_on_a_later_page_keeps_the_page_and_scene() {
        let snapshot = TextBuffer::from_string("Їжак у саду. ".repeat(2500)).create_snapshot();
        let mut ui = PagePreview::default();
        let mut draws = DrawList::default();
        let size = (980, 700);
        paint_ready(&mut ui, &mut draws, size, 1, &snapshot, FontFamily::Spleen);
        ui.turn(1);
        paint_ready(&mut ui, &mut draws, size, 1, &snapshot, FontFamily::Spleen);
        let scene = ui.cached.as_ref().unwrap().scene.clone();
        ui.apply_selection(10, 3);
        ui.apply_selection(11, 2);
        ui.recipe.seed = u32::MAX;
        ui.activate(12, size);
        assert_eq!(ui.recipe.seed, 0);
        paint_ready(&mut ui, &mut draws, size, 1, &snapshot, FontFamily::Spleen);
        assert_eq!(ui.index, 1);
        assert!(Arc::ptr_eq(&scene, &ui.cached.as_ref().unwrap().scene));
    }
    #[test]
    fn coordinated_frames_render_and_toggling_them_keeps_later_page_layout() {
        let mut ui = PagePreview::default();
        let mut draws = DrawList::default();
        let size = (1440, 900);
        let snapshot = fixture().create_snapshot();
        for (selection, name) in [
            (1, "frame-classic"),
            (3, "frame-botanical"),
            (4, "frame-geometric"),
            (5, "frame-embroidered"),
        ] {
            ui.apply_selection(4, selection);
            paint_ready(&mut ui, &mut draws, size, 1, &snapshot, FontFamily::Spleen);
            assert!(!ui.cached.as_ref().unwrap().decoration.rings.is_empty());
            evidence(&draws, size.0, size.1, name);
        }
        let saved = ui.settings().validated().unwrap();
        let mut restored = PagePreview::default();
        restored.restore(saved);
        assert_eq!(restored.settings(), saved);
        let long = TextBuffer::from_string("Їжак у саду. ".repeat(2500)).create_snapshot();
        paint_ready(&mut ui, &mut draws, size, 2, &long, FontFamily::Spleen);
        ui.turn(1);
        paint_ready(&mut ui, &mut draws, size, 2, &long, FontFamily::Spleen);
        let scene = ui.cached.as_ref().unwrap().scene.clone();
        for selection in [0, 2, 3, 4, 5, 1] {
            ui.apply_selection(4, selection);
            paint_ready(&mut ui, &mut draws, size, 2, &long, FontFamily::Spleen);
            assert_eq!(ui.index, 1);
            assert!(Arc::ptr_eq(&scene, &ui.cached.as_ref().unwrap().scene));
            assert_eq!(
                ui.cached.as_ref().unwrap().decoration.rings.is_empty(),
                selection == 0
            );
        }
    }
    #[test]
    fn navigation_rebuilds_evicted_pages_and_revision_changes_reject_old_results() {
        let mut buffer = TextBuffer::from_string("«Їжак у саду. І\u{301}мла 👩‍🌾». ".repeat(2500));
        let snap = buffer.create_snapshot();
        let mut ui = PagePreview::default();
        let mut draws = DrawList::default();
        paint_ready(
            &mut ui,
            &mut draws,
            (980, 700),
            1,
            &snap,
            FontFamily::Spleen,
        );
        let first = ui.cached.as_ref().unwrap().scene.clone();
        for index in 1..10 {
            ui.turn(1);
            assert!(ui.transform.is_none());
            paint_ready(
                &mut ui,
                &mut draws,
                (980, 700),
                1,
                &snap,
                FontFamily::Spleen,
            );
            assert_eq!(ui.cached.as_ref().unwrap().index, index);
            if index == 1 {
                evidence(&draws, 980, 700, "page-2");
                let g = ui.cached.as_ref().unwrap().scene.glyphs[0].clone();
                let rect = ui.transform.unwrap().rect(g.hit);
                assert!(
                    matches!(ui.click((980,700), rect[0]+rect[2]/2.0, rect[1]+rect[3]/2.0), Action::Jump { scalar, .. } if scalar == g.source.start && scalar > 0)
                );
                ui.apply_selection(5, 1);
                paint_ready(
                    &mut ui,
                    &mut draws,
                    (980, 700),
                    1,
                    &snap,
                    FontFamily::Spleen,
                );
                evidence(&draws, 980, 700, "page-2-width");
                ui.apply_selection(5, 0);
            }
            assert!(ui.scenes.len() <= KEPT_PAGES);
            assert!(!ui
                .cached
                .as_ref()
                .unwrap()
                .scene
                .glyphs
                .iter()
                .any(|g| g.initial));
        }
        for _ in 0..9 {
            ui.turn(-1);
        }
        paint_ready(
            &mut ui,
            &mut draws,
            (980, 700),
            1,
            &snap,
            FontFamily::Spleen,
        );
        assert_eq!(ui.cached.as_ref().unwrap().scene, first);
        ui.turn(1);
        ui.paint(&mut draws, (980, 700), 1, &snap, FontFamily::Spleen);
        buffer.insert(0, "Ґ");
        let edited = buffer.create_snapshot();
        paint_ready(
            &mut ui,
            &mut draws,
            (980, 700),
            1,
            &edited,
            FontFamily::Spleen,
        );
        assert_eq!(ui.index, 0);
        assert_eq!(ui.cached.as_ref().unwrap().key.1, edited.revision);
        assert_eq!(ui.checkpoints.len(), 2);
        assert_eq!(ui.cached.as_ref().unwrap().scene.glyphs[0].ch, 'Ґ');
        ui.close();
        assert!(ui.worker.is_none());
    }
    #[test]
    fn long_manuscript_preview_turns_every_page_and_preserves_jump_targets() {
        let project = crate::publication_project::load(std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/publication/long-manuscript.textedpub"
        )))
        .unwrap();
        let snapshot = project.snapshot().unwrap();
        for mode in crate::publication::RenderMode::ALL {
            let mut ui = PagePreview::default();
            ui.restore(crate::publication::Settings {
                render_mode: mode,
                ..project.settings
            });
            let size = (1180, 940);
            let mut draws = DrawList::default();
            let mut source = String::new();
            let mut count = 0;
            loop {
                paint_ready(&mut ui, &mut draws, size, 71, &snapshot, FontFamily::Spleen);
                let physical = ui.cached.as_ref().unwrap().scene.clone();
                assert_eq!(ui.cached.as_ref().unwrap().index, count);
                for glyph in &physical.glyphs {
                    source.extend(
                        snapshot
                            .content
                            .slice(glyph.source.clone())
                            .chars()
                            .filter(|c| !c.is_whitespace()),
                    );
                }
                evidence(
                    &draws,
                    size.0,
                    size.1,
                    &format!("long-{}-{}", mode.name().to_lowercase(), count + 1),
                );
                // Zoom changes the display transform, never pagination or artwork.
                ui.zoom = Zoom::Width;
                paint_ready(&mut ui, &mut draws, size, 71, &snapshot, FontFamily::Spleen);
                assert!(Arc::ptr_eq(&physical, &ui.cached.as_ref().unwrap().scene));
                ui.zoom = Zoom::Fit;
                paint_ready(&mut ui, &mut draws, size, 71, &snapshot, FontFamily::Spleen);
                let glyph = physical
                    .glyphs
                    .iter()
                    .find(|g| !g.initial && !g.ch.is_whitespace())
                    .unwrap();
                let r = ui.transform.unwrap().rect(glyph.hit);
                assert!(
                    matches!(ui.click(size, r[0]+r[2]/2.0, r[1]+r[3]/2.0), Action::Jump { document: 71, scalar, .. } if scalar == glyph.source.start)
                );
                count += 1;
                if !physical.has_more {
                    break;
                }
                ui.turn(1);
                assert!(count < 30);
            }
            assert!(count > 3);
            assert_eq!(
                source,
                project
                    .text
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .collect::<String>()
            );
        }
    }
    fn evidence(draws: &DrawList, w: usize, h: usize, name: &str) {
        if let Some(dir) = std::env::var_os("TEXTED_PAGE_EVIDENCE") {
            use std::io::Write;
            std::fs::create_dir_all(&dir).unwrap();
            let mut raster = crate::raster::Rasterizer::default();
            let pixels = raster
                .render(
                    draws,
                    w as u32,
                    h as u32,
                    crate::framebuffer::ScreenMapping::new((w as u32, h as u32), None),
                )
                .unwrap();
            let mut file =
                std::fs::File::create(std::path::PathBuf::from(dir).join(format!("{name}.ppm")))
                    .unwrap();
            write!(file, "P6\n{w} {h}\n255\n").unwrap();
            file.write_all(pixels).unwrap();
        }
    }
    fn paint_ready(
        ui: &mut PagePreview,
        draws: &mut DrawList,
        size: (usize, usize),
        document: u64,
        snapshot: &BufferSnapshot,
        family: FontFamily,
    ) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            ui.paint(draws, size, document, snapshot, family);
            if ui.cached.is_some() {
                return;
            }
            assert!(ui.error.is_none(), "{:?}", ui.error);
            assert!(
                std::time::Instant::now() < deadline,
                "page did not complete"
            );
            std::thread::yield_now();
        }
    }
    fn fixture() -> TextBuffer {
        TextBuffer::from_string(format!("Їжак прокинувся у тихому саду. {}\n\nЄ стежка поміж дерев. {}\n\nҐанок дивиться на схід. {}",
            "Світло торкається листя, а вітер змінює ритм гілок. ".repeat(6),
            "Слова складаються у рядки, залишаючи простір для думки. ".repeat(6),
            "Сторінка зберігає тишу, колір і відчуття ранку. ".repeat(5)))
    }
    #[test]
    fn zoom_reuses_physical_layout_and_hit_testing_tracks_the_initial() {
        let buffer = fixture();
        let snap = buffer.create_snapshot();
        let mut ui = PagePreview::default();
        let mut draws = DrawList::default();
        paint_ready(
            &mut ui,
            &mut draws,
            (980, 700),
            7,
            &snap,
            FontFamily::Spleen,
        );
        let physical = ui.cached.as_ref().unwrap().scene.clone();
        let retained = ui.cached.as_ref().unwrap().scene.glyphs.as_ptr();
        for zoom in [Zoom::Width, Zoom::Fit] {
            ui.zoom = zoom;
            paint_ready(
                &mut ui,
                &mut draws,
                (980, 700),
                7,
                &snap,
                FontFamily::Spleen,
            );
            assert_eq!(ui.cached.as_ref().unwrap().scene, physical);
            assert_eq!(ui.cached.as_ref().unwrap().scene.glyphs.as_ptr(), retained);
            let cap = physical.glyphs.iter().find(|g| g.initial).unwrap();
            let rect = ui.transform.unwrap().rect(cap.hit);
            assert!(
                matches!(ui.click((980,700),rect[0]+rect[2]/2.0,rect[1]+rect[3]/2.0),Action::Jump {document:7,revision,scalar:0} if revision == snap.revision)
            );
        }
        assert_eq!(
            buffer.create_snapshot().content.to_string(),
            snap.content.to_string()
        );
    }
    #[test]
    fn changes_rebuild_only_the_target_document_and_preview_controls_never_edit_text() {
        let mut buffer = fixture();
        let original = buffer.create_snapshot();
        let mut ui = PagePreview::default();
        let mut other = PagePreview::default();
        let mut draws = DrawList::default();
        paint_ready(
            &mut ui,
            &mut draws,
            (980, 700),
            7,
            &original,
            FontFamily::Spleen,
        );
        let before = ui.cached.as_ref().unwrap().scene.clone();
        ui.apply_selection(0, 3);
        assert!(ui.transform.is_none());
        ui.apply_selection(1, 5);
        paint_ready(
            &mut ui,
            &mut draws,
            (980, 700),
            7,
            &original,
            FontFamily::Spleen,
        );
        assert_ne!(ui.cached.as_ref().unwrap().scene, before);
        paint_ready(
            &mut other,
            &mut draws,
            (980, 700),
            8,
            &original,
            FontFamily::Spleen,
        );
        assert_eq!(other.cached.as_ref().unwrap().scene, before);
        assert_eq!(
            buffer.create_snapshot().content.to_string(),
            original.content.to_string()
        );
        buffer.insert(0, "Ґ");
        let after = buffer.create_snapshot();
        paint_ready(
            &mut ui,
            &mut draws,
            (980, 700),
            7,
            &after,
            FontFamily::Spleen,
        );
        assert_eq!(
            ui.cached
                .as_ref()
                .unwrap()
                .scene
                .glyphs
                .iter()
                .find(|g| g.initial)
                .unwrap()
                .ch,
            'Ґ'
        );
        assert_eq!(ui.cached.as_ref().unwrap().key.1, after.revision);
    }
    #[test]
    fn preview_clips_and_small_windows_always_have_a_back_button() {
        let snap = fixture().create_snapshot();
        for (w, h) in [(1440, 900), (980, 700), (480, 360), (320, 200), (160, 144)] {
            let mut ui = PagePreview::default();
            let mut draws = DrawList::default();
            paint_ready(&mut ui, &mut draws, (w, h), 1, &snap, FontFamily::Spleen);
            for d in &draws.draws {
                assert!(d.rect[0] >= 0.0 && d.rect[1] >= 0.0);
                assert!(
                    d.rect[0] + d.rect[2] <= w as f32 + 0.001
                        && d.rect[1] + d.rect[3] <= h as f32 + 0.001
                );
            }
            let r = Geometry::new(w, h, false).controls[6];
            assert!(r.x + r.w <= w && r.y + r.h <= h);
            assert!(matches!(
                ui.click((w, h), (r.x + 4) as f32, (r.y + 4) as f32),
                Action::Close
            ));
            evidence(&draws, w, h, &format!("a4-{w}x{h}"));
        }
    }
}
