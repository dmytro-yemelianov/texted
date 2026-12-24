//! Direct selection and previews for the local UPA divider pack.
use super::{draw_box, draw_rect, label, ornament::Layout, DrawList, FontEngine, Palette, Rect};
use crate::lace::archive::{self, Settings};

pub(super) fn layout(w: usize, h: usize, compact: bool, position: Option<(f32, f32)>) -> Layout {
    Layout::for_gallery(w, h, compact, position, archive::patterns().len(), 7)
}
pub(super) fn cards(layout: &Layout, editing: u16) -> Vec<(u16, Rect)> {
    if layout.wide {
        archive::patterns()
            .iter()
            .enumerate()
            .map(|(i, p)| {
                (
                    p.number,
                    Rect {
                        y: layout.gallery.y + i * layout.card_step,
                        h: layout.card_step - 2,
                        ..layout.gallery
                    },
                )
            })
            .collect()
    } else {
        vec![(
            editing,
            Rect {
                x: layout.gallery.x + layout.card_step,
                w: layout.gallery.w.saturating_sub(2 * layout.card_step),
                ..layout.gallery
            },
        )]
    }
}
pub(super) enum Action {
    Select(u16),
    Step(isize),
}
pub(super) fn hit(layout: &Layout, x: f32, y: f32, editing: u16) -> Option<Action> {
    for (number, card) in cards(layout, editing) {
        if card.contains(x, y) {
            return Some(Action::Select(number));
        }
    }
    if !layout.wide && layout.gallery.contains(x, y) {
        return Some(Action::Step(
            if x < (layout.gallery.x + layout.card_step) as f32 {
                -1
            } else {
                1
            },
        ));
    }
    None
}
#[derive(Default)]
pub(super) struct Previews {
    cache: archive::Cache,
}
impl Previews {
    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &mut self,
        draws: &mut DrawList,
        font: &mut FontEngine,
        layout: &Layout,
        size: (usize, usize),
        settings: Settings,
        editing: u16,
        row_height: u16,
        palette: &Palette,
        focused: bool,
        active: bool,
        cells: bool,
        unavailable: Option<&str>,
    ) {
        let compact = layout.panel.pad == 8;
        for (number, card) in cards(layout, editing) {
            let chosen = number == editing;
            draw_box(
                draws,
                size.0,
                size.1,
                card.x,
                card.y,
                card.w,
                card.h,
                palette.input_bg,
                if chosen {
                    palette.input_active
                } else {
                    palette.input_border
                },
            );
            if chosen && focused {
                draw_rect(
                    draws,
                    size.0,
                    size.1,
                    card.x,
                    card.y,
                    2,
                    card.h,
                    palette.status_accent,
                );
            }
            let title = if compact {
                format!("#{number:03}")
            } else {
                archive::pattern(number).name()
            };
            let sample_w = if layout.wide { 76 } else { 0 };
            font.draw_preview(
                draws,
                [size.0 as f32, size.1 as f32],
                [
                    (card.x + 8) as f32,
                    (card.y + if compact { 2 } else { 4 }) as f32,
                ],
                [
                    card.w.saturating_sub(sample_w + 16) as f32,
                    card.h.saturating_sub(if compact { 4 } else { 8 }) as f32,
                ],
                &title,
                palette.text,
            );
            if sample_w > 0 && !cells {
                self.stamp(
                    draws,
                    font,
                    Rect {
                        x: card.x + card.w - sample_w - 4,
                        y: card.y + 2,
                        w: sample_w,
                        h: card.h.saturating_sub(4),
                    },
                    size,
                    Settings {
                        pattern: number,
                        size: archive::Size::Small,
                        strength: 1.0,
                        arrangement: archive::Arrangement::Repeat,
                        ..settings
                    },
                    60,
                    8,
                    palette,
                    1.0,
                );
            }
        }
        if !layout.wide {
            for (x, title) in [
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
                    (x + 3, layout.gallery.y + 4),
                    title,
                    palette.status_accent,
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
            palette.bg,
            palette.panel_border,
        );
        let heading = if cells {
            "Перегляд: вікно / Kitty".into()
        } else if let Some(reason) = unavailable {
            format!("Лише перегляд: {reason}")
        } else {
            format!(
                "{} / #{editing:03}{}",
                settings.arrangement.name(),
                if active { "" } else { " / Перегляд" }
            )
        };
        let heading_h = if r.h >= if compact { 28 } else { 48 } {
            if compact {
                12
            } else {
                24
            }
        } else {
            0
        };
        if heading_h > 0 {
            label(
                draws,
                font,
                size,
                (r.x + 6, r.y + 4),
                &heading,
                palette.status_text,
                r.w.saturating_sub(12),
            );
        }
        if !cells {
            self.stamp(
                draws,
                font,
                Rect {
                    x: r.x + 6,
                    y: r.y + heading_h,
                    w: r.w.saturating_sub(12),
                    h: r.h.saturating_sub(heading_h + 4),
                },
                size,
                Settings {
                    pattern: editing,
                    ..settings
                },
                if compact { 96 } else { 180 },
                row_height,
                palette,
                if compact { 1.0 } else { 2.0 },
            );
        }
        if layout.wide && !compact {
            let p = &layout.panel;
            let y = p.rect.y + p.row_top + p.rows * p.step + 14;
            for (i, text) in [
                format!(
                    "{}; Hough (2025), PDF с. {}.",
                    match settings.arrangement {
                        archive::Arrangement::Repeat => "Оригінальний рапорт",
                        archive::Arrangement::Spaced => "Генеративні інтервали",
                        archive::Arrangement::Balanced => "Генеративний баланс",
                    },
                    archive::pattern(editing).pdf_page
                ),
                "Вузькі смуги й рамки зберігають оригінальний рапорт.".to_owned(),
            ]
            .iter()
            .enumerate()
            {
                if y + i * 24 + 20 < p.rect.y + p.buttons {
                    label(
                        draws,
                        font,
                        size,
                        (r.x, y + i * 24),
                        text,
                        palette.status_text,
                        r.w,
                    );
                }
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn stamp(
        &mut self,
        draws: &mut DrawList,
        font: &mut FontEngine,
        r: Rect,
        screen: (usize, usize),
        settings: Settings,
        width: u16,
        height: u16,
        palette: &Palette,
        max_scale: f32,
    ) {
        let Some(tile) = self.cache.get(settings, width, height) else {
            return;
        };
        let Some(bounds) = tile.layers.first().map(|l| &l.sprite) else {
            return;
        };
        let scale = max_scale
            .min(r.w as f32 / bounds.width as f32)
            .min(r.h as f32 / bounds.height as f32);
        if scale < 1.0 {
            return;
        }
        let scale = scale.floor();
        let x = r.x as f32 + (r.w as f32 - bounds.width as f32 * scale) / 2.0
            - bounds.origin[0] as f32 * scale;
        let y = r.y as f32 + (r.h as f32 - bounds.height as f32 * scale) / 2.0
            - bounds.origin[1] as f32 * scale;
        for layer in &tile.layers {
            let s = &layer.sprite;
            let glyph = font.sprite_glyph(s);
            draws.push(
                [
                    x + s.origin[0] as f32 * scale,
                    y + s.origin[1] as f32 * scale,
                    s.width as f32 * scale,
                    s.height as f32 * scale,
                ],
                [screen.0 as f32, screen.1 as f32],
                crate::editor_view::mix(
                    palette.bg,
                    settings.colours.resolve(layer.ink, palette),
                    settings.strength,
                ),
                Some(glyph),
            );
        }
    }
}
