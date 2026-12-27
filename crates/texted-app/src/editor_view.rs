//! Immutable view models and focused drawing-command preparation.
use crate::{
    graphics::{draw_box, draw_rect, DrawList, FontEngine},
    horizontal_scroll::{Scrollbar, BAR_HEIGHT},
    lace::{layer::Placed, table::Relation},
    search_ui::{CLOSE_X, NEXT_X, PANEL_WIDTH, PREVIOUS_X},
};
use std::time::{Duration, Instant};
use texted_app::{
    appearance::Paper,
    search::{SearchBarMode, SearchState},
    selection::{SelectionMode, SelectionState},
};
use texted_buffer::BufferSnapshot;
use texted_layout::{ViewportConfig, ViewportLayout, VisibleLine};
pub(crate) struct ViewModel<'a> {
    pub palette: &'a texted_app::appearance::Palette,
    pub snap: &'a BufferSnapshot,
    pub layout: &'a ViewportLayout,
    pub config: &'a ViewportConfig,
    pub selection: &'a SelectionState,
    pub search_state: &'a SearchState,
    pub compact: bool,
    pub width: usize,
    pub height: usize,
    pub text_height: usize,
    pub line_digits: usize,
    pub caret_visible: bool,
    pub current_scrollbar: Option<Scrollbar>,
    pub show_perf_hud: bool,
    pub gpu_name: &'a str,
    pub frame_start: Instant,
    pub layout_time: Duration,
    pub lace: Option<LaceLayer<'a>>,
}
/// The lace to draw under the text.
pub(crate) struct LaceLayer<'a> {
    /// Connections; `Placed::row` counts the selected rows, which start at `first_row`.
    pub placed: &'a [Placed],
    /// Each connection's style and sprite, one per `placed`; none when every style is off.
    pub looks: &'a [crate::lace::service::Look],
    /// Ornaments in empty space, placed like connections.
    pub extras: &'a [crate::lace::service::Extra],
    /// Each style's colour, in `LaceStyle::ALL` order, before `strength` fades it.
    pub colours: [u32; crate::visuals::LaceStyle::ALL.len()],
    /// The first selected row's place in `layout.visible_lines`: minus the number of
    /// hidden rows above. Rows outside the visible lines sit whole line heights beyond
    /// them.
    pub first_row: isize,
    /// How far the colour goes from the background towards the text, 0 to 1.
    pub strength: f32,
}
pub(crate) fn paint(
    buffer: &mut DrawList,
    font_engine: &mut FontEngine,
    ui_font: &mut FontEngine,
    model: &ViewModel<'_>,
) {
    paint_with_ornaments(buffer, font_engine, ui_font, model, &[]);
}
pub(crate) fn paint_with_ornaments(
    buffer: &mut DrawList,
    font_engine: &mut FontEngine,
    ui_font: &mut FontEngine,
    model: &ViewModel<'_>,
    ornaments: &[crate::vector_lace::Paint],
) -> std::ops::Range<usize> {
    buffer.reset(model.palette.bg);
    paint_ruling(buffer, font_engine, model);
    paint_gutter(buffer, model);
    paint_search(buffer, model);
    paint_selection(buffer, font_engine, model);
    paint_lace(buffer, font_engine, model);
    for item in ornaments {
        item.draw(
            buffer,
            [
                model.config.text_x(),
                0.,
                model.config.width_px - 8.,
                model.text_height as f32,
            ],
        );
    }
    let text_start = buffer.draws.len();
    paint_text(buffer, font_engine, ui_font, model);
    let text_end = buffer.draws.len();
    paint_caret(buffer, font_engine, model);
    if model.search_state.mode != SearchBarMode::Closed {
        buffer
            .cells
            .push(texted_app::cell_grid::CellCommand::HideCursor);
    }
    paint_search_bar(buffer, ui_font, model);
    if model.show_perf_hud {
        paint_hud(buffer, ui_font, model);
    }
    text_start..text_end
}
/// Lines or squares for the letters to stand on, over the whole page.
fn paint_ruling(buffer: &mut DrawList, font: &FontEngine, model: &ViewModel<'_>) {
    let (Some(foot), Some(first)) = (
        font.baseline(model.config),
        model.layout.visible_lines.first(),
    ) else {
        return;
    };
    let row = model.config.line_height_px;
    if !font.paper.sets_rows() {
        return;
    }
    let step = row / font.paper.rules() as f32;
    let strength = if font.paper == Paper::Grid { 0.3 } else { 0.42 };
    if step < 5. {
        return;
    }
    let color = mix(model.palette.bg, 0x5b86c4, strength);
    let (width, height) = (model.width as f32, model.text_height as f32);
    let thick = (row / 48.).round().max(1.);
    // Counted from the first row, so that the rows after it never drift from their lines.
    let from = (first.y_px + foot).rem_euclid(step);
    for i in 0..=(height / step) as usize {
        let y = (from + i as f32 * step).round();
        buffer.push([0., y, width, thick], [width, height], color, None);
    }
    if font.paper == Paper::Grid {
        let from = model.config.text_x().rem_euclid(step);
        for i in 0..=(width / step) as usize {
            let x = (from + i as f32 * step).round();
            buffer.push([x, 0., thick, height], [width, height], color, None);
        }
    }
}
fn paint_gutter(buffer: &mut DrawList, model: &ViewModel<'_>) {
    let ViewModel { width, height, .. } = *model;
    // 4. Render Gutter (Line numbers)
    if model.config.show_line_numbers && model.config.line_number_gutter_width_px > 0.0 {
        let gutter_width_int = model.config.line_number_gutter_width_px as usize;
        draw_rect(
            buffer,
            width,
            height,
            0,
            0,
            gutter_width_int,
            model.text_height,
            model.palette.gutter_bg,
        );
        draw_rect(
            buffer,
            width,
            height,
            gutter_width_int.saturating_sub(1),
            0,
            1,
            model.text_height,
            model.palette.gutter_border,
        );
    }
}

fn paint_search(buffer: &mut DrawList, model: &ViewModel<'_>) {
    let ViewModel {
        snap,
        layout,
        config,
        search_state,
        ..
    } = *model;
    for highlight in search_state.highlights(snap, layout, config).highlights {
        let rect = highlight.rect;
        buffer.push_within(
            [rect.x, rect.y + 2., rect.width, rect.height],
            [
                config.text_x(),
                0.,
                config.width_px - 8.,
                model.text_height as f32,
            ],
            if highlight.active {
                model.palette.search_active
            } else {
                model.palette.search_match
            },
            None,
        );
    }
}

