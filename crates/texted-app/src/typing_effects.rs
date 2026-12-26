//! Shared particle painter for document typing and the settings preview.
use crate::{
    appearance::Palette,
    appearance_ui::Rect,
    graphics::{draw_rect, DrawList},
    lace::sparks::{Particle, Shape},
    visuals::{LaceColour, LaceStyle, LaceStyles},
};
/// Accepted editor actions wait for their buffer revision before using the caret
/// geometry. This covers keyboard and pointer navigation without emitting at the
/// old caret, on rejected commands, or on ordinary mouse hover.
#[derive(Default)]
pub(crate) struct Feedback {
    pending: std::collections::VecDeque<Pending>,
    observed: Option<(u64, crate::buffer_service::EditContext)>,
    wrote: bool,
}
struct Pending {
    sequence: u64,
    tab: u64,
    before: crate::buffer_service::EditContext,
    bursts: usize,
    inserted: bool,
}
impl Feedback {
    pub fn bursts(command: &crate::commands::EditorCommand) -> usize {
        use crate::commands::EditorCommand as C;
        match command {
            C::Insert(text) | C::Write { text, .. } => text.chars().take(32).count(),
            C::Delete { .. }
            | C::Move { .. }
            | C::MoveVisual { .. }
            | C::Pointer { .. }
            | C::Drag { .. } => 1,
            _ => 0,
        }
    }
    pub fn queue(
        &mut self,
        sequence: u64,
        tab: u64,
        before: crate::buffer_service::EditContext,
        bursts: usize,
        inserted: bool,
    ) {
        if bursts == 0 {
            return;
        }
        if self.pending.len() == 64 {
            self.pending.pop_front();
        }
        self.pending.push_back(Pending {
            sequence,
            tab,
            before,
            bursts,
            inserted,
        });
    }
    /// Whether the last places taken are new letters, not a caret that moved.
    pub fn wrote(&self) -> bool {
        self.wrote
    }
    /// The text as it is now needs no effect.
    pub fn forget(&mut self, tab: u64, current: &crate::buffer_service::Published) {
        self.pending.clear();
        self.observed = Some((tab, current.context()));
    }
    pub fn take(&mut self, tab: u64, current: &crate::buffer_service::Published) -> Vec<usize> {
        self.wrote = false;
        let mut ready = Vec::new();
        self.pending.retain(|pending| {
            if pending.tab != tab || pending.before.document != current.document {
                return false;
            }
            if pending.sequence > current.completed_through {
                return true;
            }
            if pending.before.revision != current.snapshot.revision
                || pending.before.cursor != current.snapshot.cursor_offset
            {
                ready.push((pending.bursts, pending.inserted));
            }
            false
        });
        let context = current.context();
        let changed = self.observed.is_some_and(|(old_tab, old)| {
            old_tab == tab
                && old.document == context.document
                && (old.revision != context.revision || old.cursor != context.cursor)
        });
        self.observed = Some((tab, context));
        let cursor = current.snapshot.cursor_offset;
        // Clipboard cut/paste, undo and search navigation are completed by other
        // controllers. Their actual edit/caret change also deserves one effect.
        if ready.is_empty() && changed {
            return vec![cursor];
        }
        if ready.iter().all(|(_, inserted)| *inserted) {
            self.wrote = !ready.is_empty();
            let count = ready.iter().map(|(count, _)| count).sum::<usize>().min(32);
            let end = current.snapshot.content.byte_to_char(cursor);
            // IME commits and queued typing still get one burst at each letter,
            // rather than stacking their different motions at the final caret.
            (end.saturating_sub(count)..end)
                .map(|offset| current.snapshot.content.char_to_byte(offset + 1))
                .collect()
        } else {
            vec![cursor; ready.len().min(32)]
        }
    }
}

