//! Direct ornament selection and cached previews, using the editor's stroke renderer.
use super::{draw_box, draw_rect, label, DrawList, FontEngine, LaceStyle, Palette, Panel, Rect};
use crate::lace::{
    sprite::Sprite,
    style::{divider, flourish, styled},
};
use crate::visuals::LaceStyles;
use std::sync::Arc;

pub(super) enum Action {
    Select(LaceStyle),
    Toggle(LaceStyle),
    Step(isize),
    Regenerate,
}
pub(super) struct Layout {
    pub panel: Panel,
    pub gallery: Rect,
    pub preview: Rect,
    pub wide: bool,
    pub(super) card_step: usize,
}
impl Layout {
    pub fn new(width: usize, height: usize, compact: bool, position: Option<(f32, f32)>) -> Self {
        Self::for_gallery(width, height, compact, position, LaceStyle::ALL.len(), 8)
    }
    pub(super) fn for_gallery(
        width: usize,
        height: usize,
        compact: bool,
        position: Option<(f32, f32)>,
        items: usize,
        rows: usize,
    ) -> Self {
        let mut p = Panel::new(width, height, compact);
        let header = p.row_top;
        let tail = if compact { 32 } else { 80 };
        let wide =
            width >= if compact { 600 } else { 720 } && height >= if compact { 320 } else { 540 };
        let mut preview_h = if compact { 32 } else { 104 };
        let mut card_step = if compact { 16 } else { 28 };
        if wide {
            card_step = card_step.min(height.saturating_sub(header + tail) / items.max(1));
        }
        if !wide {
            let extra = height.saturating_sub(header + tail + p.step);
            card_step = card_step.min(extra / 2);
            preview_h = preview_h.min(extra.saturating_sub(card_step));
        }
        let gallery_w;
        if wide {
            p.rect.w = width
                .saturating_sub(p.pad)
                .min(if compact { 640 } else { 880 })
                / 8
                * 8;
            gallery_w = if compact { 184 } else { 208 };
            p.label_left = gallery_w + 2 * p.pad;
            p.input = p.label_left + if compact { 72 } else { 128 };
            p.row_top += preview_h;
        } else {
            gallery_w = p.rect.w.saturating_sub(2 * p.pad);
            p.row_top += card_step + preview_h;
        }
        p.rows = (height.saturating_sub(p.row_top + tail) / p.step).clamp(1, rows);
        let body_end =
            (p.row_top + p.rows * p.step).max(if wide { header + card_step * items } else { 0 });
        p.rect.h = body_end + tail;
        p.buttons = body_end + if compact { 0 } else { 16 };
        let unit = if compact { 8 } else { 16 };
        p.rect.x = width.saturating_sub(p.rect.w) / 2 / 8 * 8;
        p.rect.y = height.saturating_sub(p.rect.h) / 2 / unit * unit;
        if let Some((x, y)) = position {
            p.rect.x = x.max(0.0).min(width.saturating_sub(p.rect.w) as f32) as usize / 8 * 8;
            p.rect.y =
                y.max(0.0).min(height.saturating_sub(p.rect.h) as f32) as usize / unit * unit;
        }
        let gallery = Rect {
            x: p.rect.x + p.pad,
            y: p.rect.y + header,
            w: gallery_w,
            h: if wide { card_step * items } else { card_step },
        };
        let preview = Rect {
            x: p.rect.x + if wide { p.label_left } else { p.pad },
            y: p.rect.y + header + if wide { 0 } else { card_step },
            w: p.rect.w.saturating_sub(if wide {
                p.label_left + p.pad
            } else {
                2 * p.pad
            }),
            h: preview_h,
        };
        Self {
            panel: p,
            gallery,
            preview,
            wide,
            card_step,
        }
    }
    pub fn cards(&self, editing: LaceStyle) -> Vec<(LaceStyle, Rect)> {
        if self.wide {
            LaceStyle::ALL
                .into_iter()
                .enumerate()
                .map(|(i, style)| {
                    (
                        style,
                        Rect {
                            y: self.gallery.y + i * self.card_step,
                            h: self.card_step - 2,
                            ..self.gallery
                        },
                    )
                })
                .collect()
        } else {
            vec![(
                editing,
                Rect {
                    x: self.gallery.x + self.card_step,
                    w: self.gallery.w.saturating_sub(2 * self.card_step),
                    ..self.gallery
                },
            )]
        }
    }
    fn checkbox(&self, card: Rect) -> Rect {
        Rect {
            w: self.card_step.min(card.w),
            ..card
        }
    }
    pub fn variant_button(&self) -> Rect {
        let compact = self.panel.pad == 8;
        let w = if compact { 56 } else { 112 };
        if self.preview.h < 28 || self.preview.w < w + 100 {
            return Rect {
                x: 0,
                y: 0,
                w: 0,
                h: 0,
            };
        }
        Rect {
            x: self.preview.x + self.preview.w - w - 8,
            y: self.preview.y + 4,
            w,
            h: if compact { 16 } else { 24 },
        }
    }
    pub fn hit(&self, x: f32, y: f32, editing: LaceStyle) -> Option<Action> {
        if self.variant_button().contains(x, y) {
            return Some(Action::Regenerate);
        }
        for (style, card) in self.cards(editing) {
            if self.checkbox(card).contains(x, y) {
                return Some(Action::Toggle(style));
            }
            if card.contains(x, y) {
                return Some(Action::Select(style));
            }
        }
        if !self.wide && self.gallery.contains(x, y) {
            return Some(Action::Step(
                if x < (self.gallery.x + self.card_step) as f32 {
                    -1
                } else {
                    1
                },
            ));
        }
        None
    }
}

