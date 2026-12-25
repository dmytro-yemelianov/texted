//! Live typing sample and animation choices that alternate per character.
use super::{draw_box, draw_rect, label, DrawList, FontEngine, Palette, Panel, Rect};
use crate::lace::sparks::{Motion, Settings, Sparks};
use std::time::Instant;

pub(super) fn reserved(width: usize, compact: bool, height: usize) -> usize {
    let base = if compact { 48 + 32 + 16 } else { 96 + 80 + 32 };
    let desired = if compact {
        if width < 280 {
            124
        } else {
            110
        }
    } else {
        144
    };
    desired.min(height.saturating_sub(base))
}
fn area(p: &Panel, compact: bool, height: usize) -> Rect {
    let h = reserved(p.rect.w, compact, height);
    Rect {
        x: p.rect.x + p.pad,
        y: p.rect.y + p.row_top - h,
        w: p.rect.w.saturating_sub(2 * p.pad),
        h,
    }
}
fn cards(p: &Panel, compact: bool, height: usize, editing: usize) -> Vec<(Motion, Rect)> {
    let r = area(p, compact, height);
    let columns = if compact {
        if r.w >= 280 {
            3
        } else {
            2
        }
    } else {
        5
    };
    let step = if compact { 14 } else { 28 };
    let rows = (r.h.saturating_sub(if compact { 24 } else { 40 }) / step)
        .max(1)
        .min(Motion::ALL.len().div_ceil(columns));
    let first = (editing / columns).saturating_sub(rows - 1);
    Motion::ALL
        .into_iter()
        .enumerate()
        .map(|(i, m)| {
            (
                m,
                Rect {
                    x: r.x + i % columns * (r.w / columns),
                    y: r.y
                        + if (first..first + rows).contains(&(i / columns)) {
                            (i / columns - first) * step
                        } else {
                            0
                        },
                    w: (r.w / columns).saturating_sub(2),
                    h: if (first..first + rows).contains(&(i / columns)) {
                        step.min(r.h.saturating_sub((i / columns - first) * step))
                    } else {
                        0
                    },
                },
            )
        })
        .collect()
}
pub(super) fn hit(
    p: &Panel,
    compact: bool,
    height: usize,
    editing: usize,
    x: f32,
    y: f32,
) -> Option<usize> {
    cards(p, compact, height, editing)
        .iter()
        .position(|(_, r)| r.contains(x, y))
}
pub(super) struct Preview {
    start: Instant,
    next: f64,
    step: usize,
    sparks: Sparks,
    pen: crate::typing_pen::Pen,
    key: Option<(Settings, Rect, u32, u32)>,
}
impl Default for Preview {
    fn default() -> Self {
        Self {
            start: Instant::now(),
            next: 0.0,
            step: 0,
            sparks: Sparks::default(),
            pen: Default::default(),
            key: None,
        }
    }
}
impl Preview {
    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &mut self,
        draws: &mut DrawList,
        font: &mut FontEngine,
        p: &Panel,
        size: (usize, usize),
        compact: bool,
        settings: Settings,
        colour: u32,
        palette: &Palette,
        focused: bool,
        editing: usize,
        cells: bool,
    ) {
        let r = area(p, compact, size.1);
        let card_list = cards(p, compact, size.1, editing);
        for (i, (motion, c)) in card_list.iter().enumerate() {
            if c.h < 8 {
                continue;
            }
            let on = settings.motion.contains(*motion);
            draw_box(
                draws,
                size.0,
                size.1,
                c.x,
                c.y,
                c.w,
                c.h,
                if on {
                    palette.selection
                } else {
                    palette.input_bg
                },
                if focused && editing == i {
                    palette.input_active
                } else {
                    palette.input_border
                },
            );
            let name = if compact {
                [
                    "Фонтан",
                    "Спалах",
                    "Орбіта",
                    "Конф.",
                    "Генер.",
                    "Краплі",
                    "Сніг",
                    "Дощ",
                    "Вогники",
                    "Бульб.",
                    "Перо",
                ][i]
            } else {
                motion.name()
            };
            let check = if compact { 8 } else { 12 };
            draw_box(
                draws,
                size.0,
                size.1,
                c.x + 3,
                c.y + 3,
                check,
                check,
                palette.input_bg,
                if on {
                    palette.input_active
                } else {
                    palette.input_border
                },
            );
            if on {
                draw_rect(
                    draws,
                    size.0,
                    size.1,
                    c.x + 5,
                    c.y + 5,
                    check - 4,
                    check - 4,
                    palette.status_accent,
                );
            }
            label(
                draws,
                font,
                size,
                (c.x + check + 6, c.y + if compact { 2 } else { 5 }),
                name,
                if cells {
                    palette.gutter_text
                } else {
                    palette.text
                },
                c.w.saturating_sub(check + 8),
            );
        }
        let top = card_list
            .iter()
            .map(|(_, c)| c.y + c.h)
            .max()
            .unwrap_or(r.y)
            + 4;
        let sample = Rect {
            x: r.x,
            y: top,
            w: r.w,
            h: (r.y + r.h).saturating_sub(top + 4),
        };
        if sample.h < 16 {
            return;
        }
        draw_box(
            draws,
            size.0,
            size.1,
            sample.x,
            sample.y,
            sample.w,
            sample.h,
            palette.bg,
            palette.input_border,
        );
        let key = (settings, sample, palette.bg, colour);
        let now = self.start.elapsed().as_secs_f64();
        if self.key != Some(key) {
            self.sparks.clear();
            self.pen.clear();
            self.step = 0;
            self.next = now;
            self.key = Some(key);
        }
        self.pen.show_guide(settings.guide);
        self.pen.begin_frame(
            0,
            0,
            0,
            0,
            now,
            settings.motion.contains(Motion::Pen) && !cells,
        );
        let text = "Слова оживають";
        let count = text.chars().count();
        let char_w = font.char_width_px.max(1.0) as usize;
        let shown = count.min(sample.w.saturating_sub(16) / char_w);
        let x = sample.x + sample.w.saturating_sub(shown * char_w) / 2;
        let falling = [Motion::Drops, Motion::Snow, Motion::Rain]
            .into_iter()
            .any(|m| settings.motion.contains(m));
        let y = sample.y + sample.h / if falling { 3 } else { 2 };
        // Let the single pen finish the phrase before resetting the preview.
        let emit = now >= self.next && !(self.step >= shown && self.pen.active());
        if emit {
            self.step = (self.step + 1) % (shown + 6).max(1);
            self.next = now + 0.17;
        }
        let visible = self.step.min(shown);
        if self.step == 0 {
            self.pen.clear();
        }
        let text_start = draws.draws.len();
        label(
            draws,
            font,
            size,
            (x, y),
            &text.chars().take(visible).collect::<String>(),
            palette.text,
            sample.w.saturating_sub(8),
        );
        let text_end = draws.draws.len();
        draw_rect(
            draws,
            size.0,
            size.1,
            x + visible * char_w,
            y,
            1,
            if compact { 8 } else { 16 },
            palette.caret,
        );
        if emit && !cells && self.step > 0 && self.step <= shown {
            let bounds = [
                (x + (self.step - 1) * char_w) as f32,
                y as f32,
                char_w as f32,
                font.line_height_px,
            ];
            let roof = crate::typing_effects::ink_roof(&draws.draws, bounds, palette.bg);
            self.sparks.spawn_on(
                [(x + self.step * char_w) as f32, y as f32],
                &roof,
                colour,
                now,
                if compact { 1.0 } else { 2.0 },
                settings,
            );
            if settings.motion.contains(Motion::Pen) {
                self.pen.start_letter(
                    &draws.draws[text_start..text_end],
                    bounds,
                    now,
                    settings.lifetime,
                    colour,
                    palette.bg,
                    text.chars().nth(self.step - 1),
                );
            }
        }
        let tips = self.pen.apply(&mut draws.draws[text_start..text_end], now);
        crate::typing_pen::paint_tips(
            draws,
            tips,
            [
                sample.x as f32,
                sample.y as f32,
                (sample.x + sample.w) as f32,
                (sample.y + sample.h) as f32,
            ],
        );
        if !compact {
            label(
                draws,
                font,
                size,
                (sample.x + 8, sample.y + 6),
                if cells {
                    "Прев’ю потребує графіки"
                } else if settings.motion.is_empty() {
                    "Оберіть анімації вище"
                } else {
                    "Прев’ю · один рух на кожну літеру"
                },
                palette.gutter_text,
                sample.w.saturating_sub(16),
            );
        }
        crate::typing_effects::paint(draws, size, sample, self.sparks.live(now), palette.bg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        appearance::Appearance,
        appearance_ui::{AppearanceUi, SPARK_MOTION},
        framebuffer::ScreenMapping,
        raster::Rasterizer,
    };
    #[test]
    fn pen_preview_is_available_even_in_the_smallest_gallery() {
        for (w, h, compact) in [(980, 700, false), (320, 200, true), (160, 144, true)] {
            let mut ui = AppearanceUi::new(Appearance::default());
            ui.set_open(true);
            ui.toggle_motion(4); // remove Generative
            ui.toggle_motion(10); // Pen
            let settings = ui.settings.clone();
            let p = ui.panel(w, h, compact);
            let pen_card = cards(&p, compact, h, 10)[10].1;
            assert!(pen_card.h >= 8);
            assert_eq!(
                hit(
                    &p,
                    compact,
                    h,
                    10,
                    (pen_card.x + 2) as f32,
                    (pen_card.y + 2) as f32
                ),
                Some(10)
            );
            let mut font = FontEngine::new(if compact { 8. } else { 18. });
            let mut draws = DrawList::default();
            ui.paint(&mut draws, &mut font, w, h, compact);
            assert!(ui.motion_preview.pen.active());
            assert!(ui.motion_preview.sparks.is_empty());
            for _ in 0..3 {
                ui.motion_preview.start -= std::time::Duration::from_millis(180);
                draws = DrawList::default();
                ui.paint(&mut draws, &mut font, w, h, compact);
            }
            assert_eq!(ui.settings, settings);
            if let Some(dir) = std::env::var_os("SUVIY_BODY_PEN_REVIEW") {
                let mut raster = Rasterizer::default();
                let rgb = raster
                    .render(
                        &draws,
                        w as u32,
                        h as u32,
                        ScreenMapping::new((w as u32, h as u32), None),
                    )
                    .unwrap();
                std::fs::create_dir_all(&dir).unwrap();
                let mut image = format!("P6\n{w} {h}\n255\n").into_bytes();
                image.extend_from_slice(rgb);
                std::fs::write(
                    std::path::PathBuf::from(dir).join(format!("pen-motion-{w}.ppm")),
                    image,
                )
                .unwrap();
            }
        }
    }
    #[test]
    fn pen_preview_waits_for_the_last_symbol_before_repeating() {
        let mut ui = AppearanceUi::new(Appearance::default());
        ui.set_open(true);
        ui.toggle_motion(4);
        ui.toggle_motion(10);
        let mut font = FontEngine::new(18.);
        let mut held = false;
        let mut restarted = false;
        let mut previous = 0;
        for _ in 0..90 {
            ui.motion_preview.start -= std::time::Duration::from_millis(180);
            ui.paint(&mut DrawList::default(), &mut font, 980, 700, false);
            let step = ui.motion_preview.step;
            if step == previous && step > 0 && ui.motion_preview.pen.active() {
                held = true;
            }
            if step == 0 && previous > 0 {
                assert!(!ui.motion_preview.pen.active());
                restarted = true;
                break;
            }
            previous = step;
        }
        assert!(held, "the preview should wait while the queue drains");
        assert!(
            restarted,
            "the preview must resume once the last symbol finishes"
        );
    }
    #[test]
    fn preview_alternates_selected_motions_and_fits_small_panels() {
        for (w, h, compact) in [(980, 700, false), (320, 200, true), (160, 144, true)] {
            let mut ui = AppearanceUi::new(Appearance::default());
            ui.set_open(true);
            ui.toggle_motion(4);
            ui.toggle_motion(0);
            ui.toggle_motion(1);
            ui.set_focus(SPARK_MOTION);
            let settings_before = ui.settings.clone();
            let p = ui.panel(w, h, compact);
            assert!(p.rect.x + p.rect.w <= w && p.rect.y + p.rect.h <= h);
            for (_, r) in cards(&p, compact, h, ui.motion_editing) {
                assert!(r.x + r.w <= p.rect.x + p.rect.w && r.y + r.h <= p.rect.y + p.row_top);
            }
            let mut font = FontEngine::new(if compact { 8.0 } else { 18.0 });
            let mut draws = DrawList::default();
            ui.paint(&mut draws, &mut font, w, h, compact);
            if compact && h < 160 {
                continue;
            }
            let mut raster = Rasterizer::default();
            let map = ScreenMapping::new((w as u32, h as u32), None);
            let first = raster
                .render(&draws, w as u32, h as u32, map)
                .unwrap()
                .to_vec();
            for delta in [200, 200, 80] {
                ui.motion_preview.start -= std::time::Duration::from_millis(delta);
                draws = DrawList::default();
                ui.paint(&mut draws, &mut font, w, h, compact);
            }
            let last = raster.render(&draws, w as u32, h as u32, map).unwrap();
            assert_ne!(first, last, "preview must move without keyboard events");
            assert_eq!(
                ui.settings, settings_before,
                "preview does not edit preferences"
            );
            assert!(!ui.motion_preview.sparks.is_empty());
            if let Some(dir) = std::env::var_os("TEXTED_PREVIEW_EVIDENCE") {
                use std::io::Write;
                std::fs::create_dir_all(&dir).unwrap();
                let mut file = std::fs::File::create(
                    std::path::PathBuf::from(dir).join(format!("motion-multi-{w}x{h}.ppm")),
                )
                .unwrap();
                write!(file, "P6\n{w} {h}\n255\n").unwrap();
                file.write_all(last).unwrap();
            }
        }
    }
}
