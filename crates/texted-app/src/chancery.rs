//! «Канцелярський»: a pressure-written chancery hand, joined and varied by rule.
//!
//! Like `cursive`, the same curves paint the ink and drive the pen. A letter depends only on
//! what stands before it, so typing never changes ink already on the page; whatever needs
//! the next character is a separate connection.
use crate::{
    appearance::Flourishes,
    cursive::WrittenStroke,
    graphics::{CachedGlyph, GlyphKey},
    ink_path::Plan,
};
use std::{collections::HashMap, sync::Arc, sync::OnceLock};
mod forms;
mod swirls;

const X_HEIGHT: f32 = 0.28;
const BASELINE: f32 = 0.76;
const SLANT: f32 = 0.36;
const HAIR: f32 = 0.030;
/// Added between letters, in x-heights.
const SPACING: f32 = 0.05;
/// Characters this hand lacks are written by the plain handwriting at this size.
pub(crate) const PLAIN: f32 = X_HEIGHT / 0.37;
/// How far to lower a plain character's cell, in ems, to share the baseline.
pub(crate) const PLAIN_DROP: f32 = BASELINE * (1. - PLAIN);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Entry {
    /// Nothing joins from the left.
    Fresh,
    /// Begins with a hook on the baseline: «л», «м», «я».
    Low,
    At(f32, f32),
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Exit {
    Lift,
    Base,
    High,
}
#[derive(Clone, Copy, Debug)]
struct Node {
    x: f32,
    y: f32,
    w: f32,
    sharp: bool,
}
type Stroke = Vec<Node>;
struct Letter {
    entry: Entry,
    width: f32,
    exit: Exit,
    forms: Vec<(Exit, Vec<Stroke>)>,
    /// Whether spirals of this letter would reach out to the left, above and below.
    sweeps: [bool; 2],
}

/// What stands before a letter, as far as its shape cares.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub(crate) struct Context {
    /// The previous letter joins into this one.
    joined: bool,
    /// «т» after «с», or «t» after «c».
    roofed: bool,
    /// A long tail hangs close by on the left.
    crowded: bool,
    swirl: Swirl,
}
/// The spirals a capital grows here.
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
    /// Room on the left, in x-heights, so that a sweep never closes the gap between words.
    fn bearing(self, letter: &Letter) -> f32 {
        let [above, below] = letter.sweeps;
        match self {
            _ if !above && !below => 0.,
            Self::None => 0.,
            Self::Modest => 0.3,
            Self::Rich => 0.7,
            Self::Opening => 1.,
            // It passes under the word before.
            Self::Grand if !above => 0.3,
            Self::Grand => 1.2,
            Self::GrandOpening => 1.8,
        }
    }
}
impl Context {
    pub fn of(chars: &[char], at: usize) -> Self {
        let ch = chars[at];
        let previous = at.checked_sub(1).map(|i| chars[i]);
        let joined = match (previous.and_then(find), find(ch)) {
            (Some(p), Some(l)) => {
                p.exit != Exit::Lift
                    && l.entry != Entry::Fresh
                    // A line from the top of «о» down to the hook of «л» would make it an «а».
                    && !(p.exit == Exit::High && l.entry == Entry::Low)
            }
            _ => false,
        };
        Self {
            joined,
            roofed: matches!((previous, ch), (Some('с'), 'т') | (Some('c'), 't')),
            crowded: chars[at.saturating_sub(2)..at]
                .iter()
                .any(|c| "рфдзуfgjpqy".contains(*c)),
            swirl: Swirl::None,
        }
    }
    /// Lets a capital that begins a word grow spirals. The first one in a row
    /// has the margin to itself.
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

fn parse(row: &forms::Row) -> Letter {
    let stroke = |text: &str| -> Stroke {
        text.split_whitespace()
            .map(|node| {
                let sharp = node.ends_with('!');
                let mut values = node
                    .trim_end_matches('!')
                    .split(',')
                    .map(|v| v.parse().expect("chancery point"));
                Node {
                    x: values.next().expect("x"),
                    y: values.next().expect("y"),
                    w: values.next().unwrap_or(HAIR),
                    sharp,
                }
            })
            .collect()
    };
    let mut letter = Letter {
        entry: row.1,
        sweeps: [false; 2],
        width: row.2 + SPACING,
        exit: row.3,
        forms: row
            .4
            .iter()
            .map(|(exit, text)| (*exit, text.split(';').map(stroke).collect()))
            .collect(),
    };
    if row.0.is_uppercase() {
        letter.sweeps = swirls::reach_left(&letter);
    }
    letter
}
fn find(ch: char) -> Option<&'static Letter> {
    static LETTERS: OnceLock<HashMap<char, Letter>> = OnceLock::new();
    LETTERS
        .get_or_init(|| forms::ROWS.iter().map(|r| (r.0, parse(r))).collect())
        .get(&ch)
}
fn letter(ch: char, context: Context) -> Option<&'static Letter> {
    static ROOFED: OnceLock<Letter> = OnceLock::new();
    if context.roofed {
        return Some(ROOFED.get_or_init(|| parse(&forms::ROOFED)));
    }
    find(ch)
}
pub(crate) fn has(ch: char) -> bool {
    find(ch).is_some()
}
/// The width of the letter's cell in ems.
pub(crate) fn advance(ch: char, context: Context) -> Option<f32> {
    letter(ch, context).map(|l| (l.width + context.swirl.bearing(l)) * X_HEIGHT)
}

