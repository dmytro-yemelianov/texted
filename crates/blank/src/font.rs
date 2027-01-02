//! The typeface of printed words, PT Sans. Sizes are in the unit of the caller.
use std::{collections::BTreeMap, sync::OnceLock};
use ttf_parser::{Face, GlyphId, OutlineBuilder};

pub const REGULAR: &[u8] = include_bytes!("../fonts/PTSans-Regular.ttf");
pub const BOLD: &[u8] = include_bytes!("../fonts/PTSans-Bold.ttf");

pub fn face(bold: bool) -> &'static Face<'static> {
    static FACES: OnceLock<[Face<'static>; 2]> = OnceLock::new();
    let faces = FACES.get_or_init(|| {
        [REGULAR, BOLD]
            .map(|data| Face::parse(data, 0).expect("the typeface comes with the program"))
    });
    &faces[usize::from(bold)]
}
/// The glyph of a character, or the empty box.
pub fn glyph(ch: char, bold: bool) -> GlyphId {
    face(bold).glyph_index(ch).unwrap_or(GlyphId(0))
}
pub fn has(ch: char) -> bool {
    face(false).glyph_index(ch).is_some()
}
/// How far a glyph moves the pen, as a share of the size.
pub fn advance(glyph: GlyphId, bold: bool) -> f32 {
    let face = face(bold);
    f32::from(face.glyph_hor_advance(glyph).unwrap_or(0)) / f32::from(face.units_per_em())
}
pub fn width(text: &str, size: f32, bold: bool) -> f32 {
    let all = text.chars().map(|ch| advance(glyph(ch, bold), bold));
    size * all.sum::<f32>()
}
/// Breaks a text into rows no wider than `width`. A word that is wider is cut.
pub fn wrap(text: &str, size: f32, bold: bool, width: f32) -> Vec<String> {
    let wide = |s: &str| self::width(s, size, bold) > width;
    let mut rows = Vec::new();
    for line in text.lines() {
        let mut row = String::new();
        for word in line.split_whitespace() {
            let longer = match row.is_empty() {
                true => word.to_owned(),
                false => format!("{row} {word}"),
            };
            if !wide(&longer) {
                row = longer;
                continue;
            }
            if !row.is_empty() {
                rows.push(std::mem::take(&mut row));
            }
            for ch in word.chars() {
                row.push(ch);
                if row.chars().count() > 1 && wide(&row) {
                    row.pop();
                    rows.push(std::mem::replace(&mut row, ch.to_string()));
                }
            }
        }
        rows.push(row);
    }
    rows
}
/// Every character the typeface has, by glyph.
pub fn letters(bold: bool) -> BTreeMap<u16, char> {
    let mut all = BTreeMap::new();
    let tables = face(bold).tables().cmap.into_iter();
    for table in tables.flat_map(|t| t.subtables).filter(|t| t.is_unicode()) {
        table.codepoints(|code| {
            if let (Some(ch), Some(glyph)) = (char::from_u32(code), table.glyph_index(code)) {
                all.entry(glyph.0).or_insert(ch);
            }
        });
    }
    all
}
/// Draws a row of text with its foot at `y`, downwards being more.
pub fn draw(
    path: &mut tiny_skia::PathBuilder,
    text: &str,
    [x, y]: [f32; 2],
    size: f32,
    bold: bool,
) {
    struct Pen<'a>(&'a mut tiny_skia::PathBuilder, f32, f32, f32);
    impl Pen<'_> {
        fn at(&self, x: f32, y: f32) -> (f32, f32) {
            (self.1 + x * self.3, self.2 - y * self.3)
        }
    }
    impl OutlineBuilder for Pen<'_> {
        fn move_to(&mut self, x: f32, y: f32) {
            let (x, y) = self.at(x, y);
            self.0.move_to(x, y);
        }
        fn line_to(&mut self, x: f32, y: f32) {
            let (x, y) = self.at(x, y);
            self.0.line_to(x, y);
        }
        fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
            let ((a, b), (x, y)) = (self.at(a, b), self.at(x, y));
            self.0.quad_to(a, b, x, y);
        }
        fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
            let ((a, b), (c, d), (x, y)) = (self.at(a, b), self.at(c, d), self.at(x, y));
            self.0.cubic_to(a, b, c, d, x, y);
        }
        fn close(&mut self) {
            self.0.close();
        }
    }
    let scale = size / f32::from(face(bold).units_per_em());
    let mut x = x;
    for ch in text.chars() {
        let glyph = glyph(ch, bold);
        face(bold).outline_glyph(glyph, &mut Pen(path, x, y, scale));
        x += size * advance(glyph, bold);
    }
}
