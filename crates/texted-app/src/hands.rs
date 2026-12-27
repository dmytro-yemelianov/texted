//! The engine's faces in the editor: their letters painted into masks.
use crate::{
    appearance::{self, VectorFontFamily},
    cursive::paint,
    graphics::CachedGlyph,
};
use std::sync::Arc;
pub(crate) mod library;
pub(crate) use suviy_hand::Context;
use suviy_hand::{hands, Face, Flourishes, Over, Style, Tool, Writing};

/// How a character looks beside its neighbours.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub(crate) enum Look {
    #[default]
    Plain,
    Heavy,
    /// Rubbed out: a trace of it is left.
    Gone,
    /// A sign that gives others their style. It is there to be edited, not read.
    Sign,
}
/// How pale a sign is.
const SIGN: f32 = 0.3;
/// How pale the trace of a letter is.
const TRACE: f32 = 0.17;

/// A face that stays as it is while someone writes with it.
pub(crate) enum Held {
    BuiltIn(&'static Face),
    Own(Arc<Face>),
}
impl std::ops::Deref for Held {
    type Target = Face;
    fn deref(&self) -> &Face {
        match self {
            Self::BuiltIn(face) => face,
            Self::Own(face) => face,
        }
    }
}
/// The face whose letters this family writes, if it is written by hand.
pub(crate) fn face(family: VectorFontFamily) -> Option<Held> {
    Some(match family {
        VectorFontFamily::Cursive => Held::BuiltIn(hands::cursive()),
        VectorFontFamily::Chancery => Held::BuiltIn(hands::chancery()),
        VectorFontFamily::Bastarda => Held::BuiltIn(hands::bastarda()),
        VectorFontFamily::Own(id) => Held::Own(library::face(id)?),
        VectorFontFamily::CormorantGaramond | VectorFontFamily::Caveat => return None,
    })
}
/// Who writes one character of a text.
pub(crate) struct Writer<'a> {
    pub face: &'a Face,
    /// The characters it sees, and where among them this one is. Two hands never join.
    pub chars: &'a [char],
    pub at: usize,
    pub context: Context,
    /// Size against the text's own, and how far to lower the cell, in ems.
    pub size: f32,
    pub drop: f32,
}
impl<'a> Writer<'a> {
    /// Characters the `own` face lacks are written by the plain hand, at a size that
    /// matches.
    pub fn new(
        own: &'a Face,
        flourishes: appearance::Flourishes,
        chars: &'a [char],
        at: usize,
    ) -> Option<Self> {
        let mut writer = Self {
            face: own,
            chars,
            at,
            context: Context::default(),
            size: 1.,
            drop: 0.,
        };
        if !own.has(chars[at]) && !own.divides(chars) {
            let plain = hands::cursive();
            if !plain.has(chars[at]) {
                return None;
            }
            let from = at - usize::from(at > 0 && !own.has(chars[at - 1]));
            let to = at + 1 + usize::from(chars.get(at + 1).is_some_and(|&c| !own.has(c)));
            let size = own.x_height() / plain.x_height();
            writer = Self {
                face: plain,
                chars: &chars[from..to],
                at: at - from,
                size,
                drop: own.baseline() * (1. - size),
                ..writer
            };
        }
        let context = writer.face.context(writer.chars, writer.at);
        writer.context = context.flourished(writer.chars, writer.at, flourishes.into());
        Some(writer)
    }
    /// What comes next, if this hand writes it too, and what that sees on its left.
    pub fn next(&self) -> Option<(char, Context)> {
        let next = *self.chars.get(self.at + 1)?;
        Some((next, self.face.context(self.chars, self.at + 1)))
    }
}

impl From<appearance::Flourishes> for Flourishes {
    fn from(chosen: appearance::Flourishes) -> Self {
        match chosen {
            appearance::Flourishes::Off => Self::Off,
            appearance::Flourishes::Modest => Self::Modest,
            appearance::Flourishes::Rich => Self::Rich,
            appearance::Flourishes::Grand => Self::Grand,
        }
    }
}