/// Quiet illuminated ribbon: soft paper wash, rounded ends, hairline rim and gold rail.
/// Geometry is confined to the existing selection rectangles; hit-testing stays unchanged.
fn selection_ribbon(buffer: &mut DrawList, rect: [f32; 4], model: &ViewModel<'_>, colour: u32) {
    let [x, y, w, h] = rect;
    if w <= 0. || h <= 0. {
        return;
    }
    let clip = [
        model.config.text_x(),
        0.,
        model.config.width_px - 8.,
        model.text_height as f32,
    ];
    let radius = (h * 0.16).clamp(1., 5.).min(w * 0.5);
    let fill = mix(model.palette.bg, mix(colour, 0xe6bd73, 0.35), 0.62);
    let edge = mix(colour, model.palette.text, 0.18);
    let gold = mix(0xe6bd73, model.palette.text, 0.15);
    // Six horizontal bands approximate a rounded rectangle at both bitmap and vector scales.
    for band in 0..6 {
        let v = (band as f32 + 0.5) / 6.;
        let inset = radius * (1. - (1. - (v * 2. - 1.).powi(2)).sqrt());
        buffer.push_within(
            [
                x + inset,
                y + band as f32 * h / 6.,
                (w - 2. * inset).max(0.),
                h / 6. + 0.1,
            ],
            clip,
            fill,
            None,
        );
    }
    let stroke = (h / 32.).clamp(0.65, 1.5);
    for r in [
        [x + radius, y, w - 2. * radius, stroke],
        [x, y + radius, stroke, h - 2. * radius],
        [x + w - stroke, y + radius, stroke, h - 2. * radius],
    ] {
        buffer.push_within(r, clip, edge, None);
    }
    // A restrained hand-drawn underline: fixed spatial waves, with pressure
    // easing in and out. No clock or frame randomness can make selection flicker.
    let length = (w - 2. * radius).max(stroke);
    let segments = (length / 2.).ceil().clamp(1., 256.) as usize;
    for i in 0..segments {
        let at = i as f32 / segments as f32;
        let dx = at * length;
        let pressure = 0.6 + 0.7 * (std::f32::consts::PI * at).sin();
        let wave = ((dx / 19.).sin() * 0.23 + (dx / 7.).sin() * 0.09) * stroke;
        buffer.push_within(
            [
                x + radius + dx,
                y + h - stroke * 1.8 + wave,
                length / segments as f32 + 0.15,
                stroke * pressure,
            ],
            clip,
            gold,
            None,
        );
    }
    // A bright leading nib makes tiny selections and active initials easy to see.
    buffer.push_within(
        [x, y + radius, stroke * 1.5, (h - 2. * radius).max(stroke)],
        clip,
        colour,
        None,
    );
}

fn paint_selection(buffer: &mut DrawList, font_engine: &mut FontEngine, model: &ViewModel<'_>) {
    let ViewModel {
        snap,
        layout,
        config,
        selection,
        ..
    } = *model;
    let (sl, sc, el, ec) = if (selection.anchor_line, selection.anchor_col)
        <= (selection.active_line, selection.active_col)
    {
        (
            selection.anchor_line,
            selection.anchor_col,
            selection.active_line,
            selection.active_col,
        )
    } else {
        (
            selection.active_line,
            selection.active_col,
            selection.anchor_line,
            selection.anchor_col,
        )
    };
    let mut previous = None;
    for row in &layout.visible_lines {
        if previous == Some(row.line_index) {
            continue;
        }
        previous = Some(row.line_index);
        let (from, to) = if selection.mode == SelectionMode::Block {
            (
                selection.anchor_col.min(selection.active_col),
                selection.anchor_col.max(selection.active_col),
            )
        } else {
            (
                if row.line_index == sl { sc } else { 0 },
                if row.line_index == el { ec } else { usize::MAX },
            )
        };
        if row.line_index >= sl && row.line_index <= el {
            if let Some(rect) = layout.initial_highlight(row.line_index, from, to) {
                selection_ribbon(
                    buffer,
                    [rect.x, rect.y + 2., rect.width, rect.height],
                    model,
                    model.palette.selection,
                );
            }
        }
    }
    // 6. Render Selection Highlights
    if selection.mode == SelectionMode::Block {
        let min_l = selection.anchor_line.min(selection.active_line);
        let max_l = selection.anchor_line.max(selection.active_line);
        let min_c = selection.anchor_col.min(selection.active_col);
        let max_c = selection.anchor_col.max(selection.active_col);

        for v_line in &layout.visible_lines {
            let l_idx = v_line.line_index;
            {
                if l_idx >= min_l && l_idx <= max_l {
                    let row_y = v_line.y_px as usize;
                    let Some(mut rect) = layout.highlight(config, v_line, min_c, max_c) else {
                        continue;
                    };
                    if let Some(cap) = v_line.initial.filter(|_| v_line.start_col == 0) {
                        let left = v_line
                            .x_for_col(config, cap.col + 1)
                            .max(rect.x)
                            .min(rect.x + rect.width);
                        rect.width -= left - rect.x;
                        rect.x = left;
                    }
                    let sel_x = rect.x.round() as usize;
                    let sel_w = rect.width.round() as usize;

                    selection_ribbon(
                        buffer,
                        [
                            sel_x as f32,
                            (row_y + 2) as f32,
                            sel_w as f32,
                            font_engine.line_height_px,
                        ],
                        model,
                        model.palette.block_selection,
                    );
                }
            }
        }
    } else if selection.mode == SelectionMode::Stream {
        let (s_line, s_col) = if (selection.anchor_line, selection.anchor_col)
            <= (selection.active_line, selection.active_col)
        {
            (selection.anchor_line, selection.anchor_col)
        } else {
            (selection.active_line, selection.active_col)
        };
        let (e_line, e_col) = if (selection.anchor_line, selection.anchor_col)
            <= (selection.active_line, selection.active_col)
        {
            (selection.active_line, selection.active_col)
        } else {
            (selection.anchor_line, selection.anchor_col)
        };

        let lines = SnapshotLines(snap);

        if (s_line, s_col) != (e_line, e_col) {
            for v_line in &layout.visible_lines {
                let l_idx = v_line.line_index;
                {
                    if l_idx >= s_line && l_idx <= e_line {
                        let row_y = v_line.y_px as usize;
                        let line_len = lines.get(l_idx).map(|l| l.len_chars()).unwrap_or(0);

                        let from_c = if l_idx == s_line { s_col } else { 0 };
                        let to_c = if l_idx == e_line { e_col } else { line_len };

                        if l_idx == e_line && from_c >= to_c {
                            continue;
                        }

                        let Some(mut rect) = layout.highlight(config, v_line, from_c, to_c) else {
                            continue;
                        };
                        if let Some(cap) = v_line.initial.filter(|_| v_line.start_col == 0) {
                            let left = v_line
                                .x_for_col(config, cap.col + 1)
                                .max(rect.x)
                                .min(rect.x + rect.width);
                            rect.width -= left - rect.x;
                            rect.x = left;
                        }
                        let sel_x = rect.x.round() as usize;
                        let sel_w = rect.width.round() as usize;

                        selection_ribbon(
                            buffer,
                            [
                                sel_x as f32,
                                (row_y + 2) as f32,
                                sel_w as f32,
                                font_engine.line_height_px,
                            ],
                            model,
                            model.palette.selection,
                        );
                    }
                }
            }
        }
    }
}

/// Full visible rows, or one clipped row when zoom makes it taller than the viewport.
pub(crate) fn drawn_rows(lines: &[VisibleLine], line_height: f32, text_height: usize) -> usize {
    let full = lines
        .iter()
        .take_while(|l| l.y_px + line_height <= text_height as f32)
        .count();
    full.max(usize::from(
        text_height > 0 && lines.first().is_some_and(|l| l.y_px < text_height as f32),
    ))
}