/// Actual shaped advance bounds, with drop-cap exclusion replacing the body cell.
pub(crate) fn letter_bounds(
    snap: &texted_buffer::BufferSnapshot,
    layout: &texted_layout::ViewportLayout,
    config: &texted_layout::ViewportConfig,
    offset: usize,
) -> Option<[f32; 4]> {
    let scalar = snap.content.byte_to_char(offset);
    let previous = scalar
        .checked_sub(1)
        .filter(|&i| !matches!(snap.content.char(i), '\n' | '\r'));
    let byte = previous.map_or(offset, |i| snap.content.char_to_byte(i));
    let (line, col) = snap.offset_to_line_col(byte);
    let row = layout
        .visible_lines
        .iter()
        .find(|r| r.line_index == line && col >= r.start_col && col < r.end_col)?;
    if let Some(cap) = row.initial.filter(|cap| cap.col == col) {
        return Some([cap.rect.x, cap.rect.y + 2., cap.rect.width, cap.rect.height]);
    }
    let x = row.x_for_col(config, col);
    let width = row.x_for_col(config, col + 1) - x;
    Some([x, row.y_px + 2., width.max(0.5), config.line_height_px])
}
/// A bounded skyline sampled from the same cropped glyph masks the GPU paints.
/// Spaces remain holes; wide letters and illuminated initials keep their true silhouette.
pub(crate) fn ink_roof(
    draws: &[crate::graphics::Draw],
    bounds: [f32; 4],
    bg: u32,
) -> crate::lace::sparks::Roof {
    let [left, top, width, height] = bounds;
    let columns = (width.ceil().max(1.) as usize).min(256);
    let rows = (height.ceil().max(1.) as usize).min(512);
    let step = width.max(0.5) / columns as f32;
    let mut mask = vec![false; columns * rows];
    for draw in draws {
        let Some(glyph) = &draw.glyph else {
            continue;
        };
        let [x, y, w, h] = draw.rect;
        if w <= 0. || h <= 0. || x + w < left || x > left + width || y + h < top || y > top + height
        {
            continue;
        }
        for row in 0..rows {
            let py = top + (row as f32 + 0.5) * height / rows as f32;
            if py < y || py >= y + h {
                continue;
            }
            let v = draw.crop[1] + (py - y) / h * (draw.crop[3] - draw.crop[1]);
            let gy = ((v * glyph.height as f32) as usize).min(glyph.height as usize - 1);
            for column in 0..columns {
                let px = left + (column as f32 + 0.5) * step;
                if px < x || px >= x + w {
                    continue;
                }
                let u = draw.crop[0] + (px - x) / w * (draw.crop[2] - draw.crop[0]);
                let gx = ((u * glyph.width as f32) as usize).min(glyph.width as usize - 1);
                if glyph.coverage[gy * glyph.width as usize + gx] >= 96 {
                    mask[row * columns + column] = draw.color != bg;
                }
            }
        }
    }
    crate::lace::sparks::Roof {
        left,
        step,
        heights: (0..columns)
            .map(|column| {
                (0..rows)
                    .find(|&row| mask[row * columns + column])
                    .map(|row| top + row as f32 * height / rows as f32)
            })
            .collect(),
    }
}

