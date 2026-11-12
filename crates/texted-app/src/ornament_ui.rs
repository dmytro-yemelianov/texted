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
    pub fn hit(&self, x: f32, y: f32, editing: LaceStyle) -> Option<Action> {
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
    shape: [f32; 3],
    thumb: Arc<Sprite>,
    stroke: Arc<Sprite>,
    rule: Arc<Sprite>,
    flourish: Arc<Sprite>,
}
/// One sample per style; shape changes replace that slot. Repainting a frame builds no paths.
#[derive(Default)]
pub(super) struct Previews {
    samples: [Option<Sample>; 13],
}
impl Previews {
    fn sample(&mut self, style: LaceStyle, shape: [f32; 3]) -> &Sample {
        let index = style as usize;
        if self.samples[index]
            .as_ref()
            .is_none_or(|s| s.shape != shape)
        {
            self.samples[index] = Some(Sample {
                shape,
                thumb: Arc::new(styled(&[[0.5, 0.5], [44.5, 0.5]], style, 0, shape)),
                stroke: Arc::new(styled(&[[0.5, 0.5], [180.5, 0.5]], style, 0, shape)),
                rule: Arc::new(divider(180.0, 16.0, style, 0, shape)),
                flourish: Arc::new(flourish([8.0, 16.0], 4.0, style, 0, shape)),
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
                let sample = self.sample(style, look.shape());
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
            "Preview: window / Kitty".to_owned()
        } else if let Some(reason) = unavailable {
            format!("Preview only: {reason}")
        } else if compact {
            format!("{} preview", editing.name())
        } else {
            format!(
                "{} preview  /  {}",
                editing.name(),
                if styles.get(editing).on {
                    "Enabled"
                } else {
                    "Off"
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
                r.w.saturating_sub(12),
            );
        }
        if cells {
            return;
        }
        let look = styles.get(editing);
        let sample = self.sample(editing, look.shape());
        let color = look.colour.resolve(c);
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
        let before = previews.sample(LaceStyle::Vine, shape).stroke.clone();
        assert!(Arc::ptr_eq(
            &before,
            &previews.sample(LaceStyle::Vine, shape).stroke
        ));
        let changed = previews
            .sample(LaceStyle::Vine, [shape[0] + 2.0, shape[1], shape[2]])
            .stroke
            .clone();
        assert!(!Arc::ptr_eq(&before, &changed));
        assert_ne!(before.coverage, changed.coverage);
        for style in LaceStyle::ALL {
            previews.sample(style, styles.get(style).shape());
        }
        assert_eq!(
            previews.samples.iter().flatten().count(),
            LaceStyle::ALL.len()
        );
    }
}