/// The lace under the text: each placed sprite as a glyph quad on the text's pixel
/// grid, in the background colour moved `strength` of the way to the text colour.
/// Only connections that touch a drawn row are drawn (a hidden row's own strokes are
/// not), clipped to the drawn rows' glyphs: two pixels below the first row's top to
/// `drawn` line heights further.
fn paint_lace(buffer: &mut DrawList, font: &mut FontEngine, model: &ViewModel<'_>) {
    let Some(lace) = &model.lace else {
        return;
    };
    let lines = &model.layout.visible_lines;
    let step = font.line_height_px;
    let drawn = drawn_rows(lines, step, model.text_height);
    let (placed, Some(first)) = (lace.placed, lines.first()) else {
        return;
    };
    if drawn == 0 {
        return;
    }
    // A selected row's place among the drawn rows; hidden rows lie outside 0..drawn.
    let at = |row: usize| lace.first_row + row as isize;
    let is_drawn = |at: isize| (0..drawn as isize).contains(&at);
    // A selected row's top: a visible line's, or whole line heights beyond them.
    let row_top = |row: usize| {
        let at = at(row);
        match usize::try_from(at).ok().and_then(|at| lines.get(at)) {
            Some(line) => (line.y_px as usize) as f32,
            None => first.y_px + at as f32 * step,
        }
    };
    let colours = lace
        .colours
        .map(|c| mix(model.palette.bg, c, lace.strength));
    let pixel = font.pixel_px();
    // Column x accumulated and rounded as `draw_string` places glyphs, so faces whose
    // width lands on half pixels round the same way as the text.
    let columns = placed.iter().map(|p| p.col).max().unwrap_or(0) + 1;
    let mut xs = Vec::with_capacity(columns);
    let mut x = model.config.text_x();
    for _ in 0..columns {
        xs.push(x.round());
        x += font.char_width_px;
    }
    // Text glyphs sit two pixels below the row's top, as in `paint_text`.
    let top = first.y_px + 2.0;
    let area = [
        model.config.text_x(),
        top,
        model.config.width_px,
        top + drawn as f32 * step,
    ];
    for (p, look) in placed.iter().zip(lace.looks) {
        let (sprite, mut color) = (&look.sprite, colours[look.style as usize]);
        if sprite.width == 0 || sprite.height == 0 {
            continue;
        }
        let touches_drawn = match p.rel {
            Relation::H | Relation::S(_) => is_drawn(at(p.row)),
            Relation::V | Relation::Dr | Relation::Dl => {
                is_drawn(at(p.row)) || is_drawn(at(p.row) + 1)
            }
        };
        if !touches_drawn {
            continue;
        }
        let glyph = font.sprite_glyph(sprite);
        let row = usize::try_from(at(p.row)).ok().and_then(|i| lines.get(i));
        if row.is_some_and(|r| r.initial.is_some() && r.start_col == 0) {
            continue;
        }
        let base = row.map_or(model.config.text_x(), |r| {
            r.x_for_col(model.config, r.start_col)
        });
        if !matches!(p.rel, Relation::H | Relation::S(_)) {
            let below = usize::try_from(at(p.row) + 1)
                .ok()
                .and_then(|i| lines.get(i));
            let below_base = below.map_or(model.config.text_x(), |r| {
                r.x_for_col(model.config, r.start_col)
            });
            if (base - below_base).abs() > 0.5
                || below.is_some_and(|r| r.initial.is_some() && r.start_col == 0)
            {
                continue;
            }
        }
        let x = xs[p.col] + base - model.config.text_x() + sprite.origin[0] as f32 * pixel;
        let y = row_top(p.row) + 2.0 + sprite.origin[1] as f32 * pixel;
        let size = [sprite.width as f32 * pixel, sprite.height as f32 * pixel];
        if look.style == crate::visuals::LaceStyle::Tesla {
            let halo = mix(model.palette.bg, color, 0.3);
            for [dx, dy] in [[-1., 0.], [1., 0.], [0., -1.], [0., 1.]] {
                buffer.push_within(
                    [x + dx, y + dy, size[0], size[1]],
                    area,
                    halo,
                    Some(glyph.clone()),
                );
            }
            color = mix(color, model.palette.text, 0.65 * lace.strength);
        }
        buffer.push_within([x, y, size[0], size[1]], area, color, Some(glyph));
    }
    // Empty-space ornaments: a divider in its blank row, a flourish rising into the one
    // above its paragraph's first row.
    for e in lace.extras {
        if !(is_drawn(at(e.row)) || is_drawn(at(e.row) - 1)) {
            continue;
        }
        let mut draw = |sprite: &std::sync::Arc<crate::lace::sprite::Sprite>, color: u32| {
            if sprite.width == 0 {
                return;
            }
            let glyph = font.sprite_glyph(sprite);
            let x = (model.config.text_x() + e.col as f32 * font.char_width_px).round()
                + sprite.origin[0] as f32 * pixel;
            let y = row_top(e.row) + 2.0 + sprite.origin[1] as f32 * pixel;
            let size = [sprite.width as f32 * pixel, sprite.height as f32 * pixel];
            buffer.push_within([x, y, size[0], size[1]], area, color, Some(glyph));
        };
        match &e.look {
            crate::lace::service::ExtraLook::Procedural(look) => {
                draw(&look.sprite, colours[look.style as usize])
            }
            crate::lace::service::ExtraLook::Archive {
                tile,
                colours,
                strength,
            } => {
                for layer in &tile.layers {
                    draw(
                        &layer.sprite,
                        mix(
                            model.palette.bg,
                            colours.resolve(layer.ink, model.palette),
                            *strength,
                        ),
                    );
                }
            }
        }
    }
}

/// Each channel of `from` moved `t` of the way to `to`.
pub(crate) fn mix(from: u32, to: u32, t: f32) -> u32 {
    [16, 8, 0].iter().fold(0, |out, &shift| {
        let (a, b) = (((from >> shift) & 255) as f32, ((to >> shift) & 255) as f32);
        out | (((a + (b - a) * t).round().clamp(0.0, 255.0) as u32) << shift)
    })
}

fn paint_text(
    buffer: &mut DrawList,
    font_engine: &mut FontEngine,
    ui_font: &mut FontEngine,
    model: &ViewModel<'_>,
) {
    let ViewModel {
        layout,
        width,
        text_height,
        line_digits,
        ..
    } = *model;
    // 7. Render visible lines using the selected native bitmap strike.
    let drawn = drawn_rows(
        &layout.visible_lines,
        font_engine.line_height_px,
        text_height,
    );
    let mut previous_initial = None;
    for line in &layout.visible_lines[..drawn] {
        let y_int = line.y_px as usize;

        // Gutter line number (only on non-continuation rows)
        if model.config.show_line_numbers && !line.is_continuation {
            let num_str = format!("{:>width$}", line.line_index + 1, width = line_digits);
            let number_font = if font_engine.is_vector() {
                &mut *ui_font
            } else {
                &mut *font_engine
            };
            number_font.draw_string(
                buffer,
                width,
                text_height,
                10,
                y_int + 2,
                &num_str,
                model.palette.gutter_text,
            );
        }

        font_engine.draw_document_row(buffer, line, model.config, text_height, model.palette.text);
        if let Some(cap) = line.initial {
            if previous_initial != Some(line.line_index) {
                previous_initial = Some(line.line_index);
                let smooth = font_engine.is_vector();
                let art = font_engine.initial_art;
                font_engine.initials.paint_at(
                    buffer,
                    cap,
                    art,
                    smooth,
                    [
                        model.config.text_x(),
                        0.0,
                        model.config.width_px - 8.0,
                        text_height as f32,
                    ],
                    line.line_index,
                );
            }
        }
    }
}

