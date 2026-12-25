//! Bounded viewport artwork cache. Shares the artwork generator with publication;
//! the editor owns its recipe, illumination and smooth or pixel sampling independently.
use crate::{
    bounded_cache::BoundedCache,
    graphics::{CachedGlyph, DrawList, GlyphKey},
    publication::InitialArt,
};
use std::sync::Arc;
mod ornament;
use crate::ink_path as pen;

type Layers = Vec<(u32, Arc<CachedGlyph>)>;
struct Animation {
    anchor: (usize, usize, char),
    start: f64,
    life: f64,
    plan: Option<(Vec<u8>, pen::Plan)>,
    frame: Option<(u32, Layers)>,
}
pub(crate) struct Renderer {
    document: u128,
    now: f64,
    enabled: bool,
    animations: Vec<Animation>,
    masks: BoundedCache<Vec<u8>, Arc<Layers>>,
}
impl Default for Renderer {
    fn default() -> Self {
        Self {
            document: 0,
            now: 0.,
            enabled: false,
            animations: Vec::new(),
            masks: BoundedCache::new(96, 8 * 1024 * 1024),
        }
    }
}
impl Renderer {
    pub fn begin_frame(&mut self, document: u128, now: f64, enabled: bool) {
        if self.document != document || !enabled {
            self.animations.clear();
        }
        self.document = document;
        self.now = now;
        self.enabled = enabled;
        self.animations.retain(|a| now - a.start < a.life);
    }
    pub fn start(&mut self, line: usize, col: usize, ch: char) {
        let anchor = (line, col, ch);
        if !self.enabled || self.animations.iter().any(|a| a.anchor == anchor) {
            return;
        }
        if self.animations.len() == 8 {
            self.animations.remove(0);
        }
        self.animations.push(Animation {
            anchor,
            start: self.now,
            life: 1.8,
            plan: None,
            frame: None,
        });
    }
    pub fn active(&self) -> bool {
        !self.animations.is_empty()
    }
    #[cfg(test)]
    pub fn paint(
        &mut self,
        target: &mut DrawList,
        cap: texted_layout::initial::Visible,
        art: InitialArt,
        smooth: bool,
        area: [f32; 4],
    ) {
        self.paint_at(target, cap, art, smooth, area, usize::MAX);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn paint_at(
        &mut self,
        target: &mut DrawList,
        cap: texted_layout::initial::Visible,
        art: InitialArt,
        smooth: bool,
        area: [f32; 4],
        line: usize,
    ) {
        let max = if smooth {
            1000.0
        } else {
            (art.pixels.grid.scale() * 16).min(256) as f32
        };
        let scale = (max / cap.rect.height.max(cap.rect.width)).min(1.0);
        let width = (cap.rect.width * scale).ceil().max(1.0) as u32;
        let height = (cap.rect.height * scale).ceil().max(1.0) as u32;
        let flourished = art.pattern == crate::publication::InitialPattern::Flourished;
        let mut key = serde_json::to_vec(&art).unwrap();
        key.extend((cap.ch as u32).to_le_bytes());
        key.extend(width.to_le_bytes());
        key.extend(height.to_le_bytes());
        key.push(u8::from(smooth));
        let layers = if let Some(layers) = self.masks.get(&key) {
            layers.clone()
        } else {
            let mut scene = ornament::scene(cap.ch, art, height);
            if flourished {
                let thinnest = if smooth { 0.8 } else { 1.1 } / height as f32;
                let outline = crate::publication_vector::initial_outline(cap.ch);
                scene = crate::flourish::scene(cap.ch, art, thinnest, outline);
            }
            if !smooth {
                // Fine vector strokes otherwise disappear under binary sampling.
                for path in &mut scene.paths {
                    if let Some(stroke) = &mut path.stroke {
                        *stroke = stroke.max(if path.ink == 4 { 1.6 } else { 1.0 } / height as f32);
                    }
                }
            }
            let mut written = flourished
                .then(|| crate::flourish::written(cap.ch, art, width, height))
                .flatten()
                .into_iter()
                .flatten();
            let layers: Layers =
                crate::publication_vector::raster(&scene, width, height, art.colors())
                    .into_iter()
                    .map(|(color, sprite)| {
                        let mut coverage = sprite.coverage.clone();
                        if !smooth {
                            for a in &mut coverage {
                                *a = if *a >= 128 { 255 } else { 0 };
                            }
                        }
                        (
                            color,
                            Arc::new(CachedGlyph {
                                pen: written.next(),
                                smooth,
                                key: GlyphKey(crate::graphics::next_font_id(), 0),
                                width,
                                height,
                                coverage,
                            }),
                        )
                    })
                    .collect();
            let cost = layers
                .iter()
                .map(|(_, g)| g.coverage.capacity() + std::mem::size_of::<CachedGlyph>())
                .sum::<usize>()
                + key.capacity();
            let layers = Arc::new(layers);
            self.masks.insert(key.clone(), layers.clone(), cost);
            layers
        };
        let mut tip = None;
        let layers = if let Some(animation) = self
            .animations
            .iter_mut()
            .find(|a| a.anchor == (line, cap.col, cap.ch))
        {
            if animation.plan.as_ref().is_none_or(|(k, _)| k != &key) {
                let written = flourished
                    .then(|| crate::flourish::plan(cap.ch, art, width, height))
                    .flatten();
                if written.is_some() {
                    // The long line needs time to be followed by eye.
                    animation.life = 3.2;
                }
                let plan =
                    written.unwrap_or_else(|| pen::Plan::new(&layers, art.seed ^ cap.ch as u32));
                animation.plan = Some((key, plan));
                animation.frame = None;
            }
            let progress = ((self.now - animation.start) / animation.life).clamp(0., 1.) as f32;
            let frames = (animation.life * 30.) as f32;
            let frame = (progress * frames).floor() as u32;
            let plan = &animation.plan.as_ref().unwrap().1;
            if animation
                .frame
                .as_ref()
                .is_none_or(|(old, _)| *old != frame)
            {
                let masks = layers
                    .iter()
                    .map(|(c, g)| {
                        (
                            *c,
                            Arc::new(CachedGlyph {
                                pen: None,
                                key: GlyphKey(crate::graphics::next_font_id(), 0),
                                smooth: g.smooth,
                                width: g.width,
                                height: g.height,
                                coverage: plan.coverage(g, frame as f32 / frames),
                            }),
                        )
                    })
                    .collect();
                animation.frame = Some((frame, masks));
            }
            tip = plan.tip(progress);
            Arc::new(animation.frame.as_ref().unwrap().1.clone())
        } else {
            layers
        };
        for (color, glyph) in layers.iter() {
            target.push_within(
                [
                    cap.rect.x,
                    cap.rect.y + 2.0,
                    cap.rect.width,
                    cap.rect.height,
                ],
                area,
                display_ink(*color, target.clear),
                Some(glyph.clone()),
            );
        }
        if let Some((p, pressure)) = tip {
            let x = cap.rect.x + p[0] * cap.rect.width;
            let y = cap.rect.y + 2. + p[1] * cap.rect.height;
            let radius = (cap.rect.height / 110.).clamp(0.65, 1.5) * pressure;
            let gold = display_ink(art.colors()[3], target.clear);
            target.push_within(
                [x - radius, y - radius, radius * 2., radius * 2.],
                area,
                gold,
                None,
            );
        }
    }
}

/// Retain each recipe's hue while giving its ink enough light on dark editor paper.
/// The stored recipe and exported PDF keep their original print colors.
fn display_ink(color: u32, background: u32) -> u32 {
    let luma = |c: u32| ((c >> 16 & 255) * 54 + (c >> 8 & 255) * 183 + (c & 255) * 19) / 256;
    if luma(background) >= 128 || luma(color) >= 155 {
        return color;
    }
    let amount = (155 - luma(color)) as f32 / (255 - luma(color)) as f32;
    [16, 8, 0].into_iter().fold(0, |out, shift| {
        let c = (color >> shift & 255) as f32;
        out | ((c + (255. - c) * amount).round() as u32) << shift
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        appearance::{Appearance, EditorRender},
        graphics::FontEngine,
        publication::InitialPattern,
    };
    use texted_buffer::TextBuffer;
    use texted_layout::{initial::Settings, LayoutEngine, ViewportConfig};
    #[test]
    fn editor_initials_reuse_publication_paths_with_bounded_masks_in_both_modes() {
        for mode in [EditorRender::Pixel, EditorRender::Vector] {
            let mut font = FontEngine::with_editor_settings(&Appearance {
                editor_render: mode,
                ..Default::default()
            });
            let c = ViewportConfig {
                width_px: 700.,
                height_px: 500.,
                line_height_px: font.line_height_px,
                char_width_px: font.char_width_px,
                word_wrap: true,
                show_line_numbers: false,
                initials: Settings {
                    lines: 3,
                    every_paragraph: true,
                    em_px: 32.,
                    supports: None,
                    opening_line: None,
                },
                ..Default::default()
            };
            let snap = TextBuffer::from_string("Їжак office Україна і ґанок. ".repeat(20))
                .create_snapshot();
            let view = LayoutEngine::compute_layout_with(&snap, &c, None, font.measurer());
            let cap = view.visible_lines[0].initial.unwrap();
            for pattern in crate::publication::InitialPattern::ALL {
                let art = InitialArt {
                    pattern,
                    seed: 17,
                    ..Default::default()
                };
                let mut draws = DrawList::default();
                let smooth = font.is_vector();
                font.initials
                    .paint(&mut draws, cap, art, smooth, [0., 0., 700., 500.]);
                assert!(!draws.draws.is_empty());
                let ids: Vec<_> = draws
                    .draws
                    .iter()
                    .map(|d| d.glyph.as_ref().unwrap().key)
                    .collect();
                for d in &draws.draws {
                    let g = d.glyph.as_ref().unwrap();
                    assert!(g.width < 1024 && g.height < 1024);
                    assert_eq!(g.smooth, smooth);
                    if !smooth {
                        assert!(g.coverage.iter().all(|&a| a == 0 || a == 255));
                    }
                }
                draws.reset(0);
                font.initials
                    .paint(&mut draws, cap, art, smooth, [0., 0., 700., 500.]);
                assert_eq!(
                    ids,
                    draws
                        .draws
                        .iter()
                        .map(|d| d.glyph.as_ref().unwrap().key)
                        .collect::<Vec<_>>()
                );
                if matches!(
                    pattern,
                    InitialPattern::Geometric
                        | InitialPattern::Embroidered
                        | InitialPattern::Interlaced
                ) {
                    let scene = crate::publication_vector::initial('Ї', art);
                    assert_ne!(
                        scene,
                        crate::publication_vector::initial('Ї', InitialArt { seed: 18, ..art })
                    );
                }
            }
            assert!(font.initials.masks.bytes() <= 8 * 1024 * 1024);
        }
    }
    #[test]
    fn the_typing_pen_writes_a_flourished_initial_along_its_own_strokes() {
        let cap = texted_layout::initial::Visible {
            col: 0,
            ch: 'Щ',
            seed: None,
            rect: texted_layout::Rect {
                x: 40.,
                y: 20.,
                width: 170.,
                height: 200.,
            },
        };
        let art = InitialArt {
            pattern: InitialPattern::Flourished,
            ..Default::default()
        };
        let mut draws = DrawList::default();
        Renderer::default().paint(&mut draws, cap, art, true, [0., 0., 700., 500.]);
        let mut pen = crate::typing_pen::Pen::default();
        pen.begin_frame(1, 1, 2, 2, 0., true);
        let bounds = [40., 22., 170., 200.];
        pen.start_letter(&draws.draws, bounds, 0., 100, 0xffffff, 0, Some('Щ'));
        let queue = pen.queue();
        assert_eq!(queue.len(), 2, "the letter, then the line around it");
        assert_eq!(queue[0].1 + queue[0].2, queue[1].1);
        assert!(queue[1].2 > queue[0].2, "the long line takes longer");
    }
    #[test]
    fn rich_editor_initials_render_at_actual_typing_size_on_light_and_dark_paper() {
        let before = InitialArt {
            pixels: crate::publication::PixelSettings {
                detail: crate::publication::PixelDetail::Simple,
                ..Default::default()
            },
            ..Default::default()
        };
        let after = crate::appearance::EditorInitialSettings::default().art;
        let mut draws = DrawList::default();
        draws.reset(0x202020);
        let mut renderer = Renderer::default();
        let mut font = FontEngine::new(14.);
        for (row, (art, bg, title)) in [
            (before, 0x202020, "Було"),
            (after, 0x202020, "Стало"),
            (before, 0xfffdf6, "Було"),
            (after, 0xfffdf6, "Стало"),
        ]
        .into_iter()
        .enumerate()
        {
            let y = row * 170;
            crate::graphics::draw_rect(&mut draws, 900, 680, 0, y, 900, 170, bg);
            // Contrast adapts to the paper on each row, as in the editor.
            draws.clear = bg;
            font.draw_preview(
                &mut draws,
                [900., 680.],
                [8., y as f32 + 6.],
                [120., 20.],
                title,
                if bg == 0x202020 { 0xdddddd } else { 0x333333 },
            );
            for (col, ch) in ['Ї', 'Є', 'Ґ', 'Ж', 'Н', 'А'].into_iter().enumerate() {
                renderer.paint(
                    &mut draws,
                    texted_layout::initial::Visible {
                        ch,
                        col: 0,
                        seed: None,
                        rect: texted_layout::Rect {
                            x: col as f32 * 150. + 22.,
                            y: y as f32 + 28.,
                            width: 108.8,
                            height: 128.,
                        },
                    },
                    art,
                    true,
                    [0., 0., 900., 680.],
                );
            }
        }
        let mut raster = crate::raster::Rasterizer::default();
        let pixels = raster
            .render(
                &draws,
                900,
                680,
                crate::framebuffer::ScreenMapping::new((900, 680), None),
            )
            .unwrap();
        assert_ne!(
            &pixels[..900 * 170 * 3],
            &pixels[900 * 170 * 3..900 * 340 * 3]
        );
        assert!(renderer.masks.bytes() <= 8 * 1024 * 1024);
        if let Some(dir) = std::env::var_os("SUVIY_INITIAL_REVIEW") {
            std::fs::create_dir_all(&dir).unwrap();
            let mut image = b"P6\n900 680\n255\n".to_vec();
            image.extend_from_slice(pixels);
            std::fs::write(
                std::path::PathBuf::from(dir).join("editor-initials-before-after.ppm"),
                image,
            )
            .unwrap();
        }
    }

    #[test]
    fn pen_is_local_stable_bounded_and_returns_to_cached_ink() {
        let art = crate::appearance::EditorInitialSettings::default().art;
        let mut renderer = Renderer::default();
        let area = [0., 0., 800., 800.];
        for ch in ['Ї', 'І', 'Є', 'Ґ', 'Щ', 'і'] {
            let cap = texted_layout::initial::Visible {
                ch,
                col: 0,
                seed: None,
                rect: texted_layout::Rect {
                    x: 10.,
                    y: 10.,
                    width: 104.,
                    height: 128.,
                },
            };
            let mut full = DrawList::default();
            renderer.paint(&mut full, cap, art, true, area);
            let ids = |d: &DrawList| {
                d.draws
                    .iter()
                    .filter_map(|d| d.glyph.as_ref().map(|g| g.key))
                    .collect::<Vec<_>>()
            };
            renderer.begin_frame(1, 0., true);
            renderer.start(0, 0, ch);
            renderer.begin_frame(1, 0.4, true);
            let mut early = DrawList::default();
            renderer.paint_at(&mut early, cap, art, true, area, 0);
            let mut same = DrawList::default();
            renderer.start(0, 0, ch); // cursor feedback cannot restart a running pen
            renderer.paint_at(&mut same, cap, art, true, area, 0);
            assert_eq!(renderer.animations[0].start, 0.);
            assert_eq!(ids(&early), ids(&same));
            assert_ne!(ids(&full), ids(&early));
            let mut untouched = DrawList::default();
            renderer.paint_at(&mut untouched, cap, art, true, area, 3);
            assert_eq!(ids(&full), ids(&untouched));
            renderer.begin_frame(1, 2., true);
            let mut done = DrawList::default();
            renderer.paint_at(&mut done, cap, art, true, area, 0);
            assert_eq!(ids(&full), ids(&done));
            assert!(!renderer.active());
            renderer.start(0, 0, ch);
            renderer.begin_frame(2, 2.1, true);
            assert!(
                !renderer.active(),
                "tab/document switches discard pen state"
            );
        }
        renderer.begin_frame(2, 3., true);
        for line in 0..100 {
            renderer.start(line, 0, 'А');
        }
        assert_eq!(renderer.animations.len(), 8);
        renderer.begin_frame(2, 3.1, false);
        assert!(!renderer.active());
    }

    #[test]
    fn screen_ink_adapts_to_dark_paper_without_changing_print_colors() {
        let art = InitialArt::default();
        for color in art.colors() {
            assert_eq!(display_ink(color, 0xffffff), color);
            assert!(display_ink(color, 0x202020) >= color);
        }
    }
}
