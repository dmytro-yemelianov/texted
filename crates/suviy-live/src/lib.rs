//! Living handwriting for any program: a form filled in a browser, a letter, an animation.
//!
//! [`Live`] holds a text and how it is written. It gives a [`Page`]: the pen's strokes with
//! their pressure, place and time. The page turns into an SVG path, whole or as far as the
//! pen has come. Letters keep their shape while others are typed or erased around them, and
//! the same seed always gives the same page.
//!
//! Lengths are in the caller's own unit: millimetres of a form, points or pixels. The page
//! begins at the top left corner, with `y` down. Places in a text count characters.
mod abi;
mod arm;
mod grain;
#[cfg(not(target_arch = "wasm32"))]
pub mod hands;
mod ink;
mod layout;
mod movement;
mod real;
mod slips;
mod time;
pub use ink::{Page, Part, Row, Shape, Stroke};
pub use movement::movement;
pub use real::{trace, Real, Written};
use serde::Deserialize;
pub use slips::Mend;
use std::{ops::Range, sync::Arc};
pub use suviy_hand::{signs::Style, Face, Over, Paper, Source, Tool};

/// The hands that come with the engine, as `Options::hand` names them.
pub const HANDS: [&str; 3] = ["cursive", "chancery", "bastarda"];
/// Longer texts belong to an editor.
pub const LONGEST: usize = 20_000;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Flourishes {
    #[default]
    Off,
    Modest,
    Rich,
    Grand,
}
/// How the text is written.
#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Options {
    /// One of [`HANDS`], or "own" for the face given to [`Live::set_face`].
    pub hand: String,
    /// The size of the letters: the height of their line without a gap.
    pub size: f32,
    /// From one line to the next, such as between the rules of a form.
    pub line: Option<f32>,
    /// Where lines wrap.
    pub width: Option<f32>,
    /// Lines below this are left out; see [`Page::rest`].
    pub height: Option<f32>,
    pub align: Align,
    /// The width of a box, for forms with one letter in each.
    pub cell: Option<f32>,
    /// Writes smaller, down to 60 %, until the text fits `width` and `height`.
    pub fit: bool,
    /// From a careful hand, 0, to a hurried one, 1.
    pub speed: f32,
    /// How far the pen turns to its broad edge, from 0 to 1.
    pub nib: f32,
    pub flourishes: Flourishes,
    /// What the hand writes with; `pen` is the one its face was made with.
    pub tool: Tool,
    /// What is printed under the text. It sets how far apart lines are, unless `line` does.
    pub paper: Paper,
    /// How far lines, words and gaps stray from a ruler, from 0 to 1.
    pub life: f32,
    /// The share of words with a slip of the pen: a letter skipped, doubled or swapped. Like
    /// the next ones it changes what is written, never the text.
    pub typos: f32,
    /// The share of words that are misspelt.
    pub mistakes: f32,
    /// The share of words begun twice, repeated, or left out and put in above the line.
    pub doubts: f32,
    /// How many typos and mistakes the writer sees and puts right, from 0 to 1.
    pub mended: f32,
    pub mend: Mend,
    pub seed: u32,
    /// `#rrggbb`, for [`Live::svg`].
    pub color: String,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            hand: HANDS[0].into(),
            size: 24.,
            line: None,
            width: None,
            height: None,
            align: Align::Start,
            cell: None,
            fit: false,
            speed: 0.2,
            nib: 0.,
            flourishes: Flourishes::Off,
            tool: Tool::Pen,
            paper: Paper::Plain,
            life: 0.5,
            typos: 0.,
            mistakes: 0.,
            doubts: 0.,
            mended: 0.8,
            mend: Mend::Any,
            seed: 1,
            color: "#1f2a5a".into(),
        }
    }
}
impl Options {
    fn check(&self, own: bool) -> Result<(), String> {
        let length = |name: &str, value: Option<f32>| match value {
            Some(v) if !(v.is_finite() && v > 0. && v <= 1e5) => {
                Err(format!("{name} must be above 0"))
            }
            _ => Ok(()),
        };
        length("size", Some(self.size))?;
        length("line", self.line)?;
        length("width", self.width)?;
        length("height", self.height)?;
        length("cell", self.cell)?;
        for (name, share) in [
            ("speed", self.speed),
            ("nib", self.nib),
            ("life", self.life),
            ("typos", self.typos),
            ("mistakes", self.mistakes),
            ("doubts", self.doubts),
            ("mended", self.mended),
        ] {
            if !(0. ..=1.).contains(&share) {
                return Err(format!("{name} must be from 0 to 1"));
            }
        }
        let color = self.color.strip_prefix('#').unwrap_or("");
        if color.len() != 6 || !color.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("color must look like #1f2a5a".into());
        }
        let known = HANDS.contains(&self.hand.as_str()) || (own && self.hand == "own");
        if !known {
            return Err(format!("there is no hand \"{}\"", self.hand));
        }
        Ok(())
    }
}