fn paint_caret(buffer: &mut DrawList, _font_engine: &mut FontEngine, model: &ViewModel<'_>) {
    let ViewModel {
        layout,
        width,
        height,
        text_height,
        caret_visible,
        current_scrollbar,
        ..
    } = *model;
    // 8. Render Caret (character-based positioning)
    if caret_visible
        && layout.caret_rect.x >= model.config.text_x()
        && layout.caret_rect.x <= model.config.width_px - 8.0
    {
        let r = layout.caret_rect;
        let y = r.y + 2.0;
        if y >= 0.0 && y < text_height as f32 {
            buffer
                .cells
                .push(texted_app::cell_grid::CellCommand::Cursor {
                    at: [r.x.round(), y],
                });
        }
        buffer.push_within(
            [r.x.round(), y, 2.0, r.height],
            [
                model.config.text_x(),
                0.0,
                // After a full row the caret stands right at the text's edge.
                model.config.width_px - 8.0 + 2.0,
                text_height as f32,
            ],
            model.palette.caret,
            None,
        );
    }

    if let Some(bar) = current_scrollbar {
        draw_rect(
            buffer,
            width,
            height,
            bar.track.x as usize,
            bar.track.y as usize,
            bar.track.width as usize,
            BAR_HEIGHT,
            model.palette.gutter_bg,
        );
        draw_rect(
            buffer,
            width,
            height,
            bar.thumb.x.round() as usize,
            bar.thumb.y as usize,
            bar.thumb.width.round() as usize,
            bar.thumb.height as usize,
            model.palette.gutter_text,
        );
    }
}

fn input_box(
    buffer: &mut DrawList,
    font_engine: &mut FontEngine,
    model: &ViewModel<'_>,
    rect: (usize, usize, usize, usize),
    text: &str,
    active: bool,
) {
    let (x, y, w, h) = rect;
    draw_box(
        buffer,
        model.width,
        model.height,
        x,
        y,
        w,
        h,
        model.palette.input_bg,
        if active {
            model.palette.input_active
        } else {
            model.palette.input_border
        },
    );
    font_engine.draw_string(
        buffer,
        model.width.min(x + w.saturating_sub(3)),
        model.height,
        x + 5,
        y + 3,
        text,
        model.palette.text,
    );
    if active && model.caret_visible {
        let max_chars = (w.saturating_sub(9) as f32 / font_engine.char_width_px).ceil() as usize;
        let chars = text.chars().take(max_chars + 1).count();
        let caret = x + 5 + (chars as f32 * font_engine.char_width_px).round() as usize;
        if caret < x + w - 4 {
            buffer
                .cells
                .push(texted_app::cell_grid::CellCommand::Cursor {
                    at: [caret as f32, (y + 4) as f32],
                });
            draw_rect(
                buffer,
                model.width,
                model.height,
                caret,
                y + 4,
                2,
                h - 8,
                model.palette.caret,
            );
        }
    }
}
fn button(
    buffer: &mut DrawList,
    font_engine: &mut FontEngine,
    model: &ViewModel<'_>,
    rect: (usize, usize, usize),
    label: &str,
    padding: usize,
) {
    let (x, y, w) = rect;
    draw_box(
        buffer,
        model.width,
        model.height,
        x,
        y,
        w,
        24,
        model.palette.button_bg,
        model.palette.button_border,
    );
    font_engine.draw_string(
        buffer,
        model.width,
        model.height,
        x + padding,
        y + 3,
        label,
        model.palette.text,
    );
}
fn paint_search_bar(buffer: &mut DrawList, font_engine: &mut FontEngine, model: &ViewModel<'_>) {
    if model.compact || model.width < PANEL_WIDTH + 16 {
        paint_compact_search(buffer, font_engine, model);
        return;
    }
    let ViewModel {
        width,
        height,
        search_state,
        ..
    } = *model;
    if search_state.mode == SearchBarMode::Closed {
        return;
    }
    let panel_x = width.saturating_sub(PANEL_WIDTH + 16);
    let panel_y = 10;
    let panel_h = if search_state.mode == SearchBarMode::Replace {
        68
    } else {
        36
    };
    draw_box(
        buffer,
        width,
        height,
        panel_x,
        panel_y,
        PANEL_WIDTH,
        panel_h,
        model.palette.panel_bg,
        model.palette.panel_border,
    );
    let input_x = panel_x + 50;
    let input_y = panel_y + 6;
    font_engine.draw_string(
        buffer,
        width,
        height,
        panel_x + 8,
        input_y + 3,
        "Знайти:",
        model.palette.status_text,
    );
    input_box(
        buffer,
        font_engine,
        model,
        (input_x, input_y, 160, 24),
        &search_state.find_query,
        search_state.active_field == 0,
    );
    font_engine.draw_string(
        buffer,
        width,
        height,
        input_x + 168,
        input_y + 3,
        &search_state.label(),
        model.palette.status_text,
    );
    button(
        buffer,
        font_engine,
        model,
        (panel_x + PREVIOUS_X, input_y, 52),
        "< Назад",
        6,
    );
    button(
        buffer,
        font_engine,
        model,
        (panel_x + NEXT_X, input_y, 52),
        "Далі >",
        6,
    );
    font_engine.draw_string(
        buffer,
        width,
        height,
        panel_x + CLOSE_X,
        input_y + 3,
        "X",
        model.palette.gutter_text,
    );
    if search_state.mode == SearchBarMode::Replace {
        let y = panel_y + 36;
        font_engine.draw_string(
            buffer,
            width,
            height,
            panel_x + 8,
            y + 3,
            "Заміна:",
            model.palette.status_text,
        );
        input_box(
            buffer,
            font_engine,
            model,
            (input_x, y, 160, 24),
            &search_state.replace_query,
            search_state.active_field == 1,
        );
        button(
            buffer,
            font_engine,
            model,
            (panel_x + 245, y, 65),
            "Замінити",
            6,
        );
        button(buffer, font_engine, model, (panel_x + 320, y, 42), "Усе", 8);
    }
}

fn paint_compact_search(buffer: &mut DrawList, font: &mut FontEngine, model: &ViewModel<'_>) {
    use crate::search_ui::CompactBar;
    let mode = model.search_state.mode;
    if mode == SearchBarMode::Closed {
        return;
    }
    let g = CompactBar::new(mode, model.width);
    let c = model.palette;
    draw_box(
        buffer,
        model.width,
        model.height,
        g.panel.x,
        g.panel.y,
        g.panel.w,
        g.panel.h,
        c.panel_bg,
        c.panel_border,
    );
    for (r, text, active) in [
        (
            g.find,
            model.search_state.find_query.as_str(),
            model.search_state.active_field == 0,
        ),
        (
            g.replacement,
            model.search_state.replace_query.as_str(),
            model.search_state.active_field == 1,
        ),
    ] {
        if r.y == 40 && mode != SearchBarMode::Replace {
            continue;
        }
        draw_box(
            buffer,
            model.width,
            model.height,
            r.x,
            r.y,
            r.w,
            r.h,
            c.input_bg,
            if active {
                c.input_active
            } else {
                c.input_border
            },
        );
        font.draw_string(
            buffer,
            (r.x + r.w).saturating_sub(2),
            model.height,
            r.x + 2,
            r.y + 3,
            text,
            c.text,
        );
        if active && model.caret_visible {
            let count = text.chars().take(r.w / 8).count();
            let x = r.x + 2 + count * 8;
            if x + 1 < r.x + r.w {
                buffer
                    .cells
                    .push(texted_app::cell_grid::CellCommand::Cursor {
                        at: [x as f32, (r.y + 2) as f32],
                    });
                draw_rect(
                    buffer,
                    model.width,
                    model.height,
                    x,
                    r.y + 2,
                    1,
                    10,
                    c.caret,
                );
            }
        }
    }
    font.draw_string(
        buffer,
        model.width,
        model.height,
        g.panel.x + 2,
        10,
        "Знайти",
        c.text,
    );
    font.draw_string(
        buffer,
        g.panel.x + g.panel.w - 4,
        model.height,
        g.panel.x + 4,
        25,
        &model.search_state.label(),
        c.status_text,
    );
    for (r, text) in [
        (g.previous, "<"),
        (g.next, ">"),
        (g.close, "X"),
        (g.one, "Одне"),
        (g.all, "Усе"),
    ] {
        if r.y == 40 && mode != SearchBarMode::Replace {
            continue;
        }
        draw_box(
            buffer,
            model.width,
            model.height,
            r.x,
            r.y,
            r.w,
            r.h,
            c.button_bg,
            c.button_border,
        );
        font.draw_string(
            buffer,
            r.x + r.w,
            model.height,
            r.x + 2,
            r.y + 3,
            text,
            c.text,
        );
    }
    if mode == SearchBarMode::Replace {
        font.draw_string(
            buffer,
            model.width,
            model.height,
            g.panel.x + 2,
            43,
            "Заміна",
            c.text,
        );
    }
}

