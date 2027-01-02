//! A handwriting face whose letters, rules and flourishes are data.
//!
//! Every point of a letter may have a pressure of its own. `docs/handwriting-format.md` describes
//! the files; a face carries no code, so one from a stranger is safe to open.
use crate::{
    cursive::{self, Join},
    hash, noise, Layer, Style, Writing,
};
use std::collections::HashMap;
mod dividers;
mod ink;
mod over;
mod read;
mod sweeps;
mod tails;
use dividers::Divider;
pub(crate) use ink::Coat;
use ink::Ink;
pub use ink::Tone;
pub use over::Over;
pub(crate) use read::Pen;
pub use read::{Error, Source};
use read::{Hurry, Joins, Marks, Nib, Sweeps, Variation};

/// A face, read and checked.
#[derive(Debug)]
pub struct Face {
    pub id: String,
    pub name: String,
    pub(crate) pen: Pen,
    variation: Variation,
    ink: Ink,
    hurry: Hurry,
    marks: Marks,
    joins: Joins,
    pub(crate) letters: HashMap<char, Letter>,
    /// Letters with a shape of their own after a certain other.
    after: HashMap<(char, char), Letter>,
    choices: Vec<Choice>,
    sweeps: Sweeps,
    /// How words may end.
    tails: Vec<tails::Tail>,
    dividers: Vec<Divider>,
}
/// Letters that take a form because of what stands before them.
#[derive(Debug)]
struct Choice {
    letters: String,
    /// Only with one of these among the two characters on the left.
    near: Option<String>,
    form: String,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Entry {
    /// Nothing joins from the left.
    Fresh,
    /// Joins arrive at a height the engine knows. Only the plain hand has them so far.
    Middle,
    /// Frames and shading: upright, and still at the edges of the cell.
    Grid,
    /// Begins with a hook on the baseline: «л», «м», «я».
    Low,
    At(f32, f32),
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Exit {
    Lift,
    Base,
    High,
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Node {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub sharp: bool,
}
pub(crate) type Stroke = Vec<Node>;
/// The pace a form belongs to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Mood {
    Any,
    /// A careful hand, or a digit on its own.
    Careful,
    /// A hurried hand, or a digit among others.
    Hurried,
}
#[derive(Clone, Debug)]
pub(crate) struct Form {
    name: String,
    /// Tells its lot from the other forms'. Comes from the name alone.
    salt: u32,
    /// How often a hand takes it, against the letter's other forms.
    weight: f32,
    exit: Exit,
    pub strokes: Vec<Stroke>,
    pub mood: Mood,
    /// Written before the first stroke only when nothing joins from the left.
    pub lead: Stroke,
    /// Whether a join flows on into the first point instead of turning there.
    pub smooth: bool,
    /// Where the join to the next letter leaves when it is not the last point.
    pub leave: Option<[f32; 2]>,
    /// Where a letter that joins from its top leaves for a low hook.
    pub low: Option<[f32; 2]>,
}
#[derive(Clone, Debug)]
pub(crate) struct Letter {
    pub entry: Entry,
    pub width: f32,
    pub exit: Exit,
    pub forms: Vec<Form>,
    /// Dots, breves and crossbars, written after the word.
    pub marks: Vec<Stroke>,
    /// Where the dot stands, as a share of the width. An accent takes its place.
    dot: Option<f32>,
    /// Whether spirals of this letter would reach out to the left, above and below.
    sweeps: [bool; 2],
}

impl Letter {
    /// A letter of one form that joins nothing.
    pub fn plain(width: f32, entry: Entry, strokes: Vec<Stroke>) -> Self {
        Self {
            entry,
            width,
            exit: Exit::Lift,
            forms: vec![Form::new("plain", Exit::Lift, strokes)],
            marks: Vec::new(),
            dot: None,
            sweeps: [false; 2],
        }
    }
    /// Whether the first stroke starts well under the x-height, as in «е» and «s».
    pub fn begins_low(&self) -> bool {
        self.forms[0].strokes[0][0].y < 0.7
    }
}
impl Form {
    /// FNV-1a.
    fn salt(name: &str) -> u32 {
        name.bytes().fold(0x811c_9dc5, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
        })
    }
    fn new(name: &str, exit: Exit, strokes: Vec<Stroke>) -> Self {
        Self {
            name: name.into(),
            salt: Self::salt(name),
            weight: 1.,
            exit,
            strokes,
            mood: Mood::Any,
            lead: Stroke::new(),
            smooth: false,
            leave: None,
            low: None,
        }
    }
}

/// What stands before a letter, as far as its shape cares.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct Context {
    /// The previous letter joins into this one.
    joined: bool,
    /// Where the pen comes in, for a face whose joins keep to set heights.
    join: Option<Join>,
    /// A digit that follows another digit.
    among: bool,
    /// The two characters on the left, the nearest first.
    before: [Option<char>; 2],
    swirl: Swirl,
    /// The line is an ornament, and this is a part of its mark.
    divider: Option<dividers::Place>,
}
/// How far a capital that begins a word may sweep out.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Flourishes {
    Off,
    #[default]
    Modest,
    Rich,
    Grand,
}
/// The sweeps a capital grows here.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
enum Swirl {
    #[default]
    None,
    Modest,
    Rich,
    /// Rich, with nothing on the left to run into.
    Opening,
    Grand,
    /// Grand, with nothing on the left to run into.
    GrandOpening,
}
impl Swirl {
    fn opens(self) -> bool {
        matches!(self, Self::Opening | Self::GrandOpening)
    }
}
impl Context {
    /// Lets a capital that begins a word sweep out. The first one in a row has the margin
    /// to itself.
    pub fn flourished(mut self, chars: &[char], at: usize, style: Flourishes) -> Self {
        let opening = at == 0;
        let inside = at.checked_sub(1).is_some_and(|i| {
            let previous = chars[i];
            previous.is_alphanumeric() || "’'ʼ-".contains(previous)
        });
        self.swirl = match style {
            _ if inside || !chars[at].is_uppercase() => Swirl::None,
            Flourishes::Off => Swirl::None,
            Flourishes::Modest => Swirl::Modest,
            Flourishes::Rich if opening => Swirl::Opening,
            Flourishes::Rich => Swirl::Rich,
            Flourishes::Grand if opening => Swirl::GrandOpening,
            Flourishes::Grand => Swirl::Grand,
        };
        self
    }
}

