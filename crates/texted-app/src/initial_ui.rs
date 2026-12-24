//! Live, isolated sample of the editor's own initial artwork and pen itinerary.
use super::{label, DrawList, FontEngine, Palette, Panel};
use crate::{appearance::EditorInitialSettings, editor_initials::Renderer};
use std::time::Instant;

pub(super) fn reserved(compact: bool, height: usize) -> usize {
    (if compact { 64 } else { 128 }).min(height.saturating_sub(if compact { 128 } else { 240 }))
}
pub(super) struct Preview {
    clock: Instant,
    renderer: Renderer,
    key: Option<(EditorInitialSettings, bool, usize, usize, u64)>,
}
impl Default for Preview {
    fn default() -> Self {
        Self {
            clock: Instant::now(),
            renderer: Renderer::default(),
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
        panel: &Panel,
        size: (usize, usize),
        compact: bool,
        style: EditorInitialSettings,
        smooth: bool,
        palette: &Palette,
        cells: bool,
    ) {
        let h = reserved(compact, size.1);
        if h < 24 || cells {
            return;
        }
        let now = self.clock.elapsed().as_secs_f64();
        let cycle = if style.pen { (now / 3.2) as u64 } else { 0 };
        let key = (style, smooth, size.0, size.1, cycle);
        // Changing an art setting restarts this sample only, never document ink.
        let changed = self.key != Some(key);
        if changed {
            self.renderer.begin_frame(u128::MAX, now, false);
            self.key = Some(key);
        }
        self.renderer.begin_frame(u128::MAX, now, style.pen);
        let ch = ['Ї', 'Є', 'Ґ', 'Щ'][cycle as usize % 4];
        if changed {
            self.renderer.start(0, 0, ch);
        }
        let x = panel.rect.x + panel.pad;
        let y = panel.rect.y + panel.row_top - h;
        let height = (h - 8) as f32;
        let width = height * 0.82;
        let cap = texted_layout::initial::Visible {
            ch,
            col: 0,
            seed: None,
            rect: texted_layout::Rect {
                x: x as f32,
                y: y as f32,
                width,
                height,
            },
        };
        self.renderer.paint_at(
            draws,
            cap,
            style.art,
            smooth,
            [
                x as f32,
                y as f32,
                (panel.rect.x + panel.rect.w - panel.pad) as f32,
                (y + h) as f32,
            ],
            0,
        );
        let text_x = x + width as usize + 12;
        label(
            draws,
            font,
            size,
            (text_x, y + h / 3),
            if style.pen {
                "Перо й чорнило"
            } else {
                "Буквиця"
            },
            palette.text,
            (panel.rect.x + panel.rect.w - panel.pad).saturating_sub(text_x),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::appearance_ui::{AppearanceUi, INITIAL_PEN};
    #[test]
    fn native_pen_preview_moves_without_editing_and_fits_compact_panels() {
        for (w, h, compact) in [(980, 700, false), (320, 200, true)] {
            let mut ui = AppearanceUi::new(crate::appearance::Appearance::default());
            ui.set_open(true);
            ui.set_focus(INITIAL_PEN);
            let settings = ui.settings.clone();
            let mut font = FontEngine::new(if compact { 8. } else { 16. });
            let mut draws = DrawList::default();
            ui.paint(&mut draws, &mut font, w, h, compact);
            let map = crate::framebuffer::ScreenMapping::new((w as u32, h as u32), None);
            let mut raster = crate::raster::Rasterizer::default();
            let first = raster
                .render(&draws, w as u32, h as u32, map)
                .unwrap()
                .to_vec();
            ui.initial_preview.clock -= std::time::Duration::from_millis(900);
            draws = DrawList::default();
            ui.paint(&mut draws, &mut font, w, h, compact);
            let next = raster.render(&draws, w as u32, h as u32, map).unwrap();
            assert_ne!(first, next);
            assert_eq!(ui.settings, settings);
            if let Some(dir) = std::env::var_os("SUVIY_PEN_REVIEW") {
                std::fs::create_dir_all(&dir).unwrap();
                let mut image = format!("P6\n{w} {h}\n255\n").into_bytes();
                image.extend_from_slice(next);
                std::fs::write(
                    std::path::PathBuf::from(dir).join(format!("pen-ui-{w}.ppm")),
                    image,
                )
                .unwrap();
            }
            ui.settings.editor_initial_style.pen = false;
            assert!(!ui.motion_preview_active());
        }
    }
}