struct Sample {
    tick: u64,
    shape: [f32; 3],
    seed: u32,
    recipe: crate::visuals::FlourishSettings,
    thumb: Arc<Sprite>,
    stroke: Arc<Sprite>,
    rule: Arc<Sprite>,
    flourish: Arc<Sprite>,
}
/// One sample per style; shape changes replace that slot. Repainting a frame builds no paths.
#[derive(Default)]
pub(super) struct Previews {
    samples: [Option<Sample>; 14],
    start: Option<std::time::Instant>,
    variants: Option<FlourishSamples>,
}
struct FlourishSamples {
    key: (LaceStyle, [f32; 3], crate::visuals::FlourishSettings, u32),
    sprites: Vec<Arc<Sprite>>,
}
pub(super) struct FlourishLayout {
    pub panel: Panel,
    pub preview: Rect,
    pub button: Rect,
}
pub(super) fn flourish_layout(
    width: usize,
    height: usize,
    compact: bool,
    position: Option<(f32, f32)>,
) -> FlourishLayout {
    let mut p = Panel::new(width, height, compact);
    let header = p.row_top;
    let tail = if compact { 32 } else { 80 };
    let preview_h =
        (if compact { 64 } else { 112 }).min(height.saturating_sub(header + tail + p.step));
    p.row_top += preview_h;
    p.rows = (height.saturating_sub(p.row_top + tail) / p.step).clamp(1, 8);
    p.buttons = p.row_top + p.rows * p.step + if compact { 0 } else { 16 };
    p.rect.h = p.row_top + p.rows * p.step + tail;
    let unit = if compact { 8 } else { 16 };
    p.rect.y = height.saturating_sub(p.rect.h) / 2 / unit * unit;
    if let Some((x, y)) = position {
        p.rect.x = x.max(0.0).min(width.saturating_sub(p.rect.w) as f32) as usize / 8 * 8;
        p.rect.y = y.max(0.0).min(height.saturating_sub(p.rect.h) as f32) as usize / unit * unit;
    }
    let preview = Rect {
        x: p.rect.x + p.pad,
        y: p.rect.y + header,
        w: p.rect.w.saturating_sub(2 * p.pad),
        h: preview_h,
    };
    let bw = if compact { 56 } else { 112 };
    let button = if preview.h >= 48 && preview.w >= bw + 100 {
        Rect {
            x: preview.x + preview.w - bw - 4,
            y: preview.y + 2,
            w: bw,
            h: if compact { 16 } else { 24 },
        }
    } else {
        Rect {
            x: 0,
            y: 0,
            w: 0,
            h: 0,
        }
    };
    FlourishLayout {
        panel: p,
        preview,
        button,
    }
}
impl Previews {
    #[allow(clippy::too_many_arguments)]
    pub fn paint_flourishes(
        &mut self,
        draws: &mut DrawList,
        font: &mut FontEngine,
        layout: &FlourishLayout,
        size: (usize, usize),
        styles: &LaceStyles,
        seed: u32,
        style: LaceStyle,
        c: &Palette,
        cells: bool,
    ) {
        let r = layout.preview;
        if r.h < 24 {
            return;
        }
        draw_box(
            draws,
            size.0,
            size.1,
            r.x,
            r.y,
            r.w,
            r.h.saturating_sub(4),
            c.bg,
            c.panel_border,
        );
        label(
            draws,
            font,
            size,
            (r.x + 4, r.y + 3),
            &format!("{} / візерунок {}", style.name(), seed),
            c.status_text,
            r.w.saturating_sub(layout.button.w + 16),
        );
        let b = layout.button;
        if b.w > 0 {
            draw_box(
                draws,
                size.0,
                size.1,
                b.x,
                b.y,
                b.w,
                b.h,
                c.button_bg,
                c.button_border,
            );
            label(
                draws,
                font,
                size,
                (b.x + 4, b.y + 2),
                if b.w < 100 {
                    "Новий"
                } else {
                    "Новий візерунок"
                },
                c.text,
                b.w - 8,
            );
        }
        if cells {
            return;
        }
        let shape = styles.get(style).shape();
        let key = (style, shape, styles.flourish, seed);
        if self.variants.as_ref().is_none_or(|v| v.key != key) {
            self.variants = Some(FlourishSamples {
                key,
                sprites: (0..6)
                    .map(|i| {
                        Arc::new(flourish(
                            [8.0, 16.0],
                            4.0,
                            style,
                            seed.wrapping_add(i),
                            shape,
                            styles.flourish,
                        ))
                    })
                    .collect(),
            });
        }
        let count = (r.w / 90).clamp(1, 6);
        let step = r.w / count;
        for (i, sprite) in self
            .variants
            .as_ref()
            .unwrap()
            .sprites
            .iter()
            .take(count)
            .enumerate()
        {
            stamp(
                draws,
                font,
                Rect {
                    x: r.x + i * step + 4,
                    y: r.y + 30,
                    w: step.saturating_sub(8),
                    h: r.h.saturating_sub(38),
                },
                sprite,
                styles.get(style).colour.resolve(c),
                3.0,
            );
        }
    }

