//! The shapes of the plain hand, read from `hands/cursive`.
//!
//! Units are x-heights: the baseline is 0, small letters reach 1, capitals about 1.85 and
//! descenders −0.9. Letters are written upright; the common slant is added later.
pub(super) mod signs;
use crate::{face, hands};
use std::{collections::HashMap, sync::OnceLock};

/// When a form is chosen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Mood {
    Any,
    /// A careful hand, or a digit on its own.
    Calm,
    /// A hurried hand, or a digit among others.
    Hurried,
}
/// How a letter lets go of the pen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Exit {
    /// Nothing joins on the right.
    Lift,
    /// From the baseline.
    Base,
    /// From near the x-height, as after «о» or «в».
    High,
}

/// How a letter takes the join from its left.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Entry {
    /// Starts afresh: capitals, digits, punctuation.
    Fresh,
    Middle,
    /// Begins with a hook on the baseline, as «л», «м», «я».
    Low,
    /// Frames and shading: upright, and still at the edges of the cell.
    Grid,
}

#[derive(Clone)]
pub(super) struct Letter {
    pub width: f32,
    pub entry: Entry,
    pub exit: Exit,
    pub forms: Vec<Form>,
    /// Dots, breves and crossbars, written after the word.
    pub marks: Vec<Vec<Node>>,
}
impl Letter {
    /// Whether the first stroke starts well under the x-height, as in «е» and «s».
    pub fn begins_low(&self) -> bool {
        self.forms[0].strokes[0][0].at[1] < 0.7
    }
}
#[derive(Clone)]
pub(super) struct Form {
    pub mood: Mood,
    pub lead: Vec<Node>,
    pub smooth: bool,
    pub strokes: Vec<Vec<Node>>,
    pub leave: Option<[f32; 2]>,
    pub low: Option<[f32; 2]>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Node {
    pub at: [f32; 2],
    pub sharp: bool,
}

fn stroke(nodes: &face::Stroke) -> Vec<Node> {
    let node = |n: &face::Node| Node {
        at: [n.x, n.y],
        sharp: n.sharp,
    };
    nodes.iter().map(node).collect()
}
fn form(form: &face::Form) -> Form {
    Form {
        mood: match form.mood {
            face::Mood::Any => Mood::Any,
            face::Mood::Careful => Mood::Calm,
            face::Mood::Hurried => Mood::Hurried,
        },
        lead: stroke(&form.lead),
        smooth: form.smooth,
        strokes: form.strokes.iter().map(stroke).collect(),
        leave: form.leave,
        low: form.low,
    }
}
fn letter_of(letter: &face::Letter) -> Letter {
    Letter {
        width: letter.width,
        entry: match letter.entry {
            face::Entry::Fresh => Entry::Fresh,
            face::Entry::Low => Entry::Low,
            face::Entry::Middle | face::Entry::At(..) => Entry::Middle,
        },
        exit: match letter.exit {
            face::Exit::Lift => Exit::Lift,
            face::Exit::Base => Exit::Base,
            face::Exit::High => Exit::High,
        },
        forms: letter.forms.iter().map(form).collect(),
        marks: letter.marks.iter().map(stroke).collect(),
    }
}

pub(super) fn letter(ch: char) -> Option<&'static Letter> {
    all().get(&ch)
}
pub(super) fn all() -> &'static HashMap<char, Letter> {
    static ALL: OnceLock<HashMap<char, Letter>> = OnceLock::new();
    ALL.get_or_init(|| {
        let letters = &hands::cursive().letters;
        let mut all = letters
            .iter()
            .map(|(&ch, letter)| (ch, letter_of(letter)))
            .collect();
        signs::add(&mut all);
        all
    })
}
