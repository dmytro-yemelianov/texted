//! Embedded outline faces. Font choice is explicit, so editor typography cannot
//! leak into publication, PDF, or decorative initial recipes.
use crate::appearance::VectorFontFamily;
use std::sync::OnceLock;
use ttf_parser::{Face, Tag};
const CAVEAT: &[u8] = include_bytes!("../../../assets/fonts/outline/Caveat.ttf");
pub(crate) fn data(family: VectorFontFamily) -> &'static [u8] {
    match family {
        VectorFontFamily::CormorantGaramond => crate::publication_vector::FONT,
        VectorFontFamily::Caveat | VectorFontFamily::Cursive | VectorFontFamily::Chancery => CAVEAT,
    }
}
pub(crate) fn face(family: VectorFontFamily) -> &'static Face<'static> {
    static BOOK: OnceLock<Face<'static>> = OnceLock::new();
    static HAND: OnceLock<Face<'static>> = OnceLock::new();
    let slot = match family {
        VectorFontFamily::CormorantGaramond => &BOOK,
        VectorFontFamily::Caveat | VectorFontFamily::Cursive | VectorFontFamily::Chancery => &HAND,
    };
    slot.get_or_init(|| {
        let mut face = Face::parse(data(family), 0).expect("embedded outline font");
        face.set_variation(Tag::from_bytes(b"wght"), 400.);
        face
    })
}
pub(crate) fn span(family: VectorFontFamily) -> f32 {
    let f = face(family);
    (f.ascender() - f.descender()) as f32
}
pub(crate) fn advance(family: VectorFontFamily, ch: char) -> f32 {
    let f = face(family);
    f.glyph_index(ch)
        .and_then(|id| f.glyph_hor_advance(id))
        .unwrap_or(f.units_per_em() / 2) as f32
        / span(family)
}
pub(crate) fn baseline(family: VectorFontFamily) -> f32 {
    face(family).ascender() as f32 / span(family)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn caveat_contains_the_full_ukrainian_alphabet_and_punctuation() {
        let f = face(VectorFontFamily::Caveat);
        for ch in "АБВГҐДЕЄЖЗИІЇЙКЛМНОПРСТУФХЦЧШЩЬЮЯабвгґдеєжзиіїйклмнопрстуфхцчшщьюяʼ’—–«»".chars()
        {
            assert!(f.glyph_index(ch).is_some(), "missing {ch}");
        }
        assert!(advance(VectorFontFamily::Caveat, 'щ') > advance(VectorFontFamily::Caveat, 'і'));
    }
}