impl Context {
    /// Whether the previous letter joins into this one.
    pub fn joined(&self) -> bool {
        self.joined
    }
}

impl Face {
    /// What `chars[at]` has to know about the characters on its left.
    pub fn context(&self, chars: &[char], at: usize) -> Context {
        let divider = Divider::place(&self.dividers, chars, at);
        if divider.is_some() {
            return Context {
                divider,
                ..Context::default()
            };
        }
        let before = [1, 2].map(|back| at.checked_sub(back).map(|i| chars[i]));
        let previous = before[0].and_then(|c| self.letters.get(&c));
        if self.joins.heights {
            let join = previous
                .zip(self.letters.get(&chars[at]))
                .and_then(|(p, l)| cursive::join(p, l));
            let digit = |c: char| c.is_ascii_digit();
            return Context {
                joined: join.is_some(),
                join,
                among: digit(chars[at]) && before[0].is_some_and(digit),
                ..Context::default()
            };
        }
        let joined = match (previous, self.letters.get(&chars[at])) {
            (Some(p), Some(l)) => {
                p.exit != Exit::Lift
                    && l.entry != Entry::Fresh
                    // A line from the top of «о» down to the hook of «л» would make it an «а».
                    && (self.joins.sag.is_some() || !(p.exit == Exit::High && l.entry == Entry::Low))
            }
            _ => false,
        };
        Context {
            joined,
            before,
            ..Context::default()
        }
    }
    fn letter(&self, ch: char, context: Context) -> Option<&Letter> {
        let special = context.before[0].and_then(|before| self.after.get(&(ch, before)));
        special.or_else(|| self.letters.get(&ch))
    }
    /// Whether the whole line is a mark that this face writes as an ornament.
    pub fn divides(&self, line: &[char]) -> bool {
        let start = line.iter().position(|c| !c.is_whitespace());
        start.is_some_and(|at| Divider::place(&self.dividers, line, at).is_some())
    }
    pub fn has(&self, ch: char) -> bool {
        self.letters.contains_key(&ch)
    }
    /// Every character of the face, in the order of their codes.
    pub fn chars(&self) -> Vec<char> {
        let mut chars: Vec<_> = self.letters.keys().copied().collect();
        chars.sort_unstable();
        chars
    }
    /// The names of a letter's forms.
    pub fn forms(&self, ch: char) -> Vec<&str> {
        let forms = self.letters.get(&ch).map_or(&[][..], |l| &l.forms);
        forms.iter().map(|f| f.name.as_str()).collect()
    }
    /// Whether this is a frame or shading that has to meet its neighbours.
    pub fn fills_the_cell(&self, ch: char) -> bool {
        self.letters
            .get(&ch)
            .is_some_and(|l| l.entry == Entry::Grid)
    }
    /// Whether capitals can sweep out.
    pub fn flourishes(&self) -> bool {
        self.sweeps.any()
    }
    fn tone(&self, seed: u32, em: f32) -> Option<Tone> {
        (self.ink.pale > 0.).then_some(Tone {
            seed,
            unit: self.pen.x_height * em,
            coat: Coat::Fluid {
                pale: self.ink.pale,
            },
        })
    }
    /// The height of small letters in ems.
    pub fn x_height(&self) -> f32 {
        self.pen.x_height
    }
    /// From the top of the line to the foot of the letters, in ems.
    pub fn baseline(&self) -> f32 {
        self.pen.baseline
    }
    /// Room on the left, in x-heights: for a sweep, so that it never closes the gap between
    /// words, and for a line that comes down from the top of a round letter.
    fn bearing(&self, context: Context, letter: &Letter) -> f32 {
        let swirl = context.swirl;
        if context.joined && letter.entry == Entry::Low {
            let before = context.before[0].and_then(|c| self.letters.get(&c));
            if before.is_some_and(|l| l.exit == Exit::High) {
                return self.joins.sag.unwrap_or(0.);
            }
        }
        let Some(level) = self.sweeps.level(swirl) else {
            return 0.;
        };
        match letter.sweeps {
            [false, false] => 0.,
            _ if swirl.opens() => level.room.opening.unwrap_or(level.room.above),
            [true, _] => level.room.above,
            _ => level.room.below,
        }
    }
    /// The width of the letter's cell in ems.
    pub fn advance(&self, ch: char, context: Context) -> Option<f32> {
        if context.divider.is_some() {
            return Some(dividers::CELL * self.pen.x_height);
        }
        if matches!(ch, ' ' | '\u{a0}') {
            return self.pen.space.map(|space| space * self.pen.x_height);
        }
        let letter = self.letter(ch, context)?;
        Some((letter.width + self.bearing(context, letter)) * self.pen.x_height)
    }
    /// Which form this writing takes: the one a rule asks for, or one by weight.
    fn choose(&self, ch: char, letter: &Letter, context: Context, seed: u32) -> usize {
        let near = |set: &String| context.before.iter().flatten().any(|c| set.contains(*c));
        let ruled = self
            .choices
            .iter()
            .filter(|c| c.letters.contains(ch) && c.near.as_ref().is_none_or(near))
            .find_map(|c| letter.forms.iter().position(|f| f.name == c.form));
        ruled.unwrap_or_else(|| {
            draw_lots(letter.forms.iter().map(|f| (f.salt, f.weight)), seed).unwrap_or(0)
        })
    }
    /// The model form of a letter, slanted, in x-heights with `y` up.
    pub fn strokes(&self, ch: char) -> Option<Vec<Vec<[f32; 3]>>> {
        let lean = |[x, y, w]: [f32; 3]| [x + self.pen.slant * y, y, w];
        let strokes = &self.letters.get(&ch)?.forms[0].strokes;
        Some(
            strokes
                .iter()
                .map(|s| trace(s, 0).into_iter().map(lean).collect())
                .collect(),
        )
    }
    /// The form a writing takes.
    pub fn form(&self, ch: char, context: Context, seed: u32, style: Style) -> Option<&str> {
        let letter = self.letter(ch, context)?;
        let form = match self.by_heights(ch, context, seed, 1., style) {
            Some(hand) => hand.form,
            None => self.choose(ch, letter, context, seed),
        };
        Some(&letter.forms[form].name)
    }
    /// A letter on its own in the form with this number.
    pub fn render_form(
        &self,
        ch: char,
        form: usize,
        seed: u32,
        em: f32,
        style: Style,
    ) -> Vec<Writing> {
        if form >= self.forms(ch).len() {
            return Vec::new();
        }
        let context = Context::default();
        if let Some(mut hand) = self.by_heights(ch, context, seed, em, style) {
            hand.form = form;
            return hand.render(None);
        }
        let hand = Hand::new(self, ch, context, seed, em, style.speed);
        hand.map_or_else(Vec::new, |hand| Hand { form, ..hand }.render(ch))
    }
    fn by_heights(
        &self,
        ch: char,
        context: Context,
        seed: u32,
        em: f32,
        style: Style,
    ) -> Option<cursive::Hand<'_>> {
        let letter = self.letters.get(&ch).filter(|_| self.joins.heights)?;
        let among = context.among;
        Some(cursive::Hand::new(self, letter, among, seed, em, style))
    }
    /// Whether a join depends on how the next letter was written.
    pub fn reaches_for_ink(&self) -> bool {
        !self.joins.heights
    }
    /// Whether the settings can turn the pen to its broad edge.
    pub fn turns_the_nib(&self) -> bool {
        self.joins.heights
    }
    /// Every writing of every letter in each joining state, for a font file with a space of
    /// `space` ems. A font can hold only faces whose joins keep to set heights.
    pub fn font_source(&self, space: f32) -> Option<String> {
        self.joins
            .heights
            .then(|| cursive::font_source(self, space))
    }
    /// The letter's ink and, apart, the dots and breves written once the word is done.
    pub fn render(
        &self,
        ch: char,
        context: Context,
        seed: u32,
        em: f32,
        style: Style,
    ) -> Vec<Writing> {
        if let Some(place) = context.divider {
            return self.ornament(place, seed, em).into_iter().collect();
        }
        if let Some(hand) = self.by_heights(ch, context, seed, em, style) {
            return hand.render(context.join);
        }
        let hand = Hand::new(self, ch, context, seed, em, style.speed);
        hand.map_or_else(Vec::new, |hand| hand.render(ch))
    }
    /// The ornament a mark stands for. It belongs to the mark's last character, so it is
    /// written once the mark is whole.
    fn ornament(&self, place: dividers::Place, seed: u32, em: f32) -> Option<Writing> {
        let divider = Divider::choose(&self.dividers, place.first, seed)?;
        if !place.last {
            return None;
        }
        let unit = self.pen.x_height * em;
        let radius = 0.05 * unit;
        let back = f32::from(place.at) * dividers::CELL;
        let mut strokes = divider.strokes(seed, self.pen.hair);
        for (stroke, i) in strokes.iter_mut().zip(0..) {
            self.ink.wear(stroke, seed ^ hash(i), [true; 2]);
        }
        let long: f32 = strokes
            .iter()
            .flat_map(|s| s.windows(2))
            .map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]))
            .sum();
        let ink = |&[x, y, w]: &[f32; 3]| {
            let at = [(x - back) * unit, self.pen.baseline * em - y * unit];
            (at, (w * unit).max(1.05) / 2. / radius)
        };
        Writing::frame(
            strokes
                .iter()
                .map(|s| s.iter().map(ink).collect())
                .collect(),
            radius,
            |w| w * radius + 1.,
            None,
            Layer {
                advance: dividers::CELL * unit,
                seconds: f64::from((0.06 * long).clamp(0.4, 2.)),
                mark: false,
                connection: false,
            },
        )
        .map(|w| Writing {
            tone: self.tone(seed, em),
            ..w
        })
    }
    /// The stroke from `chars[at]` towards whatever follows it. It exists only once
    /// something does. `this` and `next` are the seed and the speed of the two writings: the
    /// line has to land on the letter as it was written, not on its model.
    pub fn connection(
        &self,
        chars: &[char],
        at: usize,
        context: Context,
        this: (u32, Style),
        next: (u32, Style),
        em: f32,
    ) -> Option<Writing> {
        let ch = *chars.get(at + 1)?;
        if context.divider.is_some() {
            return None;
        }
        if ch.is_whitespace() {
            let hand = Hand::new(self, chars[at], context, this.0, em, this.1.speed)?;
            if let Some(tail) = hand.tail(chars[at]) {
                let tail = hand.paint(vec![tail], false, true, [false, true])?;
                // A long way takes the pen longer than a join does.
                return Some(Writing {
                    seconds: 0.35,
                    ..tail
                });
            }
        }
        let after = self.context(chars, at + 1);
        if let Some(hand) = self.by_heights(chars[at], context, this.0, em, this.1) {
            return hand.connection(after.join?);
        }
        let hand = Hand::new(self, chars[at], context, this.0, em, this.1.speed)?;
        let next = Hand::new(self, ch, after, next.0, em, next.1.speed);
        let path = hand.connection(next.as_ref())?;
        hand.paint(vec![path], false, true, [false; 2])
    }
}

