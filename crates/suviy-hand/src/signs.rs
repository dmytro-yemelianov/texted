//! How a stretch of a text stands out, as far as a pen can do it, and the signs for it.
use std::ops::Range;

use crate::Over;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    /// A stroke over the finished words.
    Over(Over),
    /// The letters themselves, written with a heavy hand.
    Press,
    /// Small words above the line, put in later.
    Insert,
}
impl Style {
    /// Every style, its name and the signs around it in a marked text.
    pub const ALL: [(Self, &'static str, [&'static str; 2]); 10] = [
        (Self::Over(Over::Underline), "underline", ["__", "__"]),
        (Self::Over(Over::Double), "double", ["==", "=="]),
        (Self::Over(Over::Wavy), "wavy", ["^^", "^^"]),
        (Self::Over(Over::Strike), "strike", ["~~", "~~"]),
        (Self::Over(Over::Scribble), "scribble", ["##", "##"]),
        (Self::Over(Over::Crosses), "crosses", ["%%", "%%"]),
        (Self::Over(Over::Ring), "ring", ["((", "))"]),
        (Self::Over(Over::Frame), "frame", ["[[", "]]"]),
        (Self::Press, "press", ["**", "**"]),
        (Self::Insert, "insert", ["{{", "}}"]),
    ];
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|s| s.1 == name).map(|s| s.0)
    }
    pub fn bit(self) -> u16 {
        1 << Self::ALL.iter().position(|s| s.0 == self).expect("listed")
    }
}

/// Words above the line are this small, and their baseline is this high, in ems.
pub const SMALL: f32 = 0.62;
pub const RAISED: f32 = 0.56;

/// What a character of a marked text is.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Marked {
    /// The bits of its styles.
    pub styles: u16,
    /// It is part of a sign, not of the text.
    pub sign: bool,
}
/// Finds the signs in a text and what they do to each character.
pub fn read(text: &[char]) -> Vec<Marked> {
    let mut marked = vec![Marked::default(); text.len()];
    for (style, range) in pairs(text) {
        let words = range.start + 2..range.end - 2;
        for m in &mut marked[words.clone()] {
            m.styles |= style.bit();
        }
        for i in [range.start, range.start + 1, words.end, words.end + 1] {
            marked[i].sign = true;
        }
    }
    marked
}
/// Finds the styled stretches of a text, with both of their signs. Signs count only as a pair
/// around something in one paragraph, close to it on the inside; others are plain text.
pub fn pairs(text: &[char]) -> Vec<(Style, Range<usize>)> {
    let is = |at: usize, sign: &str| sign.chars().eq(text[at..].iter().copied().take(2));
    let mut pairs = Vec::new();
    for (style, _, [open, close]) in Style::ALL {
        let mut at = 0;
        while at + 2 < text.len() {
            let starts = is(at, open) && !text[at + 2].is_whitespace();
            let end = starts.then(|| {
                (at + 3..text.len())
                    .take_while(|&i| text[i - 1] != '\n')
                    .find(|&i| is(i, close) && !text[i - 1].is_whitespace())
            });
            let Some(end) = end.flatten() else {
                at += 1;
                continue;
            };
            pairs.push((style, at..end + 2));
            at = end + 2;
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_become_styles_and_plain_text_stays() {
        let read = |text: &str| {
            let chars: Vec<_> = text.chars().collect();
            let seen = chars.iter().zip(read(&chars)).filter(|(_, m)| !m.sign);
            seen.map(|(c, m)| (*c, m.styles))
                .unzip::<_, _, String, Vec<_>>()
        };
        let strike = Style::Over(Over::Strike).bit();
        assert_eq!(
            read("а~~бв~~г"),
            ("абвг".into(), vec![0, strike, strike, 0])
        );
        // Alone, around a gap or across paragraphs they are what they are.
        for plain in [
            "2 ~~ 3",
            "~~ а ~~",
            "~~а\nб~~",
            "~~~~",
            "f((x)",
            "a_b_c",
            "~~",
            "",
        ] {
            assert_eq!(read(plain).0, plain);
            assert!(read(plain).1.iter().all(|&s| s == 0));
        }
        let under = Style::Over(Over::Underline).bit();
        let both = ("а б".into(), vec![strike | under, under, under]);
        assert_eq!(read("__~~а~~ б__"), both);
    }
}
