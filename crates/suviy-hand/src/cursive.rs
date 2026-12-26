//! Writing for faces whose letters hand the pen over at heights they all share.
//!
//! Neither side of a join has to know the other's form, so a font file can hold them apart.
use crate::{hash, noise, Layer, Point, Stroke, Writing};
mod export;
pub(crate) mod signs;
use crate::{
    face::{Entry, Exit, Face, Letter, Mood, Node},
    Style,
};
pub(crate) use export::font_source;

/// The height of a line, in ems.
pub(crate) const LINE: f32 = 1.12;

/// The height and direction in which one letter hands the pen to the next. Both sides
/// use the same values whatever their variants, so joins always meet.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Join {
    /// Along the baseline into a hook.
    Low,
    /// From the baseline up to a stem or an oval.
    Middle,
    /// From the baseline into a letter that begins low, as «е».
    Loop,
    /// Across the top, as after «о».
    High,
    /// From the top down into a letter that begins low.
    Drop,
}
impl Join {
    // Levels and directions that bend the pen least over every pair of letters.
    fn level(self) -> f32 {
        match self {
            Self::Low => 0.06,
            Self::Middle => 0.38,
            Self::Loop => 0.26,
            Self::High => 0.77,
            Self::Drop => 0.57,
        }
    }
    fn direction(self) -> Point {
        match self {
            Self::Low => [1., -0.6],
            Self::Middle => [1., 2.1],
            Self::Loop => [1., 0.6],
            Self::High => [1., 0.35],
            Self::Drop => [1., -0.6],
        }
    }
}

/// How the pen travels from `previous` into `next`, if it stays on the paper.
pub(crate) fn join(before: &Letter, next: &Letter) -> Option<Join> {
    let exit = before.exit;
    let entry = next.entry;
    match (exit, entry) {
        (Exit::Lift, _) | (_, Entry::Fresh | Entry::Grid | Entry::At(..)) => None,
        // «ол» joins from under the oval: a line from its top would read as «оч».
        (Exit::High, Entry::Low) => before.forms[0].low.map(|_| Join::Low),
        (Exit::Base, Entry::Low) => Some(Join::Low),
        (Exit::Base, Entry::Middle) if next.begins_low() => Some(Join::Loop),
        (Exit::Base, Entry::Middle) => Some(Join::Middle),
        (Exit::High, Entry::Middle) if next.begins_low() => Some(Join::Drop),
        (Exit::High, Entry::Middle) => Some(Join::High),
    }
}
fn minus(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}
fn unit(v: Point) -> Point {
    let length = v[0].hypot(v[1]).max(1e-6);
    [v[0] / length, v[1] / length]
}
/// A centripetal Catmull–Rom curve: it passes every point without loops or overshoot.
fn curve(points: &[Point], out: &mut Vec<Point>) {
    const STEPS: usize = 14;
    if points.len() < 2 {
        out.extend(points);
        return;
    }
    if out.last() != points.first() {
        out.push(points[0]);
    }
    let mirror = |a: Point, b: Point| [2. * a[0] - b[0], 2. * a[1] - b[1]];
    for i in 0..points.len() - 1 {
        let (b, c) = (points[i], points[i + 1]);
        let a = if i > 0 { points[i - 1] } else { mirror(b, c) };
        let d = points.get(i + 2).copied().unwrap_or(mirror(c, b));
        let knot = |p: Point, q: Point| {
            let v = minus(q, p);
            v[0].hypot(v[1]).sqrt().max(1e-3)
        };
        let t1 = knot(a, b);
        let t2 = t1 + knot(b, c);
        let t3 = t2 + knot(c, d);
        let mix = |p: Point, q: Point, from: f32, to: f32, t: f32| -> Point {
            let k = (t - from) / (to - from);
            std::array::from_fn(|n| p[n] + (q[n] - p[n]) * k)
        };
        for step in 1..=STEPS {
            let t = t1 + (t2 - t1) * step as f32 / STEPS as f32;
            let (p, q, r) = (
                mix(a, b, 0., t1, t),
                mix(b, c, t1, t2, t),
                mix(c, d, t2, t3, t),
            );
            out.push(mix(mix(p, q, 0., t2, t), mix(q, r, t1, t3, t), t1, t2, t));
        }
    }
}
fn at(node: &Node) -> Point {
    [node.x, node.y]
}
fn trace(nodes: &[Node]) -> Vec<Point> {
    let mut out = Vec::new();
    let mut run = Vec::new();
    for node in nodes {
        run.push(at(node));
        if node.sharp {
            curve(&run, &mut out);
            run = vec![at(node)];
        }
    }
    if run.len() > 1 || out.is_empty() {
        curve(&run, &mut out);
    }
    out
}
/// A single sweep between two points with a given direction at each.
fn sweep(from: Point, leaving: Point, to: Point, arriving: Point) -> Vec<Point> {
    let gap = minus(to, from);
    let reach = gap[0].hypot(gap[1]);
    let (u, v) = (unit(leaving), unit(arriving));
    (0..=18)
        .map(|i| {
            let t = i as f32 / 18.;
            let (t2, t3) = (t * t, t * t * t);
            std::array::from_fn(|k| {
                (2. * t3 - 3. * t2 + 1.) * from[k]
                    + (t3 - 2. * t2 + t) * reach * u[k]
                    + (3. * t2 - 2. * t3) * to[k]
                    + (t3 - t2) * reach * v[k]
            })
        })
        .collect()
}
fn direction_at_start(points: &[Point]) -> Point {
    minus(points[1.min(points.len() - 1)], points[0])
}
fn direction_at_end(points: &[Point]) -> Point {
    let n = points.len();
    minus(points[n - 1], points[n.saturating_sub(2)])
}