    fn sample(
        &mut self,
        style: LaceStyle,
        shape: [f32; 3],
        seed: u32,
        recipe: crate::visuals::FlourishSettings,
        animate: bool,
    ) -> &Sample {
        let clock = self
            .start
            .get_or_insert_with(std::time::Instant::now)
            .elapsed()
            .as_secs_f64();
        let tick = if style == LaceStyle::Tesla && animate {
            (clock * 16.) as u64
        } else {
            0
        };
        let sprite = |path: &[[f32; 2]]| {
            if style == LaceStyle::Tesla {
                crate::lace::style::animated_paths(path, style, seed, shape, tick as f64 / 16.)
                    .paint_smooth()
            } else {
                styled(path, style, seed, shape)
            }
        };
        let index = style as usize;
        if self.samples[index].as_ref().is_none_or(|s| {
            s.shape != shape || s.seed != seed || s.recipe != recipe || s.tick != tick
        }) {
            self.samples[index] = Some(Sample {
                tick,
                shape,
                seed,
                recipe,
                thumb: Arc::new(sprite(&[[0.5, 0.5], [44.5, 0.5]])),
                stroke: Arc::new(sprite(&[[0.5, 0.5], [180.5, 0.5]])),
                rule: Arc::new(divider(180.0, 16.0, style, seed, shape)),
                flourish: Arc::new(flourish([8.0, 16.0], 4.0, style, seed, shape, recipe)),
            });
        }
        self.samples[index].as_ref().unwrap()
    }
    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &mut self,
        draws: &mut DrawList,
        font: &mut FontEngine,
        layout: &Layout,
        size: (usize, usize),
        styles: &LaceStyles,
        seed: u32,
        editing: LaceStyle,
        palette: &Palette,
        focused: bool,
        cells: bool,
        unavailable: Option<&str>,
    ) {
        let c = palette;
        let compact = layout.panel.pad == 8;
        let dy = 4;
        for (style, card) in layout.cards(editing) {
            let look = styles.get(style);
            let selected = style == editing;
            let border = if selected {
                c.input_active
            } else {
                c.input_border
            };
            draw_box(
                draws, size.0, size.1, card.x, card.y, card.w, card.h, c.input_bg, border,
            );
            if selected && focused {
                draw_rect(
                    draws,
                    size.0,
                    size.1,
                    card.x,
                    card.y,
                    2,
                    card.h,
                    c.status_accent,
                );
            }
            let check = layout.checkbox(card);
            let box_size = (if compact { 8 } else { 14 }).min(check.h.saturating_sub(2));
            let bx = check.x + check.w.saturating_sub(box_size) / 2;
            let by = check.y + check.h.saturating_sub(box_size) / 2;
            draw_box(
                draws,
                size.0,
                size.1,
                bx,
                by,
                box_size,
                box_size,
                c.input_bg,
                if look.on {
                    c.status_accent
                } else {
                    c.status_text
                },
            );
            if look.on && box_size > 6 {
                draw_rect(
                    draws,
                    size.0,
                    size.1,
                    bx + 3,
                    by + 3,
                    box_size - 6,
                    box_size - 6,
                    c.status_accent,
                );
            }
            let text_x = check.x + check.w;
            let sample_w = if layout.wide {
                if compact {
                    44
                } else {
                    60
                }
            } else {
                0
            };
            font.draw_preview(
                draws,
                [size.0 as f32, size.1 as f32],
                [text_x as f32, (card.y + dy) as f32],
                [
                    card.w.saturating_sub(check.w + sample_w + 4) as f32,
                    card.h.saturating_sub(2 * dy) as f32,
                ],
                style.name(),
                if selected || look.on {
                    c.text
                } else {
                    c.status_text
                },
            );
            if sample_w > 0 && !cells {
                let sample =
                    self.sample(style, look.shape(), seed, styles.flourish, style == editing);
                stamp(
                    draws,
                    font,
                    Rect {
                        x: card.x + card.w - sample_w - 4,
                        y: card.y + 2,
                        w: sample_w,
                        h: card.h.saturating_sub(4),
                    },
                    &sample.thumb,
                    look.colour.resolve(c),
                    1.0,
                );
            }
        }
        if !layout.wide {
            for (x, text) in [
                (layout.gallery.x, "<"),
                (
                    layout.gallery.x + layout.gallery.w.saturating_sub(layout.card_step),
                    ">",
                ),
            ] {
                label(
                    draws,
                    font,
                    size,
                    (x + 3, layout.gallery.y + dy),
                    text,
                    c.status_accent,
                    layout.card_step.saturating_sub(4),
                );
            }
        }
        let r = layout.preview;
        draw_box(
            draws,
            size.0,
            size.1,
            r.x,
            r.y,
            r.w,
            r.h.saturating_sub(4),
            c.bg,
            c.panel_border,
        );
        let heading = if cells {
            "Перегляд: вікно / Kitty".to_owned()
        } else if let Some(reason) = unavailable {
            format!("Лише перегляд: {reason}")
        } else if compact {
            format!("Перегляд: {}", editing.name())
        } else {
            format!(
                "{} / візерунок {} / {}",
                editing.name(),
                seed,
                if styles.get(editing).on {
                    "Увімкнено"
                } else {
                    "Вимк."
                }
            )
        };
        if r.h >= if compact { 28 } else { 48 } {
            label(
                draws,
                font,
                size,
                (r.x + 6, r.y + 4),
                &heading,
                c.status_text,
                r.w.saturating_sub(12 + layout.variant_button().w),
            );
        }
        let button = layout.variant_button();
        if button.w > 0 {
            draw_box(
                draws,
                size.0,
                size.1,
                button.x,
                button.y,
                button.w,
                button.h,
                c.button_bg,
                c.button_border,
            );
            label(
                draws,
                font,
                size,
                (button.x + 4, button.y + 2),
                if compact {
                    "Новий"
                } else {
                    "Новий візерунок"
                },
                c.text,
                button.w - 8,
            );
        }
        if cells {
            return;
        }
        let look = styles.get(editing);
        let sample = self.sample(editing, look.shape(), seed, styles.flourish, true);
        let color = if editing == LaceStyle::Tesla {
            crate::editor_view::mix(look.colour.resolve(c), c.text, 0.6)
        } else {
            look.colour.resolve(c)
        };
        if r.h < if compact { 28 } else { 48 } {
            stamp(
                draws,
                font,
                Rect {
                    x: r.x + 4,
                    y: r.y + 2,
                    w: r.w.saturating_sub(8),
                    h: r.h.saturating_sub(6),
                },
                &sample.stroke,
                color,
                1.0,
            );
            return;
        }
        if compact {
            stamp(
                draws,
                font,
                Rect {
                    x: r.x + 6,
                    y: r.y + 15,
                    w: r.w.saturating_sub(12),
                    h: r.h.saturating_sub(19),
                },
                &sample.stroke,
                color,
                1.0,
            );
        } else if r.h >= 100 {
            let text_h = 24;
            let half = r.w.saturating_sub(24) / 2;
            stamp(
                draws,
                font,
                Rect {
                    x: r.x + 8,
                    y: r.y + text_h,
                    w: r.w.saturating_sub(16),
                    h: 30,
                },
                &sample.stroke,
                color,
                2.0,
            );
            stamp(
                draws,
                font,
                Rect {
                    x: r.x + 8,
                    y: r.y + 58,
                    w: half,
                    h: 36,
                },
                &sample.rule,
                color,
                1.0,
            );
            stamp(
                draws,
                font,
                Rect {
                    x: r.x + 16 + half,
                    y: r.y + 58,
                    w: half,
                    h: 36,
                },
                &sample.flourish,
                color,
                2.0,
            );
        } else {
            stamp(
                draws,
                font,
                Rect {
                    x: r.x + 6,
                    y: r.y + 24,
                    w: r.w.saturating_sub(12),
                    h: r.h.saturating_sub(30),
                },
                &sample.stroke,
                color,
                1.0,
            );
        }
    }
}
fn stamp(
    draws: &mut DrawList,
    font: &mut FontEngine,
    r: Rect,
    sprite: &Arc<Sprite>,
    color: u32,
    max_scale: f32,
) {
    if r.w == 0 || r.h == 0 || sprite.width == 0 || sprite.height == 0 {
        return;
    }
    let scale = (r.w as f32 / sprite.width as f32)
        .min(r.h as f32 / sprite.height as f32)
        .min(max_scale);
    let (w, h) = (sprite.width as f32 * scale, sprite.height as f32 * scale);
    let glyph = font.sprite_glyph(sprite);
    draws.push_within(
        [
            r.x as f32 + (r.w as f32 - w) * 0.5,
            r.y as f32 + (r.h as f32 - h) * 0.5,
            w,
            h,
        ],
        [
            r.x as f32,
            r.y as f32,
            (r.x + r.w) as f32,
            (r.y + r.h) as f32,
        ],
        color,
        Some(glyph),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flourish_preview_retains_six_samples_and_rebuilds_after_a_trait_change() {
        let mut cache = Previews::default();
        let mut draws = DrawList::default();
        let mut font = FontEngine::new(16.0);
        let mut styles = LaceStyles::default();
        let layout = flourish_layout(980, 700, false, None);
        let palette = crate::appearance::Theme::ModernDark.palette();
        let paint = |cache: &mut Previews,
                     draws: &mut DrawList,
                     font: &mut FontEngine,
                     styles: &LaceStyles| {
            cache.paint_flourishes(
                draws,
                font,
                &layout,
                (980, 700),
                styles,
                1,
                LaceStyle::Lines,
                &palette,
                false,
            )
        };
        paint(&mut cache, &mut draws, &mut font, &styles);
        let original = cache.variants.as_ref().unwrap().sprites.clone();
        assert_eq!(original.len(), 6);
        paint(&mut cache, &mut draws, &mut font, &styles);
        assert!(original
            .iter()
            .zip(&cache.variants.as_ref().unwrap().sprites)
            .all(|(a, b)| Arc::ptr_eq(a, b)));
        styles.flourish.curl = 1.0;
        paint(&mut cache, &mut draws, &mut font, &styles);
        assert_ne!(original, cache.variants.as_ref().unwrap().sprites);
        assert_eq!(cache.variants.as_ref().unwrap().sprites.len(), 6);
    }
    #[test]
    fn gallery_preview_and_controls_fit_without_overlapping() {
        for (w, h, compact) in [
            (980, 700, false),
            (720, 540, false),
            (700, 500, false),
            (320, 200, false),
            (640, 350, true),
            (320, 200, true),
            (160, 144, true),
        ] {
            let l = Layout::new(w, h, compact, None);
            let p = &l.panel;
            assert!(
                p.rect.x + p.rect.w <= w && p.rect.y + p.rect.h <= h,
                "{w}x{h}"
            );
            for (_, card) in l.cards(LaceStyle::Vine) {
                assert!(card.x + card.w <= w && card.y + card.h <= p.done().y);
                assert!(!l.preview.contains(card.x as f32 + 1.0, card.y as f32 + 1.0));
                assert!(l
                    .hit(card.x as f32 + 1.0, card.y as f32 + 1.0, LaceStyle::Vine)
                    .is_some());
            }
            assert!(l.preview.y + l.preview.h <= p.row(0).y);
            assert!(p.row(p.rows - 1).y + p.row_h <= p.done().y);
            assert!(p.reset().x + p.reset().w < p.done().x);
        }
        assert_eq!(
            Layout::new(980, 700, false, None)
                .cards(LaceStyle::Vine)
                .len(),
            LaceStyle::ALL.len()
        );
    }
    #[test]
    fn repeated_previews_reuse_sprites_and_shape_changes_replace_one_slot() {
        let mut previews = Previews::default();
        let styles = LaceStyles::default();
        let shape = styles.vine.shape();
        let before = previews
            .sample(LaceStyle::Vine, shape, 1, Default::default(), false)
            .stroke
            .clone();
        assert!(Arc::ptr_eq(
            &before,
            &previews
                .sample(LaceStyle::Vine, shape, 1, Default::default(), false)
                .stroke
        ));
        let changed = previews
            .sample(
                LaceStyle::Vine,
                [shape[0] + 2.0, shape[1], shape[2]],
                1,
                Default::default(),
                false,
            )
            .stroke
            .clone();
        assert!(!Arc::ptr_eq(&before, &changed));
        assert_ne!(before.coverage, changed.coverage);
        let seeded = previews
            .sample(LaceStyle::Vine, shape, 2, Default::default(), false)
            .stroke
            .clone();
        assert_ne!(before.coverage, seeded.coverage);
        assert!(Arc::ptr_eq(
            &seeded,
            &previews
                .sample(LaceStyle::Vine, shape, 2, Default::default(), false)
                .stroke
        ));
        let original = previews
            .sample(LaceStyle::Vine, shape, 1, Default::default(), false)
            .stroke
            .clone();
        assert_eq!(before.coverage, original.coverage);
        for style in LaceStyle::ALL {
            previews.sample(
                style,
                styles.get(style).shape(),
                1,
                Default::default(),
                false,
            );
        }
        assert_eq!(
            previews.samples.iter().flatten().count(),
            LaceStyle::ALL.len()
        );
    }
    #[test]
    fn tesla_preview_moves_and_keeps_preferences_unchanged() {
        use crate::{
            appearance::Appearance,
            appearance_ui::{AppearanceUi, ORN_EDIT},
            framebuffer::ScreenMapping,
            raster::Rasterizer,
        };
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        ui.set_focus(ORN_EDIT);
        ui.editing = LaceStyle::Tesla;
        ui.toggle_ornament();
        assert!(ui.motion_preview_active());
        let settings = ui.settings.clone();
        let mut font = FontEngine::new(18.);
        let mut previous = None;
        for frame in 0..2 {
            ui.ornament_previews.start =
                Some(std::time::Instant::now() - std::time::Duration::from_secs(frame));
            let mut draws = DrawList::default();
            ui.paint(&mut draws, &mut font, 980, 700, false);
            let mut raster = Rasterizer::default();
            let image = raster
                .render(&draws, 980, 700, ScreenMapping::new((980, 700), None))
                .unwrap()
                .to_vec();
            if let Some(previous) = previous {
                assert!(image != previous);
            }
            assert_eq!(ui.settings, settings);
            if let Some(dir) = std::env::var_os("TEXTED_INK_REVIEW") {
                use std::io::Write;
                std::fs::create_dir_all(&dir).unwrap();
                let mut file = std::fs::File::create(
                    std::path::PathBuf::from(dir).join(format!("tesla-ui-{frame}.ppm")),
                )
                .unwrap();
                write!(file, "P6\n980 700\n255\n").unwrap();
                file.write_all(&image).unwrap();
            }
            previous = Some(image);
        }
    }
}
