//! What a person writes instead of the text: slips of the pen, misspelt words, second thoughts,
//! and how they are put right. The text itself stays as it is.
use crate::{layout::ERASED, Letter, Options};
use serde::Deserialize;
use suviy_hand::{signs::Style, Over, Tool};

/// How a wrong word is put right.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mend {
    /// Now one way, now another.
    #[default]
    Any,
    /// Struck out, and written again after it.
    Strike,
    /// Scribbled over, and written again after it.
    Scribble,
    /// Struck out, and the right one above it. A letter left out is put in above its gap.
    Above,
    /// Rubbed out, and the right one written in its place. Only a pencil can do that; a pen
    /// strikes out instead.
    Erase,
}
/// The letters as they are written, and which one of the text each stands for. One more place
/// tells the end.
pub(crate) struct Slipped {
    pub letters: Vec<Letter>,
    pub places: Vec<usize>,
}
/// Letters taken for one another by ear, or because people forget the rule.
const ALIKE: [(char, char); 22] = [
    ('е', 'и'),
    ('и', 'е'),
    ('о', 'а'),
    ('з', 'с'),
    ('с', 'з'),
    ('г', 'х'),
    ('ґ', 'г'),
    ('д', 'т'),
    ('т', 'д'),
    ('ж', 'ш'),
    ('б', 'п'),
    ('ї', 'і'),
    ('є', 'е'),
    ('щ', 'ш'),
    ('й', 'і'),
    ('a', 'e'),
    ('e', 'a'),
    ('i', 'e'),
    ('c', 's'),
    ('s', 'c'),
    ('y', 'i'),
    ('k', 'c'),
];

