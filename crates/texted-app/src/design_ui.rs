//! Direct design cards and bounded, cached samples drawn by the actual editor renderer.
use super::{draw_box, draw_rect, label, ornament, DrawList, FontEngine, Palette, Rect};
use crate::{
    design::Design,
    editor_view::{self, LaceLayer, ViewModel},
    graphics::Draw,
    lace::{
        layer::{Row, Settings, SpotKind},
        ornaments::{project, Anchor},
        service::{DocumentKey, FaceKey, LaceService},
        vectorize::FaceMetrics,
    },
    search::SearchState,
    selection::SelectionState,
    visuals::LaceStyle,
};
use std::time::{Duration, Instant};
use texted_buffer::TextBuffer;
use texted_layout::{LayoutEngine, ViewportConfig};

pub(super) fn layout(
    w: usize,
    h: usize,
    compact: bool,
    pos: Option<(f32, f32)>,
) -> ornament::Layout {
    let mut l = ornament::Layout::for_gallery(w, h, compact, pos, Design::ALL.len(), 5);
    l.preview.h = (l.panel.rect.y + l.panel.buttons).saturating_sub(l.preview.y + 8);
    l
}
pub(super) fn cards(l: &ornament::Layout, selected: usize) -> Vec<(usize, Rect)> {
    if l.wide {
        (0..Design::ALL.len())
            .map(|i| {
                (
                    i,
                    Rect {
                        y: l.gallery.y + i * l.card_step,
                        h: l.card_step - 2,
                        ..l.gallery
                    },
                )
            })
            .collect()
    } else {
        vec![(
            selected,
            Rect {
                x: l.gallery.x + l.card_step,
                w: l.gallery.w.saturating_sub(2 * l.card_step),
                ..l.gallery
            },
        )]
    }
}
pub(super) fn hit(l: &ornament::Layout, x: f32, y: f32, selected: usize) -> Option<usize> {
    if let Some((i, _)) = cards(l, selected)
        .into_iter()
        .find(|(_, r)| r.contains(x, y))
    {
        return Some(i);
    }
    if !l.wide && l.gallery.contains(x, y) {
        let delta = if x < (l.gallery.x + l.card_step) as f32 {
            -1
        } else {
            1
        };
        return Some((selected as isize + delta).rem_euclid(Design::ALL.len() as isize) as usize);
    }
    None
}

#[derive(Default)]
pub(super) struct Preview {
    cached: Option<(Design, usize, usize, DrawList)>,
}
impl Preview {
    fn sample(&mut self, design: Design, w: usize, h: usize) -> &DrawList {
        if self
            .cached
            .as_ref()
            .is_none_or(|c| (c.0, c.1, c.2) != (design, w, h))
        {
            self.cached = Some((design, w, h, sample(design, w, h)));
        }
        &self.cached.as_ref().unwrap().3
    }
    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &mut self,
        draws: &mut DrawList,
        font: &mut FontEngine,
        l: &ornament::Layout,
        size: (usize, usize),
        selected: usize,
        applied: bool,
        c: &Palette,
        cells: bool,
    ) {
        for (i, r) in cards(l, selected) {
            draw_box(
                draws,
                size.0,
                size.1,
                r.x,
                r.y,
                r.w,
                r.h,
                c.input_bg,
                if i == selected {
                    c.input_active
                } else {
                    c.input_border
                },
            );
            let name = format!(
                "{}{}",
                if i == selected && applied { "* " } else { "  " },
                Design::ALL[i].name()
            );
            label(
                draws,
                font,
                size,
                (r.x + 4, r.y + 4),
                &name,
                c.text,
                r.w.saturating_sub(8),
            );
        }
        if !l.wide {
            label(
                draws,
                font,
                size,
                (l.gallery.x, l.gallery.y + 4),
                "<",
                c.status_accent,
                l.card_step,
            );
            label(
                draws,
                font,
                size,
                (
                    l.gallery.x + l.gallery.w.saturating_sub(l.card_step),
                    l.gallery.y + 4,
                ),
                ">",
                c.status_accent,
                l.card_step,
            );
        }
        let r = l.preview;
        let compact = l.panel.pad == 8;
        let step = if compact { 12 } else { 24 };
        let design = Design::ALL[selected];
        label(
            draws,
            font,
            size,
            (r.x, r.y + 4),
            design.description(),
            c.text,
            r.w,
        );
        label(
            draws,
            font,
            size,
            (r.x, r.y + step + 4),
            if cells {
                "Для орнаментів потрібна графіка"
            } else if compact {
                "Зразок 100%"
            } else {
                "Зразок абзацу / 100% / без ефектів екрана"
            },
            c.status_text,
            r.w,
        );
        let y = r.y + 2 * step + 4;
        let h = r.h.saturating_sub(2 * step + 4);
        if cells || h < 16 || r.w < 32 {
            return;
        }
        let sample = self.sample(design, r.w, h);
        draw_rect(draws, size.0, size.1, r.x, y, r.w, h, sample.clear);
        // Samples are already clipped in local coordinates by editor_view. Keeping
        // crop coordinates intact avoids stretching glyphs cut at the sample edge.
        draws.draws.extend(sample.draws.iter().map(|d| Draw {
            rect: [
                d.rect[0] + r.x as f32,
                d.rect[1] + y as f32,
                d.rect[2],
                d.rect[3],
            ],
            color: d.color,
            glyph: d.glyph.clone(),
            crop: d.crop,
        }));
    }
}

