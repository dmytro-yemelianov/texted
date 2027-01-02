//! Typefaces that come with the program, as outlines. Sizes are heights of a capital letter.
use std::sync::OnceLock;
use tiny_skia::{Path, PathBuilder, Transform};
use ttf_parser::{Face, OutlineBuilder};

/// The id, the title and the file of each.
const ALL: [(&str, &str, &[u8]); 7] = [
    (
        "sans_bold",
        "Без засічок, жирний",
        include_bytes!("../../blank/fonts/PTSans-Bold.ttf"),
    ),
    (
        "sans",
        "Без засічок",
        include_bytes!("../../blank/fonts/PTSans-Regular.ttf"),
    ),
    (
        "narrow_bold",
        "Вузький, жирний",
        include_bytes!("../fonts/PTSansNarrow-Bold.ttf"),
    ),
    (
        "serif_bold",
        "Із засічками, жирний",
        include_bytes!("../fonts/PTSerif-Bold.ttf"),
    ),
    (
        "mono",
        "Машинописний",
        include_bytes!("../fonts/PTMono-Regular.ttf"),
    ),
    (
        "book",
        "Книжковий",
        include_bytes!("../../../assets/fonts/outline/CormorantGaramond.ttf"),
    ),
    (
        "hand",
        "Рукописний",
        include_bytes!("../../../assets/fonts/outline/Caveat.ttf"),
    ),
];
pub fn list() -> Vec<(&'static str, &'static str)> {
    ALL.iter().map(|f| (f.0, f.1)).collect()
}
pub struct Font {
    face: Face<'static>,
    /// Points of the typeface to the height of a capital letter.
    high: f32,
}
pub fn named(id: &str) -> Option<&'static Font> {
    static FONTS: OnceLock<Vec<Font>> = OnceLock::new();
    let fonts = FONTS.get_or_init(|| {
        let read = |data| {
            let face = Face::parse(data, 0).expect("typefaces come with the program");
            let high = face.capital_height().filter(|h| *h > 0);
            let high = high.map_or(0.7 * f32::from(face.units_per_em()), f32::from);
            Font { face, high }
        };
        ALL.iter().map(|f| read(f.2)).collect()
    });
    ALL.iter().position(|f| f.0 == id).map(|i| &fonts[i])
}
struct Pen(PathBuilder);
impl OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.0.quad_to(a, b, x, y);
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.0.cubic_to(a, b, c, d, x, y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}
impl Font {
    pub fn has(&self, ch: char) -> bool {
        self.face.glyph_index(ch).is_some()
    }
    /// How far a letter moves the pen.
    pub fn advance(&self, ch: char, size: f32) -> f32 {
        let glyph = self.face.glyph_index(ch).unwrap_or_default();
        f32::from(self.face.glyph_hor_advance(glyph).unwrap_or(0)) * size / self.high
    }
    pub fn width(&self, text: &str, size: f32, spacing: f32) -> f32 {
        let all: f32 = text.chars().map(|c| self.advance(c, size) + spacing).sum();
        (all - spacing).max(0.)
    }
    /// A letter with the start of its foot at 0, 0 and y down, then moved by `at`.
    pub fn letter(&self, ch: char, size: f32, at: Transform) -> Option<Path> {
        let glyph = self.face.glyph_index(ch)?;
        let mut pen = Pen(PathBuilder::new());
        self.face.outline_glyph(glyph, &mut pen)?;
        let scale = size / self.high;
        pen.0
            .finish()?
            .transform(Transform::from_scale(scale, -scale).post_concat(at))
    }
}