fn paint_hud(buffer: &mut DrawList, font_engine: &mut FontEngine, model: &ViewModel<'_>) {
    let ViewModel {
        snap,
        width,
        height,
        gpu_name,
        frame_start,
        layout_time,
        ..
    } = *model;

    let hud_w = 360usize;
    let hud_h = 114usize;
    let hud_x = width.saturating_sub(hud_w + 16);
    let hud_y = 12usize;

    draw_rect(
        buffer,
        width,
        height,
        hud_x,
        hud_y,
        hud_w,
        hud_h,
        model.palette.panel_bg,
    );
    draw_rect(
        buffer,
        width,
        height,
        hud_x,
        hud_y,
        hud_w,
        1,
        model.palette.panel_border,
    );
    draw_rect(
        buffer,
        width,
        height,
        hud_x,
        hud_y + hud_h - 1,
        hud_w,
        1,
        model.palette.panel_border,
    );
    draw_rect(
        buffer,
        width,
        height,
        hud_x,
        hud_y,
        1,
        hud_h,
        model.palette.panel_border,
    );
    draw_rect(
        buffer,
        width,
        height,
        hud_x + hud_w - 1,
        hud_y,
        1,
        hud_h,
        model.palette.panel_border,
    );

    let cur_frame_time = frame_start.elapsed();
    let l1 = "PERF HUD [F3]";
    let l2 = format!(
        "UI prepare  : {:.2} ms",
        cur_frame_time.as_secs_f64() * 1000.0
    );
    let l3 = format!(
        "Layout time : {:.1} µs",
        layout_time.as_secs_f64() * 1_000_000.0
    );
    let l4 = format!("Doc bytes   : {} B", snap.total_bytes);
    let l5 = "Snapshot: shared rope".to_string();

    font_engine.draw_string(
        buffer,
        width,
        height,
        hud_x + 10,
        hud_y + 6,
        l1,
        model.palette.status_accent,
    );
    font_engine.draw_string(
        buffer,
        width,
        height,
        hud_x + 10,
        hud_y + 24,
        &l2,
        model.palette.text,
    );
    font_engine.draw_string(
        buffer,
        width,
        height,
        hud_x + 10,
        hud_y + 42,
        &l3,
        model.palette.text,
    );
    font_engine.draw_string(
        buffer,
        width,
        height,
        hud_x + 10,
        hud_y + 60,
        &l4,
        model.palette.text,
    );
    font_engine.draw_string(
        buffer,
        width,
        height,
        hud_x + 10,
        hud_y + 78,
        &l5,
        model.palette.text,
    );
    font_engine.draw_string(
        buffer,
        width,
        height,
        hud_x + 10,
        hud_y + 96,
        gpu_name,
        model.palette.text,
    );
}

pub(crate) fn compute_gutter_metrics(
    total_lines: usize,
    show_line_numbers: bool,
    char_w: f32,
) -> (f32, usize, usize) {
    if !show_line_numbers {
        return (0.0, 10, 0);
    }
    let digits = total_lines.max(1).to_string().len().max(3);
    // 10px left pad, digits * char_w, 10px right pad before border
    let gutter_w = (10.0 + (digits as f32 * char_w) + 10.0).ceil();
    // 8px margin after the separator line before text begins
    let text_start_x = (gutter_w + 8.0).round() as usize;
    (gutter_w, text_start_x, digits)
}