/// Which form a seed takes. Each form draws its own lot, so a new form takes only its share of
/// the letters already written and moves no other.
fn draw_lots(forms: impl Iterator<Item = (u32, f32)>, seed: u32) -> Option<usize> {
    let lots = forms.map(|(salt, weight)| {
        let even = (noise(seed ^ salt) + 1.) / 2.;
        -even.max(1e-9).ln() / weight
    });
    let first = lots.enumerate().min_by(|a, b| a.1.total_cmp(&b.1));
    first.map(|(at, _)| at)
}

fn node(x: f32, y: f32, w: f32) -> Node {
    Node {
        x,
        y,
        w,
        sharp: false,
    }
}

/// One writing of one letter.
struct Hand<'a> {
    face: &'a Face,
    letter: &'a Letter,
    form: usize,
    context: Context,
    seed: u32,
    em: f32,
    speed: f32,
}
impl<'a> Hand<'a> {
    fn new(
        face: &'a Face,
        ch: char,
        context: Context,
        seed: u32,
        em: f32,
        speed: f32,
    ) -> Option<Self> {
        let letter = face.letter(ch, context)?;
        Some(Self {
            face,
            letter,
            form: face.choose(ch, letter, context, seed),
            context,
            seed,
            em,
            speed,
        })
    }
    fn render(&self, ch: char) -> Vec<Writing> {
        let marks = &self.face.marks;
        let above = if ch.is_lowercase() {
            marks.small
        } else {
            marks.capital
        };
        let (marks, body): (Vec<_>, Vec<_>) = self
            .body()
            .into_iter()
            .partition(|s| s.iter().all(|n| n.y > above));
        let ink = |strokes: Vec<Stroke>| strokes.iter().map(|s| trace(s, 0)).collect::<Vec<_>>();
        let mut layers = Vec::new();
        let joins = [self.context.joined, self.exit() != Exit::Lift];
        layers.extend(self.paint(ink(body), false, false, joins.map(|j| !j)));
        if !marks.is_empty() {
            layers.extend(self.paint(ink(marks), true, false, [true; 2]));
        }
        layers
    }
    fn width(&self) -> f32 {
        self.letter.width + self.face.bearing(self.context, self.letter)
    }
    fn exit(&self) -> Exit {
        self.letter.forms[self.form].exit
    }
    /// The form as this hand wrote it: every point strays a little.
    fn strokes(&self) -> Vec<Stroke> {
        let bearing = self.face.bearing(self.context, self.letter);
        let mut salt = 0;
        let mut stray = |v: f32| {
            salt += 1;
            v + noise(self.seed ^ (salt * 7919)) * self.face.variation.stray * (1. + self.speed)
        };
        let mut strokes = self.letter.forms[self.form].strokes.clone();
        if let Some(level) = self.face.sweeps.level(self.context.swirl) {
            let opens = self.context.swirl.opens();
            let hair = self.face.pen.hair;
            sweeps::grow(self.letter, &mut strokes, level, opens, hair, self.seed);
        }
        strokes
            .iter()
            .map(|s| {
                s.iter()
                    .map(|n| {
                        let [x, y] = self.shaped(n.x, n.y);
                        Node {
                            x: stray(x) + bearing,
                            y: stray(y),
                            ..*n
                        }
                    })
                    .collect()
            })
            .collect()
    }
    /// Where a point of the form goes in this writing of it. The whole letter is wider or
    /// narrower, higher or lower, leans its own way, and its loops and tails are longer or
    /// shorter: points that only stray one by one leave every writing looking like a stamp.
    fn shaped(&self, x: f32, y: f32) -> [f32; 2] {
        let much = self.face.variation.shape;
        // Sweeps vary in their own way, and keep clear of the words around them.
        if much == 0. || self.face.sweeps.level(self.context.swirl).is_some() {
            return [x, y];
        }
        let own = |salt: u32| much * noise(self.seed ^ hash(salt));
        let [wide, high, lean, up, down] = [301, 302, 303, 304, 305].map(own);
        let wave = |salt: u32, along: f32| {
            let turn = std::f32::consts::PI * noise(self.seed ^ hash(salt));
            0.035 * much * (2.4 * along + turn).sin()
        };
        // The body, and then what goes above and below it.
        let body = y.clamp(0., 1.);
        let tall = (y - 1.).max(0.) * (1. + 0.2 * up);
        let deep = y.min(0.) * (1. + 0.2 * down);
        [
            // Long letters lean less, or their tops would run into the neighbours.
            x + 0.13 * wide * (x - self.letter.width / 2.)
                + 0.11 * lean * y / y.abs().max(1.)
                + wave(306, y),
            body * (1. + 0.12 * high) + tall + deep + wave(307, x) * body,
        ]
    }
    /// Which stroke lets the pen go to the right.
    fn leaving(strokes: &[Stroke]) -> usize {
        let end = |s: &Stroke| s.last().map_or(f32::MIN, |n| n.x);
        (0..strokes.len())
            .max_by(|&a, &b| end(&strokes[a]).total_cmp(&end(&strokes[b])))
            .unwrap_or(0)
    }
    /// The last stretch of an exit waits for the next character.
    fn held(&self, stroke: &Stroke) -> Node {
        let (a, b) = (stroke[stroke.len() - 2], stroke[stroke.len() - 1]);
        node(
            a.x + (b.x - a.x) * 0.35,
            a.y + (b.y - a.y) * 0.35,
            self.face.pen.hair,
        )
    }
    fn body(&self) -> Vec<Stroke> {
        let mut strokes = self.strokes();
        if self.exit() == Exit::Base {
            let at = Self::leaving(&strokes);
            let held = self.held(&strokes[at]);
            *strokes[at].last_mut().unwrap() = held;
        }
        if self.context.joined && self.letter.entry == Entry::Low {
            // The join itself makes the hook.
            strokes[0].drain(..3);
        }
        if let Some(height) = self.caught(&strokes) {
            let (a, b) = (strokes[0][0], strokes[0][1]);
            let t = (height - a.y) / (b.y - a.y);
            strokes[0][0] = node(a.x + (b.x - a.x) * t, height, a.w);
        }
        strokes
    }
    /// How high a letter that climbs into a loop, such as «в», begins after one that is left
    /// at the top, such as «о». Down to the foot of the loop and up again the pen would make a
    /// wedge, black with a broad edge and the same in every «ово».
    fn caught(&self, strokes: &[Stroke]) -> Option<f32> {
        let before = self.context.before[0].and_then(|c| self.face.letters.get(&c));
        let low = matches!(self.letter.entry, Entry::At(_, y) if y < 0.5);
        if !(self.context.joined && low && before.is_some_and(|l| l.exit == Exit::High)) {
            return None;
        }
        // The model tells: a writing of it may stray to either side of any limit.
        let model = self.letter.forms[self.form].strokes.first()?;
        let [a, b, c, ..] = model.as_slice() else {
            return None;
        };
        let climbs = a.y < 0.6 && b.y > 0.85 && c.y > 1.2 && b.x > a.x;
        let height = 0.8 + 0.08 * noise(self.seed ^ hash(311));
        climbs.then(|| height.min(strokes[0][1].y - 0.05))
    }
    /// How this writing leans: a point's shift for its height, and how low the hand lies.
    fn lean(&self) -> (f32, f32) {
        let Face { pen, hurry, .. } = self.face;
        (
            pen.slant + self.speed * hurry.slant,
            1. - self.speed * hurry.lower,
        )
    }
    /// The point of the `next` letter's own ink nearest to `x, y` of its model, as this
    /// hand's coordinates have it.
    fn landing(&self, next: &Hand, x: f32, y: f32) -> [f32; 2] {
        let body = next.body();
        let [x, y] = if next.letter.entry == Entry::Low {
            [body[0][0].x, body[0][0].y]
        } else {
            let far = |p: &[f32; 2]| (p[0] - x).hypot(p[1] - y);
            body.iter()
                .flat_map(|s| trace(s, 0))
                .map(|p| [p[0], p[1]])
                .min_by(|a, b| far(a).total_cmp(&far(b)))
                .unwrap_or([x, y])
        };
        let ((slant, low), (own, own_low)) = (next.lean(), self.lean());
        let height = y * low;
        [self.width() + x + (slant - own) * height, height / own_low]
    }
    /// How the pen runs on from the body when the word ends.
    fn tail(&self, ch: char) -> Option<Vec<[f32; 3]>> {
        let tails = &self.face.tails;
        let mut own = tails.iter().filter(|t| t.letters.contains(ch));
        let lots = own.clone().map(|t| (t.salt(), t.weight));
        let tail = own.nth(draw_lots(lots, self.seed)?)?;
        let strokes = self.strokes();
        let from = &strokes[Self::leaving(&strokes)];
        let end = match self.exit() {
            Exit::Lift => return None,
            Exit::Base => self.held(from),
            Exit::High => *from.last()?,
        };
        let mut path = vec![from[from.len() - 2], end];
        let slope = (end.y - path[0].y) / (end.x - path[0].x).max(0.05);
        let run = tail.stroke(self.seed, slope.clamp(-1.2, 1.2), self.face.pen.hair);
        path.extend(run.iter().map(|n| Node {
            x: end.x + n.x,
            y: end.y + n.y,
            ..*n
        }));
        Some(trace(&path, 1))
    }
    /// From where the body stops into `next`, or into the hairline that ends a word.
    fn connection(&self, next: Option<&Hand>) -> Option<Vec<[f32; 3]>> {
        let exit = self.exit();
        if exit == Exit::Lift {
            return None;
        }
        let strokes = self.strokes();
        let from = &strokes[Self::leaving(&strokes)];
        let last = *from.last().unwrap();
        let end = if exit == Exit::Base {
            self.held(from)
        } else {
            last
        };
        let mut path = vec![from[from.len() - 2], end];
        let width = self.width();
        let high = exit == Exit::High;
        let hair = self.face.pen.hair;
        match next.map(|n| (n, n.letter.entry)) {
            Some((n, Entry::At(x, y))) => {
                let body = n.body();
                let caught = n.caught(&n.strokes()).map(|_| body[0][0]);
                // Over the top into the crown of an oval rather than into its side.
                let to = if let Some(start) = caught {
                    let to = self.landing(n, start.x, start.y);
                    // It hangs a little between the two, and swings up into the loop.
                    path.push(node(
                        last.x + (to[0] - last.x) * 0.55,
                        last.y.min(to[1]) - 0.07,
                        hair,
                    ));
                    to
                } else if high && y == 0.5 {
                    self.landing(n, 0.24, 0.97)
                } else {
                    self.landing(n, x, y)
                };
                if !high {
                    let lift = if y > 0.8 { 0.04 } else { -0.04 };
                    path.push(node(
                        (last.x + to[0]) / 2. - 0.03,
                        last.y * 0.8 + to[1] * 0.2 + lift,
                        hair,
                    ));
                }
                path.push(node(to[0], to[1], hair));
            }
            Some((n, Entry::Low)) if !high || self.face.joins.sag.is_some() => {
                let foot = width + n.face.bearing(n.context, n.letter);
                if high {
                    // Clear of the round letter, or the two would close into an «а».
                    path.push(node(last.x + (foot - last.x) * 0.45, 0.55, hair));
                }
                path.push(node(foot - 0.10, 0.10, hair));
                path.push(node(foot - 0.01, 0.02, 0.05));
                let [x, y] = self.landing(n, 0., 0.);
                path.push(node(x, y, n.body()[0][0].w));
            }
            _ if high => path.push(node(last.x + 0.16, last.y + 0.08, hair)),
            _ => path.push(last),
        }
        Some(trace(&path, 1))
    }
    /// `free` tells whether nothing comes before the first stroke and nothing after the one
    /// that reaches furthest to the right.
    fn paint(
        &self,
        mut strokes: Vec<Vec<[f32; 3]>>,
        mark: bool,
        connection: bool,
        free: [bool; 2],
    ) -> Option<Writing> {
        let end = |s: &[[f32; 3]]| s.last().map_or(f32::MIN, |p| p[0]);
        let leaving =
            (0..strokes.len()).max_by(|&a, &b| end(&strokes[a]).total_cmp(&end(&strokes[b])));
        let part = u32::from(mark) * 64 + u32::from(connection) * 128;
        for (i, stroke) in strokes.iter_mut().enumerate() {
            let free = [i > 0 || free[0], Some(i) != leaving || free[1]];
            let seed = self.seed ^ hash(part + i as u32);
            self.face.ink.wear(stroke, seed, free);
        }
        let Face {
            pen,
            variation,
            sweeps,
            ..
        } = self.face;
        let unit = pen.x_height * self.em;
        // A hurried hand leans further and lies lower.
        let (slant, low) = self.lean();
        let weight = 1. + noise(self.seed ^ 71) * variation.weight;
        // A hairline thinner than a pixel would fade away on small text.
        let thick = |w: f32| (w * weight * unit).max(1.05);
        let radius = 0.05 * unit;
        let inked = strokes
            .iter()
            .map(|s| {
                let leaning: Vec<[f32; 3]> = s
                    .iter()
                    .map(|&[x, y, w]| [x + slant * (y * low), y * low, w])
                    .collect();
                let edge = pen.nib.as_ref().map(|nib| nib.widths(&leaning, pen.hair));
                leaning
                    .iter()
                    .enumerate()
                    .map(|(i, &[x, y, w])| {
                        let w = edge.as_ref().map_or(w, |edge| w.max(edge[i]));
                        (
                            [x * unit, pen.baseline * self.em - y * unit],
                            thick(w) / 2. / radius,
                        )
                    })
                    .collect()
            })
            .collect();
        Writing::frame(
            inked,
            radius,
            |w| w * radius + 1.,
            None,
            Layer {
                advance: self.width() * unit,
                seconds: match sweeps.level(self.context.swirl) {
                    _ if mark || connection => 0.18,
                    None => 0.65,
                    Some(level) => level.seconds,
                },
                mark,
                connection,
            },
        )
        .map(|w| Writing {
            tone: self.face.tone(self.seed ^ part, self.em),
            ..w
        })
    }
}