/// Which form this writing takes. Only what is already on the page counts, so a digit
/// never changes when the next one is typed.
fn choose(letter: &Letter, seed: u32, speed: f32, among: bool) -> usize {
    let weight = |mood: Mood| match mood {
        Mood::Any => 1.,
        Mood::Careful => (1. - speed).powi(2) * if among { 0.4 } else { 1.8 },
        Mood::Hurried => 0.15 + 2.5 * speed + if among { 0.6 } else { 0. },
    };
    let total: f32 = letter.forms.iter().map(|f| weight(f.mood)).sum();
    let mut left = hash(seed ^ 101) as f32 / u32::MAX as f32 * total;
    for (i, form) in letter.forms.iter().enumerate() {
        left -= weight(form.mood);
        if left < 0. {
            return i;
        }
    }
    letter.forms.len() - 1
}
/// One writing of one letter.
pub(crate) struct Hand<'a> {
    face: &'a Face,
    letter: &'a Letter,
    pub form: usize,
    seed: u32,
    em: f32,
    style: Style,
}
impl<'a> Hand<'a> {
    /// `among` tells a digit that follows another digit.
    pub fn new(
        face: &'a Face,
        letter: &'a Letter,
        among: bool,
        seed: u32,
        em: f32,
        style: Style,
    ) -> Self {
        Self {
            face,
            letter,
            form: choose(letter, seed, style.speed, among),
            seed,
            em,
            style,
        }
    }
    /// The letter's own ink and, separately, the marks written once the word is done.
    pub fn render(&self, entry: Option<Join>) -> Vec<Writing> {
        let mut layers = Vec::new();
        layers.extend(self.paint(&self.body(entry), false, false));
        if !self.letter.marks.is_empty() {
            layers.extend(self.paint(&self.marks(), true, false));
        }
        layers
    }
    /// The stroke that leaves for the next letter. It exists only once there is one, so
    /// appending never changes ink that is already on the page.
    pub fn connection(&self, join: Join) -> Option<Writing> {
        self.paint(&[self.exit(join)], false, true)
    }
    /// Half the nib, in ems.
    fn nib(&self) -> f32 {
        self.face.pen.hair * self.face.pen.x_height / 2.
    }
    fn body(&self, entry: Option<Join>) -> Vec<Vec<Point>> {
        let form = &self.letter.forms[self.form];
        let mut strokes: Vec<_> = form.strokes.iter().map(|s| trace(s)).collect();
        if let Some(join) = entry {
            let from = [0., join.level()];
            let first = &mut strokes[0];
            let away = unit(direction_at_start(first));
            let mut joined;
            let climb = &form.strokes[0];
            if form.smooth && climb[1].sharp && climb[0].y < from[1] && climb[1].y > from[1] {
                // Already above the climb into the letter: go straight for its peak, or
                // «os» would dip and rise again.
                *first = trace(&climb[1..]);
                joined = sweep(from, join.direction(), first[0], minus(first[0], from));
            } else if let (Entry::Low, Some(hook)) = (self.letter.entry, form.lead.last()) {
                // Settle on the line before rising.
                let mut nodes = vec![*hook];
                nodes.extend(&form.strokes[0]);
                *first = trace(&nodes);
                joined = sweep(from, join.direction(), at(hook), [1., 0.]);
            } else if !form.smooth && away[0] < -0.2 {
                // An oval begins at its upper right. Meet its left shoulder and follow
                // the same line back to the start, so its top is never drawn twice.
                let top = (0..first.len() / 2)
                    .max_by(|&a, &b| first[a][1].total_cmp(&first[b][1]))
                    .unwrap_or(0);
                let shoulder = if join == Join::High { 0.9 } else { 0.76 };
                let meet = (top..first.len() / 2)
                    .find(|&i| first[i][1] < shoulder)
                    .unwrap_or(top)
                    .max(1);
                let back = minus(first[meet - 1], first[meet]);
                joined = sweep(from, join.direction(), first[meet], back);
                joined.extend(first[1..meet].iter().rev());
                joined.push(first[0]);
            } else {
                let start = first[0];
                let arriving = if form.smooth {
                    away
                } else {
                    minus(start, from)
                };
                joined = sweep(from, join.direction(), start, arriving);
            }
            joined.pop();
            joined.append(first);
            *first = joined;
        } else if !form.lead.is_empty() {
            let mut nodes = form.lead.clone();
            nodes.extend(&form.strokes[0]);
            strokes[0] = trace(&nodes);
        }
        self.hurry(strokes)
    }
    /// Dots, breves and bars. A hurried hand flicks a dot into a dash.
    fn marks(&self) -> Vec<Vec<Point>> {
        let speed = self.style.speed;
        let marks = self.letter.marks.iter().map(|m| trace(m));
        self.hurry(
            marks
                .map(|mark| match mark[..] {
                    [dot] if speed > 0. => (0..=8)
                        .map(|i| {
                            let t = i as f32 / 8.;
                            [
                                dot[0] + t * speed * 0.3,
                                dot[1] + (t * std::f32::consts::PI).sin() * speed * 0.05,
                            ]
                        })
                        .collect(),
                    _ => mark,
                })
                .collect(),
        )
    }
    /// A fast hand cannot turn sharply: small detail melts into the larger movement. Each
    /// stroke is averaged along its length while its ends, where joins meet, stay put.
    fn hurry(&self, strokes: Vec<Vec<Point>>) -> Vec<Vec<Point>> {
        let reach = self.style.speed * 0.72;
        if reach <= 0. {
            return strokes;
        }
        const STEP: f32 = 0.03;
        strokes
            .into_iter()
            .map(|stroke| {
                if stroke.len() < 2 {
                    return stroke;
                }
                let mut even = vec![stroke[0]];
                let mut left = STEP;
                for pair in stroke.windows(2) {
                    let gap = minus(pair[1], pair[0]);
                    let length = gap[0].hypot(gap[1]);
                    let mut at = left;
                    while at <= length {
                        let t = at / length;
                        even.push([pair[0][0] + gap[0] * t, pair[0][1] + gap[1] * t]);
                        at += STEP;
                    }
                    left = at - length;
                }
                even.push(*stroke.last().unwrap());
                let last = even.len() - 1;
                (0..=last)
                    .map(|i| {
                        let span = ((reach / STEP) as usize).min(i).min(last - i);
                        let (mut sum, mut total) = ([0.; 2], 0.);
                        for (k, p) in even[i - span..=i + span].iter().enumerate() {
                            let weight = (span + 1 - k.abs_diff(span)) as f32;
                            sum = [sum[0] + p[0] * weight, sum[1] + p[1] * weight];
                            total += weight;
                        }
                        [sum[0] / total, sum[1] / total]
                    })
                    .collect()
            })
            .collect()
    }
    /// The flourish that ends a word. The editor cannot know a word has ended without
    /// changing ink on the page, so only the font uses it.
    fn finish(&self, writing: usize) -> Vec<Point> {
        let last = trace(self.letter.forms[self.form].strokes.last().unwrap());
        let [reach, height] = [[0.10, 0.36], [0.18, 0.46], [0.06, 0.32], [0.14, 0.42]][writing % 4];
        sweep(
            *last.last().unwrap(),
            direction_at_end(&last),
            [self.letter.width + reach, height],
            [1., 1.3],
        )
    }
    fn exit(&self, join: Join) -> Vec<Point> {
        let form = &self.letter.forms[self.form];
        let low = form.low.filter(|_| join == Join::Low);
        let (from, leaving) = match low.or(form.leave) {
            Some(at) if low.is_some() => (at, [1., 0.1]),
            // The bridge from a closed oval hangs down like a slack thread.
            Some(at) if matches!(join, Join::High | Join::Drop) => (at, [1., -0.9]),
            Some(at) => (at, [1., 0.35]),
            None => {
                let last = trace(form.strokes.last().unwrap());
                (*last.last().unwrap(), direction_at_end(&last))
            }
        };
        sweep(
            from,
            leaving,
            [self.letter.width, join.level()],
            join.direction(),
        )
    }
    /// Bends a point the way this writing of the letter differs from the model. Points on
    /// the cell's joining edges never move.
    fn vary(&self, p: Point) -> Point {
        let Self { seed, letter, .. } = *self;
        let ease = |t: f32| {
            let t = t.clamp(0., 1.);
            t * t * (3. - 2. * t)
        };
        let wave = |salt: u32, a: f32, b: f32| {
            (p[0] * a + p[1] * b + noise(seed ^ salt) * std::f32::consts::PI).sin() * 0.032
        };
        if letter.entry == Entry::Grid {
            let across = p[0].min(letter.width - p[0]) / 0.3;
            let along =
                (signs::top(&self.face.pen) - p[1]).min(p[1] - signs::bottom(&self.face.pen)) / 0.3;
            let free = ease(across) * ease(along);
            return [
                p[0] + free * wave(83, 1.9, 2.6),
                p[1] + free * wave(97, 3.1, 1.4),
            ];
        }
        let mut free = 1.;
        if letter.entry != Entry::Fresh {
            free *= ease(p[0] / 0.3);
        }
        if letter.exit != Exit::Lift {
            free *= ease((letter.width - p[0]) / 0.3);
        }
        // Long loops and tails keep clear of the neighbouring lines.
        let y = if p[1] > 1. {
            1. + (p[1] - 1.) * 0.9
        } else if p[1] < 0. {
            p[1] * 0.92
        } else {
            p[1]
        };
        let speed = self.style.speed;
        // Hurried letters lie lower and lean further.
        let y = y - free * speed * 0.26 * y;
        let loose = free * (1. + speed * 0.9);
        let hurried_lean = speed * 0.28;
        let tall = letter.entry == Entry::Fresh;
        let wide = noise(seed ^ 57) * 0.11;
        let high = noise(seed ^ 31) * if tall { 0.045 } else { 0.10 };
        let lean = noise(seed ^ 19) * if tall { 0.06 } else { 0.10 };
        let drift = noise(seed ^ 47) * 0.035;
        [
            p[0] + free * hurried_lean * y
                + loose * (wide * (p[0] - letter.width * 0.5) + lean * y + wave(83, 1.9, 2.6)),
            y + loose * (high * y.clamp(-0.3, 1.) + drift + wave(97, 3.1, 1.4)),
        ]
    }
    /// Ems from the cell's top left corner to pixels.
    fn place(&self, p: Point) -> Point {
        let [x, y] = self.vary(p);
        let pen = &self.face.pen;
        let slant = if self.letter.entry == Entry::Grid {
            0.
        } else {
            pen.slant
        };
        [
            (x + slant * y) * pen.x_height * self.em,
            (pen.baseline - y * pen.x_height) * self.em,
        ]
    }
    /// The path of the pen in pixels, with its pressure as a share of the nib.
    fn ink(&self, strokes: &[Vec<Point>]) -> Vec<Stroke> {
        let weight = (1. + noise(self.seed ^ 71) * 0.1) * (1. - 0.12 * self.style.speed);
        let nib = self.style.nib;
        strokes
            .iter()
            .map(|stroke| {
                if let [dot] = stroke[..] {
                    // A tiny round gives the pen something to write.
                    let at = self.place(dot);
                    return (0..=12)
                        .map(|i| {
                            let turn = i as f32 * std::f32::consts::TAU / 12.;
                            let r = self.em * 0.008;
                            ([at[0] + turn.cos() * r, at[1] + turn.sin() * r], 1.15)
                        })
                        .collect();
                }
                let points: Vec<_> = stroke.iter().map(|&p| self.place(p)).collect();
                (0..points.len())
                    .map(|i| {
                        // The nib presses on the way down and eases on the way up.
                        let before = points[i.saturating_sub(4)];
                        let after = points[(i + 4).min(points.len() - 1)];
                        let way = unit(minus(after, before));
                        let round = 0.96 + 0.2 * way[1];
                        // A turned broad edge is thin along itself and wide across.
                        let across = (way[0] * 0.469 + way[1] * 0.883).abs();
                        let edge = (2.9 * across - 0.35).max(0.32);
                        (points[i], (round + (edge - round) * nib) * weight)
                    })
                    .collect()
            })
            .collect()
    }
    fn paint(&self, strokes: &[Vec<Point>], mark: bool, connection: bool) -> Option<Writing> {
        let radius = self.em * self.nib();
        let edge = radius * (1.6 + self.style.nib) + 1.;
        Writing::frame(
            self.ink(strokes),
            radius,
            |_| edge,
            Some(LINE * self.em),
            Layer {
                advance: self.letter.width * self.face.pen.x_height * self.em,
                seconds: if mark || connection { 0.18 } else { 0.65 },
                mark,
                connection,
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face() -> &'static Face {
        crate::hands::cursive()
    }
    fn letter(ch: char) -> Option<&'static Letter> {
        face().letters.get(&ch)
    }
    fn join(a: char, b: char) -> Option<Join> {
        super::join(letter(a)?, letter(b)?)
    }
    fn hand(ch: char, seed: u32, em: f32, style: Style) -> Hand<'static> {
        Hand::new(face(), letter(ch).unwrap(), false, seed, em, style)
    }
    fn render(ch: char, entry: Option<Join>, seed: u32, em: f32, style: Style) -> Vec<Writing> {
        hand(ch, seed, em, style).render(entry)
    }
    fn connection(ch: char, join: Join, seed: u32, em: f32, style: Style) -> Option<Writing> {
        hand(ch, seed, em, style).connection(join)
    }
    fn advance(ch: char) -> Option<f32> {
        face().advance(ch, Default::default())
    }
    const SMALL: &str = "абвгґдеєжзиіїйклмнопрстуфхцчшщьюяabcdefghijklmnopqrstuvwxyz";

