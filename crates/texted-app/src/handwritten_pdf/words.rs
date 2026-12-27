//! The words under the ink: nobody sees them, but they can be searched and copied.
use pdf_writer::{
    types::{CidFontType, FontFlags, SystemInfo, TextRenderingMode, UnicodeCmap},
    Content, Name, Pdf, Rect, Ref, Str,
};
use suviy_live::{Page, Part};

pub(super) const FONT: Name = Name(b"Words");
/// Every character that was written, in the order of their first use.
#[derive(Default)]
pub(super) struct Words {
    known: Vec<char>,
}
/// A word where it stands on the page: its characters and `x`, `y` and its width.
struct Word {
    text: Vec<char>,
    place: [f32; 3],
}
fn words(page: &Page, chars: &[char]) -> Vec<Word> {
    // Where the ink of each letter is: left, right and foot.
    let mut boxes: Vec<Option<[f32; 3]>> = vec![None; chars.len()];
    for stroke in page.strokes.iter().filter(|s| s.part == Part::Body) {
        let Some(own) = boxes.get_mut(stroke.letter) else {
            continue;
        };
        for p in &stroke.points {
            let [left, right, foot] = own.unwrap_or([p[0], p[0], p[1]]);
            *own = Some([left.min(p[0]), right.max(p[0]), foot.max(p[1])]);
        }
    }
    let mut all = Vec::new();
    for row in &page.rows {
        let mut at = row.from;
        let end = row.to.min(chars.len());
        while at < end {
            // Words above the line are high over its foot, and are words of their own.
            let above = |i: usize| boxes[i].is_some_and(|b| b[2] < row.baseline - 0.35 * page.size);
            let gap = |i: usize| chars[i].is_whitespace();
            let from = at;
            at += 1;
            if gap(from) {
                continue;
            }
            while at < end && !gap(at) && above(at) == above(from) {
                at += 1;
            }
            let ink = || boxes[from..at].iter().flatten();
            let left = ink().map(|b| b[0]).fold(f32::MAX, f32::min);
            let right = ink().map(|b| b[1]).fold(f32::MIN, f32::max);
            if left >= right {
                continue;
            }
            let foot = if above(from) {
                ink().map(|b| b[2]).fold(f32::MIN, f32::max)
            } else {
                row.baseline
            };
            let mut text = chars[from..at].to_vec();
            // Without it, programs join words that stand close.
            text.push(' ');
            all.push(Word {
                text,
                place: [left, foot, right - left],
            });
        }
    }
    all
}
impl Words {
    fn code(&mut self, ch: char) -> u16 {
        let at = self.known.iter().position(|c| *c == ch);
        let at = at.unwrap_or_else(|| {
            self.known.push(ch);
            self.known.len() - 1
        });
        // No script has more; one too many would only be found as another.
        (at + 1).min(usize::from(u16::MAX)) as u16
    }
    /// Puts the words of a page under its ink. `at` gives a place of the page in points.
    pub fn lay(
        &mut self,
        page: &Page,
        chars: &[char],
        point: f32,
        at: impl Fn(f32, f32) -> [f32; 2],
        draw: &mut Content,
    ) {
        let words = words(page, chars);
        if words.is_empty() {
            return;
        }
        let high = 0.7 * page.size * point;
        draw.begin_text()
            .set_font(FONT, high)
            .set_text_rendering_mode(TextRenderingMode::Invisible);
        for word in words {
            let [x, y, width] = word.place;
            let [x, y] = at(x, y);
            // Each glyph is as wide as it is high; the word must be as wide as its ink.
            let wide = width * point / (word.text.len() - 1) as f32;
            let codes = word.text.iter().flat_map(|c| self.code(*c).to_be_bytes());
            let codes: Vec<u8> = codes.collect();
            draw.set_text_matrix([wide / high, 0., 0., 1., x, y])
                .show(Str(&codes));
        }
        draw.end_text();
    }
    /// Writes the font. It has no glyphs, only what each code means. Preview on a Mac finds
    /// no words in an empty font of type 3, so this is one of type 0.
    pub fn font(&self, pdf: &mut Pdf, own: Ref, mut id: impl FnMut() -> Ref) {
        let (map, below, about) = (id(), id(), id());
        let system = |ordering| SystemInfo {
            registry: Str(b"Adobe"),
            ordering: Str(ordering),
            supplement: 0,
        };
        let mut unicode = UnicodeCmap::<u16>::new(Name(b"SuviyUnicode"), system(b"UCS"));
        for (i, ch) in self.known.iter().take(usize::from(u16::MAX)).enumerate() {
            unicode.pair((i + 1) as u16, *ch);
        }
        pdf.stream(map, unicode.finish().as_slice());
        let base = Name(b"SuviyUnseen");
        pdf.type0_font(own)
            .base_font(base)
            .encoding_predefined(Name(b"Identity-H"))
            .descendant_font(below)
            .to_unicode(map);
        pdf.cid_font(below)
            .subtype(CidFontType::Type2)
            .base_font(base)
            .system_info(system(b"Identity"))
            .default_width(1000.)
            .font_descriptor(about);
        pdf.font_descriptor(about)
            .name(base)
            .flags(FontFlags::SYMBOLIC)
            .bbox(Rect::new(0., -200., 1000., 800.))
            .italic_angle(0.)
            .ascent(800.)
            .descent(-200.)
            .cap_height(700.)
            .stem_v(80.);
    }
}