/// Chance that depends on nothing but the word.
struct Chance(u32);
impl Chance {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9);
        let mut v = self.0;
        v = (v ^ (v >> 16)).wrapping_mul(0x21f0_aaad);
        v = (v ^ (v >> 15)).wrapping_mul(0x735a_2d97);
        v ^ (v >> 15)
    }
    fn share(&mut self) -> f32 {
        (self.next() >> 8) as f32 / (1 << 24) as f32
    }
    fn of(&mut self, count: usize) -> usize {
        self.next() as usize % count
    }
}
fn quote(ch: char) -> bool {
    matches!(ch, '\'' | '’' | 'ʼ')
}
/// The word with letters skipped, doubled or swapped, as places in it, and the place of a
/// letter that is only left out.
fn typo(word: &[char], chance: &mut Chance) -> Option<(Vec<usize>, Option<usize>)> {
    if word.len() < 4 {
        return None;
    }
    let mut all: Vec<usize> = (0..word.len()).collect();
    // First letters are seldom wrong.
    let at = 1 + chance.of(word.len() - 2);
    let kind = chance.of(3);
    match kind {
        0 if word[at] != word[at + 1] => all.swap(at, at + 1),
        1 => all.insert(at, at),
        _ => {
            all.remove(at);
            return Some((all, Some(at)));
        }
    }
    Some((all, None))
}
/// The word as someone spells it who is not sure.
fn misspelt(word: &[char], chance: &mut Chance) -> Option<Vec<(usize, char)>> {
    let plain = || word.iter().copied().enumerate();
    let mut ways: Vec<(usize, Option<char>)> = Vec::new();
    for (at, ch) in plain().skip(1) {
        let twice = word[at - 1] == ch;
        if quote(ch) || ch == 'ь' || twice {
            ways.push((at, None));
        } else if let Some(other) = ALIKE.iter().find(|a| a.0 == ch) {
            ways.push((at, Some(other.1)));
        }
    }
    if word.len() < 3 || ways.is_empty() {
        return None;
    }
    let (wrong, other) = ways[chance.of(ways.len())];
    let written = plain().filter_map(|(at, ch)| match other {
        _ if at != wrong => Some((at, ch)),
        Some(other) => Some((at, other)),
        None => None,
    });
    Some(written.collect())
}
struct Writer<'a> {
    text: &'a [Letter],
    /// How many letters this word was given.
    added: u32,
    out: Slipped,
}
impl Writer<'_> {
    fn put(&mut self, letter: Letter, place: usize) {
        self.out.letters.push(letter);
        self.out.places.push(place);
    }
    fn own(&mut self, at: usize, style: u16) {
        let mut letter = self.text[at];
        letter.styles |= style;
        self.put(letter, at);
    }
    /// The letter at `at` once more.
    fn copy(&mut self, at: usize, styles: u16, place: usize) {
        self.extra(at, self.text[at].ch, styles, place);
    }
    /// A letter that is not in the text, made from the one at `at`.
    fn extra(&mut self, at: usize, ch: char, styles: u16, place: usize) {
        let like = self.text[at];
        self.added += 1;
        // The same for the same word, whatever is before it.
        let id = Chance(Chance(like.id).next() ^ self.added).next();
        let (hurry, styles) = (like.hurry, like.styles | styles);
        self.put(
            Letter {
                ch,
                id,
                styles,
                hurry,
            },
            place,
        );
    }
}
/// None if everything is written as it stands.
pub(crate) fn slip(options: &Options, text: &[Letter]) -> Option<Slipped> {
    let shares = [options.typos, options.mistakes, options.doubts];
    // Boxes of a form have no room for any of this.
    if shares.iter().all(|s| *s <= 0.) || options.cell.is_some() {
        return None;
    }
    let strike = Style::Over(Over::Strike).bit();
    let scribble = Style::Over(Over::Scribble).bit();
    let above = Style::Insert.bit();
    let pencil = matches!(
        options.tool,
        Tool::Pencil2H | Tool::PencilHB | Tool::Pencil2B | Tool::Pencil6B
    );
    let mut writer = Writer {
        text,
        added: 0,
        out: Slipped {
            letters: Vec::with_capacity(text.len()),
            places: Vec::with_capacity(text.len() + 1),
        },
    };
    let part = |at: usize| text[at].ch.is_alphabetic() || quote(text[at].ch);
    let mut at = 0;
    while at < text.len() {
        let start = at;
        writer.added = 0;
        while at < text.len() && part(at) {
            at += 1;
        }
        if at == start {
            writer.own(at, 0);
            at += 1;
            continue;
        }
        let word: Vec<char> = text[start..at].iter().map(|l| l.ch).collect();
        let joined = |i: Option<usize>| {
            i.and_then(|i| text.get(i))
                .is_some_and(|l| l.ch.is_alphanumeric())
        };
        // A word that is still being written, numbers with letters and words that already have
        // a style are left alone.
        let left = at == text.len()
            || joined(start.checked_sub(1))
            || joined(Some(at))
            || text[start..at].iter().any(|l| l.styles != 0);
        let seed = text[start..at]
            .iter()
            .fold(options.seed, |a, l| a.rotate_left(5) ^ l.id);
        let mut chance = Chance(seed);
        let drawn = chance.share();
        let kind = if left {
            None
        } else {
            let mut sum = 0.;
            shares.iter().position(|share| {
                sum += share;
                drawn < sum
            })
        };
        let mended = chance.share() < options.mended;
        let how = match options.mend {
            Mend::Any if pencil => {
                [Mend::Erase, Mend::Above, Mend::Erase, Mend::Strike][chance.of(4)]
            }
            Mend::Any => [Mend::Strike, Mend::Above, Mend::Strike, Mend::Scribble][chance.of(4)],
            Mend::Erase if !pencil => Mend::Strike,
            how => how,
        };
        // What is not in the text belongs to the gap before the word.
        let gap = start.saturating_sub(1);
        let over = match how {
            Mend::Scribble => scribble,
            Mend::Erase => ERASED,
            _ => strike,
        };
        let wrong: Option<Vec<(usize, char)>> = match kind {
            Some(0) => match typo(&word, &mut chance) {
                Some((_, Some(lost))) if mended && how == Mend::Above => {
                    for i in start..at {
                        if i == start + lost {
                            writer.copy(i, above, gap);
                        } else {
                            writer.own(i, 0);
                        }
                    }
                    continue;
                }
                other => other.map(|(all, _)| all.into_iter().map(|i| (i, word[i])).collect()),
            },
            Some(1) => misspelt(&word, &mut chance),
            Some(_) if word.len() >= 4 => match chance.of(3) {
                // Left out and put in later.
                0 if start > 0 && text[gap].ch == ' ' && text[at].ch == ' ' => {
                    (start..at).for_each(|i| writer.own(i, above));
                    continue;
                }
                // Written twice.
                1 if how != Mend::Erase => {
                    (start..at).for_each(|i| writer.own(i, 0));
                    writer.extra(start, ' ', 0, at - 1);
                    for i in start..at {
                        writer.copy(i, over, at);
                    }
                    continue;
                }
                // Begun and begun again.
                _ => {
                    let some = 2 + chance.of(word.len() - 3);
                    for i in start..start + some {
                        writer.copy(i, over, gap);
                    }
                    if how != Mend::Erase {
                        writer.extra(start, ' ', 0, gap);
                    }
                    None
                }
            },
            _ => None,
        };
        match wrong {
            None => (start..at).for_each(|i| writer.own(i, 0)),
            Some(wrong) if !mended => {
                for (i, ch) in wrong {
                    writer.extra(start + i, ch, 0, start + i);
                }
            }
            Some(wrong) => {
                for (i, ch) in wrong {
                    writer.extra(start + i, ch, over, gap);
                }
                if how == Mend::Erase {
                    (start..at).for_each(|i| writer.own(i, 0));
                } else if how == Mend::Above {
                    (start..at).for_each(|i| writer.own(i, above));
                } else {
                    writer.extra(start, ' ', 0, gap);
                    (start..at).for_each(|i| writer.own(i, 0));
                }
            }
        }
    }
    writer.out.places.push(text.len());
    Some(writer.out)
}