/// The letter's ink and, apart, the dots and breves written once the word is done.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render(
    face: &Face,
    ch: char,
    context: Context,
    seed: u32,
    em: f32,
    style: Style,
    look: Look,
    tool: Tool,
    share: f32,
) -> Vec<Arc<CachedGlyph>> {
    let layers = face.render(ch, context, seed, em, style).into_iter();
    let unit = face.x_height() * em;
    layers
        .filter_map(|w| shown(shrink(w.with(tool, unit, seed), face, em, share), look))
        .collect()
}
/// Gives a letter the shape it has in small words, unless `share` is 1.
fn shrink(writing: Writing, face: &Face, em: f32, share: f32) -> Writing {
    if share >= 1. {
        return writing;
    }
    writing.small(share, face.x_height() * em, face.baseline() * em)
}
fn shown(writing: Writing, look: Look) -> Option<Arc<CachedGlyph>> {
    match look {
        Look::Plain => paint(writing),
        Look::Heavy => paint(writing.pressed()),
        Look::Sign | Look::Gone => {
            let mut mask = Arc::into_inner(paint(writing)?)?;
            let gone = look == Look::Gone;
            if let Some(pen) = mask.pen.as_mut().and_then(Arc::get_mut) {
                pen.gone = gone;
            }
            let pale = if gone { TRACE } else { SIGN };
            for ink in &mut mask.coverage {
                *ink = (f32::from(*ink) * pale).round() as u8;
            }
            Some(Arc::new(mask))
        }
    }
}
/// A stroke over finished words, `width` pixels long. `owner` is where the character begins
/// that completes it, from the start of the stretch: the pen makes the stroke after it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn cross(
    face: &Face,
    over: Over,
    [width, top]: [f32; 2],
    seed: u32,
    em: f32,
    owner: f32,
    tool: Tool,
    share: f32,
) -> Option<Arc<CachedGlyph>> {
    let writing = face.cross(over, width, top, seed, em)?;
    let writing = writing.with(tool, face.x_height() * em, seed);
    let mut writing = writing.broad(suviy_hand::small::pen(share));
    writing.origin[0] += owner;
    paint(writing)
}
/// The stroke towards whatever follows.
pub(crate) fn connection(
    writer: &Writer,
    this: (u32, Style),
    next: (u32, Style),
    em: f32,
    look: Look,
    tool: Tool,
    share: f32,
) -> Option<Arc<CachedGlyph>> {
    let Writer {
        face,
        chars,
        at,
        context,
        ..
    } = *writer;
    let join = face.connection(chars, at, context, this, next, em)?;
    let join = join.with(tool, face.x_height() * em, this.0);
    shown(shrink(join, face, em, share), look)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{appearance::VectorTypography, editor_typography::VectorFont, graphics::DrawList};

    #[test]
    fn a_face_writes_its_own_ornament_for_signs_it_lacks() {
        let own = Face::read(&suviy_hand::Source {
            face: ("face.toml", "format = 1\nid = \"a\"\nname = \"A\"\nversion = \"1\"\nlicense = \"MIT\"\n[pen]\nx_height = 0.3\nbaseline = 0.76\nslant = 0.2\nhair = 0.03\n"),
            rules: ("rules.toml", "[[divider]]\nname = \"fir\"\nmark = \"***\"\nwidth = 7\n"),
            letters: &[("letters.txt", "letter о  width 1\n  form a\n    0,0 1,1\n")],
        })
        .unwrap();
        let ink = |text: &str| -> Vec<usize> {
            let chars: Vec<char> = text.chars().collect();
            let layers = (0..chars.len()).map(|at| {
                let Some(w) = Writer::new(&own, Default::default(), &chars, at) else {
                    return 0;
                };
                assert!(w.face.advance(chars[at], w.context).unwrap() > 0.);
                render(
                    w.face,
                    chars[at],
                    w.context,
                    3,
                    40.,
                    Style::default(),
                    Look::Plain,
                    Tool::Pen,
                    1.,
                )
                .len()
            });
            layers.collect()
        };
        assert_eq!(ink("***"), [0, 0, 1]);
        // Among words the signs stay what they are.
        assert!(!own.divides(&"***о".chars().collect::<Vec<_>>()));
        assert_eq!(ink("***о")[3], 1);
    }
    #[test]
    fn no_character_is_faint_on_small_text() {
        let letters = "абвгґдеєжзиіїйклмнопрстуфхцчшщьюяabcdefghijklmnopqrstuvwxyz";
        let all = [letters, &letters.to_uppercase(), "0123456789.,!?:;-–—()«»"].concat();
        for (face, ch) in [hands::chancery(), hands::bastarda()]
            .into_iter()
            .flat_map(|f| all.chars().map(move |c| (f, c)))
        {
            // Alone, joined and beside a long tail.
            for before in ["", "а", "р", "с"] {
                let mut chars: Vec<char> = before.chars().collect();
                chars.push(ch);
                let context = face.context(&chars, chars.len() - 1);
                for (seed, speed) in [(0, 0.), (1, 0.), (2, 1.)] {
                    let style = Style { nib: 0., speed };
                    let layers = render(
                        face,
                        ch,
                        context,
                        seed,
                        32.,
                        style,
                        Look::Plain,
                        Tool::Pen,
                        1.,
                    );
                    assert!(!layers.is_empty(), "{before}{ch}");
                    for layer in layers {
                        assert!(
                            layer.coverage.iter().any(|&c| c > 200),
                            "{} {ch} is faint",
                            face.name
                        );
                    }
                }
            }
        }
    }
    /// Pictures to look at: set `SUVIY_CURSIVE_REVIEW` to a directory.
    #[test]
    fn bastarda_review() {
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
                    "a b c d e f g h i j k l m",
                    "n o p q r s t u v w x y z",
                    "0123456789 !?:;-—()«»",
                ],
            ),
            (
                "capitals",
                64,
                [
                    "А Б В Г Ґ Д Е Є Ж З И І Ї Й",
                    "К Л М Н О П Р С Т У Ф Х",
                    "Ц Ч Ш Щ Ь Ю Я A B C D E F G",
                    "H I J K L M N O P Q R S",
                    "T U V W X Y Z",
                ],
            ),
            (
                "joins",
                96,
                [
                    "мамамама молоко",
                    "дідусь удвох гуде, ольга",
                    "зозуля любов, хор, соловʼї",
                    "рука бере букет, їжа, щука",
                    "little hidden boy",
                ],
            ),
            (
                "words",
                40,
                [
                    "Їжак і Марія, 25.12.2026 (№ 7)",
                    "Слава, добро, душа, філософ, щастя, об’їзд, вечір",
                    "Чуєш їх, доцю, га? Кумедна ж ти, прощайся без ґольфів!",
                    "Мама мила раму, тато читав: молоко, дід, баба",
                    "S’ensuit la lettre bastarde. Nous avons ceste faveur",
                ],
            ),
        ] {
            let mut draws = DrawList::default();
            draws.reset(0x23201b);
            for (row, text) in rows.iter().enumerate() {
                let mut font = VectorFont::new(VectorTypography {
                    family: VectorFontFamily::Bastarda,
                    size_px,
                    ..Default::default()
                });
                font.draw_at(
                    &mut draws,
                    text,
                    [
                        40.,
                        12. + row as f32 * size_px as f32 * if name == "joins" { 1.3 } else { 1.6 },
                    ],
                    [0., 0., 1200., 660.],
                    0xf2e5cd,
                    row,
                    0,
                );
            }
            crate::cursive::tests::save_review(&dir, &format!("bastarda-{name}"), &draws);
        }
    }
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
                    flourishes: appearance::Flourishes::Grand,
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
    #[test]
    fn signs_review() {
        let Some(dir) = std::env::var_os("SUVIY_CURSIVE_REVIEW") else {
            return;
        };
        let mut draws = DrawList::default();
        draws.reset(0x23201b);
        let families = [
            VectorFontFamily::Cursive,
            VectorFontFamily::Chancery,
            VectorFontFamily::Bastarda,
        ];
        let rows = [
            "Чекай ~~у четвер~~ __у п’ятницю__, ##не пізніше## о ==сьомій==",
            "^^може^^ %%ні%% ((так)) [[адреса]] **обов’язково**",
        ];
        for (i, family) in families.into_iter().enumerate() {
            for (j, row) in rows.iter().enumerate() {
                let mut font = VectorFont::new(VectorTypography {
                    family,
                    size_px: 40,
                    ..Default::default()
                });
                let at = [40., 20. + (i * 2 + j) as f32 * 100.];
                font.draw_at(&mut draws, row, at, [0., 0., 1200., 660.], 0xf2e5cd, i, 0);
            }
        }
        crate::cursive::tests::save_review(&dir, "signs-over", &draws);
    }
    #[test]
    fn words_float_about_their_line_and_stay_where_they_were_written() {
        for family in [VectorFontFamily::Cursive, VectorFontFamily::Bastarda] {
            let feet = |text: &str| -> Vec<f32> {
                let mut font = VectorFont::new(VectorTypography {
                    family,
                    size_px: 90,
                    ..Default::default()
                });
                let mut draws = DrawList::default();
                font.draw(&mut draws, text, [40., 10.], [0., 0., 9000., 200.], 0);
                let ink = draws.draws.iter().filter(|d| {
                    let pen = d.glyph.as_ref().unwrap().pen.as_ref().unwrap();
                    !pen.connection && !pen.mark
                });
                ink.map(|d| d.rect[1] + d.rect[3]).collect()
            };
            let words = vec!["ими"; 24].join(" ");
            let all = feet(&words);
            assert_eq!(all.len(), 72);
            let starts: Vec<_> = all.chunks(3).map(|word| word[0]).collect();
            let low = starts.iter().copied().fold(f32::MIN, f32::max);
            let high = starts.iter().copied().fold(f32::MAX, f32::min);
            assert!((3. ..14.).contains(&(low - high)), "{}", low - high);
            // Typing on leaves the ink where it is.
            let less = feet(&words[..words.len() - "ми ими".len()]);
            assert_eq!(all[..less.len()], less);
        }
    }
    #[test]
    fn tools_review() {
        let Some(dir) = std::env::var_os("SUVIY_CURSIVE_REVIEW") else {
            return;
        };
        for (name, family, color) in [
            ("cursive", VectorFontFamily::Cursive, 0x202020),
            ("bastarda", VectorFontFamily::Bastarda, 0x1d3c8f),
        ] {
            let mut draws = DrawList::default();
            draws.reset(0xfafafa);
            for (row, tool) in Tool::ALL.into_iter().enumerate() {
                let mut font = VectorFont::new(VectorTypography {
                    family,
                    size_px: 72,
                    tool,
                    ..Default::default()
                });
                let text = "Мамо, ~~пишу~~ тобі з дороги";
                let at = [40., 8. + row as f32 * 92.];
                font.draw_at(&mut draws, text, at, [0., 0., 1200., 660.], color, row, 0);
            }
            crate::cursive::tests::save_review(&dir, &format!("tools-{name}"), &draws);
        }
    }
}
