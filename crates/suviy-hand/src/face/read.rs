//! Reads a face from its files and refuses anything the engine could not write.
use super::{dividers::Divider, ink::Ink, tails::Tail};
use super::{Choice, Entry, Exit, Face, Form, Letter, Mood, Node, Stroke, Swirl};
use serde::Deserialize;
use std::{collections::HashMap, fmt, ops::RangeInclusive};

/// The only version of the format so far.
const FORMAT: u32 = 1;
const LARGEST_FILE: usize = 1 << 20;
const MOST_LETTERS: usize = 4096;
const MOST_FORMS: usize = 16;
const MOST_TAILS: usize = 64;
const MOST_POINTS: usize = 512;
/// How far a point may lie from the letter's origin, in x-heights.
const FARTHEST: f32 = 12.;

/// The text of a face's files, each with the name to use in messages.
pub struct Source<'a> {
    pub face: (&'a str, &'a str),
    pub rules: (&'a str, &'a str),
    pub letters: &'a [(&'a str, &'a str)],
}
/// What is wrong with a face, and where.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Error {
    pub file: String,
    pub line: Option<usize>,
    pub message: String,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "{}:{line}: {}", self.file, self.message),
            None => write!(f, "{}: {}", self.file, self.message),
        }
    }
}
impl std::error::Error for Error {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Passport {
    format: u32,
    id: String,
    name: String,
    // Facts for people and catalogues; the engine only insists on a licence.
    #[serde(rename = "version")]
    _version: String,
    license: String,
    #[serde(default, rename = "source")]
    _source: String,
    pen: Pen,
    #[serde(default)]
    variation: Variation,
    #[serde(default)]
    ink: Ink,
    #[serde(default)]
    hurry: Hurry,
    #[serde(default)]
    marks: Marks,
    #[serde(default)]
    joins: Joins,
    accents: Option<Accents>,
}
/// Where accents sit on the letters they are put on.
#[derive(Deserialize, Clone, Copy)]
#[serde(deny_unknown_fields)]
struct Accents {
    /// As a share of the letter's width.
    at: f32,
    small: f32,
    capital: f32,
    /// How much of its height a capital keeps under an accent.
    crouch: f32,
}
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pen {
    pub x_height: f32,
    pub baseline: f32,
    pub slant: f32,
    pub hair: f32,
    #[serde(default)]
    pub spacing: f32,
    /// The gap between words, if the face sets its own.
    pub space: Option<f32>,
    pub(super) nib: Option<Nib>,
}
/// A broad edge, which makes a stroke wide by its direction.
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Nib {
    /// In degrees from the line of writing.
    pub angle: f32,
    /// What a stroke straight across the edge adds to a hairline.
    pub width: f32,
}
#[derive(Deserialize, Default, Debug)]
#[serde(deny_unknown_fields, default)]
pub(super) struct Variation {
    pub stray: f32,
    /// How much a letter as a whole differs from its form, from 0 to 1.
    pub shape: f32,
    pub weight: f32,
}
#[derive(Deserialize, Default, Debug)]
#[serde(deny_unknown_fields, default)]
pub(super) struct Hurry {
    pub slant: f32,
    pub lower: f32,
}
#[derive(Deserialize, Debug, Default)]
#[serde(deny_unknown_fields, default)]
pub(super) struct Joins {
    /// Room for the line from the top of a round letter down into a hook. Without it the pen
    /// lifts there.
    pub sag: Option<f32>,
    /// Whether every letter hands the pen over at heights all of them share, instead of
    /// reaching for the next one's own ink.
    pub heights: bool,
}
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Marks {
    pub small: f32,
    pub capital: f32,
}
impl Default for Marks {
    /// Nothing floats unless the face says from where.
    fn default() -> Self {
        Self {
            small: FARTHEST,
            capital: FARTHEST,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct Rules {
    class: HashMap<String, String>,
    choose: Vec<Rule>,
    tail: Vec<Tail>,
    divider: Vec<Divider>,
    sweeps: Sweeps,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    letters: String,
    near: Option<String>,
    form: String,
}
#[derive(Deserialize, Default, Debug)]
#[serde(deny_unknown_fields, default)]
pub(super) struct Sweeps {
    modest: Option<Level>,
    rich: Option<Level>,
    grand: Option<Level>,
}
impl Sweeps {
    pub fn any(&self) -> bool {
        [&self.modest, &self.rich, &self.grand]
            .iter()
            .any(|l| l.is_some())
    }
    pub fn level(&self, swirl: Swirl) -> Option<&Level> {
        match swirl {
            Swirl::None => None,
            Swirl::Modest => self.modest.as_ref(),
            Swirl::Rich | Swirl::Opening => self.rich.as_ref(),
            Swirl::Grand | Swirl::GrandOpening => self.grand.as_ref(),
        }
    }
}
/// How the sweeps of one level look.
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Level {
    /// How long the pen takes over such a letter.
    pub seconds: f64,
    /// Whether a sweep may make a small loop on its way.
    #[serde(default)]
    pub loops: bool,
    /// How far the bar of «Г» waves on.
    pub bar: Option<f32>,
    #[serde(default)]
    pub hangs: bool,
    pub room: Room,
    pub top: Shape,
    pub right: Shape,
    pub below: Shape,
    pub paired: Shape,
    pub opening: Option<Opening>,
}
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Room {
    pub above: f32,
    pub below: f32,
    pub opening: Option<f32>,
}
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Opening {
    pub below: Shape,
    pub paired: Shape,
}
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Shape {
    pub radius: f32,
    /// How far it runs, and how far it rises, before it turns.
    pub lead: f32,
    pub rise: f32,
    pub turns: f32,
}

fn toml<'a, T: Deserialize<'a>>((file, text): (&str, &'a str)) -> Result<T, Error> {
    let error = |line, message| Error {
        file: file.into(),
        line,
        message,
    };
    if text.len() > LARGEST_FILE {
        return Err(error(None, "the file is too large".into()));
    }
    toml::from_str(text).map_err(|e| {
        let line = e.span().map(|s| 1 + text[..s.start].matches('\n').count());
        error(line, e.message().into())
    })
}
pub(super) fn within(value: f32, range: RangeInclusive<f32>, what: &str) -> Result<(), String> {
    if range.contains(&value) {
        return Ok(());
    }
    let (from, to) = range.into_inner();
    Err(format!("{what} is {value}, expected {from} to {to}"))
}

/// Letters written out, or those of a `@class`.
fn class(text: String, classes: &HashMap<String, String>) -> Result<String, String> {
    match text.strip_prefix('@') {
        Some(name) if !name.is_empty() => classes
            .get(name)
            .cloned()
            .ok_or_else(|| format!("there is no class «{name}»")),
        _ => Ok(text),
    }
}

impl Face {
    pub fn read(source: &Source) -> Result<Self, Error> {
        let passport: Passport = toml(source.face)?;
        let rules: Rules = toml(source.rules)?;
        let whole = |file: &str, message: String| Error {
            file: file.into(),
            line: None,
            message,
        };
        check_passport(&passport).map_err(|m| whole(source.face.0, m))?;
        check_sweeps(&rules.sweeps).map_err(|m| whole(source.rules.0, m))?;
        let mut face = Self {
            id: passport.id,
            name: passport.name,
            pen: passport.pen,
            variation: passport.variation,
            ink: passport.ink,
            hurry: passport.hurry,
            marks: passport.marks,
            joins: passport.joins,
            letters: HashMap::new(),
            after: HashMap::new(),
            choices: Vec::new(),
            sweeps: rules.sweeps,
            tails: Vec::new(),
            dividers: Vec::new(),
        };
        let at = |file: &str, (line, message)| Error {
            file: file.into(),
            line: Some(line),
            message,
        };
        // Accents wait for the letters of every file, whatever the files' order.
        let mut accented = Vec::new();
        for &(file, text) in source.letters {
            let waiting = face.read_letters(text, passport.accents);
            accented.push((file, waiting.map_err(|e| at(file, e))?));
        }
        for (file, waiting) in accented {
            for Accented {
                line,
                accent,
                made,
                bases,
            } in waiting
            {
                face.accented(&accent, &made, &bases)
                    .map_err(|m| at(file, (line, m)))?;
            }
        }
        if face.letters.is_empty() {
            return Err(whole(source.face.0, "the face has no letters".into()));
        }
        face.check_joins().map_err(|m| whole(source.face.0, m))?;
        if face.joins.heights {
            crate::cursive::signs::add(&mut face.letters, &face.pen);
        }
        for rule in rules.choose {
            let choice = face
                .choice(rule, &rules.class)
                .map_err(|m| whole(source.rules.0, m))?;
            face.choices.push(choice);
        }
        for tail in rules.tail {
            let tail = face
                .tail(tail, &rules.class)
                .map_err(|m| whole(source.rules.0, m))?;
            face.tails.push(tail);
        }
        for divider in rules.divider {
            face.divider(divider)
                .map_err(|m| whole(source.rules.0, m))?;
        }
        Ok(face)
    }
    /// Refuses what the face's way of joining would silently leave out.
    fn check_joins(&self) -> Result<(), String> {
        let heights = self.joins.heights;
        if heights && (self.pen.nib.is_some() || self.sweeps.any() || !self.after.is_empty()) {
            return Err("a face that joins at set heights has no nib, sweeps or «after»".into());
        }
        let foreign = |l: &Letter| {
            let of_form = |f: &Form| {
                f.mood != Mood::Any
                    || !f.lead.is_empty()
                    || f.smooth
                    || f.leave.is_some()
                    || f.low.is_some()
            };
            if heights {
                matches!(l.entry, Entry::At(..)) || l.forms.iter().any(|f| f.exit != l.exit)
            } else {
                l.entry == Entry::Middle || !l.marks.is_empty() || l.forms.iter().any(of_form)
            }
        };
        let mut letters: Vec<_> = self.letters.iter().collect();
        letters.sort_by_key(|(ch, _)| **ch);
        match letters.into_iter().find(|(_, l)| foreign(l)) {
            Some((ch, _)) if heights => Err(format!(
                "«{ch}» has a place to enter or an exit of a form, which need joins without heights"
            )),
            Some((ch, _)) => Err(format!("«{ch}» needs joins with heights")),
            None => Ok(()),
        }
    }
    fn divider(&mut self, divider: Divider) -> Result<(), String> {
        let wrong = |m: String| format!("divider «{}»: {m}", divider.name);
        if self.joins.heights {
            return Err(wrong("a face that joins at set heights has none".into()));
        }
        if self.dividers.len() == MOST_TAILS {
            return Err(format!("more than {MOST_TAILS} dividers"));
        }
        if self.dividers.iter().any(|d| d.name == divider.name) {
            return Err(wrong("it is here twice".into()));
        }
        within(divider.weight, 0.001..=1000., "the weight").map_err(wrong)?;
        divider.check().map_err(wrong)?;
        self.dividers.push(divider);
        Ok(())
    }
    fn tail(&self, mut tail: Tail, classes: &HashMap<String, String>) -> Result<Tail, String> {
        let name = tail.name.clone();
        let wrong = |m: String| format!("tail «{name}»: {m}");
        if self.joins.heights {
            return Err(wrong(
                "a face that joins at set heights has no tails".into(),
            ));
        }
        if self.tails.len() == MOST_TAILS {
            return Err(format!("more than {MOST_TAILS} tails"));
        }
        if self.tails.iter().any(|t| t.name == name) {
            return Err(wrong("it is here twice".into()));
        }
        within(tail.weight, 0.001..=1000., "the weight").map_err(wrong)?;
        tail.check().map_err(wrong)?;
        tail.letters = class(tail.letters, classes).map_err(wrong)?;
        for ch in tail.letters.chars() {
            match self.letters.get(&ch) {
                None => return Err(wrong(format!("«{ch}» is missing"))),
                Some(letter) if !Tail::fits(letter) => {
                    return Err(wrong(format!("the pen always lifts after «{ch}»")))
                }
                _ => {}
            }
        }
        Ok(tail)
    }
    fn choice(&self, rule: Rule, classes: &HashMap<String, String>) -> Result<Choice, String> {
        let set = |text| class(text, classes);
        let letters = set(rule.letters)?;
        for ch in letters.chars() {
            let letter = self.letters.get(&ch);
            let letter = letter.ok_or_else(|| format!("a rule names «{ch}», which is missing"))?;
            if !letter.forms.iter().any(|f| f.name == rule.form) {
                return Err(format!("«{ch}» has no form «{}»", rule.form));
            }
        }
        Ok(Choice {
            letters,
            near: rule.near.map(set).transpose()?,
            form: rule.form,
        })
    }
    fn read_letters(
        &mut self,
        text: &str,
        accents: Option<Accents>,
    ) -> Result<Vec<Accented>, (usize, String)> {
        let mut waiting = Vec::new();
        if text.len() > LARGEST_FILE {
            return Err((1, "the file is too large".into()));
        }
        let mut open: Option<Draft> = None;
        let mut accent: Option<Accent> = None;
        for (i, line) in text.lines().enumerate() {
            let line = line.trim();
            let at = i + 1;
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(rest) = line.strip_prefix("letter ") {
                if let Some(draft) = open.take() {
                    self.close(draft)?;
                }
                accent = None;
                open = Some(Draft::new(rest, at, self.pen.spacing).map_err(|m| (at, m))?);
                continue;
            }
            if let Some(rest) = line.strip_prefix("accent ") {
                if let Some(draft) = open.take() {
                    self.close(draft)?;
                }
                let places = accents.ok_or((at, "face.toml has no [accents]".into()))?;
                accent = Some(Accent::new(rest, places).map_err(|m| (at, m))?);
                continue;
            }
            if let Some(accent) = &mut accent {
                match line.split_once(" from ") {
                    Some((made, bases)) => {
                        waiting.push(Accented {
                            line: at,
                            accent: accent.clone(),
                            made: made.trim().into(),
                            bases: bases.trim().into(),
                        });
                        Ok(())
                    }
                    None => points(&mut accent.strokes, line, self.pen.hair),
                }
                .map_err(|m| (at, m))?;
                continue;
            }
            let Some(draft) = &mut open else {
                return Err((at, "expected «letter»".into()));
            };
            match line.strip_prefix("form ") {
                Some(rest) => draft.form(rest),
                None if line == "marks" => draft.marks(),
                None => draft.points(line, self.pen.hair),
            }
            .map_err(|m| (at, m))?;
        }
        if let Some(draft) = open {
            self.close(draft)?;
        }
        Ok(waiting)
    }
    fn close(&mut self, draft: Draft) -> Result<(), (usize, String)> {
        let Draft {
            names,
            after,
            line,
            letter,
            ..
        } = draft;
        for ch in names {
            self.put(ch, after, letter.clone()).map_err(|m| (line, m))?;
        }
        Ok(())
    }
    fn put(&mut self, ch: char, after: Option<char>, mut letter: Letter) -> Result<(), String> {
        check_letter(&letter).map_err(|m| format!("«{ch}»: {m}"))?;
        if ch.is_uppercase() {
            letter.sweeps = super::sweeps::reach_left(&letter);
        }
        let taken = match after {
            Some(before) => self.after.insert((ch, before), letter).is_some(),
            None => self.letters.insert(ch, letter).is_some(),
        };
        if taken {
            return Err(format!("«{ch}» is here twice"));
        }
        if self.letters.len() + self.after.len() > MOST_LETTERS {
            return Err("too many letters".into());
        }
        Ok(())
    }
    /// `áéí from aei`
    fn accented(&mut self, accent: &Accent, made: &str, bases: &str) -> Result<(), String> {
        if made.chars().count() != bases.chars().count() {
            return Err("each accented letter needs one to be made from".into());
        }
        for (ch, base) in made.chars().zip(bases.chars()) {
            let letter = self.letters.get(&base);
            let letter = letter.ok_or_else(|| format!("the face has no «{base}»"))?;
            self.put(ch, None, accent.on(letter, base.is_uppercase()))?;
        }
        Ok(())
    }
}

/// A line of accented letters, until all plain ones are read.
struct Accented {
    line: usize,
    accent: Accent,
    made: String,
    bases: String,
}
/// A mark that makes one letter into another.
#[derive(Clone)]
struct Accent {
    /// Over the letter, not through it or under it.
    above: bool,
    places: Accents,
    strokes: Vec<Stroke>,
}
impl Accent {
    /// `acute  above`
    fn new(text: &str, places: Accents) -> Result<Self, String> {
        let words: Vec<_> = text.split_whitespace().collect();
        let above = match words[..] {
            [_, "above"] => true,
            [_, "through"] => false,
            _ => return Err("an accent has a name and lies above or through".into()),
        };
        Ok(Self {
            above,
            places,
            strokes: vec![Stroke::new()],
        })
    }
    fn on(&self, base: &Letter, tall: bool) -> Letter {
        let mut letter = base.clone();
        let Accents {
            at,
            small,
            capital,
            crouch,
        } = self.places;
        if tall && self.above {
            let forms = letter.forms.iter_mut();
            let nodes = forms
                .flat_map(|f| f.strokes.iter_mut().chain([&mut f.lead]).flatten())
                .chain(letter.marks.iter_mut().flatten());
            for node in nodes.filter(|n| n.y > 0.) {
                node.y *= crouch;
            }
            for form in &mut letter.forms {
                for at in [&mut form.leave, &mut form.low].into_iter().flatten() {
                    at[1] *= crouch;
                }
            }
        }
        if letter.dot.is_some() {
            letter.marks.clear();
        }
        let x = base.width * letter.dot.unwrap_or(at);
        let y = if tall { capital } else { small };
        letter.marks.extend(self.strokes.iter().map(|stroke| {
            let moved = stroke.iter().map(|n| Node {
                x: x + n.x,
                y: if self.above { y + n.y } else { n.y },
                ..*n
            });
            moved.collect()
        }));
        letter
    }
}

/// A letter while its lines are being read.
struct Draft {
    /// Characters written alike, such as «а» and `a`.
    names: Vec<char>,
    /// Whether the points now belong to the marks.
    marking: bool,
    after: Option<char>,
    line: usize,
    letter: Letter,
}
fn number(text: &str) -> Result<f32, String> {
    let value: f32 = text.parse().map_err(|_| format!("«{text}» is no number"))?;
    if value.is_finite() {
        Ok(value)
    } else {
        Err(format!("«{text}» is no number"))
    }
}
fn single(text: Option<&str>) -> Result<char, String> {
    let mut chars = text.unwrap_or_default().chars();
    match (chars.next(), chars.next()) {
        (Some(ch), None) => Ok(ch),
        _ => Err("expected one character".into()),
    }
}
/// `0.5,0.66`
fn place(text: Option<&str>) -> Result<[f32; 2], String> {
    let (x, y) = text
        .and_then(|t| t.split_once(','))
        .ok_or("expected a place x,y")?;
    let at = [number(x)?, number(y)?];
    for value in at {
        within(value, -FARTHEST..=FARTHEST, "a place")?;
    }
    Ok(at)
}
fn exit(text: Option<&str>) -> Result<Exit, String> {
    match text {
        Some("lift") => Ok(Exit::Lift),
        Some("base") => Ok(Exit::Base),
        Some("high") => Ok(Exit::High),
        _ => Err("an exit is lift, base or high".into()),
    }
}
impl Draft {
    /// `а  width 0.88  entry 0.03,0.5  exit base`
    fn new(text: &str, line: usize, spacing: f32) -> Result<Self, String> {
        let mut words = text.split_whitespace().peekable();
        let mut names = vec![single(words.next())?];
        while let Some(ch) = words.peek().and_then(|w| single(Some(w)).ok()) {
            names.push(ch);
            words.next();
        }
        let mut after = None;
        let mut width = None;
        let mut letter = Letter {
            entry: Entry::Fresh,
            width: 0.,
            exit: Exit::Lift,
            forms: Vec::new(),
            marks: Vec::new(),
            dot: None,
            sweeps: [false; 2],
        };
        while let Some(word) = words.next() {
            match word {
                "after" => after = Some(single(words.next())?),
                "width" => width = Some(number(words.next().unwrap_or_default())?),
                "exit" => letter.exit = exit(words.next())?,
                "dot" => letter.dot = Some(number(words.next().unwrap_or_default())?),
                "entry" => {
                    letter.entry = match words.next() {
                        Some("low") => Entry::Low,
                        Some("middle") => Entry::Middle,
                        Some(at) => {
                            let (x, y) =
                                at.split_once(',').ok_or("an entry is x,y, middle or low")?;
                            Entry::At(number(x)?, number(y)?)
                        }
                        None => return Err("an entry is x,y, middle or low".into()),
                    }
                }
                _ => return Err(format!("unknown word «{word}»")),
            }
        }
        letter.width = width.ok_or("the letter has no width")? + spacing;
        Ok(Self {
            names,
            marking: false,
            after,
            line,
            letter,
        })
    }
    /// `up  weight 40  exit lift`
    fn form(&mut self, text: &str) -> Result<(), String> {
        let mut words = text.split_whitespace();
        let name = words.next().ok_or("the form has no name")?;
        let mut form = Form::new(name, self.letter.exit, vec![Stroke::new()]);
        while let Some(word) = words.next() {
            match word {
                "weight" => form.weight = number(words.next().unwrap_or_default())?,
                "exit" => form.exit = exit(words.next())?,
                "careful" => form.mood = Mood::Careful,
                "hurried" => form.mood = Mood::Hurried,
                "smooth" => form.smooth = true,
                "leave" => form.leave = Some(place(words.next())?),
                "low" => form.low = Some(place(words.next())?),
                _ => return Err(format!("unknown word «{word}»")),
            }
        }
        within(form.weight, 0.001..=1000., "the weight")?;
        if self.letter.forms.iter().any(|f| f.name == form.name) {
            return Err(format!("form «{name}» is here twice"));
        }
        if self.letter.forms.len() == MOST_FORMS {
            return Err(format!("more than {MOST_FORMS} forms"));
        }
        self.letter.forms.push(form);
        self.marking = false;
        Ok(())
    }
    fn marks(&mut self) -> Result<(), String> {
        if !self.letter.marks.is_empty() {
            return Err("the marks are here twice".into());
        }
        self.letter.marks.push(Stroke::new());
        self.marking = true;
        Ok(())
    }
    /// Points of the form or of the marks. `[…]` holds a lead-in.
    fn points(&mut self, text: &str, hair: f32) -> Result<(), String> {
        if self.marking {
            return points(&mut self.letter.marks, text, hair);
        }
        let form = self.letter.forms.last_mut().ok_or("expected «form»")?;
        let Some(rest) = text.strip_prefix('[') else {
            return points(&mut form.strokes, text, hair);
        };
        let (lead, rest) = rest.split_once(']').ok_or("a lead-in ends with ]")?;
        if !form.lead.is_empty() || !form.strokes[0].is_empty() {
            return Err("a lead-in comes first".into());
        }
        let mut strokes = vec![Stroke::new()];
        points(&mut strokes, lead, hair)?;
        if strokes.len() > 1 {
            return Err("a lead-in is one stroke".into());
        }
        form.lead = strokes.remove(0);
        points(&mut form.strokes, rest, hair)
    }
}
/// Adds `0.5,0.66 0.56,1! 0.55,0.98,0.15 ; 0.1,1.6,0.1` to the last of `strokes`.
fn points(strokes: &mut Vec<Stroke>, text: &str, hair: f32) -> Result<(), String> {
    for word in text.split_whitespace() {
        if word == ";" {
            strokes.push(Stroke::new());
            continue;
        }
        let plain = word.strip_suffix('!');
        let mut values = plain.unwrap_or(word).split(',').map(number);
        let mut next = || values.next().transpose();
        let (Some(x), Some(y), w, None) = (next()?, next()?, next()?, next()?) else {
            return Err(format!("«{word}» is not x,y or x,y,width"));
        };
        for value in [x, y] {
            within(value, -FARTHEST..=FARTHEST, "a point")?;
        }
        let w = w.unwrap_or(hair);
        within(w, 0.001..=2., "a stroke's width")?;
        let sharp = plain.is_some();
        let stroke = strokes.last_mut().ok_or("expected a stroke")?;
        stroke.push(Node { x, y, w, sharp });
    }
    if strokes.iter().map(Vec::len).sum::<usize>() > MOST_POINTS {
        return Err(format!("more than {MOST_POINTS} points"));
    }
    Ok(())
}

fn check_passport(p: &Passport) -> Result<(), String> {
    if p.format != FORMAT {
        return Err(format!("format {} is unknown, expected {FORMAT}", p.format));
    }
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if p.id.is_empty() || p.id.len() > 64 || !p.id.chars().all(plain) {
        return Err("an id is made of a–z, 0–9 and -".into());
    }
    if p.name.trim().is_empty() || p.license.trim().is_empty() {
        return Err("a face needs a name and a license".into());
    }
    within(p.pen.x_height, 0.05..=0.8, "x_height")?;
    within(p.pen.baseline, 0.2..=1.2, "baseline")?;
    within(p.pen.slant, -1. ..=1., "slant")?;
    within(p.pen.hair, 0.001..=0.5, "hair")?;
    within(p.pen.spacing, -0.5..=1., "spacing")?;
    within(p.pen.space.unwrap_or(0.5), 0.05..=4., "space")?;
    if let Some(nib) = &p.pen.nib {
        within(nib.angle, -90. ..=90., "nib.angle")?;
        within(nib.width, 0. ..=1., "nib.width")?;
    }
    within(p.variation.stray, 0. ..=0.2, "stray")?;
    within(p.variation.shape, 0. ..=1., "shape")?;
    within(p.variation.weight, 0. ..=0.5, "weight")?;
    p.ink.check()?;
    within(p.hurry.slant, -1. ..=1., "hurry.slant")?;
    within(p.hurry.lower, 0. ..=0.6, "hurry.lower")?;
    if let Some(a) = p.accents {
        within(a.at, 0. ..=1., "accents.at")?;
        within(a.small, 0. ..=FARTHEST, "accents.small")?;
        within(a.capital, 0. ..=FARTHEST, "accents.capital")?;
        within(a.crouch, 0.2..=1., "accents.crouch")?;
    }
    if let Some(sag) = p.joins.sag {
        within(sag, 0. ..=1., "joins.sag")?;
    }
    within(p.marks.small, 0. ..=FARTHEST, "marks.small")?;
    within(p.marks.capital, 0. ..=FARTHEST, "marks.capital")
}
fn check_sweeps(sweeps: &Sweeps) -> Result<(), String> {
    for level in [&sweeps.modest, &sweeps.rich, &sweeps.grand] {
        let Some(level) = level else { continue };
        within(level.seconds as f32, 0.05..=5., "seconds")?;
        within(level.bar.unwrap_or(0.), 0. ..=4., "bar")?;
        let Room {
            above,
            below,
            opening,
        } = level.room;
        for room in [above, below, opening.unwrap_or(above)] {
            within(room, 0. ..=6., "room")?;
        }
        let opening = level.opening.iter().flat_map(|o| [&o.below, &o.paired]);
        let shapes = [&level.top, &level.right, &level.below, &level.paired];
        for shape in shapes.into_iter().chain(opening) {
            within(shape.radius, 0.05..=3., "radius")?;
            within(shape.lead, 0. ..=5., "lead")?;
            within(shape.rise, 0. ..=3., "rise")?;
            within(shape.turns, 0.4..=4., "turns")?;
        }
    }
    Ok(())
}
fn check_letter(letter: &Letter) -> Result<(), String> {
    within(letter.width, 0.02..=8., "the width")?;
    if let Entry::At(x, y) = letter.entry {
        within(x, -2. ..=4., "the entry's x")?;
        within(y, -2. ..=4., "the entry's y")?;
    }
    if letter.forms.is_empty() {
        return Err("the letter has no form".into());
    }
    if letter.marks.iter().any(Vec::is_empty) {
        return Err("the marks have an empty stroke".into());
    }
    within(letter.dot.unwrap_or(0.5), 0. ..=1., "the dot's place")?;
    for form in &letter.forms {
        let name = &form.name;
        if form.strokes.iter().any(Vec::is_empty) {
            return Err(format!("form «{name}» has an empty stroke"));
        }
        let leaving = &form.strokes[super::Hand::leaving(&form.strokes)];
        if form.exit != Exit::Lift && leaving.len() < 2 {
            return Err(format!("form «{name}» leaves from a single point"));
        }
        // The join replaces the first three points of a hook and lands on the fourth.
        // A form with a lead-in keeps its hook there.
        if letter.entry == Entry::Low && form.lead.is_empty() && form.strokes[0].len() < 5 {
            return Err(format!("form «{name}» is too short for a low entry"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FACE: &str = "format = 1\nid = \"test\"\nname = \"Test\"\nversion = \"1\"\nlicense = \"MIT\"\n[pen]\nx_height = 0.3\nbaseline = 0.76\nslant = 0.2\nhair = 0.03\n[marks]\nsmall = 1.25\ncapital = 2.8\n";
    const LETTERS: &str = "letter о  width 0.7  entry 0,0.5  exit base\n  form round\n    0,0 0.3,1,0.1 0.6,0.2\nletter н  width 0.7\n  form plain\n    0,1 0,0\n    ; 0.4,1 0.4,0";

    fn read(face: &str, rules: &str, letters: &str) -> Result<Face, String> {
        Face::read(&Source {
            face: ("face.toml", face),
            rules: ("rules.toml", rules),
            letters: &[("letters.txt", letters)],
        })
        .map_err(|e| e.to_string())
    }
    #[test]
    fn a_small_face_writes() {
        let face = read(FACE, "", LETTERS).unwrap();
        assert!(face.has('о') && !face.has('x'));
        let chars = ['о', 'н'];
        for style in [0., 1.].map(|speed| crate::Style { nib: 0., speed }) {
            for flourishes in [
                super::super::Flourishes::Off,
                super::super::Flourishes::Grand,
            ] {
                let context = face.context(&chars, 0).flourished(&chars, 0, flourishes);
                assert_eq!(face.render('о', context, 1, 40., style).len(), 1);
                assert!(face
                    .connection(&chars, 0, context, (1, style), (2, style), 40.)
                    .is_some());
            }
        }
    }
    #[test]
    fn a_tail_ends_a_word_and_nothing_else() {
        let rules = "[[tail]]\nname = \"long\"\nletters = \"о\"\nlength = [1, 2]\nrise = 1.5\n";
        let [bare, tailed] = ["", rules].map(|rules| read(FACE, rules, LETTERS).unwrap());
        let style = crate::Style::default();
        let join = |face: &Face, text: &str, seed: u32| {
            let chars: Vec<char> = text.chars().collect();
            let context = face.context(&chars, 0);
            face.connection(&chars, 0, context, (seed, style), (2, style), 40.)
        };
        let body = |face: &Face| {
            let layers = face.render('о', Default::default(), 1, 40., style);
            format!("{layers:?}")
        };
        assert_eq!(body(&bare), body(&tailed));
        for text in ["о", "оо", "он", "о."] {
            let [a, b] = [&bare, &tailed].map(|face| format!("{:?}", join(face, text, 1)));
            assert_eq!(a, b, "{text}");
        }
        let width = |face: &Face, seed| join(face, "о ", seed).unwrap().width;
        let widths: Vec<_> = (0..20).map(|seed| width(&tailed, seed)).collect();
        assert!(widths.iter().all(|&w| w > width(&bare, 1) + 8));
        // Every writing draws its own.
        assert!(widths.iter().max().unwrap() - widths.iter().min().unwrap() > 5);
    }
    #[test]
    fn a_worn_line_stays_near_the_clean_one() {
        let ink = "[ink]\ncontrast = 0.4\ntaper = 0.3\ntremor = 0.02\nrough = 0.2\npale = 0.5\n";
        let clean = read(FACE, "", LETTERS).unwrap();
        let worn = read(&format!("{FACE}{ink}"), "", LETTERS).unwrap();
        let style = crate::Style::default();
        for ch in ['о', 'н'] {
            let [a, b] = [&clean, &worn].map(|f| f.render(ch, Default::default(), 3, 100., style));
            assert!(a[0].tone.is_none());
            let tone = b[0].tone.unwrap();
            let shares: Vec<_> = (0..400)
                .map(|i| tone.at((i % 20) as f32 * 3., (i / 20) as f32 * 3.))
                .collect();
            assert!(shares.iter().all(|s| (0.49..=1.).contains(s)));
            assert!(shares.iter().any(|&s| s < 0.75) && shares.iter().any(|&s| s > 0.8));
            for (s, t) in a[0].strokes.iter().zip(&b[0].strokes) {
                assert_eq!(s.len(), t.len());
                for ((p, _), (q, w)) in s.iter().zip(t) {
                    let [x, y] = [0, 1].map(|i| (p[i] - a[0].origin[i]) - (q[i] - b[0].origin[i]));
                    // Two hundredths of an x-height of 30 pixels.
                    assert!(x.hypot(y) < 0.7 && *w > 0.);
                }
            }
        }
        assert!(read(&format!("{FACE}[ink]\npale = 2\n"), "", LETTERS).is_err());
    }
    #[test]
    fn a_line_with_only_a_mark_is_an_ornament() {
        let rules = "[[divider]]\nname = \"line\"\nmark = \"---\"\nwidth = [6, 9]\n\
            [[divider]]\nname = \"fir\"\nmark = \"***\"\nwidth = 7\nrows = [6, 9]\nnarrow = 0.1\njoined = true\n";
        let face = read(FACE, rules, LETTERS).unwrap();
        let written = |line: &str| -> Vec<usize> {
            let chars: Vec<char> = line.chars().collect();
            let layers = (0..chars.len()).map(|at| {
                let context = face.context(&chars, at);
                face.render(chars[at], context, 5, 40., crate::Style::default())
                    .len()
            });
            layers.collect()
        };
        assert_eq!(written("---"), [0, 0, 1]);
        assert_eq!(written("  *** "), [0, 0, 0, 0, 1, 0]);
        // Anything else on the line, and it is plain text again.
        for line in ["--", "----", "--- о", "**-", "***.", ""] {
            assert!(!face.divides(&line.chars().collect::<Vec<_>>()), "{line}");
        }
        // The ornament starts where its line does, whatever character carries it.
        let chars = ['-'; 3];
        let context = face.context(&chars, 2);
        let line = &face.render('-', context, 5, 40., crate::Style::default())[0];
        let left = 2. * face.advance('-', context).unwrap() * 40. - line.origin[0];
        assert!(left.abs() < 12., "{left}");
        assert!(line.width > 60);
    }
    #[test]
    fn every_kind_of_ornament_can_be_drawn() {
        for more in [
            "rows = 16\ngap = 2\nnarrow = 0\njoined = true",
            "rows = 3\nnarrow = 2\npieces = 16",
            "waves = 24\nswell = 1\ndip = [-2, 2]",
            "loops = 16\nsize = 1.5\ncurl = [-4, 4]\nradius = 2\npress = 2",
        ] {
            let rules =
                format!("[[divider]]\nname = \"a\"\nmark = \"~~~\"\nwidth = [0.5, 24]\n{more}");
            let face = read(FACE, &rules, LETTERS).unwrap();
            for seed in 0..50 {
                let drawn = face.dividers[0].strokes(seed, 0.03);
                let mut points = drawn.iter().flatten().flatten();
                assert!(points.all(|v| v.is_finite()), "{more}");
            }
        }
        for (mark, more) in [
            ("--", "width = 3"),
            ("- -", "width = 3"),
            ("ооо", "width = 3"),
            ("---", ""),
            ("---", "width = 99"),
            ("---", "width = 3\nrows = 0"),
            ("---", "width = 3\nstars = 5"),
        ] {
            let rules = format!("[[divider]]\nname = \"a\"\nmark = \"{mark}\"\n{more}");
            assert!(read(FACE, &rules, LETTERS).is_err(), "{mark} {more}");
        }
    }
    #[test]
    fn every_kind_of_tail_can_be_drawn() {
        for more in [
            "waves = 6\nswell = 1",
            "loop = 1.5\nloop_at = 0.95",
            "loop = -1.5\nloop_at = 0.05",
            "back = 8\ndepth = 3\ncurl = -4\nradius = 2",
            "rise = [-4, 4]\nbend = 6\ndip = [-2, 2]\ncurl = [-4, 4]\npress = 2\ntip = 0.001",
        ] {
            let rules =
                format!("[[tail]]\nname = \"a\"\nletters = \"о\"\nlength = [0.05, 6]\n{more}");
            let face = read(FACE, &rules, LETTERS).unwrap();
            for seed in 0..50 {
                let drawn = face.tails[0].stroke(seed, 1.2, 0.03);
                assert!(drawn.len() > 5, "{more}");
                assert!(drawn
                    .iter()
                    .all(|n| n.x.is_finite() && n.y.is_finite() && n.w > 0.));
            }
        }
    }
    #[test]
    fn a_tail_that_could_never_be_written_is_refused() {
        let tail = |letters: &str, more: &str| {
            let rules = format!("[[tail]]\nname = \"a\"\nletters = \"{letters}\"\n{more}");
            read(FACE, &rules, LETTERS).map(|_| ())
        };
        assert_eq!(tail("о", "length = 1"), Ok(()));
        for (letters, more) in [
            ("н", "length = 1"),
            ("ж", "length = 1"),
            ("@none", "length = 1"),
            ("о", "rise = 1"),
            ("о", "length = [2, 1]"),
            ("о", "length = 90"),
            ("о", "length = 1\ncurl = nan"),
            ("о", "length = 1\nweight = 0"),
            ("о", "length = 1\nspiral = 1"),
            (
                "о",
                "length = 1\n[[tail]]\nname = \"a\"\nletters = \"о\"\nlength = 1",
            ),
        ] {
            assert!(tail(letters, more).is_err(), "{letters} {more}");
        }
    }
    #[test]
    fn a_new_form_takes_only_its_own_share() {
        let form =
            |name: &str, weight: u32| format!("  form {name}  weight {weight}\n    0,0 1,1\n");
        let written = |forms: &[(&str, u32)]| -> Vec<String> {
            let forms: String = forms.iter().map(|&(n, w)| form(n, w)).collect();
            let face = read(FACE, "", &format!("letter о  width 1\n{forms}")).unwrap();
            let letter = &face.letters[&'о'];
            (0..4000u32)
                .map(|i| {
                    let seed = i.wrapping_mul(0x85eb_ca6b) ^ 'о' as u32;
                    let form = face.choose('о', letter, Default::default(), seed);
                    letter.forms[form].name.clone()
                })
                .collect()
        };
        let before = written(&[("round", 2), ("open", 1)]);
        // Its place among the others does not matter either.
        let after = written(&[("late", 1), ("open", 1), ("round", 2)]);
        for (old, new) in before.iter().zip(&after) {
            assert!(new == old || new == "late", "{old} became {new}");
        }
        for (name, share) in [("round", 0.5), ("open", 0.25), ("late", 0.25)] {
            let count = after.iter().filter(|n| *n == name).count() as f32 / 4000.;
            assert!((count - share).abs() < 0.04, "{name}: {count}");
        }
    }
    #[test]
    fn accents_sit_on_the_letters_they_are_put_on() {
        let places = "[accents]\nat = 0.5\nsmall = 1.3\ncapital = 1.6\ncrouch = 0.5\n";
        let letters = "letter i  width 1  dot 0.4\n  form a\n    0,1 0,0\n  marks\n    0.4,1.5\n\
            letter E É  width 2\n  form a\n    [0,2] 0,1 0,-1\n\
            accent acute  above\n  0.1,0.2 0,0\n  íÈ from iE\n\
            accent tail  through\n  0,0 0,-0.3\n  Ę from E";
        let source = Source {
            face: (
                "face.toml",
                &format!("{FACE}{places}[joins]\nheights = true\n"),
            ),
            rules: ("rules.toml", ""),
            letters: &[("letters.txt", letters)],
        };
        let face = Face::read(&source).unwrap();
        let at = |s: &Stroke| s.iter().map(|n| [n.x, n.y]).collect::<Vec<_>>();
        let marks = |ch| face.letters[&ch].marks.iter().map(at).collect::<Vec<_>>();
        // The dot gives way.
        assert_eq!(marks('í'), [[[0.5, 1.5], [0.4, 1.3]]]);
        assert_eq!(marks('i'), [[[0.4, 1.5]]]);
        assert_eq!(marks('È'), [[[1.1, 1.8000001], [1., 1.6]]]);
        assert_eq!(marks('Ę'), [[[1., 0.], [1., -0.3]]]);
        // A capital crouches under an accent, but not over a tail.
        let form = |ch| &face.letters[&ch].forms[0];
        assert_eq!(at(&form('È').strokes[0]), [[0., 0.5], [0., -1.]]);
        assert_eq!(at(&form('È').lead), [[0., 1.]]);
        assert_eq!(at(&form('Ę').strokes[0]), at(&form('É').strokes[0]));
        let without = format!("{FACE}{places}");
        let error = read(&without, "", letters).unwrap_err();
        assert!(error.contains("needs joins with heights"), "{error}");
    }
    #[test]
    fn mistakes_name_their_place() {
        for (rules, letters, message) in [
            ("", "letter о  width x", "letters.txt:1: «x» is no number"),
            (
                "",
                "letter о  width 1\n  form a  leave 1",
                "letters.txt:2: expected a place x,y",
            ),
            (
                "",
                "letter о  width 1\n  form a\n    [0,0 1,1",
                "letters.txt:3: a lead-in ends with ]",
            ),
            (
                "",
                "letter о  width 1\n  form a\n    0,0\n  marks",
                "letters.txt:1: «о»: the marks have an empty stroke",
            ),
            (
                "",
                "accent acute  above",
                "letters.txt:1: face.toml has no [accents]",
            ),
            ("", "letter о", "letters.txt:1: the letter has no width"),
            (
                "",
                "\nletter о  width 1",
                "letters.txt:2: «о»: the letter has no form",
            ),
            (
                "",
                "letter о  width 1\n  form a\n    0,0 1",
                "letters.txt:3: «1» is not x,y or x,y,width",
            ),
            (
                "",
                "letter о  width 1\n  form a\n    0,99",
                "letters.txt:3: a point is 99, expected -12 to 12",
            ),
            (
                "",
                "letter о  width 1\n  form a\n    0,NaN",
                "letters.txt:3: «NaN» is no number",
            ),
            (
                "",
                "letter о  width 1  exit base\n  form a\n    0,0",
                "letters.txt:1: «о»: form «a» leaves from a single point",
            ),
            (
                "",
                "letter л  width 1  entry low\n  form a\n    0,0 1,1",
                "letters.txt:1: «л»: form «a» is too short for a low entry",
            ),
            (
                "",
                "letter о  width 1\n  form a\n    0,0 ;",
                "letters.txt:1: «о»: form «a» has an empty stroke",
            ),
            (
                "[[choose]]\nletters = \"о\"\nform = \"flat\"",
                LETTERS,
                "rules.toml: «о» has no form «flat»",
            ),
            (
                "[[choose]]\nletters = \"о\"\nnear = \"@tails\"\nform = \"round\"",
                LETTERS,
                "rules.toml: there is no class «tails»",
            ),
        ] {
            assert_eq!(read(FACE, rules, letters).unwrap_err(), message);
        }
        let twice = format!("{LETTERS}\n{LETTERS}");
        let error = read(FACE, "", &twice).unwrap_err();
        assert_eq!(error, "letters.txt:8: «о» is here twice");
        let newer = FACE.replace("format = 1", "format = 2");
        let error = read(&newer, "", LETTERS).unwrap_err();
        assert_eq!(error, "face.toml: format 2 is unknown, expected 1");
        let unknown = FACE.replace("hair", "hare");
        let error = read(&unknown, "", LETTERS).unwrap_err();
        assert!(
            error.starts_with("face.toml:10: unknown field `hare`"),
            "{error}"
        );
    }
}