pub(crate) struct SnapshotLines<'a>(pub(crate) &'a BufferSnapshot);
impl<'a> SnapshotLines<'a> {
    pub(crate) fn len(&self) -> usize {
        self.0.total_lines
    }
    pub(crate) fn get(&self, line: usize) -> Option<ropey::RopeSlice<'a>> {
        (line < self.len()).then(|| self.0.line(line))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        graphics::Draw,
        lace::{
            ligatures::Mech,
            sprite::Sprite,
            table::{Entry, Relation},
        },
        viewport::Viewport,
    };
    use std::sync::Arc;
    use texted_app::appearance::{Appearance, FontFamily, Palette, Typography};

    fn placed(row: usize, col: usize, origin: [i32; 2], size: [u32; 2]) -> Placed {
        joined(Relation::H, row, col, origin, size)
    }

    fn joined(rel: Relation, row: usize, col: usize, origin: [i32; 2], size: [u32; 2]) -> Placed {
        Placed {
            row,
            col,
            rel,
            entry: Arc::new(Entry {
                mech: Mech::Fuse,
                cost: 0.0,
                keys: Vec::new(),
                path: Vec::new(),
                probe: Default::default(),
                sprite: Arc::new(Sprite {
                    origin,
                    width: size[0],
                    height: size[1],
                    coverage: vec![255; (size[0] * size[1]) as usize],
                }),
                trim: None,
                drop: Vec::new(),
                absorb: None,
            }),
        }
    }

    #[test]
    fn letters_stand_on_the_lines_of_the_paper() {
        use crate::appearance::{Appearance, EditorRender, VectorFontFamily, VectorTypography};
        for (paper, family, lines, columns) in [
            (Paper::Plain, VectorFontFamily::Cursive, 0, false),
            (Paper::Lines, VectorFontFamily::Cursive, 13, false),
            (Paper::Grid, VectorFontFamily::Chancery, 32, true),
            (Paper::Lines, VectorFontFamily::CormorantGaramond, 0, false),
        ] {
            let appearance = Appearance {
                paper,
                editor_render: EditorRender::Vector,
                vector_typography: VectorTypography {
                    family,
                    size_px: 40,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut font = FontEngine::with_editor_settings(&appearance);
            let small = appearance.vector_typography.pixels();
            match paper {
                Paper::Plain => {}
                _ if lines == 0 => {}
                Paper::Lines => assert_eq!(font.line_height_px, (0.37 * small).round() * 9. / 5.),
                Paper::Grid => assert_eq!(font.line_height_px, (0.28 * small).round() * 3.),
            }
            let mut viewport = crate::viewport::Viewport::new(|| {});
            let snapshot =
                texted_buffer::TextBuffer::from_string("ми\nми".into()).create_snapshot();
            let frame = viewport.prepare(&snapshot, &font, 480, 360);
            let palette = appearance.palette().unwrap();
            let mut draws = DrawList::default();
            paint(
                &mut draws,
                &mut font,
                &mut FontEngine::new(16.),
                &ViewModel {
                    palette: &palette,
                    snap: &snapshot,
                    layout: &frame.layout,
                    config: &frame.config,
                    selection: &SelectionState::default(),
                    search_state: &SearchState::default(),
                    compact: false,
                    width: 480,
                    height: 360,
                    text_height: 360,
                    line_digits: frame.line_digits,
                    caret_visible: false,
                    current_scrollbar: None,
                    show_perf_hud: false,
                    gpu_name: "",
                    frame_start: Instant::now(),
                    layout_time: Duration::ZERO,
                    lace: None,
                },
            );
            let rules = |across: usize| -> Vec<[f32; 4]> {
                let plain = draws.draws.iter().filter(|d| d.glyph.is_none());
                let long = plain.map(|d| d.rect).filter(|r| r[across] > 300.);
                long.filter(|r| r[5 - across] <= 2.).collect()
            };
            let across = rules(2);
            assert_eq!(across.len(), lines, "{paper:?}");
            // The gutter has an edge of its own.
            assert_eq!(rules(3).len() > 2, columns);
            if lines == 0 {
                continue;
            }
            let letters = |d: &&crate::graphics::Draw| d.glyph.is_some() && d.color == palette.text;
            assert!(draws.draws.iter().any(|d| letters(&d)));
            for ink in draws.draws.iter().filter(letters) {
                let foot = ink.rect[1] + ink.rect[3];
                let near = across.iter().map(|r| (r[1] - foot).abs());
                assert!(near.fold(f32::MAX, f32::min) < 5., "{foot} {across:?}");
            }
        }
    }
    #[test]
    fn zoomed_rows_taller_than_the_window_clip_text_and_caret_to_paper() {
        use crate::appearance::{EditorRender, VectorTypography};
        for mode in [EditorRender::Pixel, EditorRender::Vector] {
            let appearance = Appearance {
                editor_render: mode,
                vector_typography: VectorTypography {
                    size_px: 32,
                    zoom_percent: 500,
                    line_spacing: 150,
                    ..Default::default()
                },
                typography: Typography {
                    zoom_percent: 800,
                    ..Default::default()
                },
                pixel_typography: Typography {
                    zoom_percent: 800,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut font = FontEngine::with_editor_settings(&appearance);
            let mut ui = FontEngine::new(16.);
            let mut viewport = Viewport::new(|| {});
            viewport.typewriter = true;
            viewport.input(true);
            let snapshot =
                texted_buffer::TextBuffer::from_string("Їжак і довгий щоденниковий запис.".into())
                    .create_snapshot();
            let frame = viewport.prepare(&snapshot, &font, 480, 100);
            assert!(font.line_height_px > frame.text_height as f32);
            assert_eq!(frame.layout.visible_lines.len(), 1);
            assert_eq!(
                drawn_rows(&frame.layout.visible_lines, font.line_height_px, 100),
                1
            );
            let palette = appearance.palette().unwrap();
            let mut draws = DrawList::default();
            paint(
                &mut draws,
                &mut font,
                &mut ui,
                &ViewModel {
                    palette: &palette,
                    snap: &snapshot,
                    layout: &frame.layout,
                    config: &frame.config,
                    selection: &SelectionState::default(),
                    search_state: &SearchState::default(),
                    compact: false,
                    width: 480,
                    height: 132,
                    text_height: 100,
                    line_digits: frame.line_digits,
                    caret_visible: true,
                    current_scrollbar: None,
                    show_perf_hud: false,
                    gpu_name: "",
                    frame_start: Instant::now(),
                    layout_time: Duration::ZERO,
                    lace: None,
                },
            );
            assert!(draws
                .draws
                .iter()
                .any(|d| d.glyph.is_some() && d.color == palette.text));
            assert!(
                draws
                    .draws
                    .iter()
                    .filter(|d| d.glyph.is_some() && d.color == palette.text)
                    .any(|d| d.rect[3] > 20.),
                "A useful part of the ink must be visible, not just a few pixels at the edge"
            );
            assert!(draws
                .draws
                .iter()
                .any(|d| d.glyph.is_none() && d.color == palette.caret));
            assert!(draws
                .draws
                .iter()
                .all(|d| d.rect[1] >= 0. && d.rect[1] + d.rect[3] <= 100.01));
            assert_eq!(
                frame.layout.screen_to_line_col(
                    &frame.config,
                    frame.layout.caret_rect.x,
                    frame.layout.caret_rect.y + 1.
                ),
                (0, 0)
            );
        }
    }
    #[test]
    fn the_caret_after_an_exactly_full_row_is_drawn_whole() {
        let mut buffer = texted_buffer::TextBuffer::from_string("ABC".into());
        buffer.set_cursor_offset(3);
        let snapshot = buffer.create_snapshot();
        let mut font = FontEngine::new(16.0);
        let palette = Appearance::default().palette().unwrap();
        let mut viewport = Viewport::new(|| {});
        viewport.input(true);
        let mut frame = viewport.prepare(&snapshot, &font, 1200, 800);
        let x = frame.layout.caret_rect.x;
        // The text area ends right where the caret stands.
        frame.config.width_px = x + 8.0;
        let mut list = DrawList::default();
        paint_caret(
            &mut list,
            &mut font,
            &ViewModel {
                palette: &palette,
                snap: &snapshot,
                layout: &frame.layout,
                config: &frame.config,
                selection: &SelectionState::default(),
                search_state: &SearchState::default(),
                compact: false,
                width: 1200,
                height: 800,
                text_height: frame.text_height,
                line_digits: frame.line_digits,
                caret_visible: true,
                current_scrollbar: None,
                show_perf_hud: false,
                gpu_name: "",
                frame_start: Instant::now(),
                layout_time: Duration::ZERO,
                lace: None,
            },
        );
        assert!(list
            .cells
            .iter()
            .any(|c| matches!(c, crate::cell_grid::CellCommand::Cursor { .. })));
        let caret = list
            .draws
            .iter()
            .find(|d| d.color == palette.caret)
            .expect("the caret is drawn");
        assert_eq!((caret.rect[0], caret.rect[2]), (x.round(), 2.0));
    }
    #[test]
    fn painted_text_cursor_selection_and_numbers_use_the_same_viewport_origin() {
        use crate::cell_grid::CellCommand;
        let mut buffer = texted_buffer::TextBuffer::from_string("ABC\nDEF".into());
        buffer.set_cursor_offset(2);
        let snapshot = buffer.create_snapshot();
        let mut font = FontEngine::new(16.0);
        let mut ui = FontEngine::new(16.0);
        let palette = Appearance::default().palette().unwrap();
        for typewriter in [false, true] {
            let mut viewport = Viewport::new(|| {});
            viewport.typewriter = typewriter;
            viewport.input(true);
            let frame = viewport.prepare(&snapshot, &font, 1200, 800);
            let selection = SelectionState {
                mode: SelectionMode::Stream,
                anchor_line: 0,
                anchor_col: 0,
                active_line: 0,
                active_col: 2,
            };
            let mut list = DrawList::default();
            paint(
                &mut list,
                &mut font,
                &mut ui,
                &ViewModel {
                    palette: &palette,
                    snap: &snapshot,
                    layout: &frame.layout,
                    config: &frame.config,
                    selection: &selection,
                    search_state: &SearchState::default(),
                    compact: false,
                    width: 1200,
                    height: 800,
                    text_height: frame.text_height,
                    line_digits: frame.line_digits,
                    caret_visible: true,
                    current_scrollbar: None,
                    show_perf_hud: false,
                    gpu_name: "",
                    frame_start: Instant::now(),
                    layout_time: Duration::ZERO,
                    lace: None,
                },
            );
            let letters: Vec<_> = list
                .cells
                .iter()
                .filter_map(|c| {
                    if let CellCommand::Glyph { at, symbol, .. } = c {
                        Some((*symbol, *at))
                    } else {
                        None
                    }
                })
                .collect();
            let a = letters.iter().find(|(c, _)| *c == 'A').unwrap().1;
            let c = letters.iter().find(|(c, _)| *c == 'C').unwrap().1;
            assert_eq!(a[0], frame.config.text_x().round());
            assert_eq!(c[0], frame.layout.caret_rect.x.round());
            assert_eq!(c[1], frame.layout.caret_rect.y + 2.0);
            assert_eq!(letters.iter().any(|(c, _)| c.is_ascii_digit()), !typewriter);
            let highlight = frame
                .layout
                .highlight(&frame.config, &frame.layout.visible_lines[0], 0, 2)
                .unwrap();
            assert_eq!(highlight.x.round(), a[0]);
            assert_eq!(highlight.y + 2.0, a[1]);
            viewport.current = Some(frame);
            assert_eq!(viewport.point(c[0], c[1]), (0, 2));
        }
    }
    /// Paints `text` in VGA at `zoom` percent with `lace` from `first_row` at strength 0.35.
    fn painted(text: &str, zoom: u16, lace: &[Placed], first_row: isize) -> (DrawList, Palette) {
        let (list, palette, _) = painted_in(text, zoom, lace, first_row, 400);
        (list, palette)
    }

    /// `painted` in an 800 × `height` window, also returning the text area's height and
    /// how many rows `paint_text` drew.
    fn painted_in(
        text: &str,
        zoom: u16,
        lace: &[Placed],
        first_row: isize,
        height: usize,
    ) -> (DrawList, Palette, (usize, usize)) {
        painted_with_extras(text, zoom, lace, first_row, height, &[])
    }
    fn painted_with_extras(
        text: &str,
        zoom: u16,
        lace: &[Placed],
        first_row: isize,
        height: usize,
        extras: &[crate::lace::service::Extra],
    ) -> (DrawList, Palette, (usize, usize)) {
        let snapshot = texted_buffer::TextBuffer::from_string(text.into()).create_snapshot();
        let mut font = FontEngine::with_typography(Typography {
            family: FontFamily::Vga,
            size_px: 16,
            line_spacing: 100,
            zoom_percent: zoom,
        });
        let mut ui = FontEngine::new(16.0);
        let mut viewport = Viewport::new(|| {});
        let frame = viewport.prepare(&snapshot, &font, 800, height);
        let palette = Appearance::default().palette().unwrap();
        let (selection, search) = (SelectionState::default(), SearchState::default());
        let looks: Vec<_> = lace
            .iter()
            .map(|p| crate::lace::service::Look {
                style: crate::visuals::LaceStyle::Lines,
                sprite: p.entry.sprite.clone(),
            })
            .collect();
        let mut list = DrawList::default();
        paint(
            &mut list,
            &mut font,
            &mut ui,
            &ViewModel {
                palette: &palette,
                snap: &snapshot,
                layout: &frame.layout,
                config: &frame.config,
                selection: &selection,
                search_state: &search,
                compact: false,
                width: 800,
                height,
                text_height: frame.text_height,
                line_digits: frame.line_digits,
                caret_visible: false,
                current_scrollbar: None,
                show_perf_hud: false,
                gpu_name: "",
                frame_start: Instant::now(),
                layout_time: Duration::ZERO,
                lace: Some(LaceLayer {
                    placed: lace,
                    looks: &looks,
                    extras,
                    colours: [palette.text; crate::visuals::LaceStyle::ALL.len()],
                    first_row,
                    strength: 0.35,
                }),
            },
        );
        let drawn = drawn_rows(
            &frame.layout.visible_lines,
            font.line_height_px,
            frame.text_height,
        );
        (list, palette, (frame.text_height, drawn))
    }

    /// Glyph quads whose bitmap has `size` font pixels, with their places in the list.
    fn quads(list: &DrawList, size: [u32; 2]) -> Vec<(usize, &Draw)> {
        list.draws
            .iter()
            .enumerate()
            .filter(|(_, d)| {
                d.glyph
                    .as_ref()
                    .is_some_and(|g| [g.width, g.height] == size)
            })
            .collect()
    }

    fn text_quads<'a>(list: &'a DrawList, palette: &Palette) -> Vec<(usize, &'a Draw)> {
        list.draws
            .iter()
            .enumerate()
            .filter(|(_, d)| d.glyph.is_some() && d.color == palette.text)
            .collect()
    }

    #[test]
    fn archive_colour_layers_align_scale_and_clip_in_the_document_renderer() {
        use crate::lace::{
            archive,
            service::{Extra, ExtraLook},
        };
        let mut cache = archive::Cache::default();
        let settings = archive::Settings {
            colours: archive::Colours::Classic,
            size: archive::Size::FitRow,
            ..Default::default()
        };
        let tile = cache.get(settings, 192, 16).unwrap();
        let size = [tile.layers[0].sprite.width, tile.layers[0].sprite.height];
        let extra = Extra {
            row: 1,
            col: 2,
            look: ExtraLook::Archive {
                tile: tile.clone(),
                colours: settings.colours,
                strength: settings.strength,
            },
        };
        let text = "A quiet place to write.\n\nPatterns keep their shape between paragraphs.";
        for zoom in [100, 200] {
            let (list, palette, _) =
                painted_with_extras(text, zoom, &[], 0, 400, std::slice::from_ref(&extra));
            let drawn = quads(&list, size);
            assert_eq!(drawn.len(), tile.layers.len());
            assert!(drawn.iter().all(|(_, d)| d.rect == drawn[0].1.rect));
            assert_eq!(drawn[0].1.rect[2], size[0] as f32 * f32::from(zoom) / 100.0);
            for ((_, draw), layer) in drawn.iter().zip(&tile.layers) {
                assert_eq!(
                    draw.color,
                    mix(
                        palette.bg,
                        settings.colours.resolve(layer.ink, &palette),
                        settings.strength
                    )
                );
            }
            assert!(drawn.last().unwrap().0 < text_quads(&list, &palette)[0].0);
            if zoom == 200 {
                if let Some(dir) = std::env::var_os("TEXTED_PREVIEW_EVIDENCE") {
                    use std::io::Write;
                    let mut raster = crate::raster::Rasterizer::default();
                    let pixels = raster
                        .render(
                            &list,
                            800,
                            400,
                            crate::framebuffer::ScreenMapping::new((800, 400), None),
                        )
                        .unwrap();
                    std::fs::create_dir_all(&dir).unwrap();
                    let mut file = std::fs::File::create(
                        std::path::PathBuf::from(dir).join("upa-document.ppm"),
                    )
                    .unwrap();
                    write!(file, "P6\n800 400\n255\n").unwrap();
                    file.write_all(pixels).unwrap();
                }
            }
        }
        let clipped = Extra { col: -3, ..extra };
        let (list, _, _) = painted_with_extras(text, 100, &[], 0, 400, &[clipped]);
        let drawn = quads(&list, size);
        assert_eq!(drawn.len(), tile.layers.len());
        assert!(drawn
            .iter()
            .all(|(_, d)| d.rect[2] < size[0] as f32 && d.crop[0] > 0.0));
    }

    #[test]
    fn lace_draws_before_text() {
        let lace = [
            placed(0, 0, [2, 4], [3, 5]),
            placed(0, 7, [5, 9], [3, 5]),
            placed(1, 1, [-1, 12], [3, 5]),
        ];
        let (list, palette) = painted("office staff\nfifth", 100, &lace, 0);
        let strokes = quads(&list, [3, 5]);
        assert_eq!(strokes.len(), lace.len());
        let first_text = text_quads(&list, &palette)[0].0;
        let at: Vec<usize> = strokes.iter().map(|(i, _)| *i).collect();
        assert!(at.iter().all(|&i| i < first_text), "{at:?} vs {first_text}");
        // Each channel goes 35 % of the way from the background to the text colour.
        let channel = |c: u32, shift: u32| ((c >> shift) & 255) as f32;
        let want = [16, 8, 0].iter().fold(0, |out, &shift| {
            let (bg, text) = (channel(palette.bg, shift), channel(palette.text, shift));
            out | (((bg + (text - bg) * 0.35).round() as u32) << shift)
        });
        assert_ne!(want, palette.bg);
        assert!(strokes.iter().all(|(_, d)| d.color == want), "{want:06x}");
    }

    #[test]
    fn sprites_align_with_text_at_fractional_zoom() {
        let text = "abcdefghijklmnopqrstuvwxyz".repeat(2);
        let lace: Vec<Placed> = (0..text.len())
            .map(|col| placed(0, col, [0, 0], [1, 1]))
            .collect();
        let (list, palette) = painted(&text, 110, &lace, 0);
        let strokes = quads(&list, [1, 1]);
        let glyphs = text_quads(&list, &palette);
        assert_eq!(strokes.len(), text.len());
        for (col, ((_, s), (_, g))) in strokes.iter().zip(&glyphs).enumerate() {
            assert_eq!(s.rect[..2], g.rect[..2], "column {col}");
            assert!((s.rect[2] - 1.1).abs() < 1e-4, "{:?}", s.rect);
        }
    }

    #[test]
    fn hidden_rows_draw_only_their_connections_into_the_drawn_rows() {
        // Rows: two hidden above, the two drawn lines, two hidden below.
        let lace = [
            joined(Relation::V, 0, 0, [0, 13], [5, 5]),
            joined(Relation::V, 1, 0, [0, 13], [1, 6]),
            placed(1, 1, [0, 13], [1, 4]),
            placed(2, 0, [0, 0], [2, 2]),
            joined(Relation::V, 3, 0, [0, 10], [4, 12]),
            placed(4, 0, [0, 0], [3, 3]),
            joined(Relation::Dr, 4, 0, [0, 0], [6, 2]),
        ];
        let (list, _) = painted("office\nfifth", 100, &lace, -2);
        let at = |size| quads(&list, size).first().map(|q| q.1.rect);
        // The drawn rows' glyphs span 2..34: two pixels below the row tops, two rows.
        // From 16 px above the first line, two below its top and 13 down: clipped to
        // start where the first line's glyphs start.
        let down = at([1, 6]).expect("connection from the row above");
        assert_eq!([down[1], down[3]], [2.0, 3.0]);
        assert_eq!(at([2, 2]).unwrap()[1], 2.0);
        assert_eq!(down[0], at([2, 2]).unwrap()[0]);
        // From the second line's top + 2 + 10 = 28, cut where its glyphs end.
        let out = at([4, 12]).expect("connection into the row below");
        assert_eq!([out[1], out[3]], [28.0, 6.0]);
        // A hidden row's own connections, and those between hidden rows, are never
        // drawn.
        assert_eq!(at([1, 4]), None);
        assert_eq!(at([3, 3]), None);
        assert_eq!(at([5, 5]), None);
        assert_eq!(at([6, 2]), None);
    }

    #[test]
    fn the_strip_below_the_last_drawn_row_has_no_lace() {
        let text = vec!["office fifth staff"; 60].join("\n");
        // A text area that leaves a strip of 13 px under the last full row.
        let height = 400 + 13;
        let probe = painted_in(&text, 100, &[], 0, height).2;
        let (text_height, drawn) = probe;
        let bottom = 2 + drawn * 16;
        assert!(text_height >= drawn * 16 + 10, "{probe:?}");
        // The last drawn row's connection down and the hidden row's own strokes.
        let lace = [
            joined(Relation::V, drawn - 1, 0, [0, 8], [5, 20]),
            placed(drawn, 0, [0, 0], [6, 6]),
            placed(drawn, 3, [0, 0], [7, 2]),
        ];
        let (list, palette, _) = painted_in(&text, 100, &lace, 0, height);
        let strokes: Vec<[f32; 4]> = list
            .draws
            .iter()
            .filter(|d| d.glyph.is_some() && d.color == mix(palette.bg, palette.text, 0.35))
            .map(|d| d.rect)
            .collect();
        assert_eq!(strokes.len(), 1, "{strokes:?}");
        for r in &strokes {
            assert!(r[1] + r[3] <= bottom as f32, "{r:?} below {bottom}");
        }
    }
    #[test]
    fn illuminated_selection_stays_behind_unchanged_text_on_both_palettes() {
        use crate::appearance::{EditorRender, Theme};
        use crate::{framebuffer::ScreenMapping, raster::Rasterizer};
        let mut buffer = texted_buffer::TextBuffer::from_string(
            "Щедрий дощ торкається літер.\nТихий сніг і світлі дуги.".into(),
        );
        buffer.set_cursor_offset(0);
        let snap = buffer.create_snapshot();
        for theme in [Theme::ModernDark, Theme::ModernLight] {
            let appearance = Appearance {
                theme,
                editor_render: EditorRender::Vector,
                editor_initials: true,
                ..Default::default()
            };
            let palette = appearance.palette().unwrap();
            let mut font = FontEngine::with_editor_settings(&appearance);
            let mut ui = FontEngine::new(16.);
            let mut viewport = Viewport::new(|| {});
            viewport.initials = appearance
                .editor_initial_style
                .layout(true, appearance.vector_typography.pixels());
            let frame = viewport.prepare(&snap, &font, 900, 340);
            let mut selected = DrawList::default();
            let mut plain = DrawList::default();
            let selection = SelectionState {
                mode: SelectionMode::Stream,
                anchor_line: 0,
                anchor_col: 0,
                active_line: 1,
                active_col: 9,
            };
            for (list, selection) in [
                (&mut plain, &SelectionState::default()),
                (&mut selected, &selection),
            ] {
                paint(
                    list,
                    &mut font,
                    &mut ui,
                    &ViewModel {
                        palette: &palette,
                        snap: &snap,
                        layout: &frame.layout,
                        config: &frame.config,
                        selection,
                        search_state: &SearchState::default(),
                        compact: false,
                        width: 900,
                        height: 340,
                        text_height: frame.text_height,
                        line_digits: frame.line_digits,
                        caret_visible: false,
                        current_scrollbar: None,
                        show_perf_hud: false,
                        gpu_name: "",
                        frame_start: Instant::now(),
                        layout_time: Duration::ZERO,
                        lace: None,
                    },
                );
            }
            let glyphs = |d: &DrawList| {
                d.draws
                    .iter()
                    .filter_map(|d| d.glyph.as_ref().map(|g| (g.key, d.rect, d.color)))
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                glyphs(&plain),
                glyphs(&selected),
                "selection must never reshape or move text"
            );
            assert!(
                selected.draws.len() > plain.draws.len() + 8,
                "selection has a rim and rail, not one rectangle"
            );
            if let Some(dir) = std::env::var_os("TEXTED_INK_REVIEW") {
                use std::io::Write;
                std::fs::create_dir_all(&dir).unwrap();
                let mut raster = Rasterizer::default();
                let pixels = raster
                    .render(&selected, 900, 340, ScreenMapping::new((900, 340), None))
                    .unwrap();
                let mut file = std::fs::File::create(
                    std::path::PathBuf::from(dir).join(format!("selection-{theme:?}.ppm")),
                )
                .unwrap();
                write!(file, "P6\n900 340\n255\n").unwrap();
                file.write_all(pixels).unwrap();
            }
        }
    }
}
