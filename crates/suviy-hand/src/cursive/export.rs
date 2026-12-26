//! The handwriting for a font file: every writing of every letter in each joining state.
use super::{Entry, Exit, Face, Hand, Join, Mood, Point, Style};
use serde::Serialize;

/// Font units per em.
const EM: f32 = 1000.;
/// How many writings of a letter a font alternates between.
const WRITINGS: usize = 4;

#[derive(Serialize)]
struct Source {
    space: f32,
    letters: Vec<Glyphs>,
}
#[derive(Serialize)]
struct Glyphs {
    ch: char,
    width: f32,
    /// How this letter can be joined from the left: `low`, `middle`, `loop` or not at all.
    entry: &'static str,
    /// Where it lets go: `base`, `high`, `high-low` (also into a low hook) or `lift`.
    exit: &'static str,
    drawings: Vec<Drawing>,
}
#[derive(Serialize)]
struct Drawing {
    writing: usize,
    /// A digit beside other digits.
    among: bool,
    entry: Option<&'static str>,
    exit: Option<&'static str>,
    /// Pen paths as x, y and half the ink's width, with y down from the top of the line.
    strokes: Vec<Vec<[f32; 3]>>,
}
fn name(join: Join) -> &'static str {
    match join {
        Join::Low => "low",
        Join::Middle => "middle",
        Join::Loop => "loop",
        Join::High => "high",
        Join::Drop => "drop",
    }
}
/// The forms to alternate, such that neighbours in the cycle differ whenever they can.
fn cycle(forms: &[usize]) -> [usize; WRITINGS] {
    match *forms {
        [a] => [a; WRITINGS],
        [a, b] => [a, b, a, b],
        [a, b, c] => [a, b, c, b],
        _ => std::array::from_fn(|i| forms[i]),
    }
}
/// `space` is the width of a space in ems.
pub(crate) fn font_source(face: &Face, space: f32) -> String {
    let mut all: Vec<_> = face.letters.iter().collect();
    all.sort_by_key(|(ch, _)| **ch);
    let letters = all
        .into_iter()
        .map(|(&ch, letter)| {
            let joins_low = letter.forms[0].low.is_some();
            let entries: &[_] = match letter.entry {
                Entry::Fresh | Entry::Grid | Entry::At(..) => &[None],
                Entry::Low => &[None, Some(Join::Low)],
                Entry::Middle if letter.begins_low() => &[None, Some(Join::Loop), Some(Join::Drop)],
                Entry::Middle => &[None, Some(Join::Middle), Some(Join::High)],
            };
            let exits: &[_] = match letter.exit {
                Exit::Lift => &[None],
                Exit::Base => &[None, Some(Join::Middle), Some(Join::Loop), Some(Join::Low)],
                Exit::High if joins_low => {
                    &[None, Some(Join::High), Some(Join::Drop), Some(Join::Low)]
                }
                Exit::High => &[None, Some(Join::High), Some(Join::Drop)],
            };
            let mut drawings = Vec::new();
            let beside: &[bool] = if ch.is_ascii_digit() {
                &[false, true]
            } else {
                &[false]
            };
            for &among in beside {
                let unwanted = if among { Mood::Careful } else { Mood::Hurried };
                let forms: Vec<_> = (0..letter.forms.len())
                    .filter(|&i| letter.forms[i].mood != unwanted)
                    .collect();
                for (writing, form) in cycle(&forms).into_iter().enumerate() {
                    let hand = Hand {
                        face,
                        letter,
                        form,
                        seed: ch as u32 * 8 + writing as u32 * 2 + u32::from(among),
                        em: EM,
                        style: Style::default(),
                    };
                    for &entry in entries {
                        for &exit in exits {
                            let mut paths = hand.body(entry);
                            paths.extend(hand.marks());
                            paths.extend(match exit {
                                Some(join) => Some(hand.exit(join)),
                                None if letter.exit == Exit::Base && !ch.is_uppercase() => {
                                    Some(hand.finish(writing))
                                }
                                None => None,
                            });
                            let strokes = hand
                                .ink(&paths)
                                .iter()
                                .map(|s| s.iter().map(|&(p, w)| point(p, w * hand.nib())).collect())
                                .collect();
                            drawings.push(Drawing {
                                writing,
                                among,
                                entry: entry.map(name),
                                exit: exit.map(name),
                                strokes,
                            });
                        }
                    }
                }
            }
            Glyphs {
                ch,
                width: letter.width * face.pen.x_height * EM,
                entry: match letter.entry {
                    Entry::Fresh | Entry::Grid | Entry::At(..) => "fresh",
                    Entry::Low => "low",
                    Entry::Middle if letter.begins_low() => "loop",
                    Entry::Middle => "middle",
                },
                exit: match letter.exit {
                    Exit::Lift => "lift",
                    Exit::Base => "base",
                    Exit::High if joins_low => "high-low",
                    Exit::High => "high",
                },
                drawings,
            }
        })
        .collect();
    serde_json::to_string(&Source {
        space: space * EM,
        letters,
    })
    .expect("plain numbers serialize")
}
/// `half` the width of the ink in ems.
fn point(at: Point, half: f32) -> [f32; 3] {
    [at[0], at[1], half * EM].map(|v| (v * 100.).round() / 100.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_join_the_editor_makes_has_a_drawing_on_both_sides() {
        let face = crate::hands::cursive();
        let join = |a, b| super::super::join(&face.letters[&a], &face.letters[&b]);
        let source: serde_json::Value = serde_json::from_str(&font_source(face, 0.25)).unwrap();
        let has = |ch: char, side: &str, join: Join| {
            let letters = source["letters"].as_array().unwrap();
            let glyphs = letters.iter().find(|l| l["ch"] == ch.to_string()).unwrap();
            let drawings = glyphs["drawings"].as_array().unwrap();
            drawings.iter().filter(|d| d[side] == name(join)).count() >= WRITINGS
        };
        let hand = "абвгґдеєжзиіїйклмнопрстуфхцчшщьюяabcdefghijklmnopqrstuvwxyzАВОП";
        for a in hand.chars() {
            for b in hand.chars() {
                if let Some(join) = join(a, b) {
                    assert!(has(a, "exit", join) && has(b, "entry", join), "{a}{b}");
                }
            }
        }
    }
}