pub(crate) fn noise(mut x: u32) -> f32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    (x ^ (x >> 16)) as f32 / u32::MAX as f32 * 2. - 1.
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
struct Hand {
    letter: &'static Letter,
    form: usize,
    context: Context,
    seed: u32,
    em: f32,
    speed: f32,
}
impl Hand {
    fn new(ch: char, context: Context, seed: u32, em: f32, speed: f32) -> Option<Self> {
        let letter = letter(ch, context)?;
        let form = if letter.forms.len() < 2 {
            0
        } else if "узрygp".contains(ch) && context.crowded {
            // Two long tails would tangle: take the form without one.
            1
        } else if "узyg".contains(ch) {
            0
        } else if ch == 'д' {
            usize::from(context.crowded || noise(seed ^ 11) > 0.2)
        } else {
            let count = letter.forms.len();
            (((noise(seed ^ 11) + 1.) / 2. * count as f32) as usize).min(count - 1)
        };
        Some(Self {
            letter,
            form,
            context,
            seed,
            em,
            speed,
        })
    }
    fn width(&self) -> f32 {
        self.letter.width + self.context.swirl.bearing(self.letter)
    }
    fn exit(&self) -> Exit {
        self.letter.forms[self.form].0
    }
    /// The form as this hand wrote it: every point strays a little.
    fn strokes(&self) -> Vec<Stroke> {
        let bearing = self.context.swirl.bearing(self.letter);
        let mut salt = 0;
        let mut stray = |v: f32| {
            salt += 1;
            v + noise(self.seed ^ (salt * 7919)) * 0.014 * (1. + self.speed)
        };
        let mut strokes = self.letter.forms[self.form].1.clone();
        if self.context.swirl != Swirl::None {
            swirls::grow(self.letter, &mut strokes, self.context.swirl, self.seed);
        }
        strokes
            .iter()
            .map(|s| {
                s.iter()
                    .map(|n| Node {
                        x: stray(n.x) + bearing,
                        y: stray(n.y),
                        ..*n
                    })
                    .collect()
            })
            .collect()
    }
    /// Which stroke lets the pen go to the right.
    fn leaving(strokes: &[Stroke]) -> usize {
        let end = |s: &Stroke| s.last().map_or(f32::MIN, |n| n.x);
        (0..strokes.len())
            .max_by(|&a, &b| end(&strokes[a]).total_cmp(&end(&strokes[b])))
            .unwrap_or(0)
    }
    /// The last stretch of an exit waits for the next character.
    fn held(stroke: &Stroke) -> Node {
        let (a, b) = (stroke[stroke.len() - 2], stroke[stroke.len() - 1]);
        node(a.x + (b.x - a.x) * 0.35, a.y + (b.y - a.y) * 0.35, HAIR)
    }
    fn body(&self) -> Vec<Stroke> {
        let mut strokes = self.strokes();
        if self.exit() == Exit::Base {
            let at = Self::leaving(&strokes);
            let held = Self::held(&strokes[at]);
            *strokes[at].last_mut().unwrap() = held;
        }
        if self.context.joined && self.letter.entry == Entry::Low {
            // The join itself makes the hook.
            strokes[0].drain(..3);
        }
        strokes
    }
    /// From where the body stops into `next`, or into the hairline that ends a word.
    fn connection(&self, next: char, context: Context) -> Option<Vec<[f32; 3]>> {
        let exit = self.exit();
        if exit == Exit::Lift {
            return None;
        }
        let strokes = self.strokes();
        let from = &strokes[Self::leaving(&strokes)];
        let last = *from.last().unwrap();
        let end = if exit == Exit::Base {
            Self::held(from)
        } else {
            last
        };
        let mut path = vec![from[from.len() - 2], end];
        let width = self.width();
        let high = exit == Exit::High;
        match letter(next, context).map(|l| (l, l.entry)) {
            Some((_, Entry::At(x, y))) => {
                // Over the top into the crown of an oval rather than into its side.
                let to = if high && y == 0.5 {
                    [width + 0.24, 0.97]
                } else {
                    [width + x, y]
                };
                if !high {
                    let lift = if y > 0.8 { 0.04 } else { -0.04 };
                    path.push(node(
                        (last.x + to[0]) / 2. - 0.03,
                        last.y * 0.8 + to[1] * 0.2 + lift,
                        HAIR,
                    ));
                }
                path.push(node(to[0], to[1], HAIR));
            }
            Some((l, Entry::Low)) if !high => {
                path.push(node(width - 0.10, 0.10, HAIR));
                path.push(node(width - 0.01, 0.02, 0.05));
                let first = l.forms[0].1[0][3];
                path.push(node(width + first.x, first.y, first.w));
            }
            _ if high => path.push(node(last.x + 0.16, last.y + 0.08, HAIR)),
            _ => path.push(last),
        }
        Some(trace(&path, 1))
    }
    fn paint(
        &self,
        strokes: Vec<Vec<[f32; 3]>>,
        mark: bool,
        connection: bool,
    ) -> Option<Arc<CachedGlyph>> {
        let unit = X_HEIGHT * self.em;
        let slant = SLANT + self.speed * 0.22;
        let weight = 1. + noise(self.seed ^ 71) * 0.06;
        // A hairline thinner than a pixel would fade away on small text.
        let thick = |w: f32| (w * weight * unit).max(1.05);
        let radius = 0.05 * unit;
        let mut inked: Vec<Vec<([f32; 2], f32)>> = strokes
            .iter()
            .map(|s| {
                s.iter()
                    .map(|&[x, y, w]| {
                        // A hurried hand lies lower.
                        let y = y * (1. - self.speed * 0.12);
                        (
                            [(x + slant * y) * unit, BASELINE * self.em - y * unit],
                            thick(w) / 2. / radius,
                        )
                    })
                    .collect()
            })
            .collect();
        let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for (p, w) in inked.iter().flatten() {
            let edge = w * radius + 1.;
            bounds[0] = bounds[0].min(p[0] - edge);
            bounds[1] = bounds[1].min(p[1] - edge);
            bounds[2] = bounds[2].max(p[0] + edge);
            bounds[3] = bounds[3].max(p[1] + edge);
        }
        let (left, top) = (bounds[0].floor(), bounds[1].floor());
        let (width, height) = ((bounds[2] - left).ceil(), (bounds[3] - top).ceil());
        if !(1. ..=2048.).contains(&width) || !(1. ..=2048.).contains(&height) {
            return None;
        }
        let (width, height) = (width as u32, height as u32);
        for (p, _) in inked.iter_mut().flatten() {
            p[0] -= left;
            p[1] -= top;
        }
        Some(Arc::new(CachedGlyph {
            key: GlyphKey(crate::graphics::next_font_id(), 0),
            smooth: true,
            width,
            height,
            coverage: crate::cursive::coverage(width, height, &inked, radius)?,
            pen: Some(Arc::new(WrittenStroke {
                plan: Arc::new(Plan::traced(width, height, &inked, radius)),
                mark,
                seconds: match self.context.swirl {
                    _ if mark || connection => 0.18,
                    Swirl::None => 0.65,
                    Swirl::Modest => 0.85,
                    Swirl::Rich | Swirl::Opening => 1.1,
                    Swirl::Grand | Swirl::GrandOpening => 1.4,
                },
                connection,
                origin: [-left, -top],
                advance: self.width() * unit,
            })),
        }))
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
pub(crate) fn curve(points: &[[f32; 3]]) -> Vec<[f32; 3]> {
    let nodes: Vec<_> = points.iter().map(|p| node(p[0], p[1], p[2])).collect();
    trace(&nodes, 0)
}
/// The model form of a letter, slanted, in x-heights with `y` up.
pub(crate) fn strokes(ch: char) -> Option<Vec<Vec<[f32; 3]>>> {
    let lean = |[x, y, w]: [f32; 3]| [x + SLANT * y, y, w];
    let strokes = &find(ch)?.forms[0].1;
    Some(
        strokes
            .iter()
            .map(|s| trace(s, 0).into_iter().map(lean).collect())
            .collect(),
    )
}

/// The letter's ink and, apart, the dots and breves written once the word is done.
pub(crate) fn render(
    ch: char,
    context: Context,
    seed: u32,
    em: f32,
    speed: f32,
) -> Vec<Arc<CachedGlyph>> {
    let Some(hand) = Hand::new(ch, context, seed, em, speed) else {
        return Vec::new();
    };
    // Marks are the strokes that float free above their letter.
    let above = if ch.is_lowercase() { 1.25 } else { 2.8 };
    let (marks, body): (Vec<_>, Vec<_>) = hand
        .body()
        .into_iter()
        .partition(|s| s.iter().all(|n| n.y > above));
    let ink = |strokes: Vec<Stroke>| strokes.iter().map(|s| trace(s, 0)).collect::<Vec<_>>();
    let mut layers = Vec::new();
    layers.extend(hand.paint(ink(body), false, false));
    if !marks.is_empty() {
        layers.extend(hand.paint(ink(marks), true, false));
    }
    layers
}
/// The stroke from `chars[at]` towards whatever follows it. It exists only once something does.
pub(crate) fn connection(
    chars: &[char],
    at: usize,
    context: Context,
    seed: u32,
    em: f32,
    speed: f32,
) -> Option<Arc<CachedGlyph>> {
    let next = *chars.get(at + 1)?;
    let hand = Hand::new(chars[at], context, seed, em, speed)?;
    let path = hand.connection(next, Context::of(chars, at + 1))?;
    hand.paint(vec![path], false, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        appearance::{VectorFontFamily, VectorTypography},
        editor_typography::VectorFont,
        graphics::DrawList,
    };
    const SMALL: &str = "абвгґдеєжзиіїйклмнопрстуфхцчшщьюя";

    const LATIN: &str = "abcdefghijklmnopqrstuvwxyz";
    const OTHER: &str = "0123456789.,!?:;-–—()«»";

    fn contexts() -> impl Iterator<Item = Context> {
        (0..4).map(|i| Context {
            joined: i & 1 > 0,
            roofed: false,
            crowded: i & 2 > 0,
            swirl: Swirl::None,
        })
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
            assert!(has(ch), "{ch} is missing");
            assert!(advance(ch, Context::default()).unwrap() > 0.1);
            for context in contexts() {
                // Only hooks and long tails look at their context.
                let shaped = find(ch).unwrap().entry == Entry::Low || "узрдygp".contains(ch);
                if context != Context::default() && !shaped {
                    continue;
                }
                for (seed, speed) in [(0, 0.), (1, 0.), (2, 1.)] {
                    let layers = render(ch, context, seed, 32., speed);
                    assert!(!layers.is_empty(), "{ch} {context:?}");
                    for layer in layers {
                        assert!(layer.coverage.iter().any(|&c| c > 200), "{ch} is faint");
                    }
                }
            }
        }
    }
    #[test]
    fn joins_begin_on_the_letter_they_leave() {
        for set in [SMALL, LATIN] {
            for (a, b) in set.chars().flat_map(|a| set.chars().map(move |b| (a, b))) {
                let chars = [a, b];
                let mut hand = Hand::new(a, Context::of(&chars, 0), 7, 48., 0.).unwrap();
                for form in 0..hand.letter.forms.len() {
                    hand.form = form;
                    let Some(path) = hand.connection(b, Context::of(&chars, 1)) else {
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
    #[test]
    fn every_form_takes_a_join_where_its_letter_does() {
        for ch in [SMALL, LATIN].concat().chars() {
            let letter = find(ch).unwrap();
            for (i, (_, strokes)) in letter.forms.iter().enumerate() {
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
                        for (a, b) in strokes[0].iter().zip(&letter.forms[0].1[0]).take(4) {
                            assert_eq!([a.x, a.y, a.w], [b.x, b.y, b.w], "{ch} form {i}");
                        }
                    }
                    Entry::Fresh => {}
                }
            }
        }
    }
    #[test]
    fn frequent_letters_come_in_several_forms() {
        for ch in "оеиінтрвсклмп".chars() {
            let count = find(ch).unwrap().forms.len();
            let mut seen = vec![false; count];
            for seed in 0..200 {
                seen[Hand::new(ch, Context::default(), seed, 48., 0.)
                    .unwrap()
                    .form] = true;
            }
            assert!(count > 1 && (ch == 'р' || seen.iter().all(|&s| s)), "{ch}");
        }
    }
    #[test]
    fn a_round_letter_lifts_the_pen_before_a_hook() {
        for (word, joined) in [("ол", false), ("вя", false), ("ел", true), ("он", true)] {
            let chars: Vec<char> = word.chars().collect();
            assert_eq!(Context::of(&chars, 1).joined, joined, "{word}");
            let hand = Hand::new(chars[0], Context::of(&chars, 0), 5, 48., 0.).unwrap();
            let end = *hand
                .connection(chars[1], Context::of(&chars, 1))
                .unwrap()
                .last()
                .unwrap();
            assert!(joined || end[1] > 0.7, "{word} runs down to {}", end[1]);
        }
    }
    #[test]
    fn capitals_grow_spirals_only_where_a_word_begins() {
        let of = |text: &str, at: usize, style| {
            let chars: Vec<char> = text.chars().collect();
            Context::of(&chars, at).flourished(&chars, at, style).swirl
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
            let plain = Hand::new(ch, Context::default(), seed, 48., 0.).unwrap();
            for swirl in [
                Swirl::Modest,
                Swirl::Rich,
                Swirl::Opening,
                Swirl::Grand,
                Swirl::GrandOpening,
            ] {
                let mut hand = Hand::new(ch, Context::default(), seed, 48., 0.).unwrap();
                hand.context.swirl = swirl;
                let strokes = hand.strokes();
                let count = |s: &[Stroke]| s.iter().map(Vec::len).sum::<usize>();
                grown += usize::from(count(&strokes) != count(&plain.strokes()));
                for [x, y, _] in strokes.iter().flat_map(|s| trace(s, 0)) {
                    let x = x - swirl.bearing(hand.letter);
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
                    let model = &hand.letter.forms[hand.form].1;
                    let mut swept = model.clone();
                    swirls::grow(hand.letter, &mut swept, swirl, seed);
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
                let mut hand = Hand::new('Л', Context::default(), seed, 48., 0.).unwrap();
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
            assert_eq!(Context::of(&all, at), Context::of(&all[..=at], at));
        }
    }
    #[test]
    fn long_tails_make_room_for_each_other() {
        let chars: Vec<char> = "ру".chars().collect();
        let hand = Hand::new('у', Context::of(&chars, 1), 3, 48., 0.).unwrap();
        assert_eq!(hand.form, 1);
        assert_eq!(
            Hand::new('у', Context::default(), 3, 48., 0.).unwrap().form,
            0
        );
    }
    /// Pictures to look at: set `SUVIY_CURSIVE_REVIEW` to a directory.
    #[test]
    fn chancery_review() {
        let Some(dir) = std::env::var_os("SUVIY_CURSIVE_REVIEW") else {
            return;
        };
        for (name, size_px, rows) in [
            (
                "small",
                72,
                [
                    "а б в г ґ д е є ж з и і ї й к",
                    "л м н о п р с т у ф х ц ч ш щ ь ю я",
                    "сестра хата море сузір’я",
                    "дзвони й об’їзд, пиши вишня",
                    "людина філософ щастя ґанок",
                ],
            ),
            (
                "capitals",
                72,
                [
                    "А Б В Г Ґ Д Е Є Ж З И",
                    "І Ї Й К Л М Н О П Р С",
                    "Т У Ф Х Ц Ч Ш Щ Ь Ю Я",
                    "Слава Україні! Жовтень",
                    "Київ, Львів, Юрій, Ґедзь",
                ],
            ),
            (
                "flourishes",
                72,
                [
                    "Мова Мова Мова Мова",
                    "Лев Лев Лев Лев Лев Лев",
                    "Іван і Марія їдуть у Львів",
                    "Тарас, Галя, Юрій, Настя",
                    "Suviy Hello Hello Morning",
                ],
            ),
            (
                "latin",
                72,
                [
                    "a b c d e f g h i j k l m",
                    "n o p q r s t u v w x y z",
                    "A B C D E F G H I J K L M",
                    "N O P Q R S T U V W X Y Z",
                    "0123456789 !?:;-—()«»",
                ],
            ),
            (
                "forms",
                120,
                [
                    "ооооо еееее сссс",
                    "ііііі иииии ннннн",
                    "ттттт ппппп вввв",
                    "",
                    "",
                ],
            ),
            (
                "forms-2",
                120,
                [
                    "кккк лллл мммм",
                    "рано тепер коло",
                    "століття мовлення",
                    "",
                    "",
                ],
            ),
            (
                "words",
                60,
                [
                    "Suviy writes quickly",
                    "The perfect doctor, objects",
                    "Quiz: jazz & waltz, fly high",
                    "Lucas Materot, 1608",
                    "Київ — Kyiv, 25.12.2026",
                ],
            ),
            (
                "mixed",
                40,
                [
                    "Їжак і Марія, 25.12.2026 (№ 7)",
                    "Suviy пише канцелярським письмом",
                    "Чуєш їх, доцю, га? Кумедна ж ти,",
                    "прощайся без ґольфів!",
                    "Одеса — Харків: 480 км",
                ],
            ),
        ] {
            let mut draws = DrawList::default();
            draws.reset(0x23201b);
            for (row, text) in rows.iter().enumerate() {
                let mut font = VectorFont::new(VectorTypography {
                    family: VectorFontFamily::Chancery,
                    size_px,
                    flourishes: Flourishes::Grand,
                    ..Default::default()
                });
                font.draw_at(
                    &mut draws,
                    text,
                    [90., 12. + row as f32 * size_px as f32 * 1.6],
                    [0., 0., 1200., 660.],
                    0xf2e5cd,
                    row,
                    0,
                );
            }
            crate::cursive::tests::save_review(&dir, &format!("chancery-{name}"), &draws);
        }
    }
}