impl Nib {
    /// How wide a broad edge writes along a traced stroke: thin along itself, wide across.
    fn widths(&self, stroke: &[[f32; 3]], hair: f32) -> Vec<f32> {
        /// The edge turns with the hand, not at once.
        const EASE: usize = 4;
        let last = stroke.len() - 1;
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let raw: Vec<f32> = (0..=last)
            .map(|i| {
                let (a, b) = (stroke[i.saturating_sub(1)], stroke[(i + 1).min(last)]);
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let across = (dx * sin - dy * cos).abs() / dx.hypot(dy).max(1e-6);
                hair + self.width * across.powf(1.7)
            })
            .collect();
        (0..=last)
            .map(|i| {
                let near = &raw[i.saturating_sub(EASE)..=(i + EASE).min(last)];
                near.iter().sum::<f32>() / near.len() as f32
            })
            .collect()
    }
}

/// A centripetal Catmull–Rom curve through the nodes, leaving out the first `skip` spans.
fn trace(nodes: &[Node], skip: usize) -> Vec<[f32; 3]> {
    const STEPS: usize = 14;
    let mut out: Vec<[f32; 3]> = Vec::new();
    if let [n] = nodes {
        return vec![[n.x, n.y, n.w], [n.x + 0.005, n.y, n.w]];
    }
    let at = |n: &Node| [n.x, n.y];
    let mirror = |a: [f32; 2], b: [f32; 2]| [2. * a[0] - b[0], 2. * a[1] - b[1]];
    for i in skip..nodes.len() - 1 {
        let (n, m) = (&nodes[i], &nodes[i + 1]);
        let (b, c) = (at(n), at(m));
        let a = if i > 0 && !n.sharp {
            at(&nodes[i - 1])
        } else {
            mirror(b, c)
        };
        let d = if i + 2 < nodes.len() && !m.sharp {
            at(&nodes[i + 2])
        } else {
            mirror(c, b)
        };
        let knot = |p: [f32; 2], q: [f32; 2]| (q[0] - p[0]).hypot(q[1] - p[1]).sqrt().max(1e-3);
        let t1 = knot(a, b);
        let t2 = t1 + knot(b, c);
        let t3 = t2 + knot(c, d);
        let mix = |p: [f32; 2], q: [f32; 2], from: f32, to: f32, t: f32| -> [f32; 2] {
            let k = (t - from) / (to - from);
            [p[0] + (q[0] - p[0]) * k, p[1] + (q[1] - p[1]) * k]
        };
        for step in usize::from(!out.is_empty())..=STEPS {
            let share = step as f32 / STEPS as f32;
            let t = t1 + (t2 - t1) * share;
            let (p, q, r) = (
                mix(a, b, 0., t1, t),
                mix(b, c, t1, t2, t),
                mix(c, d, t2, t3, t),
            );
            let [x, y] = mix(mix(p, q, 0., t2, t), mix(q, r, t1, t3, t), t1, t2, t);
            let press = share * share * (3. - 2. * share);
            out.push([x, y, n.w + (m.w - n.w) * press]);
        }
    }
    out
}

