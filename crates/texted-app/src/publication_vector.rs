//! Smooth publication outlines: one embedded font, shared path geometry for
//! antialiased preview and true vector PDF. No system font lookup or font I/O.
use crate::appearance::VectorFontFamily;
use crate::{
    manuscript,
    publication::{InitialArt, InitialPattern},
};
use std::sync::{Arc, OnceLock};
use texted_layout::page::{self, Rect};
use ttf_parser::{Face, OutlineBuilder, Tag};

mod interlace;
pub const FONT_NAME: &str = "Cormorant Garamond";
pub(super) const FONT: &[u8] =
    include_bytes!("../../../assets/fonts/outline/CormorantGaramond.ttf");
fn face() -> &'static Face<'static> {
    static FACE: OnceLock<Face<'static>> = OnceLock::new();
    FACE.get_or_init(|| {
        let mut f = Face::parse(FONT, 0).expect("bundled outline font");
        f.set_variation(Tag::from_bytes(b"wght"), 400.0);
        f
    })
}
fn span() -> f32 {
    (face().ascender() - face().descender()) as f32
}
pub fn advance(ch: char) -> f32 {
    let f = face();
    f.glyph_index(ch)
        .and_then(|id| f.glyph_hor_advance(id))
        .unwrap_or(f.units_per_em() / 2) as f32
        / span()
}
pub fn supports(ch: char) -> bool {
    face().glyph_index(ch).is_some()
}
pub fn ink(ch: char) -> Option<Rect> {
    ink_with(VectorFontFamily::CormorantGaramond, ch)
}
fn ink_with(family: VectorFontFamily, ch: char) -> Option<Rect> {
    let f = crate::outline_font::face(family);
    let span = crate::outline_font::span(family);
    let id = f.glyph_index(ch)?;
    let b = f.glyph_bounding_box(id)?;
    let width = f.glyph_hor_advance(id)? as f32;
    Some(Rect {
        x: b.x_min as f32 / width,
        y: (f.ascender() - b.y_max) as f32 / span,
        w: (b.x_max - b.x_min) as f32 / width,
        h: (b.y_max - b.y_min) as f32 / span,
    })
}
/// A contour initial reserves room for its vine as part of its ink box.
pub fn layout(
    snapshot: &texted_buffer::BufferSnapshot,
    spec: page::PageSpec,
    cursor: page::PageCursor,
    cancelled: &dyn Fn() -> bool,
) -> Option<page::PageScene> {
    let mut scene = page::layout_page_with_shaper(
        snapshot,
        spec,
        cursor,
        cancelled,
        |ch| ink(ch).map(|r| Rect { w: r.w * 1.5, ..r }),
        advance,
        Some(&|text| {
            super::publication_shaping::shape(
                text,
                spec.typography.kerning,
                spec.typography.ligatures,
            )
        }),
    )?;
    scene.unsupported_clusters += scene
        .glyphs
        .iter()
        .filter(|g| !g.ch.is_whitespace() && !supports(g.ch) && g.ch != '\u{fffd}')
        .count();
    Some(scene)
}
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Move(f32, f32),
    Line(f32, f32),
    Quad(f32, f32, f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Close,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    pub commands: Vec<Command>,
    pub ink: usize,
    pub stroke: Option<f32>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub paths: Vec<Path>,
}
struct Builder {
    commands: Vec<Command>,
    origin: [f32; 2],
    scale: [f32; 2],
}
impl Builder {
    fn point(&self, x: f32, y: f32) -> [f32; 2] {
        [
            (x - self.origin[0]) * self.scale[0],
            (self.origin[1] - y) * self.scale[1],
        ]
    }
}
impl OutlineBuilder for Builder {
    fn move_to(&mut self, x: f32, y: f32) {
        let p = self.point(x, y);
        self.commands.push(Command::Move(p[0], p[1]));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.point(x, y);
        self.commands.push(Command::Line(p[0], p[1]));
    }
    fn quad_to(&mut self, x: f32, y: f32, tx: f32, ty: f32) {
        let p = self.point(x, y);
        let t = self.point(tx, ty);
        self.commands.push(Command::Quad(p[0], p[1], t[0], t[1]));
    }
    fn curve_to(&mut self, x: f32, y: f32, u: f32, v: f32, tx: f32, ty: f32) {
        let p = self.point(x, y);
        let q = self.point(u, v);
        let t = self.point(tx, ty);
        self.commands
            .push(Command::Cubic(p[0], p[1], q[0], q[1], t[0], t[1]));
    }
    fn close(&mut self) {
        self.commands.push(Command::Close);
    }
}
fn outline(ch: char, initial: bool) -> Vec<Command> {
    outline_with(VectorFontFamily::CormorantGaramond, ch, initial)
}
fn outline_with(family: VectorFontFamily, ch: char, initial: bool) -> Vec<Command> {
    let f = crate::outline_font::face(family);
    let Some(id) = f.glyph_index(ch).or_else(|| f.glyph_index('\u{fffd}')) else {
        return vec![];
    };
    let Some(bounds) = f.glyph_bounding_box(id) else {
        return vec![];
    };
    let mut b = if initial {
        Builder {
            commands: vec![],
            origin: [bounds.x_min as f32, bounds.y_max as f32],
            scale: [
                0.65 / (bounds.x_max - bounds.x_min) as f32,
                0.90 / (bounds.y_max - bounds.y_min) as f32,
            ],
        }
    } else {
        Builder {
            commands: vec![],
            origin: [0.0, f.ascender() as f32],
            scale: [
                1.0 / f.glyph_hor_advance(id).unwrap_or(f.units_per_em() / 2) as f32,
                1.0 / crate::outline_font::span(family),
            ],
        }
    };
    f.outline_glyph(id, &mut b);
    if initial {
        for c in &mut b.commands {
            shift(c, 0.02, 0.05);
        }
    }
    b.commands
}
fn shift(c: &mut Command, x: f32, y: f32) {
    match c {
        Command::Move(a, b) | Command::Line(a, b) => {
            *a += x;
            *b += y;
        }
        Command::Quad(a, b, c, d) => {
            *a += x;
            *b += y;
            *c += x;
            *d += y;
        }
        Command::Cubic(a, b, c, d, e, f) => {
            *a += x;
            *b += y;
            *c += x;
            *d += y;
            *e += x;
            *f += y;
        }
        Command::Close => {}
    }
}
pub fn body(ch: char) -> Scene {
    body_with(VectorFontFamily::CormorantGaramond, ch)
}
fn body_with(family: VectorFontFamily, ch: char) -> Scene {
    let mut commands = outline_with(family, ch, false);
    if commands.is_empty() && !ch.is_whitespace() {
        commands = vec![
            Command::Move(0.15, 0.15),
            Command::Line(0.85, 0.15),
            Command::Line(0.85, 0.85),
            Command::Line(0.15, 0.85),
            Command::Close,
            Command::Move(0.25, 0.25),
            Command::Line(0.25, 0.75),
            Command::Line(0.75, 0.75),
            Command::Line(0.75, 0.25),
            Command::Close,
        ];
    }
    Scene {
        paths: vec![Path {
            commands,
            ink: 0,
            stroke: None,
        }],
    }
}
pub fn glyph_key(glyph: &page::Glyph) -> Vec<u32> {
    let mut key = vec![glyph.ch as u32];
    if let Some(cluster) = &glyph.shaped {
        key.push(cluster.advance.to_bits());
        for g in &cluster.glyphs {
            key.extend([u32::from(g.id), g.x.to_bits(), g.y.to_bits()]);
        }
    }
    key
}
pub fn body_glyph(glyph: &page::Glyph) -> Scene {
    body_glyph_with(VectorFontFamily::CormorantGaramond, glyph)
}
fn body_glyph_with(family: VectorFontFamily, glyph: &page::Glyph) -> Scene {
    let f = crate::outline_font::face(family);
    let span = crate::outline_font::span(family);
    let Some(cluster) = &glyph.shaped else {
        return body_with(family, glyph.ch);
    };
    let mut commands = Vec::new();
    for glyph in &cluster.glyphs {
        let mut builder = Builder {
            commands: Vec::new(),
            origin: [-glyph.x * span, f.ascender() as f32 + glyph.y * span],
            scale: [1.0 / (cluster.advance * span), 1.0 / span],
        };
        f.outline_glyph(ttf_parser::GlyphId(glyph.id), &mut builder);
        commands.extend(builder.commands);
    }
    Scene {
        paths: vec![Path {
            commands,
            ink: 0,
            stroke: None,
        }],
    }
}
fn glyph_ink(family: VectorFontFamily, glyph: &page::Glyph) -> Option<Rect> {
    let f = crate::outline_font::face(family);
    let span = crate::outline_font::span(family);
    let Some(cluster) = &glyph.shaped else {
        return ink_with(family, glyph.ch);
    };
    let mut bounds: Option<Rect> = None;
    for glyph in &cluster.glyphs {
        let Some(b) = f.glyph_bounding_box(ttf_parser::GlyphId(glyph.id)) else {
            continue;
        };
        let r = Rect {
            x: (glyph.x + b.x_min as f32 / span) / cluster.advance,
            y: glyph.y + (f.ascender() - b.y_max) as f32 / span,
            w: (b.x_max - b.x_min) as f32 / span / cluster.advance,
            h: (b.y_max - b.y_min) as f32 / span,
        };
        bounds = Some(bounds.map_or(r, |old| {
            let x = old.x.min(r.x);
            let y = old.y.min(r.y);
            Rect {
                x,
                y,
                w: (old.x + old.w).max(r.x + r.w) - x,
                h: (old.y + old.h).max(r.y + r.h) - y,
            }
        }));
    }
    bounds
}
/// Crop the preview mask to actual ink, retaining bearings in its placement.
pub(crate) fn body_preview(glyph: &page::Glyph) -> (Scene, Rect) {
    body_preview_with(VectorFontFamily::CormorantGaramond, glyph)
}
pub(crate) fn body_preview_with(family: VectorFontFamily, glyph: &page::Glyph) -> (Scene, Rect) {
    let mut scene = body_glyph_with(family, glyph);
    let bounds = glyph_ink(family, glyph)
        .filter(|r| r.w > 0.0 && r.h > 0.0)
        .unwrap_or(Rect {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
        });
    let point = |x: &mut f32, y: &mut f32| {
        *x = (*x - bounds.x) / bounds.w;
        *y = (*y - bounds.y) / bounds.h;
    };
    for path in &mut scene.paths {
        for c in &mut path.commands {
            match c {
                Command::Move(x, y) | Command::Line(x, y) => point(x, y),
                Command::Quad(x, y, u, v) => {
                    point(x, y);
                    point(u, v);
                }
                Command::Cubic(x, y, u, v, a, b) => {
                    point(x, y);
                    point(u, v);
                    point(a, b);
                }
                Command::Close => {}
            }
        }
    }
    (scene, bounds)
}
/// The letter alone, as the font draws it, filling an initial's tile.
pub(crate) fn initial_outline(ch: char) -> Vec<Command> {
    outline(ch, true)
}
pub fn initial(ch: char, art: InitialArt) -> Scene {
    let letter = outline(ch, true);
    if art.pattern == InitialPattern::Flourished {
        return crate::flourish::scene(ch, art, 0., letter);
    }
    if art.pattern == InitialPattern::Interlaced {
        return interlace::compose(ch, art, letter);
    }
    let mut paths = vec![
        Path {
            commands: letter.clone(),
            ink: 0,
            stroke: None,
        },
        Path {
            commands: letter,
            ink: 3,
            stroke: Some(0.003),
        },
    ];
    let family = match art.pattern {
        InitialPattern::Mixed => art.seed % 3,
        InitialPattern::Geometric => 1,
        InitialPattern::Embroidered => 2,
        _ => 0,
    };
    if family != 0 {
        return interlace::compose(ch, art, outline(ch, true));
    }
    let g = manuscript::geometry(8.0, 16.0, ch, art.seed);
    let p = |p: [f32; 2]| [0.70 + (p[0] - 8.0) / 4.4 * 0.27, 0.05 + p[1] / 16.0 * 0.90];
    let [a, b, c, d] = g.stem.0.map(p);
    paths.push(Path {
        commands: vec![
            Command::Move(a[0], a[1]),
            Command::Cubic(b[0], b[1], c[0], c[1], d[0], d[1]),
        ],
        ink: 2,
        stroke: Some(0.006),
    });
    for leaf in g.leaves {
        let base = p(leaf.base);
        let tip = p(leaf.tip);
        let dx = tip[0] - base[0];
        let dy = tip[1] - base[1];
        let breadth = leaf.width / 4.4 * 0.27;
        let n = [-dy, dx];
        let length = n[0].hypot(n[1]);
        let n = n.map(|v| v / length * breadth);
        let mid = [base[0] + dx * 0.48, base[1] + dy * 0.48];
        paths.push(Path {
            commands: vec![
                Command::Move(base[0], base[1]),
                Command::Cubic(
                    mid[0] + n[0],
                    mid[1] + n[1],
                    tip[0] + n[0] * 0.2,
                    tip[1] + n[1] * 0.2,
                    tip[0],
                    tip[1],
                ),
                Command::Cubic(
                    tip[0] - n[0] * 0.2,
                    tip[1] - n[1] * 0.2,
                    mid[0] - n[0],
                    mid[1] - n[1],
                    base[0],
                    base[1],
                ),
                Command::Close,
            ],
            ink: 2,
            stroke: None,
        });
        paths.push(Path {
            commands: vec![
                Command::Move(base[0], base[1]),
                Command::Line(tip[0], tip[1]),
            ],
            ink: 3,
            stroke: Some(0.0018),
        });
    }
    Scene { paths }
}
fn skia_path(commands: &[Command]) -> Option<tiny_skia::Path> {
    let mut p = tiny_skia::PathBuilder::new();
    for c in commands {
        match *c {
            Command::Move(x, y) => p.move_to(x, y),
            Command::Line(x, y) => p.line_to(x, y),
            Command::Quad(x, y, u, v) => p.quad_to(x, y, u, v),
            Command::Cubic(x, y, u, v, a, b) => p.cubic_to(x, y, u, v, a, b),
            Command::Close => p.close(),
        }
    }
    p.finish()
}
pub(crate) fn raster(
    scene: &Scene,
    width: u32,
    height: u32,
    palette: [u32; 4],
) -> Vec<(u32, Arc<crate::lace::sprite::Sprite>)> {
    if width == 0
        || height == 0
        || width > 2048
        || height > 2048
        || width as u64 * height as u64 > 4 * 1024 * 1024
    {
        return vec![];
    }
    let mut masks: Vec<_> = (0..4)
        .map(|_| tiny_skia::Pixmap::new(width, height).unwrap())
        .collect();
    for path in &scene.paths {
        let Some(p) = skia_path(&path.commands) else {
            continue;
        };
        for (ink, pix) in masks.iter_mut().enumerate() {
            let mut paint = tiny_skia::Paint::default();
            paint.set_color_rgba8(255, 255, 255, 255);
            paint.anti_alias = true;
            if path.ink != ink {
                paint.blend_mode = tiny_skia::BlendMode::Clear;
            }
            let transform = tiny_skia::Transform::from_scale(width as f32, height as f32);
            if let Some(w) = path.stroke {
                pix.stroke_path(
                    &p,
                    &paint,
                    &tiny_skia::Stroke {
                        width: w,
                        line_cap: tiny_skia::LineCap::Round,
                        line_join: tiny_skia::LineJoin::Round,
                        ..Default::default()
                    },
                    transform,
                    None,
                );
            } else {
                pix.fill_path(&p, &paint, tiny_skia::FillRule::Winding, transform, None);
            }
        }
    }
    let mut layers = Vec::new();
    for (pix, color) in masks.into_iter().zip(palette) {
        let coverage: Vec<_> = pix.data().chunks_exact(4).map(|p| p[3]).collect();
        if coverage.iter().any(|p| *p != 0) {
            layers.push((
                color,
                Arc::new(crate::lace::sprite::Sprite {
                    origin: [0, 0],
                    width,
                    height,
                    coverage,
                }),
            ));
        }
    }
    layers
}
/// Smooth mask for physical decoration points; stroke widths stay in points.
pub(crate) fn decoration(
    points: &[[f32; 2]],
    filled: bool,
    weight: f32,
) -> Option<(Rect, Arc<crate::lace::sprite::Sprite>)> {
    if points.is_empty() {
        return None;
    }
    let min = [0, 1].map(|axis| points.iter().map(|p| p[axis]).fold(f32::MAX, f32::min) - weight);
    let max = [0, 1].map(|axis| points.iter().map(|p| p[axis]).fold(f32::MIN, f32::max) + weight);
    let rect = Rect {
        x: min[0],
        y: min[1],
        w: max[0] - min[0],
        h: max[1] - min[1],
    };
    let scale = 2.0f32.min(1022.0 / rect.w.max(rect.h));
    let width = (rect.w * scale).ceil() as u32;
    let height = (rect.h * scale).ceil() as u32;
    if width == 0
        || height == 0
        || width > 2048
        || height > 2048
        || width as u64 * height as u64 > 4 * 1024 * 1024
    {
        return None;
    }
    let mut pix = tiny_skia::Pixmap::new(width, height)?;
    let mut p = tiny_skia::PathBuilder::new();
    p.move_to(points[0][0] - min[0], points[0][1] - min[1]);
    for point in &points[1..] {
        p.line_to(point[0] - min[0], point[1] - min[1]);
    }
    if filled {
        p.close();
    }
    let path = p.finish()?;
    let mut paint = tiny_skia::Paint::default();
    paint.set_color_rgba8(255, 255, 255, 255);
    let transform = tiny_skia::Transform::from_scale(scale, scale);
    if filled {
        pix.fill_path(&path, &paint, tiny_skia::FillRule::Winding, transform, None);
    } else {
        pix.stroke_path(
            &path,
            &paint,
            &tiny_skia::Stroke {
                width: weight,
                line_cap: tiny_skia::LineCap::Round,
                line_join: tiny_skia::LineJoin::Round,
                ..Default::default()
            },
            transform,
            None,
        );
    }
    Some((
        rect,
        Arc::new(crate::lace::sprite::Sprite {
            origin: [0, 0],
            width,
            height,
            coverage: pix.data().chunks_exact(4).map(|p| p[3]).collect(),
        }),
    ))
}
/// Emit original outlines. Raster previews are never inserted into a vector PDF.
pub(crate) fn pdf(scene: &Scene, palette: [u32; 4], content: &mut pdf_writer::Content) {
    for path in &scene.paths {
        let rgb = palette.get(path.ink).copied().unwrap_or(0xfffdf6);
        let color = [
            ((rgb >> 16) & 255) as f32 / 255.0,
            ((rgb >> 8) & 255) as f32 / 255.0,
            (rgb & 255) as f32 / 255.0,
        ];
        content
            .set_fill_rgb(color[0], color[1], color[2])
            .set_stroke_rgb(color[0], color[1], color[2]);
        let mut prev = [0.0, 0.0];
        for c in &path.commands {
            match *c {
                Command::Move(x, y) => {
                    content.move_to(x, 1.0 - y);
                    prev = [x, y];
                }
                Command::Line(x, y) => {
                    content.line_to(x, 1.0 - y);
                    prev = [x, y];
                }
                Command::Quad(x, y, u, v) => {
                    content.cubic_to(
                        prev[0] + (x - prev[0]) * 2.0 / 3.0,
                        1.0 - (prev[1] + (y - prev[1]) * 2.0 / 3.0),
                        u + (x - u) * 2.0 / 3.0,
                        1.0 - (v + (y - v) * 2.0 / 3.0),
                        u,
                        1.0 - v,
                    );
                    prev = [u, v];
                }
                Command::Cubic(x, y, u, v, a, b) => {
                    content.cubic_to(x, 1.0 - y, u, 1.0 - v, a, 1.0 - b);
                    prev = [a, b];
                }
                Command::Close => {
                    content.close_path();
                }
            }
        }
        if let Some(width) = path.stroke {
            content.set_line_width(width).stroke();
        } else {
            content.fill_nonzero();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn proportional_pagination_preserves_sources_across_page_breaks() {
        let text = "Їжак і ґава: вузькі літери, широкі Ш та М. «Єдність».\n\n".repeat(150);
        let snapshot = texted_buffer::TextBuffer::from_string(text.clone()).create_snapshot();
        let spec = page::PageSpec {
            vector: true,
            initial_every_paragraph: true,
            ..Default::default()
        };
        let mut cursor = page::PageCursor::default();
        let mut source = String::new();
        let mut pages = 0;
        loop {
            let scene = layout(&snapshot, spec, cursor, &|| false).unwrap();
            pages += 1;
            for glyph in &scene.glyphs {
                if !glyph.ch.is_whitespace() {
                    source.extend(snapshot.content.slice(glyph.source.clone()).chars());
                }
                assert!(
                    glyph.hit.x >= scene.text.x - 0.01
                        && glyph.hit.x + glyph.hit.w <= scene.text.x + scene.text.w + 0.01
                );
                assert!(
                    glyph.hit.y >= scene.text.y - 0.01
                        && glyph.hit.y + glyph.hit.h <= scene.text.y + scene.text.h + 0.01
                );
            }
            if let Some(next) = scene.next {
                cursor = next;
            } else {
                break;
            }
            assert!(pages < 50);
        }
        assert!(pages > 1);
        assert_eq!(
            source,
            text.chars()
                .filter(|c| !c.is_whitespace())
                .collect::<String>()
        );
        assert!(layout(&snapshot, spec, page::PageCursor::default(), &|| true).is_none());
        let (_, sprite) = decoration(&[[10.0, 10.0], [10.0, 790.0]], false, 1.0).unwrap();
        assert!(sprite.width < 1024 && sprite.height < 1024);
        assert!(
            sprite.coverage.iter().any(|p| *p != 0),
            "vertical frame strokes must remain visible"
        );
    }
    #[test]
    fn bundled_font_has_all_ukrainian_letters_and_real_curves() {
        for ch in "АБВГҐДЕЄЖЗИІЇЙКЛМНОПРСТУФХЦЧШЩЬЮЯабвгґдеєжзиіїйклмнопрстуфхцчшщьюя’«»".chars()
        {
            assert!(supports(ch), "{ch}");
            assert!(ink(ch).is_some(), "{ch}");
        }
        assert!(advance('і') < advance('Ш'));
        assert!(body('Є')
            .paths
            .iter()
            .flat_map(|p| &p.commands)
            .any(|c| matches!(c, Command::Quad(..) | Command::Cubic(..))));
        let a = initial('Ї', InitialArt::default());
        assert_eq!(a, initial('Ї', InitialArt::default()));
        let masks = raster(&a, 180, 256, InitialArt::default().colors());
        assert!(!masks.is_empty());
        assert!(masks
            .iter()
            .any(|(_, s)| s.coverage.iter().any(|p| *p > 0 && *p < 255)));
    }
}