    const MORE: &str = "ёъыэßáàâäãåąéèêëęėěíìîïįóòôöõøúùûüůýÿńñňćčçśšşźžżłĺŕřġўǫ";
    const SIGNS: &str = "§±@#№$₴€£^&*{}[]<>~`%|\\_°×÷·•≈≠≤≥√∞πµ©®™¡¿‹›‚→←↔↑↓⇒✓✗♥♦♠♣☺☹★○●□☑■△▽";
    const STYLES: [Style; 4] = [
        Style { nib: 0., speed: 0. },
        Style { nib: 1., speed: 0. },
        Style {
            nib: 0.,
            speed: 0.5,
        },
        Style { nib: 1., speed: 1. },
    ];
    /// The pen's position in cell pixels after a share `time` of its way along a layer.
    fn nib(layer: &Writing, time: f32) -> Point {
        let mut way = 0.;
        let mut passed = Vec::new();
        for stroke in &layer.strokes {
            for (i, (at, _)) in stroke.iter().enumerate() {
                if i > 0 {
                    let step = minus(*at, stroke[i - 1].0);
                    way += step[0].hypot(step[1]);
                }
                passed.push((way, *at));
            }
        }
        let next = passed.iter().position(|(at, _)| *at >= time * way);
        minus(passed[next.unwrap_or(passed.len() - 1)].1, layer.origin)
    }
    #[test]
    fn marks_are_a_layer_of_their_own() {
        for ch in SMALL.chars().chain(SMALL.to_uppercase().chars()) {
            for seed in 0..12 {
                let layers = render(ch, None, seed, 32., Style::default());
                let marked = !letter(ch).unwrap().marks.is_empty();
                assert_eq!(layers.len(), 1 + usize::from(marked), "marks of {ch}");
            }
        }
    }
    #[test]
    fn frames_meet_across_cells_and_lines() {
        let touches = |ch: char, at: Point| {
            (0..20).all(|seed| {
                let hand = hand(ch, seed, 1., STYLES[seed as usize % 4]);
                hand.body(None).iter().any(|s| {
                    [s[0], *s.last().unwrap()].iter().any(|&p| {
                        let p = hand.vary(p);
                        (p[0] - at[0]).hypot(p[1] - at[1]) < 0.01
                    })
                })
            })
        };
        let middle = (signs::top(&face().pen) + signs::bottom(&face().pen)) / 2.;
        for ch in "─┌└├┬┴┼╭╰".chars() {
            assert!(touches(ch, [1., middle]), "{ch} right");
        }
        for ch in "─┐┘┤┬┴┼╮╯".chars() {
            assert!(touches(ch, [0., middle]), "{ch} left");
        }
        for ch in "│┌┐├┤┬┼╭╮".chars() {
            assert!(touches(ch, [0.5, signs::bottom(&face().pen)]), "{ch} down");
        }
        for (ch, x) in [('═', 1.), ('╔', 1.), ('╩', 1.), ('╬', 0.), ('╗', 0.)] {
            assert!(
                touches(ch, [x, middle + 0.13]) && touches(ch, [x, middle - 0.13]),
                "{ch}"
            );
        }
    }
    #[test]
    fn digits_take_plainer_forms_in_a_hurry_and_inside_numbers() {
        let share = |ch: char, mood: Mood, speed: f32, among: bool| {
            let letter = letter(ch).unwrap();
            (0..2000)
                .filter(|&seed| letter.forms[choose(letter, seed, speed, among)].mood == mood)
                .count()
        };
        assert!(
            share('1', Mood::Careful, 0., false) > 1000,
            "a lone 1 has a foot"
        );
        assert!(share('1', Mood::Careful, 0., true) < 700);
        assert_eq!(share('1', Mood::Careful, 1., false), 0);
        for ch in ['1', '2', '3', '5', '7', '8', '9'] {
            let (calm, fast) = (
                share(ch, Mood::Hurried, 0., false),
                share(ch, Mood::Hurried, 1., true),
            );
            assert!(calm < 300 && fast > 900, "{ch}: {calm} {fast}");
        }
    }
    #[test]
    fn letters_written_at_different_speeds_still_meet() {
        for (a, b) in [
            ('а', 'н'),
            ('о', 'с'),
            ('о', 'л'),
            ('м', 'и'),
            ('в', 'е'),
            ('r', 'd'),
        ] {
            for left in STYLES {
                for right in STYLES {
                    let join = join(a, b).unwrap();
                    let link = connection(a, join, 7, 48., left).unwrap();
                    let next = render(b, Some(join), 91, 48., right);
                    let (end, start) = (nib(&link, 1.), nib(&next[0], 0.));
                    let width = advance(a).unwrap() * 48.;
                    assert!(
                        (end[0] - width - start[0]).hypot(end[1] - start[1]) < 0.06,
                        "gap in {a}{b}: {left:?} {right:?}"
                    );
                    let body = render(a, None, 7, 48., left);
                    let (end, start) = (nib(&body[0], 1.), nib(&link, 0.));
                    if letter(a).unwrap().forms[0].leave.is_none() && join != Join::Low {
                        assert!((end[0] - start[0]).hypot(end[1] - start[1]) < 0.06);
                    }
                }
            }
        }
    }
    #[test]
    fn speed_melts_detail() {
        let length = |speed: f32| -> f32 {
            let hand = hand(
                'ш',
                5,
                1.,
                Style {
                    speed,
                    ..Default::default()
                },
            );
            hand.body(None)[0]
                .windows(2)
                .map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]))
                .sum()
        };
        assert!(length(1.) < length(0.5) && length(0.5) < length(0.) * 0.95);
    }
    #[test]
    fn no_writing_of_any_letter_is_cut_by_its_line() {
        let upper = SMALL.to_uppercase();
        for ch in SMALL
            .chars()
            .chain(upper.chars())
            .chain("0123456789„“()/?!".chars())
            .chain(MORE.chars())
            .chain(MORE.replace(['ß', 'ÿ'], "").to_uppercase().chars())
            .chain(SIGNS.chars())
        {
            for seed in 0..400 {
                let style = STYLES[seed as usize % STYLES.len()];
                let hand = hand(ch, seed, 1., style);
                for p in hand.body(None).into_iter().chain(hand.marks()).flatten() {
                    let y = hand.place(p)[1];
                    assert!(
                        y > hand.nib() * 1.2 && y < LINE - hand.nib() * 1.2,
                        "{ch} is cut at {y} with seed {seed}"
                    );
                }
            }
        }
    }
    #[test]
    fn joins_meet_for_every_pair_whatever_the_variants() {
        for a in SMALL.chars().chain("АБВЗДКМОЮЯALORSZ".chars()) {
            for b in SMALL.chars() {
                let Some(join) = join(a, b) else {
                    let (a, b) = (letter(a).unwrap(), letter(b).unwrap());
                    assert!(
                        a.exit == Exit::Lift || (a.exit == Exit::High && b.entry == Entry::Low)
                    );
                    continue;
                };
                for (left, right) in [(1, 2), (37, 912)] {
                    let link = connection(a, join, left, 24., Style::default()).unwrap();
                    let next = render(b, Some(join), right, 24., Style::default());
                    let (end, start) = (nib(&link, 1.), nib(&next[0], 0.));
                    let width = advance(a).unwrap() * 24.;
                    assert!(
                        (end[0] - width - start[0]).abs() < 0.05
                            && (end[1] - start[1]).abs() < 0.05,
                        "gap in {a}{b}: {end:?} {start:?}"
                    );
                }
            }
        }
        for pair in ["аА", "О.", "а1", "1а", "а ", "’я"] {
            let mut chars = pair.chars();
            assert_eq!(
                join(chars.next().unwrap(), chars.next().unwrap()),
                None,
                "{pair}"
            );
        }
    }
    #[test]
    fn a_joined_letter_and_its_exit_are_one_line() {
        for ch in SMALL
            .chars()
            .filter(|&c| letter(c).unwrap().forms.iter().all(|f| f.leave.is_none()))
        {
            for seed in 0..6 {
                let body = render(ch, None, seed, 72., Style::default());
                let link = connection(ch, Join::Middle, seed, 72., Style::default()).unwrap();
                let (end, start) = (nib(&body[0], 1.), nib(&link, 0.));
                assert!(
                    (end[0] - start[0]).hypot(end[1] - start[1]) < 0.05,
                    "{ch} breaks before its join"
                );
            }
        }
    }
    #[test]
    fn the_same_letter_is_written_visibly_differently_but_never_changes_afterwards() {
        for ch in SMALL.chars() {
            let trail = |seed: u32| -> Vec<Point> {
                let layer = render(ch, None, seed, 100., Style::default());
                (0..=60).map(|i| nib(&layer[0], i as f32 / 60.)).collect()
            };
            assert_eq!(trail(5), trail(5));
            // Average distance between neighbouring writings, in ems.
            let mut apart = 0.;
            for seed in 0..10 {
                let (a, b) = (trail(seed), trail(seed + 1));
                apart += a
                    .iter()
                    .zip(&b)
                    .map(|(p, q)| (p[0] - q[0]).hypot(p[1] - q[1]))
                    .sum::<f32>()
                    / a.len() as f32
                    / 100.;
            }
            assert!(apart / 10. > 0.015, "{ch} varies only by {}", apart / 10.);
        }
    }
    #[test]
    fn ovals_run_counterclockwise_and_separate_strokes_lift_the_nib() {
        for ch in ['о', 'О', 'a', 'с'] {
            let ink = render(ch, None, 17, 96., Style::default());
            let points: Vec<_> = (0..=300).map(|i| nib(&ink[0], i as f32 / 300.)).collect();
            let area: f32 = points
                .windows(2)
                .map(|p| p[0][0] * p[1][1] - p[1][0] * p[0][1])
                .sum();
            assert!(area < 0., "oval motion reversed: {ch}");
        }
        for ch in ['Н', 'П', 'Т', 'к', 'ю'] {
            let ink = render(ch, None, 17, 96., Style::default());
            assert!(ink[0].strokes.len() > 1, "missing pen lift in {ch}");
        }
    }
}
