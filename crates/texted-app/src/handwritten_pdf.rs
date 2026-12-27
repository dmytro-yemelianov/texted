//! The document as a letter: A4 pages written by the editor's hand with ink that soaks into
//! paper. Only the ink is saved, so that it can be printed on real paper, and under it words
//! that nobody sees, for search and for copying.
use crate::{
    appearance::{self, VectorFontFamily, VectorTypography},
    editor_typography::{hurry, seed_of},
    hands,
    publication_pdf::{check_cancel, save, Report},
    writing::Writing,
};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, TextStr};
use std::path::Path;
use suviy_live::{Flourishes, Known, Live, Options, Paper, Real};
use texted_buffer::BufferSnapshot;

mod words;
use words::Words;

/// How to write it, as the editor does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Letter {
    pub typography: VectorTypography,
    pub paper: Paper,
    pub writing: Writing,
}
/// In millimetres.
const A4: [f32; 2] = [210., 297.];
const MARGIN: f32 = 20.;
const POINT: f32 = 72. / 25.4;
/// Fine enough for print, and a page still fits the memory of any Mac.
const DPI: f32 = 400.;
const MOST_PAGES: usize = 200;
/// More characters than a page has room for.
const PAGE: usize = 6000;

impl Letter {
    /// None if the editor's letters are not written by hand.
    pub fn new(settings: &appearance::Appearance) -> Option<Self> {
        let typography = settings.vector_typography;
        (settings.vector_editor() && hands::face(typography.family).is_some()).then_some(Self {
            typography,
            paper: settings.paper,
            writing: settings.writing,
        })
    }
    fn hand(&self) -> Result<Live, String> {
        let set = &self.typography;
        let face = hands::face(set.family).ok_or("Почерку вже немає в теці")?;
        // People write smaller where no lines tell them how high letters are.
        let small = if self.paper == Paper::Plain { 3. } else { 5. };
        let size = small / face.x_height();
        let mut live = Live::default();
        let hand = match set.family {
            VectorFontFamily::Chancery => "chancery",
            VectorFontFamily::Bastarda => "bastarda",
            VectorFontFamily::Own(_) => "own",
            _ => "cursive",
        };
        if let hands::Held::Own(face) = face {
            live.set_face(face);
        }
        let style = crate::cursive::style(set);
        live.set(Options {
            hand: hand.into(),
            size,
            line: (self.paper == Paper::Plain).then(|| size * f32::from(set.line_spacing) / 100.),
            width: Some(A4[0] - 2. * MARGIN),
            height: Some(A4[1] - 2. * MARGIN),
            speed: style.speed,
            nib: style.nib,
            flourishes: match set.flourishes {
                appearance::Flourishes::Off => Flourishes::Off,
                appearance::Flourishes::Modest => Flourishes::Modest,
                appearance::Flourishes::Rich => Flourishes::Rich,
                appearance::Flourishes::Grand => Flourishes::Grand,
            },
            tool: set.tool,
            paper: self.paper,
            typos: f32::from(self.writing.typos) / 100.,
            mistakes: f32::from(self.writing.mistakes) / 100.,
            doubts: f32::from(self.writing.doubts) / 100.,
            mended: f32::from(self.writing.mended) / 100.,
            mend: self.writing.mend(),
            ..Options::default()
        })?;
        Ok(live)
    }
    /// The characters with the shapes they have in the editor, without the signs of styles.
    fn letters(&self, snapshot: &BufferSnapshot) -> Vec<Known> {
        let mut all = Vec::with_capacity(snapshot.content.len_chars());
        let mut at = 0;
        for (line, text) in snapshot.content.lines().enumerate() {
            let chars: Vec<char> = text.chars().collect();
            let marked = suviy_hand::signs::read(&chars);
            for (column, (&ch, marked)) in chars.iter().zip(marked).enumerate() {
                let known = snapshot.character_ids.written(at + column);
                if marked.sign {
                    continue;
                }
                let pace = known.filter(|_| self.typography.typing_pace);
                all.push(Known {
                    ch,
                    seed: seed_of(known.map(|k| k.0), line, column, ch),
                    styles: marked.styles,
                    hurry: pace.map_or(0., |k| hurry(k.1)),
                });
            }
            at += chars.len();
        }
        all
    }
}
/// Writes the whole document to a PDF file.
pub(crate) fn export(
    path: &Path,
    snapshot: &BufferSnapshot,
    letter: Letter,
    cancelled: &dyn Fn() -> bool,
) -> Result<Report, String> {
    let (bytes, mut report) = build(snapshot, letter, cancelled)?;
    save(path, &bytes, cancelled)?;
    report.bytes = bytes.len();
    Ok(report)
}
fn build(
    snapshot: &BufferSnapshot,
    letter: Letter,
    cancelled: &dyn Fn() -> bool,
) -> Result<(Vec<u8>, Report), String> {
    let letters = letter.letters(snapshot);
    let mut live = letter.hand()?;
    let mut pdf = Pdf::new();
    pdf.set_version(1, 7);
    let [catalog, tree, info] = [1, 2, 3].map(Ref::new);
    let mut next = 4;
    let mut id = || {
        next += 1;
        Ref::new(next - 1)
    };
    let mut pages = Vec::new();
    let mut words = Words::default();
    let font = id();
    let mut unsupported_clusters = 0;
    let mut from = 0;
    loop {
        check_cancel(cancelled)?;
        if pages.len() == MOST_PAGES {
            return Err(format!("Рукопис довший за {MOST_PAGES} сторінок"));
        }
        let part = &letters[from..(from + PAGE).min(letters.len())];
        live.set_written(part.iter().copied());
        let chars: Vec<char> = live.text().chars().collect();
        let page = live.page();
        let mut draw = Content::new();
        let at = |x: f32, y: f32| [(MARGIN + x) * POINT, (A4[1] - MARGIN - y) * POINT];
        words.lay(page, &chars, POINT, at, &mut draw);
        // Characters that were joined into one are counted as typed.
        let done = page.rest.map(|rest| typed(part, rest));
        unsupported_clusters += page.missing.chars().count();
        let written = live.on_paper(&Real {
            dpi: DPI,
            ..letter.writing.real()
        })?;
        check_cancel(cancelled)?;
        let [width, height] = written.sheet.size();
        let picture = jpeg(&written.sheet.ink(), width, height)?;
        let (image, content, page) = (id(), id(), id());
        let mut stream = pdf.image_xobject(image, &picture);
        stream.filter(Filter::DctDecode);
        stream.width(width as i32).height(height as i32);
        stream.color_space().device_rgb();
        stream.bits_per_component(8);
        stream.finish();
        let [x, y, w, h] = written.place;
        draw.transform([
            w * POINT,
            0.,
            0.,
            h * POINT,
            (MARGIN + x) * POINT,
            (A4[1] - MARGIN - y - h) * POINT,
        ])
        .x_object(Name(b"Ink"));
        pdf.stream(content, &draw.finish());
        let mut leaf = pdf.page(page);
        leaf.parent(tree)
            .media_box(Rect::new(0., 0., A4[0] * POINT, A4[1] * POINT))
            .contents(content);
        let mut resources = leaf.resources();
        resources.x_objects().pair(Name(b"Ink"), image);
        resources.fonts().pair(words::FONT, font);
        resources.finish();
        leaf.finish();
        pages.push(page);
        match done {
            Some(0) => return Err("Рядок не вміщується на сторінці".into()),
            Some(done) => from += done,
            None => break,
        }
    }
    words.font(&mut pdf, font, &mut id);
    pdf.catalog(catalog).pages(tree);
    pdf.pages(tree)
        .kids(pages.iter().copied())
        .count(pages.len() as i32);
    pdf.document_info(info)
        .creator(TextStr("Suviy"))
        .producer(TextStr(concat!("Suviy ", env!("CARGO_PKG_VERSION"))));
    let bytes = pdf.finish();
    let report = Report {
        pages: pages.len(),
        bytes: bytes.len(),
        unsupported_clusters,
    };
    Ok((bytes, report))
}
/// How many typed characters make the first `rest` written ones.
fn typed(letters: &[Known], rest: usize) -> usize {
    let mut live = Live::default();
    let (mut low, mut high) = (rest, letters.len());
    // Few letters are typed in parts, so the answer is close to `rest`.
    while low < high {
        let middle = low + (high - low) / 2;
        live.set_written(letters[..middle].iter().copied());
        if live.len() < rest {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    low
}
/// Ink on white. Fine lines keep their colour, which halving it would blur.
fn jpeg(ink: &[u8], width: usize, height: usize) -> Result<Vec<u8>, String> {
    let mut white = Vec::with_capacity(width * height * 3);
    for point in ink.chunks_exact(4) {
        let cover = u32::from(point[3]);
        white.extend(
            point[..3]
                .iter()
                .map(|&c| (255 - (255 - u32::from(c)) * cover / 255) as u8),
        );
    }
    let side = |v: usize| u16::try_from(v).map_err(|_| "The page is too large".to_owned());
    let mut file = Vec::new();
    let mut encoder = jpeg_encoder::Encoder::new(&mut file, 88);
    encoder.set_sampling_factor(jpeg_encoder::SamplingFactor::F_1_1);
    encoder
        .encode(
            &white,
            side(width)?,
            side(height)?,
            jpeg_encoder::ColorType::Rgb,
        )
        .map_err(|e| e.to_string())?;
    Ok(file)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::appearance::{Appearance, EditorRender};
    use texted_buffer::TextBuffer;

    fn settings(family: VectorFontFamily) -> Appearance {
        Appearance {
            editor_render: EditorRender::Vector,
            vector_typography: VectorTypography {
                family,
                ..Default::default()
            },
            ..Default::default()
        }
    }
    #[test]
    fn a_document_becomes_written_pages() {
        let letter = Letter::new(&settings(VectorFontFamily::Bastarda)).unwrap();
        assert!(Letter::new(&settings(VectorFontFamily::Caveat)).is_none());
        let text = "Люба Маріє! Чекай нас ~~у четвер~~ {{у пи\u{306}ятницю}}.\n".repeat(24);
        let snapshot = TextBuffer::from_string(text).create_snapshot();
        let (bytes, report) = build(&snapshot, letter, &|| false).unwrap();
        assert!(bytes.starts_with(b"%PDF-1.7"));
        assert!((2..=3).contains(&report.pages), "{report:?}");
        assert_eq!(report.unsupported_clusters, 0);
        // Words can be found: the page names its font, and the font tells its letters.
        let has = |what: &[u8]| bytes.windows(what.len()).any(|w| w == what);
        assert!(has(b"/Words") && has(b"/ToUnicode") && has(b"<041B>"));
        assert_eq!(
            build(&snapshot, letter, &|| true).unwrap_err(),
            "PDF export cancelled"
        );
        // A left hand smears what a right one leaves clean.
        let mut left = settings(VectorFontFamily::Bastarda);
        left.writing.hand = crate::writing::Hand::LeftSide;
        let left = Letter::new(&left).unwrap();
        assert!(build(&snapshot, left, &|| false).unwrap().0 != bytes);
        // An empty document is an empty sheet.
        let empty = TextBuffer::from_string(String::new()).create_snapshot();
        assert_eq!(build(&empty, letter, &|| false).unwrap().1.pages, 1);
    }
    #[test]
    fn slips_are_on_the_page_and_the_words_to_find_are_those_of_the_document() {
        let text = "Ранкове сонце розбудило маленьке містечко, і люди вийшли. ".repeat(24);
        let snapshot = TextBuffer::from_string(text).create_snapshot();
        let mut settings = settings(VectorFontFamily::Cursive);
        let plain = Letter::new(&settings).unwrap();
        (settings.writing.typos, settings.writing.mistakes) = (20, 20);
        settings.writing.doubts = 10;
        let slips = Letter::new(&settings).unwrap();
        let written = |letter: &Letter| {
            let mut live = letter.hand().unwrap();
            live.set_written(letter.letters(&snapshot));
            (live.text(), live.svg(), live.page().rest)
        };
        let (a, b) = (written(&plain), written(&slips));
        assert_eq!(a.0, b.0);
        assert_ne!(a.1, b.1);
        // Mending takes room, so less of the text fits a page.
        assert!(b.2.unwrap() < a.2.unwrap());
        let pages = |l| build(&snapshot, l, &|| false).unwrap().1.pages;
        // A pencil rubs them out, and the words to find are still the same.
        settings.vector_typography.tool = suviy_hand::Tool::Pencil2B;
        settings.writing.mend = crate::writing::Mend::Erase;
        let rubbed = Letter::new(&settings).unwrap();
        assert_eq!(written(&rubbed).0, a.0);
        assert!(pages(rubbed) >= 1);
        let [plain, slips] = [plain, slips].map(|l| build(&snapshot, l, &|| false).unwrap().1);
        assert_eq!(slips.unsupported_clusters, 0);
        assert!(slips.pages >= plain.pages);
    }
    #[test]
    fn letters_keep_the_shape_they_have_in_the_editor() {
        let letter = Letter::new(&settings(VectorFontFamily::Cursive)).unwrap();
        let mut buffer = TextBuffer::from_string("мама\nтато".into());
        let before = letter.letters(&buffer.create_snapshot());
        buffer.insert(0, "Ой, ");
        let after = letter.letters(&buffer.create_snapshot());
        assert_eq!(before, after[4..]);
    }
    #[test]
    fn typed_characters_are_counted_after_joining_marks() {
        let known = |ch| Known {
            ch,
            seed: 1,
            styles: 0,
            hurry: 0.,
        };
        let letters: Vec<_> = "ми\u{306} та".chars().map(known).collect();
        assert_eq!([1, 3, 5].map(|n| typed(&letters, n)), [1, 4, 6]);
    }
}
