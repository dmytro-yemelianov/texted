//! What is wrong with a face that reads well.
use crate::{cursive::LINE, Face, Style, Writing};
use std::collections::{BTreeMap, BTreeSet};

pub const UKRAINIAN: &str = "абвгґдеєжзиіїйклмнопрстуфхцчшщьюя";
pub const LATIN: &str = "abcdefghijklmnopqrstuvwxyz";
const SIGNS: &str = "0123456789.,!?:;-–—()«»’";

/// The size letters are checked at, in pixels.
const EM: f32 = 48.;
/// The widest gap a reader does not see, in ems.
const GAP: f32 = 0.01;

#[derive(Debug, Default)]
pub struct Report {
    /// What shows as broken writing.
    pub faults: Vec<String>,
    /// What may well be meant.
    pub notes: Vec<String>,
}

/// Ink of a layer from the corner of its letter's cell, with half its width.
pub(crate) fn ink(writing: &Writing) -> impl Iterator<Item = ([f32; 2], f32)> + '_ {
    let [x, y] = writing.origin;
    let ink = writing.strokes.iter().flatten();
    ink.map(move |&(p, w)| ([p[0] - x, p[1] - y], w * writing.radius))
}
/// How far short of the letter a join stops, in pixels.
fn gap(join: &Writing, letter: &[Writing]) -> f32 {
    let Some((end, w)) = ink(join).last() else {
        return f32::MAX;
    };
    letter
        .iter()
        .flat_map(ink)
        .map(|(p, r)| (p[0] - end[0] + join.advance).hypot(p[1] - end[1]) - r - w)
        .fold(f32::MAX, f32::min)
}
fn list(chars: impl IntoIterator<Item = char>) -> String {
    let words: Vec<_> = chars.into_iter().map(String::from).collect();
    words.join(" ")
}

