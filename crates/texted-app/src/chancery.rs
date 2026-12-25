//! «Канцелярський» in the editor: `suviy_hand::chancery` painted into masks.
use crate::{appearance, cursive::paint, graphics::CachedGlyph};
use std::sync::Arc;
use suviy_hand::Flourishes;
pub(crate) use suviy_hand::{chancery::face, Context};

/// Characters this hand lacks are written by the plain handwriting at this size.
pub(crate) fn plain_size() -> f32 {
    face().x_height() / suviy_hand::cursive::X_HEIGHT
}
/// How far to lower a plain character's cell, in ems, to share the baseline.
pub(crate) fn plain_drop() -> f32 {
    face().baseline() * (1. - plain_size())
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
pub(crate) fn render(
    ch: char,
    context: Context,
    seed: u32,
    em: f32,
    speed: f32,
) -> Vec<Arc<CachedGlyph>> {
    let layers = face().render(ch, context, seed, em, speed);
    layers.into_iter().filter_map(paint).collect()
}
/// The stroke from `chars[at]` towards whatever follows it.
pub(crate) fn connection(
    chars: &[char],
    at: usize,
    context: Context,
    seed: u32,
    em: f32,
    speed: f32,
) -> Option<Arc<CachedGlyph>> {
    paint(face().connection(chars, at, context, seed, em, speed)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        appearance::{VectorFontFamily, VectorTypography},
        editor_typography::VectorFont,
        graphics::DrawList,
    };

    #[test]
    fn no_character_is_faint_on_small_text() {
        let letters = "абвгґдеєжзиіїйклмнопрстуфхцчшщьюяabcdefghijklmnopqrstuvwxyz";
        let all = [letters, &letters.to_uppercase(), "0123456789.,!?:;-–—()«»"].concat();
        for ch in all.chars() {
            // Alone, joined and beside a long tail.
            for before in ["", "а", "р", "с"] {
                let mut chars: Vec<char> = before.chars().collect();
                chars.push(ch);
                let context = face().context(&chars, chars.len() - 1);
                for (seed, speed) in [(0, 0.), (1, 0.), (2, 1.)] {
                    let layers = render(ch, context, seed, 32., speed);
                    assert!(!layers.is_empty(), "{before}{ch}");
                    for layer in layers {
                        assert!(layer.coverage.iter().any(|&c| c > 200), "{ch} is faint");
                    }
                }
            }
        }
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
}
