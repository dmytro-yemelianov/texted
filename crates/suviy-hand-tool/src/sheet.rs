//! One picture with every form of every letter, the joins and some words. Letters and their
//! forms are numbered, so a remark can name one: «12, form 3».
use suviy_hand::{
    check::{LATIN, UKRAINIAN},
    hands,
    proof::Suspect,
    Face, Style, Writing,
};
use tiny_skia::{Color, LineCap, Paint, PathBuilder, Pixmap, Stroke, Transform};

const WIDTH: f32 = 1800.;
const MARGIN: f32 = 40.;
const EM: f32 = 72.;
const ROW: f32 = 128.;
/// Room for the joins of one letter.
const COLUMN: f32 = 430.;
const LABEL: f32 = 22.;
/// Taller sheets would take too much memory.
const TALLEST: f32 = 24_000.;
const INK: [u8; 3] = [35, 32, 48];
const GREY: [u8; 3] = [150, 120, 90];
const WORDS: &[&str] = &[
    "Щоденник записую щовечора вдома",
    "Жовте вікно, хліб, цукор, буква Ґ",
    "з’їв яблуко — любов, юшка, об’єднання",
    "Київ, Львів, Одеса, 25 грудня 2026",
    "молоко мама вода друзі удвох",
    "The quick brown fox jumps over",
    "the lazy dog, hello! coffee, will",
];

/// Written layers and where their frames go.
#[derive(Default)]
struct Page {
    ink: Vec<(Writing, [f32; 2], [u8; 3])>,
    at: [f32; 2],
}
impl Page {
    fn put(&mut self, layers: impl IntoIterator<Item = Writing>, x: f32, y: f32, color: [u8; 3]) {
        for layer in layers {
            let at = [x - layer.origin[0], y - layer.origin[1]];
            self.ink.push((layer, at, color));
        }
    }
    /// Writes text with its joins and returns its width.
    fn write(&mut self, face: &Face, text: &str, [x, y]: [f32; 2], em: f32, color: [u8; 3]) -> f32 {
        let chars: Vec<char> = text.chars().collect();
        let seed = |at: usize| (y as u32 * 31 + x as u32 + at as u32).wrapping_mul(0x9e37_79b9);
        self.write_as(face, &chars, seed, [x, y], em, color)
    }
    /// Writes characters with the given seeds.
    fn write_as(
        &mut self,
        face: &Face,
        chars: &[char],
        seed: impl Fn(usize) -> u32,
        [x, y]: [f32; 2],
        em: f32,
        color: [u8; 3],
    ) -> f32 {
        let style = Style::default();
        let mut pen = 0.;
        for (at, &ch) in chars.iter().enumerate() {
            let context = face.context(chars, at);
            self.put(
                face.render(ch, context, seed(at), em, style),
                x + pen,
                y,
                color,
            );
            let (this, next) = ((seed(at), style), (seed(at + 1), style));
            let join = face.connection(chars, at, context, this, next, em);
            self.put(join, x + pen, y, color);
            // A character the face lacks leaves a gap.
            pen += face.advance(ch, context).unwrap_or(0.3) * em;
        }
        pen
    }
    fn label(&mut self, number: usize, x: f32, y: f32) -> f32 {
        self.write(hands::cursive(), &number.to_string(), [x, y], LABEL, GREY)
    }
    /// Moves on if `width` more does not fit the row.
    fn fit(&mut self, width: f32) {
        if self.at[0] > MARGIN && self.at[0] + width > WIDTH - MARGIN {
            self.next_row();
        }
    }
    fn next_row(&mut self) {
        self.at = [MARGIN, self.at[1] + ROW];
    }
    /// A block of its own.
    fn next_part(&mut self) {
        self.next_row();
        self.at[1] += ROW * 0.4;
    }
}

