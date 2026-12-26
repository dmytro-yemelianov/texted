//! Which letters sit badly next to others: what [`check`](crate::check) lets pass, but a
//! reader stumbles over.
use crate::{
    check::{ink, LATIN, UKRAINIAN},
    Face, Style, Writing,
};
use std::collections::{BTreeMap, BTreeSet};

const EM: f32 = 48.;
/// Heights the white is measured at, across the body of small letters.
const ROWS: usize = 12;
/// White beyond this looks no wider, in x-heights.
const OPEN: f32 = 1.5;
/// How often each pair is written, so that most forms get their turn.
const WRITINGS: u32 = 6;
/// A join over this much white inside a letter adds a line to it, in x-heights.
const CROSSED: f32 = 0.35;
/// The share of the face's usual white under which letters run together.
const CROWDED: f32 = 0.2;
/// The gap that begins to look like a space, in x-heights and against the usual one.
const APART: (f32, f32) = (1.2, 2.);
/// A form in trouble less often than this is not to blame itself.
const BLAMED: f32 = 0.15;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Trouble {
    /// The join runs across the letter it arrives at.
    Crossed,
    Crowded,
    /// The pen lifts and the gap looks like a space.
    Apart,
}
/// One writing of a pair.
#[derive(Clone, Debug)]
pub struct Pair {
    pub letters: [char; 2],
    pub forms: [String; 2],
    /// What the two letters were written with.
    pub seeds: [u32; 2],
}
/// A form that is in trouble next to several letters.
#[derive(Clone, Debug)]
pub struct Suspect {
    pub trouble: Trouble,
    pub letter: char,
    pub form: String,
    /// Whether the letter is the second of its pairs.
    pub second: bool,
    /// How many of its writings in this place were in trouble, and out of how many.
    pub times: [usize; 2],
    /// One writing of each pair in trouble.
    pub pairs: Vec<Pair>,
}
#[derive(Clone, Debug, Default)]
pub struct Proof {
    /// The most troublesome first.
    pub suspects: Vec<Suspect>,
    /// Pairs in trouble that no form is to blame for.
    pub others: Vec<(Trouble, Pair)>,
}

/// Lengths of a written pair, in x-heights.
struct Measure {
    joined: bool,
    /// The white between the letters, averaged over the height of small ones.
    white: f32,
    /// How near their ink comes; below zero it runs together.
    near: f32,
    /// How far the join runs over white once it has met the letter it arrives at.
    crossed: f32,
}