pub(crate) fn colour(styles: LaceStyles, palette: &Palette) -> u32 {
    LaceStyle::ALL
        .into_iter()
        .filter(|&s| s != LaceStyle::Lines && styles.get(s).on)
        .map(|s| styles.get(s).colour)
        .next()
        .unwrap_or(LaceColour::Gold)
        .resolve(palette)
}
pub(crate) fn paint(
    draws: &mut DrawList,
    size: (usize, usize),
    clip: Rect,
    particles: Vec<Particle>,
    bg: u32,
) {
    for p in particles {
        if matches!(p.shape, Shape::Snowflake | Shape::Drop | Shape::Streak) {
            let c = crate::editor_view::mix(p.colour, bg, p.fade);
            let clip_rect = [
                clip.x as f32,
                clip.y as f32,
                (clip.x + clip.w).min(size.0) as f32,
                (clip.y + clip.h).min(size.1) as f32,
            ];
            let mut dot = |x: f32, y: f32, w: f32, h: f32| {
                draws.push_within([x, y, w, h], clip_rect, c, None)
            };
            let n = p.size.max(0.15);
            match p.shape {
                Shape::Snowflake => {
                    let radius = n * 4.;
                    let stroke = (n * 0.65).max(0.35);
                    for arm in 0..6 {
                        let angle = p.angle + arm as f32 * std::f32::consts::TAU / 6.;
                        for step in 0..=3 {
                            let r = radius * step as f32 / 3.;
                            dot(
                                p.at[0] + angle.cos() * r,
                                p.at[1] + angle.sin() * r,
                                stroke,
                                stroke,
                            );
                        }
                    }
                }
                Shape::Drop => {
                    dot(p.at[0], p.at[1] - 2. * n, n.max(0.5), 3. * n);
                    dot(p.at[0] - n * 0.5, p.at[1], 2. * n, 1.5 * n);
                }
                Shape::Streak => {
                    for step in 0..5 {
                        dot(
                            p.at[0] - p.angle.cos() * step as f32 * n,
                            p.at[1] - p.angle.sin() * step as f32 * n,
                            n.max(0.5),
                            n.max(0.5),
                        );
                    }
                }
                _ => unreachable!(),
            }
            continue;
        }
        let n = p.size.round().max(1.0) as isize;
        let x = p.at[0].floor() as isize;
        let y = p.at[1].floor() as isize;
        let c = crate::editor_view::mix(p.colour, bg, p.fade);
        let mut rect = |x: isize, y: isize, w: isize, h: isize| {
            let left = x.max(clip.x as isize).max(0) as usize;
            let top = y.max(clip.y as isize).max(0) as usize;
            let right = (x + w).max(0) as usize;
            let bottom = (y + h).max(0) as usize;
            let right = right.min(clip.x + clip.w).min(size.0);
            let bottom = bottom.min(clip.y + clip.h).min(size.1);
            draw_rect(
                draws,
                size.0,
                size.1,
                left,
                top,
                right.saturating_sub(left),
                bottom.saturating_sub(top),
                c,
            );
        };
        match p.shape {
            Shape::Star => {
                rect(x - n, y, n * 3, n);
                rect(x, y - n, n, n * 3);
            }
            Shape::Dot => rect(x, y, n, n),
            Shape::Drop => {
                rect(x, y - n * 2, n, n * 3);
                rect(x - n, y, n * 3, n * 2);
            }
            Shape::Snowflake => {
                for arm in 0..6 {
                    let angle = p.angle + arm as f32 * std::f32::consts::TAU / 6.;
                    for step in 1..=4 {
                        let dx = (angle.cos() * (step * n) as f32).round() as isize;
                        let dy = (angle.sin() * (step * n) as f32).round() as isize;
                        rect(x + dx, y + dy, n, n);
                        if step == 3 {
                            for side in [-0.8_f32, 0.8] {
                                rect(
                                    x + dx - ((angle + side).cos() * n as f32 * 1.6) as isize,
                                    y + dy - ((angle + side).sin() * n as f32 * 1.6) as isize,
                                    n,
                                    n,
                                );
                            }
                        }
                    }
                }
            }
            Shape::Streak => {
                for step in 0..7 {
                    rect(
                        x - (p.angle.cos() * (step * n) as f32) as isize,
                        y - (p.angle.sin() * (step * n) as f32) as isize,
                        n,
                        n,
                    );
                }
            }
            Shape::Glow => {
                rect(x - n, y, n * 3, n);
                rect(x, y - n, n, n * 3);
                rect(x, y, n, n);
            }
            Shape::Ring => {
                for step in 0..20 {
                    let angle = step as f32 * std::f32::consts::TAU / 20.;
                    rect(
                        x + (angle.cos() * n as f32 * 3.) as isize,
                        y + (angle.sin() * n as f32 * 3.) as isize,
                        n,
                        n,
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        buffer_service::Published,
        commands::{EditorCommand, Motion},
    };
    #[test]
    fn feedback_waits_for_completion_tracks_unicode_letters_and_discards_other_documents() {
        let mut p = Published {
            snapshot: texted_buffer::TextBuffer::from_string("аб".into()).create_snapshot(),
            selection: Default::default(),
            document: 1,
            completed_through: 0,
            busy: None,
            can_undo: false,
            can_redo: false,
        };
        p.snapshot.cursor_offset = 0;
        let mut feedback = Feedback::default();
        assert_eq!(Feedback::bursts(&EditorCommand::Insert("аб".into())), 2);
        assert_eq!(Feedback::bursts(&EditorCommand::Insert(String::new())), 0);
        assert_eq!(
            Feedback::bursts(&EditorCommand::Move {
                motion: Motion::Left,
                extend: false,
                block: false
            }),
            1
        );
        feedback.queue(1, 7, p.context(), 2, true);
        assert!(feedback.take(7, &p).is_empty());
        p.snapshot.cursor_offset = 4;
        p.snapshot.revision += 1;
        p.completed_through = 1;
        assert_eq!(feedback.take(7, &p), [2, 4]);
        assert!(feedback.take(7, &p).is_empty());
        feedback.queue(2, 7, p.context(), 1, false);
        p.snapshot.cursor_offset = 0;
        p.completed_through = 2;
        assert_eq!(feedback.take(7, &p), [0]);
        feedback.queue(3, 7, p.context(), 1, false);
        p.completed_through = 3;
        assert!(feedback.take(7, &p).is_empty(), "boundary no-op");
        p.snapshot.revision += 1;
        assert_eq!(
            feedback.take(7, &p),
            [0],
            "clipboard deletion without a direct edit intent"
        );
        feedback.queue(4, 7, p.context(), 1, false);
        p.snapshot.cursor_offset = 2;
        p.completed_through = 4;
        assert!(feedback.take(8, &p).is_empty(), "tab switch");
        feedback.queue(5, 7, p.context(), 1, false);
        p.document = 2;
        p.completed_through = 5;
        p.snapshot.cursor_offset = 0;
        assert!(feedback.take(7, &p).is_empty(), "document load");
        for i in 0..100 {
            feedback.queue(10 + i, 7, p.context(), 32, true);
        }
        assert_eq!(feedback.pending.len(), 64);
    }
    #[test]
    fn weather_shapes_are_distinct_and_clip_inside_their_preview() {
        use crate::{
            framebuffer::ScreenMapping,
            graphics::FontEngine,
            lace::sparks::{Motion as ParticleMotion, Settings, Sparks},
            raster::Rasterizer,
        };
        let size = (1000, 420);
        let mut draws = DrawList::default();
        draws.reset(0x18202a);
        let mut font = FontEngine::new(18.);
        for (column, motion) in [
            ParticleMotion::Drops,
            ParticleMotion::Snow,
            ParticleMotion::Rain,
            ParticleMotion::Fireflies,
            ParticleMotion::Bubbles,
        ]
        .into_iter()
        .enumerate()
        {
            let x = column * 200;
            font.draw_string(
                &mut draws,
                x + 190,
                size.1,
                x + 10,
                12,
                motion.name(),
                0xe0d8c8,
            );
            for (row, age) in [0.12, 0.24, 0.36].into_iter().enumerate() {
                let clip = Rect {
                    x,
                    y: 50 + row * 120,
                    w: 200,
                    h: 110,
                };
                let mut sparks = Sparks::default();
                sparks.spawn(
                    [(x + 75) as f32, (clip.y + 80) as f32],
                    0xaaddff,
                    10.,
                    2.,
                    Settings {
                        motion: motion.into(),
                        count: 5,
                        lifetime: 150,
                        ..Default::default()
                    },
                );
                let start = draws.draws.len();
                paint(&mut draws, size, clip, sparks.live(10. + age), 0x18202a);
                assert!(draws.draws.len() > start);
                assert!(draws.draws[start..]
                    .iter()
                    .all(|d| d.rect[0] >= clip.x as f32
                        && d.rect[1] >= clip.y as f32
                        && d.rect[0] + d.rect[2] <= (clip.x + clip.w) as f32
                        && d.rect[1] + d.rect[3] <= (clip.y + clip.h) as f32));
            }
        }
        if let Some(dir) = std::env::var_os("TEXTED_PREVIEW_EVIDENCE") {
            use std::io::Write;
            std::fs::create_dir_all(&dir).unwrap();
            let mut raster = Rasterizer::default();
            let pixels = raster
                .render(
                    &draws,
                    size.0 as u32,
                    size.1 as u32,
                    ScreenMapping::new((size.0 as u32, size.1 as u32), None),
                )
                .unwrap();
            let mut file =
                std::fs::File::create(std::path::PathBuf::from(dir).join("typing-weather.ppm"))
                    .unwrap();
            write!(file, "P6\n{} {}\n255\n", size.0, size.1).unwrap();
            file.write_all(pixels).unwrap();
        }
    }
    #[test]
    fn rain_targets_measured_ukrainian_letters_and_the_illuminated_initial() {
        use crate::{
            appearance::{Appearance, EditorRender},
            graphics::FontEngine,
        };
        let settings = Appearance {
            editor_render: EditorRender::Vector,
            editor_initials: true,
            ..Default::default()
        };
        let mut font = FontEngine::with_editor_settings(&settings);
        let snap = texted_buffer::TextBuffer::from_string("ЩіщЇ".into()).create_snapshot();
        let config = texted_layout::ViewportConfig {
            width_px: 800.,
            height_px: 500.,
            line_height_px: font.line_height_px,
            char_width_px: font.char_width_px,
            text_top_px: 100.,
            word_wrap: true,
            show_line_numbers: false,
            initials: settings
                .editor_initial_style
                .layout(true, settings.vector_typography.pixels()),
            ..Default::default()
        };
        let layout =
            texted_layout::LayoutEngine::compute_layout_with(&snap, &config, None, font.measurer());
        let palette = settings.palette().unwrap();
        let mut draws = DrawList::default();
        draws.reset(palette.bg);
        for row in &layout.visible_lines {
            font.draw_document_row(&mut draws, row, &config, 500, palette.text);
            if let Some(cap) = row.initial.filter(|_| !row.is_continuation) {
                font.initials.paint(
                    &mut draws,
                    cap,
                    settings.editor_initial_style.art,
                    true,
                    [0., 0., 800., 500.],
                );
            }
        }
        let mut widths = Vec::new();
        let mut roofs = Vec::new();
        for scalar in 1..=4 {
            let bounds =
                letter_bounds(&snap, &layout, &config, snap.content.char_to_byte(scalar)).unwrap();
            widths.push(bounds[2]);
            let roof = ink_roof(&draws.draws, bounds, palette.bg);
            assert!(roof.sample(0.).is_some(), "letter {scalar} has real ink");
            assert!(roof.heights.len() <= 256);
            assert!(roof
                .heights
                .iter()
                .flatten()
                .all(|&y| y >= bounds[1] && y < bounds[1] + bounds[3]));
            roofs.push(roof);
        }
        assert!(
            widths[0] > widths[2] * 2.,
            "initial uses its large layout box"
        );
        assert!(widths[2] > widths[1] * 1.5, "щ must be wider than і");
        assert!(
            roofs[1].heights.iter().any(Option::is_none),
            "side bearings are not landing surfaces"
        );
        let i_top = roofs[1]
            .heights
            .iter()
            .flatten()
            .copied()
            .fold(f32::INFINITY, f32::min);
        let sh_top = roofs[2]
            .heights
            .iter()
            .flatten()
            .copied()
            .fold(f32::INFINITY, f32::min);
        assert!(
            i_top < sh_top,
            "the dot of і is part of its landing contour"
        );
        if let Some(dir) = std::env::var_os("TEXTED_INK_REVIEW") {
            use crate::{
                framebuffer::ScreenMapping,
                lace::sparks::{Motion, Settings, Sparks},
                raster::Rasterizer,
            };
            use std::io::Write;
            std::fs::create_dir_all(&dir).unwrap();
            let mut sparks = Sparks::default();
            for roof in &roofs {
                sparks.spawn_on(
                    [roof.left, 150.],
                    roof,
                    0xaaddff,
                    10.,
                    2.,
                    Settings {
                        motion: Motion::Drops.into(),
                        count: 8,
                        lifetime: 160,
                        ..Default::default()
                    },
                );
            }
            paint(
                &mut draws,
                (800, 500),
                Rect {
                    x: 0,
                    y: 0,
                    w: 800,
                    h: 500,
                },
                sparks.live(10.24),
                palette.bg,
            );
            let mut raster = Rasterizer::default();
            let pixels = raster
                .render(&draws, 800, 500, ScreenMapping::new((800, 500), None))
                .unwrap();
            let mut file =
                std::fs::File::create(std::path::PathBuf::from(dir).join("rain-on-letters.ppm"))
                    .unwrap();
            write!(file, "P6\n800 500\n255\n").unwrap();
            file.write_all(pixels).unwrap();
        }
    }
}