impl Face {
    pub fn check(&self) -> Report {
        let mut report = Report::default();
        self.check_characters(&mut report);
        self.check_line(&mut report);
        self.check_joins_meet(&mut report);
        report
    }
    fn check_characters(&self, report: &mut Report) {
        for (what, letters) in [("Ukrainian", UKRAINIAN), ("Latin", LATIN)] {
            for (size, letters) in [
                ("small", letters.into()),
                ("capital", letters.to_uppercase()),
            ] {
                let missing: Vec<_> = letters.chars().filter(|&c| !self.has(c)).collect();
                if !missing.is_empty() {
                    let missing = list(missing);
                    report
                        .notes
                        .push(format!("no {size} {what} letters: {missing}"));
                }
            }
        }
        let missing: Vec<_> = SIGNS.chars().filter(|&c| !self.has(c)).collect();
        if !missing.is_empty() {
            report
                .notes
                .push(format!("no digits or signs: {}", list(missing)));
        }
        let single = [UKRAINIAN, LATIN].concat();
        let single: Vec<_> = single
            .chars()
            .filter(|&c| self.forms(c).len() == 1)
            .collect();
        if !single.is_empty() {
            report.notes.push(format!(
                "always written with the same form: {}",
                list(single)
            ));
        }
    }
    /// Faces whose joins keep to set heights are cut at the edges of their line.
    fn check_line(&self, report: &mut Report) {
        if self.reaches_for_ink() {
            return;
        }
        // Frames and shading run up to the edge on purpose.
        for ch in self
            .chars()
            .into_iter()
            .filter(|c| !self.fills_the_cell(*c))
        {
            for (form, name) in self.forms(ch).into_iter().enumerate() {
                let over = (0..8)
                    .flat_map(|seed| self.render_form(ch, form, seed, EM, Style::default()))
                    .flat_map(|l| ink(&l).collect::<Vec<_>>())
                    .map(|(p, r)| (r - p[1]).max(p[1] + r - LINE * EM))
                    .fold(0., f32::max);
                if over > GAP * EM {
                    let over = over / EM / self.x_height();
                    report.faults.push(format!(
                        "«{ch}» form {name} is cut by its line: {over:.2} too far"
                    ));
                }
            }
        }
    }
    fn check_joins_meet(&self, report: &mut Report) {
        // By the letter and form a join arrives at: how short it stops, and after what.
        let mut short: BTreeMap<(char, String), (f32, char)> = BTreeMap::new();
        let mut lifts: BTreeMap<char, BTreeSet<char>> = BTreeMap::new();
        for set in [UKRAINIAN, LATIN] {
            let set: Vec<_> = set.chars().filter(|&c| self.has(c)).collect();
            for (&a, &b) in set.iter().flat_map(|a| set.iter().map(move |b| (a, b))) {
                let chars = [a, b];
                let [from, to] = [0, 1].map(|at| self.context(&chars, at));
                for (i, speeds) in [[0., 0.], [0., 1.], [1., 0.], [0., 0.]].iter().enumerate() {
                    let [this, that] = speeds.map(|speed| Style { nib: 0., speed });
                    let (seed, next) = (i as u32 * 97 + a as u32, i as u32 * 89 + b as u32);
                    let join = self.connection(&chars, 0, from, (seed, this), (next, that), EM);
                    let Some(join) = join.filter(|_| to.joined()) else {
                        lifts.entry(a).or_default().insert(b);
                        continue;
                    };
                    let gap = gap(&join, &self.render(b, to, next, EM, that));
                    if gap > GAP * EM {
                        let form = self.form(b, to, next, that).unwrap_or_default();
                        let worst = short.entry((b, form.into())).or_insert((gap, a));
                        if gap > worst.0 {
                            *worst = (gap, a);
                        }
                    }
                }
            }
        }
        for ((ch, form), (gap, after)) in short {
            let gap = gap / EM / self.x_height();
            report.faults.push(format!(
                "a join stops {gap:.2} short of «{ch}» form {form}, as in «{after}{ch}»"
            ));
        }
        let all = |ch: char| {
            let set = if UKRAINIAN.contains(ch) {
                UKRAINIAN
            } else {
                LATIN
            };
            set.chars().filter(|&c| self.has(c)).count()
        };
        let (never, some): (Vec<_>, Vec<_>) =
            lifts.into_iter().partition(|(ch, to)| to.len() == all(*ch));
        if !never.is_empty() {
            let never = list(never.into_iter().map(|(ch, _)| ch));
            report
                .notes
                .push(format!("the pen always lifts after: {never}"));
        }
        // Letters that lift before the same ones share a line.
        let mut alike: BTreeMap<BTreeSet<char>, Vec<char>> = BTreeMap::new();
        for (ch, to) in some {
            alike.entry(to).or_default().push(ch);
        }
        for (to, from) in alike {
            let (from, to) = (list(from), list(to));
            report.notes.push(format!(
                "the pen may lift between any of «{from}» and «{to}»"
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{hands, Face, Source};

    #[test]
    fn the_built_in_faces_have_no_faults() {
        std::thread::scope(|scope| {
            for face in [hands::cursive(), hands::chancery(), hands::bastarda()] {
                scope.spawn(move || {
                    let report = face.check();
                    assert!(report.faults.is_empty(), "{}: {report:#?}", face.name);
                });
            }
        });
    }
    #[test]
    fn a_join_that_misses_and_a_tall_letter_are_faults() {
        let face = "format = 1\nid = \"t\"\nname = \"T\"\nversion = \"1\"\nlicense = \"MIT\"\n[pen]\nx_height = 0.3\nbaseline = 0.76\nslant = 0.2\nhair = 0.03\n";
        let read = |face: &str, letters| {
            Face::read(&Source {
                face: ("face.toml", face),
                rules: ("rules.toml", ""),
                letters: &[("letters.txt", letters)],
            })
            .unwrap()
            .check()
        };
        let good =
            "letter а  width 1  entry 0,0.5  exit base\n form plain\n 0,0.5 0.3,1 0.5,0 0.8,0.1";
        let report = read(face, good);
        assert!(report.faults.is_empty(), "{report:?}");
        assert!(report.notes[0].starts_with("no small Ukrainian letters: б"));
        let report = read(
            &format!("{face}[joins]\nheights = true\n"),
            "letter б  width 1\n form tall\n 0,0 0.2,2.9",
        );
        assert!(
            report.faults[0].contains("«б» form tall is cut"),
            "{report:?}"
        );
        assert!(report
            .notes
            .iter()
            .any(|n| n == "the pen always lifts after: б"));
    }
}