/// Ink in x-heights from the start of the first letter, `y` up, with half its width.
fn body(face: &Face, layers: &[Writing], shift: f32) -> Vec<[f32; 3]> {
    let (unit, foot) = (EM * face.x_height(), EM * face.baseline());
    let ink = layers.iter().flat_map(ink);
    ink.map(|(p, r)| [(p[0] + shift) / unit, (foot - p[1]) / unit, r / unit])
        .collect()
}
/// How far the ink reaches at each height: to the right, or to the left for a `side` of −1.
fn reach(ink: &[[f32; 3]], side: f32) -> [Option<f32>; ROWS] {
    std::array::from_fn(|row| {
        let y = (row as f32 + 0.5) / ROWS as f32;
        ink.iter()
            .filter(|p| (p[1] - y).abs() <= p[2] + 0.5 / ROWS as f32)
            .map(|p| side * p[0] + p[2])
            .reduce(f32::max)
    })
}
/// The distance between the edges of two dots of ink.
fn apart(p: &[f32; 3], q: &[f32; 3]) -> f32 {
    (p[0] - q[0]).hypot(p[1] - q[1]) - p[2] - q[2]
}
fn median(values: impl Iterator<Item = f32>) -> f32 {
    let mut values: Vec<_> = values.collect();
    values.sort_unstable_by(f32::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or(0.)
}

impl Face {
    /// Writes every pair of letters that may meet in a word and compares each with the rest
    /// of the face.
    pub fn proof(&self) -> Proof {
        let written = self.write_pairs();
        let white = median(written.iter().map(|(_, m)| m.white));
        let near = median(written.iter().map(|(_, m)| m.near));
        let wide = APART.0.max(APART.1 * near);
        let trouble = |m: &Measure| {
            if m.crossed > CROSSED {
                Some(Trouble::Crossed)
            } else if m.white < CROWDED * white {
                Some(Trouble::Crowded)
            } else if !m.joined && m.near > wide {
                Some(Trouble::Apart)
            } else {
                None
            }
        };
        let written = written.into_iter().map(|(p, m)| (p, trouble(&m)));
        blame(written.collect())
    }
    fn write_pairs(&self) -> Vec<(Pair, Measure)> {
        let mut written = Vec::new();
        for set in [UKRAINIAN, LATIN] {
            let small: Vec<_> = set.chars().filter(|&c| self.has(c)).collect();
            let capitals = set.to_uppercase();
            let capitals = capitals.chars().filter(|&c| self.has(c));
            for a in small.iter().copied().chain(capitals) {
                for &b in &small {
                    written.extend((0..WRITINGS).map(|i| self.write_pair([a, b], i)));
                }
            }
        }
        written
    }
    fn write_pair(&self, letters: [char; 2], writing: u32) -> (Pair, Measure) {
        let style = Style::default();
        let context = [0, 1].map(|at| self.context(&letters, at));
        // Both letters count, or a letter would meet all others in the same few forms.
        let seeds = [0, 1].map(|at| {
            let [this, other] = [letters[at], letters[1 - at]].map(u32::from);
            (writing * 2 + at as u32) * 0x1_0001 + this * 31 + other * 1009
        });
        let [a, b] = [0, 1].map(|at| self.render(letters[at], context[at], seeds[at], EM, style));
        let forms = [0, 1].map(|at| {
            let form = self.form(letters[at], context[at], seeds[at], style);
            form.unwrap_or_default().to_owned()
        });
        let [this, next] = seeds.map(|seed| (seed, style));
        let join = self
            .connection(&letters, 0, context[0], this, next, EM)
            .filter(|_| context[1].joined());
        let step = self.advance(letters[0], context[0]).unwrap_or(0.) * EM;
        let (a, b) = (body(self, &a, 0.), body(self, &b, step));
        let white = reach(&a, 1.).into_iter().zip(reach(&b, -1.));
        let white = white.map(|sides| match sides {
            (Some(right), Some(left)) => (-left - right).min(OPEN),
            _ => OPEN,
        });
        let near = a.iter().flat_map(|p| b.iter().map(move |q| apart(p, q)));
        let line = body(self, join.as_slice(), 0.);
        let touches = |p: &[f32; 3]| b.iter().any(|q| apart(p, q) < 0.);
        let met = line.iter().position(touches).unwrap_or(line.len());
        let crossed = line[met..].windows(2).filter(|w| !touches(&w[1]));
        let measure = Measure {
            joined: join.is_some(),
            white: white.sum::<f32>() / ROWS as f32,
            near: near.fold(f32::MAX, f32::min),
            crossed: crossed
                .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
                .sum(),
        };
        let pair = Pair {
            letters,
            forms,
            seeds,
        };
        (pair, measure)
    }
}

/// Finds the fewest forms that explain the trouble: the one that explains most goes first and
/// takes its pairs with it.
fn blame(written: Vec<(Pair, Option<Trouble>)>) -> Proof {
    type Place = (usize, char, String);
    let place = |pair: &Pair, at: usize| (at, pair.letters[at], pair.forms[at].clone());
    let mut all: BTreeMap<Place, usize> = BTreeMap::new();
    for (pair, _) in &written {
        for at in [0, 1] {
            *all.entry(place(pair, at)).or_default() += 1;
        }
    }
    let bad = written.into_iter().filter_map(|(p, t)| Some((t?, p)));
    let mut bad: Vec<_> = bad.collect();
    let mut proof = Proof::default();
    loop {
        let mut counts: BTreeMap<(Trouble, Place), usize> = BTreeMap::new();
        for (trouble, pair) in &bad {
            for at in [0, 1] {
                *counts.entry((*trouble, place(pair, at))).or_default() += 1;
            }
        }
        let share = |place: &Place, n: usize| n as f32 / all[place] as f32;
        let worst = counts
            .into_iter()
            .filter(|((_, place), n)| *n > 2 && share(place, *n) >= BLAMED)
            .max_by(|((_, p), n), ((_, q), m)| {
                let weight = |place, n: usize| n as f32 * share(place, n);
                weight(p, *n).total_cmp(&weight(q, *m))
            });
        let Some(((trouble, worst), times)) = worst else {
            break;
        };
        let (at, letter, form) = &worst;
        let (its, rest): (Vec<_>, Vec<_>) = bad
            .into_iter()
            .partition(|(t, pair)| *t == trouble && place(pair, *at) == worst);
        bad = rest;
        proof.suspects.push(Suspect {
            trouble,
            letter: *letter,
            form: form.clone(),
            second: *at == 1,
            times: [times, all[&worst]],
            pairs: once(its.into_iter().map(|(_, pair)| pair), |p| p.letters),
        });
    }
    proof.others = once(bad, |(trouble, pair)| (*trouble, pair.letters));
    proof
}
/// The first item of each kind.
fn once<T, K: Ord>(items: impl IntoIterator<Item = T>, kind: impl Fn(&T) -> K) -> Vec<T> {
    let mut seen = BTreeSet::new();
    let items = items.into_iter();
    items.filter(|item| seen.insert(kind(item))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{hands, Source};

    fn proof(letters: &str) -> Proof {
        let face = "format = 1\nid = \"t\"\nname = \"T\"\nversion = \"1\"\nlicense = \"MIT\"\n[pen]\nx_height = 0.3\nbaseline = 0.76\nslant = 0.0\nhair = 0.03\n";
        let face = Face::read(&Source {
            face: ("face.toml", face),
            rules: ("rules.toml", ""),
            letters: &[("letters.txt", letters)],
        });
        face.unwrap().proof()
    }
    /// Upright strokes in the middle of their cells.
    fn posts(letters: &str) -> String {
        let post = |c| format!("letter {c}  width 1\n form plain\n 0.5,0 0.5,1\n");
        letters.chars().map(post).collect()
    }

    #[test]
    fn the_school_hand_reads_evenly() {
        let proof = hands::cursive().proof();
        assert!(proof.suspects.is_empty(), "{:?}", proof.suspects);
        assert!(proof.others.is_empty(), "{:?}", proof.others);
    }
    #[test]
    fn every_form_is_tried_after_other_letters() {
        for face in [hands::cursive(), hands::chancery(), hands::bastarda()] {
            let written = face.write_pairs();
            let tried = written.iter().map(|(p, _)| (p.letters[1], &p.forms[1][..]));
            let tried: BTreeSet<_> = tried.collect();
            for ch in [UKRAINIAN, LATIN].concat().chars() {
                for form in face.forms(ch) {
                    assert!(tried.contains(&(ch, form)), "{}: «{ch}» {form}", face.name);
                }
            }
        }
    }
    #[test]
    fn an_even_row_of_posts_has_no_suspects() {
        let proof = proof(&posts("абвгд"));
        assert!(proof.suspects.is_empty() && proof.others.is_empty());
    }
    #[test]
    fn the_letter_that_runs_into_others_is_named_once() {
        let tight = "letter е  width 1\n form tight\n -0.45,0 -0.45,1 0.5,1\n";
        let proof = proof(&(posts("абвгд") + tight));
        let [suspect] = &proof.suspects[..] else {
            panic!("{proof:?}");
        };
        assert_eq!(suspect.trouble, Trouble::Crowded);
        assert_eq!((suspect.letter, suspect.second), ('е', true));
        assert_eq!(suspect.form, "tight");
        assert!(suspect.pairs.iter().any(|p| p.letters == ['а', 'е']));
    }
    #[test]
    fn the_letter_that_leaves_a_hole_is_named() {
        let wide = "letter е  width 3\n form wide\n 0.5,0 0.5,1\n";
        let proof = proof(&(posts("абвгд") + wide));
        let suspect = &proof.suspects[0];
        assert_eq!(suspect.trouble, Trouble::Apart);
        assert_eq!((suspect.letter, suspect.second), ('е', false));
        assert_eq!(suspect.times, [36, 36]);
    }
    #[test]
    fn a_join_across_a_letter_is_noticed() {
        // The pen comes to the far side of «е» and shuts its open bowl.
        let letters = "letter а  width 1  entry 0,0.5  exit base\n form plain\n 0,0.5 0.3,1 0.5,0 0.8,0.1\nletter е  width 1.4  entry 1.2,0.9  exit base\n form open\n 1.2,0.9 0.6,1 0.1,0.5 0.6,0 1.2,0.1\n";
        let proof = proof(letters);
        let crossed = |s: &&Suspect| s.trouble == Trouble::Crossed;
        let suspect = proof.suspects.iter().find(crossed).expect("a suspect");
        assert_eq!((suspect.letter, suspect.second), ('е', true));
    }
}