/// Alphabets first, then the rest.
fn in_order(face: &Face) -> Vec<char> {
    let mut order: Vec<char> = Vec::new();
    for set in [UKRAINIAN, LATIN] {
        order.extend(set.chars().chain(set.to_uppercase().chars()));
    }
    order.retain(|&c| face.has(c));
    for ch in face.chars() {
        if !order.contains(&ch) && !face.fills_the_cell(ch) {
            order.push(ch);
        }
    }
    order
}
fn lay_out(face: &Face) -> Page {
    let mut page = Page {
        at: [MARGIN, MARGIN],
        ..Page::default()
    };
    for (number, ch) in in_order(face).into_iter().enumerate() {
        let forms = face.forms(ch).len();
        let cell = face.advance(ch, Default::default()).unwrap_or(0.) * EM + 16.;
        page.fit(34. + cell * forms as f32);
        let [x, y] = page.at;
        page.label(number + 1, x, y);
        for form in 0..forms {
            let x = x + 34. + cell * form as f32;
            let layers = face.render_form(ch, form, 7, EM, Style::default());
            page.put(layers, x, y, INK);
            if forms > 1 {
                page.label(form + 1, x + cell * 0.3, y + EM * 1.15);
            }
        }
        page.at[0] += 34. + cell * forms as f32 + 14.;
    }
    page.next_part();
    for (set, [a, b, c]) in [(UKRAINIAN, ["о", "а", "и"]), (LATIN, ["o", "a", "n"])] {
        for ch in set.chars().filter(|&c| face.has(c)) {
            page.fit(COLUMN);
            let at = page.at;
            let width = page.write(face, &format!("{ch}{ch}{ch}"), at, EM, INK);
            let text = format!("{a}{ch}{b}{ch}{c}");
            page.write(face, &text, [at[0] + width + 24., at[1]], EM, INK);
            page.at[0] += COLUMN;
        }
        page.next_row();
    }
    page.at[1] += ROW * 0.4;
    for (i, words) in WORDS.iter().enumerate() {
        let column = WIDTH / 2. - MARGIN;
        let at = [MARGIN + column * (i % 2) as f32, page.at[1]];
        page.write(face, words, at, EM * 0.8, INK);
        if i % 2 == 1 || i + 1 == WORDS.len() {
            page.next_row();
        }
    }
    page
}
/// The numbered suspects of a proof, each in a few of its pairs.
pub fn draw_suspects(face: &Face, suspects: &[Suspect]) -> Result<Vec<u8>, String> {
    const SHOWN: usize = 48;
    const PAIRS: usize = 4;
    const PAIR: f32 = 96.;
    let mut page = Page {
        at: [MARGIN, MARGIN],
        ..Page::default()
    };
    let block = 34. + PAIR * PAIRS as f32;
    for (number, suspect) in suspects.iter().take(SHOWN).enumerate() {
        page.fit(block);
        let [x, y] = page.at;
        page.label(number + 1, x, y);
        // Spread over the pairs: neighbours in the alphabet look alike.
        let shown = suspect.pairs.len().min(PAIRS);
        for i in 0..shown {
            let pair = &suspect.pairs[i * suspect.pairs.len() / shown];
            let at = [x + 34. + PAIR * i as f32, y];
            page.write_as(face, &pair.letters, |at| pair.seeds[at % 2], at, EM, INK);
        }
        page.at[0] += block + 14.;
    }
    page.next_row();
    paint(page)
}
/// The sheet as a PNG.
pub fn draw(face: &Face) -> Result<Vec<u8>, String> {
    paint(lay_out(face))
}
fn paint(page: Page) -> Result<Vec<u8>, String> {
    let height = page.at[1] + MARGIN;
    if height > TALLEST {
        return Err("the face has too many forms for one sheet".into());
    }
    let mut map = Pixmap::new(WIDTH as u32, height as u32).ok_or("the sheet is too large")?;
    map.fill(Color::from_rgba8(250, 246, 236, 255));
    for (writing, [x, y], [r, g, b]) in &page.ink {
        let mut paint = Paint::default();
        paint.set_color_rgba8(*r, *g, *b, 255);
        let place = Transform::from_translate(*x, *y);
        for pair in writing.strokes.iter().flat_map(|s| s.windows(2)) {
            let mut path = PathBuilder::new();
            path.move_to(pair[0].0[0], pair[0].0[1]);
            path.line_to(pair[1].0[0], pair[1].0[1]);
            let Some(path) = path.finish() else {
                continue;
            };
            let stroke = Stroke {
                width: writing.radius * (pair[0].1 + pair[1].1),
                line_cap: LineCap::Round,
                ..Stroke::default()
            };
            map.stroke_path(&path, &paint, &stroke, place, None);
        }
    }
    map.encode_png().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_shows_every_letter_once() {
        let face = hands::bastarda();
        let page = lay_out(face);
        let bottom = |(w, at, _): &(Writing, [f32; 2], [u8; 3])| at[1] + w.height as f32;
        let right = |(w, at, _): &(Writing, [f32; 2], [u8; 3])| at[0] + w.width as f32;
        assert!(page.ink.iter().all(|i| bottom(i) < page.at[1] + MARGIN));
        assert!(page.ink.iter().all(|i| right(i) <= WIDTH));
        let order = in_order(face);
        assert_eq!(order.len(), face.chars().len());
        assert_eq!(&order[..3], ['а', 'б', 'в']);
    }
}