fn sample(design: Design, w: usize, h: usize) -> DrawList {
    let settings = design.sample();
    let palette = settings.palette().unwrap();
    let mut font = FontEngine::with_typography(settings.typography);
    let mut ui_font = FontEngine::new(16.0);
    let first = "Тихий сад. Листя тягнеться до світла, а стежка веде поміж дерев.";
    let second = "Тиха сторінка дає кожному слову простір. Візерунки повторюють ритм тексту.";
    let snap = TextBuffer::from_string(format!("{first}\n\n{second}")).create_snapshot();
    let config = ViewportConfig {
        width_px: w as f32,
        height_px: h as f32,
        line_height_px: font.line_height_px,
        char_width_px: font.char_width_px,
        word_wrap: true,
        show_line_numbers: false,
        line_number_gutter_width_px: 0.0,
        text_inset_px: 8.0,
        ..Default::default()
    };
    let layout = LayoutEngine::compute_layout(&snap, &config, None);
    let rows: Vec<Row<'_>> = layout
        .visible_lines
        .iter()
        .map(|r| Row {
            line: r.line_index,
            start_col: r.start_col,
            text: &r.text,
        })
        .collect();
    // Fixed sample paragraphs use the same paragraph-width rule as the document
    // scanner. Projection, ornament selection, sprites and painting are shared.
    let shorter = first.chars().count().min(second.chars().count());
    let cells = (shorter / 2).clamp(6, 40);
    let anchors = [
        Anchor {
            line: 1,
            col: (shorter / 2).saturating_sub(cells / 2),
            kind: SpotKind::Divider {
                cells: cells as u16,
            },
        },
        Anchor {
            line: 2,
            col: 0,
            kind: SpotKind::Flourish,
        },
    ];
    let lace = settings.visuals().lace;
    let spots = project(
        &anchors,
        &rows,
        Some(config.columns()),
        lace.styles.dividers,
        lace.styles.flourishes,
    );
    let face = font.face();
    let metrics = FaceMetrics::measure(
        |c| face.glyph(c).map(<[u8]>::to_vec),
        face.width,
        face.height,
    )
    .unwrap();
    let mut service = LaceService::new(|| {});
    let shown = service.place(
        FaceKey {
            id: face.id(),
            cell: [face.width, font.line_height_px.round() as u16],
            serifs: lace.serifs,
        },
        face,
        metrics,
        DocumentKey { id: 1, revision: 0 },
        &rows,
        &spots,
        Settings {
            density: lace.density,
            spacing: lace.spacing,
            seed: lace.seed,
        },
        &lace.styles,
        0.0,
    );
    let mut draws = DrawList::default();
    editor_view::paint(
        &mut draws,
        &mut font,
        &mut ui_font,
        &ViewModel {
            palette: &palette,
            snap: &snap,
            layout: &layout,
            config: &config,
            selection: &SelectionState::default(),
            search_state: &SearchState::default(),
            compact: false,
            width: w,
            height: h,
            text_height: h,
            line_digits: 0,
            caret_visible: false,
            current_scrollbar: None,
            show_perf_hud: false,
            gpu_name: "",
            frame_start: Instant::now(),
            layout_time: Duration::ZERO,
            lace: Some(LaceLayer {
                placed: shown.placed,
                looks: shown.looks,
                extras: shown.extras,
                colours: LaceStyle::ALL.map(|s| lace.styles.get(s).colour.resolve(&palette)),
                first_row: 0,
                strength: lace.strength,
            }),
        },
    );
    draws
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeated_preview_reuses_glyphs_and_resize_rebuilds_clipped_sample() {
        let mut preview = Preview::default();
        for d in Design::ALL {
            let first = preview.sample(d, 480, 240);
            assert!(first.draws.len() > 100);
            let glyph = first.draws.iter().find_map(|d| d.glyph.clone()).unwrap();
            let again = preview.sample(d, 480, 240);
            assert!(again
                .draws
                .iter()
                .filter_map(|d| d.glyph.as_ref())
                .any(|g| std::sync::Arc::ptr_eq(g, &glyph)));
            let small = preview.sample(d, 120, 80);
            assert!(small
                .draws
                .iter()
                .all(|d| d.rect[0] + d.rect[2] <= 120.0 && d.rect[1] + d.rect[3] <= 80.0));
        }
    }
}