/// A smooth curve through points `x, y, width`.
pub fn curve(points: &[[f32; 3]]) -> Vec<[f32; 3]> {
    let nodes: Vec<_> = points.iter().map(|p| node(p[0], p[1], p[2])).collect();
    trace(&nodes, 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hands::chancery as face;
    const SMALL: &str = "абвгґдеєжзиіїйклмнопрстуфхцчшщьюя";

    const LATIN: &str = "abcdefghijklmnopqrstuvwxyz";
    const OTHER: &str = "0123456789.,!?:;-–—()«»";

    /// From the top of «о» the pen goes into the loop of «в» without a way down to its foot.
    #[test]
    fn a_loop_after_a_round_letter_has_no_wedge() {
        for face in [crate::hands::bastarda(), face()] {
            let chars: Vec<char> = "ов".chars().collect();
            let lowest = |seed: u32| {
                let style = Style::default();
                let join = face
                    .connection(
                        &chars,
                        0,
                        Context::default(),
                        (seed, style),
                        (seed + 1, style),
                        100.,
                    )
                    .expect("they join");
                let foot = face.baseline() * 100.;
                let unit = face.x_height() * 100.;
                let points = crate::check::ink(&join).map(|(p, _)| (foot - p[1]) / unit);
                points.fold(f32::MAX, f32::min)
            };
            let low = (0..50).map(lowest).fold(f32::MAX, f32::min);
            assert!(low > 0.55, "{}: {low}", face.name);
        }
    }
    /// One form differs as a whole from one writing to the next, not only point by point.
    #[test]
    fn letters_are_no_stamps() {
        for face in [crate::hands::bastarda(), face()] {
            let height = |seed: u32| {
                let all = face.render_form('в', 0, seed, 100., Style::default());
                let ys = || all.iter().flat_map(crate::check::ink).map(|(p, _)| p[1]);
                ys().fold(f32::MIN, f32::max) - ys().fold(f32::MAX, f32::min)
            };
            let all: Vec<f32> = (0..60).map(height).collect();
            let most = all.iter().copied().fold(f32::MIN, f32::max);
            let least = all.iter().copied().fold(f32::MAX, f32::min);
            assert!(most / least > 1.12, "{}: {least} to {most}", face.name);
        }
    }
    #[test]
    fn every_character_is_written_in_every_context() {
        let all = [
            SMALL,
            LATIN,
            &SMALL.to_uppercase(),
            &LATIN.to_uppercase(),
            OTHER,
        ]
        .concat();
        for ch in all.chars() {
            assert!(face().has(ch), "{ch} is missing");
            assert!(face().advance(ch, Context::default()).unwrap() > 0.1);
            // Alone, joined, beside a long tail and in the shape made for «ст».
            for before in ["", "а", "р", "с"] {
                let mut chars: Vec<char> = before.chars().collect();
                chars.push(ch);
                let context = face().context(&chars, chars.len() - 1);
                for (seed, speed) in [(0, 0.), (1, 0.), (2, 1.)] {
                    let style = Style { nib: 0., speed };
                    let layers = face().render(ch, context, seed, 32., style);
                    assert!(!layers.is_empty(), "{before}{ch}");
                    assert!(layers.iter().all(|l| !l.strokes.is_empty()));
                }
            }
        }
    }
    #[test]
    fn joins_begin_on_the_letter_they_leave() {
        for set in [SMALL, LATIN] {
            for (a, b) in set.chars().flat_map(|a| set.chars().map(move |b| (a, b))) {
                let chars = [a, b];
                let mut hand = Hand::new(face(), a, face().context(&chars, 0), 7, 48., 0.).unwrap();
                for form in 0..hand.letter.forms.len() {
                    hand.form = form;
                    let next = Hand::new(face(), b, face().context(&chars, 1), 8, 48., 0.);
                    let Some(path) = hand.connection(next.as_ref()) else {
                        continue;
                    };
                    let start = path[0];
                    let near = hand
                        .body()
                        .iter()
                        .flat_map(|s| trace(s, 0))
                        .map(|p| (p[0] - start[0]).hypot(p[1] - start[1]))
                        .fold(f32::MAX, f32::min);
                    assert!(near < 0.02, "{a}{b} form {form} starts {near} away");
                    assert!(path.iter().all(|p| p.iter().all(|v| v.is_finite())));
                }
            }
        }
    }
    /// Ink of a layer from the corner of its letter's cell.
    fn ink(writing: &Writing) -> impl Iterator<Item = ([f32; 2], f32)> + '_ {
        let [x, y] = writing.origin;
        writing
            .strokes
            .iter()
            .flatten()
            .map(move |&(p, w)| ([p[0] - x, p[1] - y], w * writing.radius))
    }
    #[test]
    fn joins_reach_the_next_letter_as_it_was_written() {
        for (face, always) in [(face(), false), (crate::hands::bastarda(), true)] {
            for set in [SMALL, LATIN] {
                for (a, b) in set.chars().flat_map(|a| set.chars().map(move |b| (a, b))) {
                    let chars = [a, b];
                    let [from, to] = [0, 1].map(|at| face.context(&chars, at));
                    for (i, speeds) in [(1, [0., 0.]), (2, [0., 1.]), (3, [1., 0.])] {
                        let styles = speeds.map(|speed| Style { nib: 0., speed });
                        let (this, next) = ((i * 97, styles[0]), (i * 89 + 5, styles[1]));
                        let em = 48.;
                        let join = face.connection(&chars, 0, from, this, next, em);
                        let Some(join) = join.filter(|_| to.joined) else {
                            assert!(!always, "{} «{a}{b}» never joins", face.name);
                            continue;
                        };
                        let &(end, w) = join.strokes[0].last().unwrap();
                        let end = [
                            end[0] - join.origin[0] - join.advance,
                            end[1] - join.origin[1],
                        ];
                        let gap = face
                            .render(b, to, next.0, em, next.1)
                            .iter()
                            .flat_map(|l| ink(l).collect::<Vec<_>>())
                            .map(|(p, r)| {
                                (p[0] - end[0]).hypot(p[1] - end[1]) - r - w * join.radius
                            })
                            .fold(f32::MAX, f32::min);
                        assert!(gap < 0.5, "{} «{a}{b}» {i}: {gap} px short", face.name);
                    }
                }
            }
        }
    }
    #[test]
    fn every_form_takes_a_join_where_its_letter_does() {
        for ch in [SMALL, LATIN].concat().chars() {
            let letter = face().letters.get(&ch).unwrap();
            for (i, Form { strokes, .. }) in letter.forms.iter().enumerate() {
                match letter.entry {
                    Entry::At(x, y) => {
                        let near = strokes
                            .iter()
                            .flat_map(|s| trace(s, 0))
                            .map(|p| (p[0] - x).hypot(p[1] - y))
                            .fold(f32::MAX, f32::min);
                        assert!(near < 0.14, "{ch} form {i} is {near} from its join");
                    }
                    // The join replaces this hook, whichever form follows it.
                    Entry::Low => {
                        for (a, b) in strokes[0].iter().zip(&letter.forms[0].strokes[0]).take(4) {
                            assert_eq!([a.x, a.y, a.w], [b.x, b.y, b.w], "{ch} form {i}");
                        }
                    }
                    Entry::Fresh | Entry::Middle | Entry::Grid => {}
                }
            }
        }
    }
    #[test]
    fn frequent_letters_come_in_several_forms() {
        for ch in "оеиінтрвсклмп".chars() {
            let count = face().letters.get(&ch).unwrap().forms.len();
            let mut seen = vec![false; count];
            for seed in 0..200 {
                seen[Hand::new(face(), ch, Context::default(), seed, 48., 0.)
                    .unwrap()
                    .form] = true;
            }
            assert!(count > 1 && (ch == 'р' || seen.iter().all(|&s| s)), "{ch}");
        }
    }
    #[test]
    fn a_round_letter_runs_down_into_a_hook_beside_it() {
        let sag = face().joins.sag.unwrap();
        for (word, room) in [("ол", sag), ("вя", sag), ("ел", 0.), ("он", 0.)] {
            let chars: Vec<char> = word.chars().collect();
            let context = face().context(&chars, 1);
            assert!(context.joined, "{word}");
            let hand = Hand::new(face(), chars[0], face().context(&chars, 0), 5, 48., 0.).unwrap();
            let next = Hand::new(face(), chars[1], context, 6, 48., 0.).unwrap();
            let bearing = face().bearing(context, next.letter);
            assert!(
                (bearing - room).abs() < 1e-6,
                "{word} stands {bearing} away"
            );
            let end = *hand.connection(Some(&next)).unwrap().last().unwrap();
            if room > 0. {
                assert!(end[1] < 0.4, "{word} stops at {}", end[1]);
            }
        }
    }
    #[test]
    fn every_small_letter_joins_the_next_and_varies() {
        for ch in [SMALL, LATIN].concat().chars() {
            let forms = &face().letters.get(&ch).unwrap().forms;
            assert!(forms.len() > 1, "{ch} has one form");
            assert!(
                forms.iter().any(|f| f.exit != Exit::Lift),
                "{ch} never joins"
            );
        }
    }
    #[test]
    fn capitals_grow_spirals_only_where_a_word_begins() {
        let of = |text: &str, at: usize, style| {
            let chars: Vec<char> = text.chars().collect();
            face()
                .context(&chars, at)
                .flourished(&chars, at, style)
                .swirl
        };
        assert_eq!(of("Або", 0, Flourishes::Modest), Swirl::Modest);
        assert_eq!(of("Або", 0, Flourishes::Rich), Swirl::Opening);
        assert_eq!(of("і Або", 2, Flourishes::Rich), Swirl::Rich);
        assert_eq!(of("Або", 0, Flourishes::Off), Swirl::None);
        assert_eq!(of("або", 0, Flourishes::Rich), Swirl::None);
        assert_eq!(of("АБО", 1, Flourishes::Rich), Swirl::None);
    }
    #[test]
    fn spirals_stay_near_the_letter_and_leave_its_exit_alone() {
        let mut grown = 0;
        let all = [SMALL, LATIN].concat().to_uppercase();
        for (ch, seed) in all.chars().flat_map(|c| (0..24).map(move |s| (c, s))) {
            let plain = Hand::new(face(), ch, Context::default(), seed, 48., 0.).unwrap();
            for swirl in [
                Swirl::Modest,
                Swirl::Rich,
                Swirl::Opening,
                Swirl::Grand,
                Swirl::GrandOpening,
            ] {
                let mut hand = Hand::new(face(), ch, Context::default(), seed, 48., 0.).unwrap();
                hand.context.swirl = swirl;
                let strokes = hand.strokes();
                let count = |s: &[Stroke]| s.iter().map(Vec::len).sum::<usize>();
                grown += usize::from(count(&strokes) != count(&plain.strokes()));
                for [x, y, _] in strokes.iter().flat_map(|s| trace(s, 0)) {
                    let x = x - face().bearing(hand.context, hand.letter);
                    // Between the tails of the line above and the capitals of the one below.
                    assert!((-3.0..3.8).contains(&y), "{ch} {seed} {swirl:?} y {y}");
                    assert!((-4.5..4.5).contains(&x), "{ch} {seed} {swirl:?} x {x}");
                    // Inside a line a sweep may only pass over the word before or under it.
                    let opening = matches!(swirl, Swirl::Opening | Swirl::GrandOpening);
                    let clear = opening || !(-0.1..0.8).contains(&y) || x > -1.;
                    assert!(
                        clear,
                        "{ch} {seed} {swirl:?} runs into the word before at {x},{y}"
                    );
                }
                if plain.exit() == Exit::Base {
                    let model = &hand.letter.forms[hand.form].strokes;
                    let mut swept = model.clone();
                    let level = face().sweeps.level(swirl).unwrap();
                    let hair = face().pen.hair;
                    sweeps::grow(hand.letter, &mut swept, level, swirl.opens(), hair, seed);
                    let end = |s: &[Stroke]| *s[Hand::leaving(s)].last().unwrap();
                    let (a, b) = (end(model), end(&swept));
                    assert_eq!([a.x, a.y], [b.x, b.y], "{ch} {seed} {swirl:?} exit moved");
                }
            }
        }
        assert!(grown > 4800, "only {grown} capitals changed");
    }
    #[test]
    fn no_two_sweeps_are_alike() {
        let ends: Vec<[f32; 2]> = (0..40)
            .map(|seed| {
                let mut hand = Hand::new(face(), 'Л', Context::default(), seed, 48., 0.).unwrap();
                hand.context.swirl = Swirl::Grand;
                let strokes = hand.strokes();
                let far = |s: &&Stroke| s.iter().map(|n| n.x).fold(9., f32::min);
                let swept = strokes
                    .iter()
                    .min_by(|a, b| far(a).total_cmp(&far(b)))
                    .unwrap();
                [swept.last().unwrap().x, swept.last().unwrap().y]
            })
            .collect();
        for (i, a) in ends.iter().enumerate() {
            for b in &ends[..i] {
                assert!((a[0] - b[0]).hypot(a[1] - b[1]) > 0.005, "{a:?} twice");
            }
        }
        let xs = ends.iter().map(|e| e[0]);
        assert!(xs.clone().fold(-9., f32::max) - xs.fold(9., f32::min) > 1.);
    }
    #[test]
    fn a_letter_ignores_what_follows_it() {
        let all: Vec<char> = "Щастя, дзвони й сузір’я".chars().collect();
        for at in 0..all.len() {
            assert_eq!(face().context(&all, at), face().context(&all[..=at], at));
        }
    }
    #[test]
    fn long_tails_make_room_for_each_other() {
        let chars: Vec<char> = "ру".chars().collect();
        let hand = Hand::new(face(), 'у', face().context(&chars, 1), 3, 48., 0.).unwrap();
        assert_eq!(hand.letter.forms[hand.form].name, "short");
        assert_eq!(
            Hand::new(face(), 'у', Context::default(), 3, 48., 0.)
                .unwrap()
                .form,
            0
        );
    }
}