/// A character and the number that decides how it is written, for as long as it lives.
#[derive(Clone, Copy, Debug)]
struct Letter {
    ch: char,
    id: u32,
    /// The bits of its [`Style`]s.
    styles: u16,
    /// How much faster than the rest it is written, from 0 to 1.
    hurry: f32,
}
/// A character as another program wrote it before, for [`Live::set_written`].
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Known {
    pub ch: char,
    /// The number its shape was made from.
    pub seed: u32,
    /// The bits of its [`Style`]s.
    pub styles: u16,
    /// How much faster than the rest it was written, from 0 to 1.
    pub hurry: f32,
}
/// A text that is being written.
#[derive(Default)]
pub struct Live {
    options: Options,
    own: Option<Arc<Face>>,
    letters: Vec<Letter>,
    next: u32,
    page: Option<Page>,
    pen: time::Pen,
}
impl Live {
    pub fn new(options: Options) -> Result<Self, String> {
        let mut live = Self::default();
        live.set(options)?;
        Ok(live)
    }
    pub fn options(&self) -> &Options {
        &self.options
    }
    pub fn set(&mut self, options: Options) -> Result<(), String> {
        options.check(self.own.is_some())?;
        self.options = options;
        self.page = None;
        Ok(())
    }
    /// Gives a face of the caller's own and writes with it.
    pub fn set_face(&mut self, face: impl Into<Arc<Face>>) {
        self.own = Some(face.into());
        self.options.hand = "own".into();
        self.page = None;
    }
    pub fn text(&self) -> String {
        self.letters.iter().map(|l| l.ch).collect()
    }
    pub fn len(&self) -> usize {
        self.letters.len()
    }
    pub fn is_empty(&self) -> bool {
        self.letters.is_empty()
    }
    /// Puts `text` in place of `range`. Letters outside it stay as they are written.
    pub fn replace(&mut self, range: Range<usize>, text: &str) {
        let end = range.end.min(self.len());
        let start = range.start.min(end);
        let room = LONGEST - (self.len() - (end - start));
        // What is written inside a stretch belongs to it.
        let around = |at: Option<usize>| {
            at.and_then(|at| self.letters.get(at))
                .map_or(0, |l| l.styles)
        };
        let styles = around(start.checked_sub(1)) & around(Some(end));
        let next = &mut self.next;
        let new: Vec<_> = composed(text)
            .take(room)
            .map(|ch| {
                *next = next.wrapping_add(1);
                Letter {
                    ch,
                    id: *next,
                    styles,
                    hurry: 0.,
                }
            })
            .collect();
        self.letters.splice(start..end, new);
        self.page = None;
    }
    pub fn write(&mut self, text: &str) {
        self.replace(self.len()..self.len(), text);
    }
    /// Makes the text `text`, touching only what differs. For an input field that gives its
    /// whole value after each key.
    pub fn set_text(&mut self, text: &str) {
        let new: Vec<char> = composed(text).take(LONGEST).collect();
        let same = |a: &mut dyn Iterator<Item = char>, b: &mut dyn Iterator<Item = char>| {
            a.zip(b).take_while(|(a, b)| a == b).count()
        };
        let old = self.letters.iter().map(|l| l.ch);
        let head = same(&mut old.clone(), &mut new.iter().copied());
        let left = old.len().min(new.len()) - head;
        let tail = same(&mut old.clone().rev(), &mut new.iter().rev().copied()).min(left);
        if head + tail == old.len() && old.len() == new.len() {
            return;
        }
        let middle: String = new[head..new.len() - tail].iter().collect();
        self.replace(head..old.len() - tail, &middle);
    }
    /// Gives the characters of `range` a style or takes it away.
    pub fn style(&mut self, range: Range<usize>, style: Style, on: bool) {
        let end = range.end.min(self.len());
        for letter in &mut self.letters[range.start.min(end)..end] {
            letter.styles = letter.styles & !style.bit() | if on { style.bit() } else { 0 };
        }
        self.page = None;
    }
    /// Like [`Live::set_text`], for a text with signs such as `~~struck out~~`; see
    /// [`Style::ALL`]. Places then count characters without the signs.
    pub fn set_marked(&mut self, text: &str) {
        let text: Vec<char> = composed(text).take(2 * LONGEST).collect();
        let marked = suviy_hand::signs::read(&text);
        let seen = || text.iter().zip(&marked).filter(|(_, m)| !m.sign);
        self.set_text(&seen().map(|(c, _)| c).collect::<String>());
        for (letter, (_, marked)) in self.letters.iter_mut().zip(seen()) {
            letter.styles = marked.styles;
        }
        self.page = None;
    }
    /// Takes characters with the shapes they have in another program, such as an editor. They
    /// are kept as long as [`Options::seed`] is.
    pub fn set_written(&mut self, letters: impl IntoIterator<Item = Known>) {
        let mut all: Vec<Letter> = Vec::new();
        for known in letters {
            // A mark typed apart belongs to the letter before it.
            let whole = all.last().and_then(|last| compose(last.ch, known.ch));
            if let (Some(whole), Some(last)) = (whole, all.last_mut()) {
                last.ch = whole;
                continue;
            }
            if known.ch == '\r' || all.len() == LONGEST {
                continue;
            }
            all.push(Letter {
                ch: if known.ch == '\t' { ' ' } else { known.ch },
                id: layout::id_of(self.options.seed, known.seed),
                styles: known.styles,
                hurry: known.hurry.clamp(0., 1.),
            });
        }
        self.letters = all;
        self.next = 0;
        self.page = None;
    }
    fn face(&self) -> &Face {
        match (self.options.hand.as_str(), &self.own) {
            ("own", Some(face)) => face,
            ("chancery", _) => suviy_hand::hands::chancery(),
            ("bastarda", _) => suviy_hand::hands::bastarda(),
            _ => suviy_hand::hands::cursive(),
        }
    }
    /// The height of small letters as a share of [`Options::size`].
    pub fn x_height(&self) -> f32 {
        self.face().x_height()
    }
    /// The written page.
    pub fn page(&mut self) -> &Page {
        if self.page.is_none() {
            let page = match slips::slip(&self.options, &self.letters) {
                None => layout::write(self.face(), &self.options, &self.letters),
                Some(slips::Slipped { letters, places }) => {
                    let mut page = layout::write(self.face(), &self.options, &letters);
                    // The page tells places in the text, not in what was made of it.
                    for stroke in &mut page.strokes {
                        stroke.letter = places[stroke.letter];
                    }
                    for row in &mut page.rows {
                        [row.from, row.to] = [row.from, row.to].map(|at| places[at]);
                    }
                    page.rest = page.rest.map(|at| places[at]);
                    page
                }
            };
            self.pen.see(&page);
            self.page = Some(page);
        }
        self.page.as_ref().expect("just written")
    }
    /// The ink as an SVG path to be filled, as far as the pen comes in `seconds` when it
    /// writes the whole page from the start.
    pub fn path(&mut self, seconds: f64) -> String {
        self.page().path(seconds)
    }
    /// The whole page as an SVG file.
    pub fn svg(&mut self) -> String {
        let color = self.options.color.clone();
        match self.grain("ink") {
            Some(grain) => self.page().svg("url(#ink)", &grain),
            None => self.page().svg(&color, ""),
        }
    }
    /// The grain of a pencil or a ballpoint: an SVG `<pattern>` called `id` for the `<defs>`
    /// of a page, to fill the path with. None if the tool covers the paper evenly.
    pub fn grain(&mut self, id: &str) -> Option<String> {
        let id: String = id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            .collect();
        let unit = self.face().x_height() * self.page().size;
        let Options { tool, seed, .. } = self.options;
        grain::pattern(tool, &id, &self.options.color, unit, seed)
    }
    /// The ink at the moment `now`, in seconds of the caller's own clock, while the text is
    /// being typed: the pen writes only what is new. True while it is still moving.
    pub fn frame(&mut self, now: f64) -> (String, bool) {
        self.page();
        let page = self.page.as_ref().expect("just written");
        self.pen.frame(page, now)
    }
}
/// Some systems give «й» as «и» and a breve apart; a hand knows only the whole letter.
fn composed(text: &str) -> impl Iterator<Item = char> + '_ {
    let mut chars = text.chars().filter(|&c| c != '\r').peekable();
    std::iter::from_fn(move || {
        let ch = chars.next()?;
        let whole = chars.peek().and_then(|&mark| compose(ch, mark));
        let Some(whole) = whole else {
            return Some(if ch == '\t' { ' ' } else { ch });
        };
        chars.next();
        Some(whole)
    })
}
/// The letter that a mark after `ch` makes of it.
fn compose(ch: char, mark: char) -> Option<char> {
    Some(match (ch, mark) {
        ('и', '\u{306}') => 'й',
        ('И', '\u{306}') => 'Й',
        ('і', '\u{308}') => 'ї',
        ('І', '\u{308}') => 'Ї',
        _ => return None,
    })
}
#[cfg(test)]
mod tests;
