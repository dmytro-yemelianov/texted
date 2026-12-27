//! Paints the handwriting engine's strokes into masks for the editor.
//!
//! The letters live in `suviy_hand`. The same strokes paint the permanent ink and drive the
//! pen. Nothing here has a clock.
use crate::{
    graphics::{CachedGlyph, GlyphKey},
    ink_path::Plan,
};
use std::sync::Arc;
use suviy_hand::{Point, Stroke, Style, Writing};

/// How the settings hold the pen.
pub(crate) fn style(settings: &crate::appearance::VectorTypography) -> Style {
    Style {
        nib: f32::from(settings.nib_tilt) / 100.,
        speed: f32::from(settings.writing_speed) / 100.,
    }
}

pub(crate) struct WrittenStroke {
    pub plan: Arc<Plan>,
    pub mark: bool,
    /// It was rubbed out and shows only a trace.
    pub gone: bool,
    /// How long the pen takes at the ordinary pace.
    pub seconds: f64,
    /// This layer belongs to the following character, though painted in the
    /// preceding cell. Its owner is one advance to the right.
    pub connection: bool,
    /// Top left corner of the letter's cell, in mask pixels from the mask's own corner.
    /// Slanted ink reaches beyond the cell, so the two differ.
    pub origin: Point,
    pub advance: f32,
    /// The strokes of the pen in mask pixels, `[x, y, width]`.
    pub strokes: Vec<Vec<[f32; 3]>>,
}
impl WrittenStroke {
    /// Where the unclipped mask goes for a cell at `cell`.
    pub fn rect(&self, cell: Point, mask: &CachedGlyph) -> [f32; 4] {
        [
            cell[0] - self.origin[0],
            cell[1] - self.origin[1],
            mask.width as f32,
            mask.height as f32,
        ]
    }
}

/// Paints pen strokes whose pressure is a share of `radius` into a mask.
pub(crate) fn coverage(width: u32, height: u32, inked: &[Stroke], radius: f32) -> Option<Vec<u8>> {
    let mut pixmap = tiny_skia::Pixmap::new(width, height)?;
    let mut paint = tiny_skia::Paint::default();
    paint.set_color_rgba8(255, 255, 255, 255);
    for stroke in inked {
        for pair in stroke.windows(2) {
            let mut path = tiny_skia::PathBuilder::new();
            path.move_to(pair[0].0[0], pair[0].0[1]);
            path.line_to(pair[1].0[0], pair[1].0[1]);
            let Some(path) = path.finish() else {
                continue;
            };
            pixmap.stroke_path(
                &path,
                &paint,
                &tiny_skia::Stroke {
                    width: radius * (pair[0].1 + pair[1].1),
                    line_cap: tiny_skia::LineCap::Round,
                    ..Default::default()
                },
                tiny_skia::Transform::identity(),
                None,
            );
        }
    }
    Some(pixmap.data().chunks_exact(4).map(|p| p[3]).collect())
}
/// One layer of a letter as a mask, with the route of the pen that writes it.
pub(crate) fn paint(writing: Writing) -> Option<Arc<CachedGlyph>> {
    let Writing {
        strokes,
        radius,
        width,
        height,
        ..
    } = writing;
    let mut mask = coverage(width, height, &strokes, radius)?;
    if let Some(tone) = writing.tone {
        for (i, ink) in mask.iter_mut().enumerate().filter(|(_, ink)| **ink > 0) {
            let i = i as u32;
            let share = tone.at((i % width) as f32, (i / width) as f32);
            *ink = (f32::from(*ink) * share).round() as u8;
        }
    }
    Some(Arc::new(CachedGlyph {
        key: GlyphKey(crate::graphics::next_font_id(), 0),
        smooth: true,
        width,
        height,
        coverage: mask,
        pen: Some(Arc::new(WrittenStroke {
            plan: Arc::new(Plan::traced(width, height, &strokes, radius)),
            mark: writing.mark,
            gone: false,
            seconds: writing.seconds,
            connection: writing.connection,
            origin: writing.origin,
            advance: writing.advance,
            strokes: strokes
                .iter()
                .map(|s| {
                    s.iter()
                        .map(|&([x, y], p)| [x, y, 2. * radius * p])
                        .collect()
                })
                .collect(),
        })),
    }))
}
#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    /// The height of a line in ems.
    const LINE: f32 = 1.12;
    use crate::{
        appearance::{VectorFontFamily, VectorTypography},
        editor_typography::VectorFont,
        graphics::DrawList,
    };
    const SMALL: &str = "абвгґдеєжзиіїйклмнопрстуфхцчшщьюяabcdefghijklmnopqrstuvwxyz";

    fn advance(ch: char) -> Option<f32> {
        suviy_hand::hands::cursive().advance(ch, Default::default())
    }
    fn render(ch: char, seed: u32, em: f32, style: Style) -> Vec<Arc<CachedGlyph>> {
        let face = suviy_hand::hands::cursive();
        crate::hands::render(
            face,
            ch,
            Default::default(),
            seed,
            em,
            style,
            Default::default(),
            Default::default(),
            1.,
        )
    }

    #[test]
    fn every_letter_digit_and_common_sign_is_authored() {
        let upper = SMALL.to_uppercase();
        for ch in SMALL
            .chars()
            .chain(upper.chars())
            .chain("0123456789.,:;!?…-–—'’«»„“”()/+=".chars())
        {
            assert!(advance(ch).is_some(), "missing {ch}");
            for seed in 0..12 {
                let layers = render(ch, seed, 32., Style::default());
                assert!(!layers.is_empty(), "nothing written for {ch}");
                for layer in &layers {
                    assert!(layer.coverage.iter().any(|&a| a > 128), "empty {ch}");
                    let pen = layer.pen.as_ref().unwrap();
                    assert!(
                        pen.origin[1] <= 0.
                            && layer.height as f32 - pen.origin[1] <= (32. * LINE).ceil() + 1.,
                        "{ch} leaves its line"
                    );
                    assert_eq!(pen.plan.coverage(layer, 1.), layer.coverage);
                }
            }
        }
    }
    const MORE: &str = "ёъыэßáàâäãåąéèêëęėěíìîïįóòôöõøúùûüůýÿńñňćčçśšşźžżłĺŕřġўǫ";
    const SIGNS: &str = "§±@#№$₴€£^&*{}[]<>~`%|\\_°×÷·•≈≠≤≥√∞πµ©®™¡¿‹›‚→←↔↑↓⇒✓✗♥♦♠♣☺☹★○●□☑■△▽";
    const GRID: &str = "─│┌┐└┘├┤┬┴┼═║╔╗╚╝╠╣╦╩╬╭╮╰╯░▒▓█▀▄▌▐";
    #[test]
    fn everything_on_a_keyboard_and_the_rest_of_europe_is_handwritten() {
        let upper = MORE.replace('ß', "").to_uppercase();
        for ch in ('!'..='~')
            .chain(MORE.chars())
            .chain(upper.chars().filter(|c| c.is_uppercase() && *c != 'Ÿ'))
            .chain(SIGNS.chars())
            .chain(GRID.chars())
        {
            assert!(advance(ch).is_some(), "missing {ch}");
            for seed in 0..2 {
                for style in STYLES {
                    let layers = render(ch, seed, 40., style);
                    assert!(!layers.is_empty(), "nothing written for {ch}");
                    assert!(layers.iter().all(|l| l.coverage.iter().any(|&a| a > 100)));
                }
            }
        }
    }
    #[test]
    fn signs_review() {
        review(
            "signs-0",
            &[
                "0 1 2 3 4 5 6 7 8 9  1  2  3  5  7  8  9",
                "111 222 333 444 555 666 777 888 999",
                "§§§§§ ±±±±± @@@@@ ##### №№№№№ $$$$",
                "^^^^ &&& ***** {{}} [[]] ₴₴₴₴₴ €€ ££",
                "<<<< >>>> ~~~~~ ````` %%% ||| \\\\\\ ___",
                "a_b  x[1] = {2 * 3}; if (a < b && c)",
            ],
        );
        review(
            "signs-1",
            &[
                "° × ÷ · • ≈ ≠ ≤ ≥ √ ∞ π µ © ® ™ ¡ ¿ ‹ › ‚",
                "→ ← ↔ ↑ ↓ ⇒ ✓ ✗ ♥ ♦ ♠ ♣ ☺ ☹ ★ ○ ● □ ☑ ■ △ ▽",
                "ё ъ ы э Ё Ъ Ы Э  объём  это  сыр  ß",
                "á à â ä ã å ą é ę ė ě í ï į ó ö õ ø ú ü ů ý",
                "ń ñ ç ś š ź ž ż ł ř  café naïve Łódź über",
                "Á Â Ä Å Ą É Ę Í Ö Ø Ü Ç Ś Š Ž Ż Ł Ñ",
            ],
        );
        let mut hurry = [""; 6];
        hurry.fill("1 2 3 5 7 8 9  25.12.2026  13857 1297");
        review_style("digits", &hurry, 64, |row| (0, row as u8 * 20));
        // Rows as close as lines of the editor get.
        review_grid(&[
            "┌──────┬──────┐  ╔══════╦══════╗  ╭─────╮",
            "│ так  │ ні   │  ║ ░░▒▒ ║ ▓▓██ ║  │ ☺ ♥ │",
            "├──────┼──────┤  ╠══════╬══════╣  ╰─────╯",
            "└──────┴──────┘  ╚══════╩══════╝  ▀▄▌▐ ░▒▓█",
        ]);
    }
    fn review_grid(rows: &[&str]) {
        let Some(dir) = std::env::var_os("SUVIY_CURSIVE_REVIEW") else {
            return;
        };
        let mut draws = DrawList::default();
        draws.reset(0x23201b);
        for (row, &text) in rows.iter().enumerate() {
            let mut font = VectorFont::new(VectorTypography {
                family: VectorFontFamily::Cursive,
                size_px: 64,
                ..Default::default()
            });
            let pitch = 64. * LINE;
            font.draw_at(
                &mut draws,
                text,
                [24., 12. + row as f32 * pitch],
                [0., 0., 1200., 660.],
                0xf2e5cd,
                row,
                0,
            );
        }
        save_review(&dir, "grid", &draws);
    }
    const STYLES: [Style; 4] = [
        Style { nib: 0., speed: 0. },
        Style { nib: 1., speed: 0. },
        Style {
            nib: 0.,
            speed: 0.5,
        },
        Style { nib: 1., speed: 1. },
    ];
    #[test]
    fn a_turned_nib_thickens_downstrokes_and_dots_keep_their_weight() {
        let ink = |nib: f32| -> (f32, f32) {
            // «/» runs down the slant; a join rises along the nib's edge.
            let amount = |g: &CachedGlyph| g.coverage.iter().map(|&a| f32::from(a)).sum::<f32>();
            let style = Style {
                nib,
                ..Default::default()
            };
            let writer = crate::hands::Writer::new(
                suviy_hand::hands::cursive(),
                Default::default(),
                &['и', 'н'],
                0,
            );
            let writer = writer.unwrap();
            let join = crate::hands::connection(
                &writer,
                (3, style),
                (0, style),
                96.,
                Default::default(),
                Default::default(),
                1.,
            )
            .unwrap();
            (amount(&render('/', 3, 96., style)[0]), amount(&join))
        };
        let (round, broad) = (ink(0.), ink(1.));
        assert!(
            broad.0 / broad.1 > round.0 / round.1 * 1.15,
            "{round:?} {broad:?}"
        );
        // A full stop stays as heavy as it was.
        let dot = |speed: f32| {
            let g = &render(
                '.',
                3,
                96.,
                Style {
                    speed,
                    ..Default::default()
                },
            )[0];
            g.coverage.iter().map(|&a| f32::from(a)).sum::<f32>()
        };
        assert!(dot(1.) > dot(0.) * 0.7);
    }
    #[test]
    fn sheets_review() {
        review(
            "alphabet",
            &[
                "а б в г ґ д е є ж з и і ї й к л м",
                "н о п р с т у ф х ц ч ш щ ь ю я",
                "А Б В Г Ґ Д Е Є Ж З И І Ї Й К Л",
                "М Н О П Р С Т У Ф Х Ц Ч Ш",
                "Щ Ь Ю Я  0 1 2 3 4 5 6 7 8 9",
                "« » „ “ ( ) ? ! : ; … - – — + = /",
            ],
        );
        review(
            "latin",
            &[
                "a b c d e f g h i j k l m n o",
                "p q r s t u v w x y z",
                "A B C D E F G H I J K L M",
                "N O P Q R S T U V W X Y Z",
                "The quick brown fox jumps over",
                "the lazy dog. Suviy editor, hello!",
            ],
        );
        review(
            "words",
            &[
                "Щоденник записую щовечора вдома",
                "Сьогодні добре працював, їжа смачна",
                "Жовте вікно, хліб, цукор, буква Ґ",
                "Diary: Привіт, hello, 25 грудня 2026",
                "тепле літо, зелений ліс, глибока ріка",
                "з’їв яблуко — любов, юшка, об’єднання",
            ],
        );
        review(
            "ge",
            &[
                "ґ ґ ґ ґ  ґґґ  ч ч ччч  г г ггг",
                "ґанок ґудзик ґава аґрус дзиґа",
                "ґрунт ґрати ґніт Ґанок леґінь",
            ],
        );
        review(
            "repeats",
            &[
                "аааааааа  нннннннн  оооооооо",
                "дддддддд  кккккккк  рррррррр",
                "вввввввв  зззззззз  уууууууу",
                "ееееееее  тттттттт  яяяяяяяя",
                "мама мама мама мама мама",
                "вода вода вода  book book book",
            ],
        );
        review(
            "pairs",
            &[
                "ол ом оя ов оо об од ок ос от ою",
                "вл вм вя ви ве во вв ьо ью юл юм",
                "ал ам ая аб ав аг аґ ад ає аж аз",
                "ху цу чу шу щу фу єю її йо лл мм",
                "бо ба би бу бр фа фо фі рр ро ря",
                "br os we vi wo th ff ll sh qu ing",
            ],
        );
    }
    #[test]
    fn small_letters_review() {
        let rows: Vec<String> = SMALL
            .chars()
            .map(|c| format!("{c} {c} {c} {c} {c}{c}{c} о{c}а{c}и"))
            .collect();
        for (page, rows) in rows.chunks(4).enumerate() {
            let rows: Vec<_> = rows.iter().map(String::as_str).collect();
            review_at(&format!("small-{page:02}"), &rows, 98);
        }
    }
    #[test]
    fn capitals_review() {
        let upper = SMALL.to_uppercase();
        let rows: Vec<String> = upper
            .chars()
            .chain("0123456789".chars())
            .collect::<Vec<_>>()
            .chunks(3)
            .map(|c| c.iter().map(|c| format!("{c} {c} {c}а{c}он  ")).collect())
            .collect();
        for (page, rows) in rows.chunks(6).enumerate() {
            let rows: Vec<_> = rows.iter().map(String::as_str).collect();
            review(&format!("capitals-{page:02}"), &rows);
        }
    }
    #[test]
    fn style_review() {
        let text = "Щоденник, добре працював. Diary 2026";
        let rows = [text; 6];
        review_style("speed", &rows, 64, |row| (0, row as u8 * 20));
        review_style("nib", &rows, 64, |row| (row as u8 * 20, 0));
        review_style("both", &rows, 64, |row| (60, row as u8 * 20));
    }
    #[test]
    fn marks_review() {
        let text = include_str!("../../../examples/handwriting-marks.txt");
        let rows: Vec<_> = text.lines().filter(|l| !l.is_empty()).collect();
        for (page, rows) in rows.chunks(6).enumerate() {
            review(&format!("marks-{page:02}"), rows);
        }
    }
    fn review(name: &str, rows: &[&str]) {
        review_at(name, rows, 64);
    }
    fn review_at(name: &str, rows: &[&str], size_px: u16) {
        review_style(name, rows, size_px, |_| (0, 0));
    }
    /// Rows typed at a steady pace of 0, 4, 7 and 10, then one speeding up letter by letter.
    #[test]
    fn pace_review() {
        let Some(dir) = std::env::var_os("SUVIY_CURSIVE_REVIEW") else {
            return;
        };
        let mut draws = DrawList::default();
        draws.reset(0x23201b);
        for row in 0..5 {
            let mut buffer = texted_buffer::TextBuffer::new();
            for (i, ch) in "Щоденник, добре працював. Diary".chars().enumerate()
            {
                let pace = [0, 4, 7, 10, (i / 2).min(10) as u8][row];
                buffer.insert_at_pace(buffer.cursor_offset(), &ch.to_string(), pace);
            }
            let mut font = VectorFont::new(VectorTypography {
                family: VectorFontFamily::Cursive,
                size_px: 64,
                ..Default::default()
            });
            font.source = Some(buffer.create_snapshot());
            font.draw_at(
                &mut draws,
                "Щоденник, добре працював. Diary",
                [24., 12. + row as f32 * 105.],
                [0., 0., 1200., 660.],
                0xf2e5cd,
                0,
                0,
            );
        }
        save_review(&dir, "pace", &draws);
    }
    /// `style` gives the nib tilt and writing speed of each row.
    fn review_style(name: &str, rows: &[&str], size_px: u16, style: fn(usize) -> (u8, u8)) {
        let Some(dir) = std::env::var_os("SUVIY_CURSIVE_REVIEW") else {
            return;
        };
        let mut draws = DrawList::default();
        draws.reset(0x23201b);
        for (row, &text) in rows.iter().enumerate() {
            let (nib_tilt, writing_speed) = style(row);
            let mut font = VectorFont::new(VectorTypography {
                family: VectorFontFamily::Cursive,
                size_px,
                nib_tilt,
                writing_speed,
                ..Default::default()
            });
            font.draw_at(
                &mut draws,
                text,
                [24., 12. + row as f32 * size_px as f32 * 1.64],
                [0., 0., 1200., 660.],
                0xf2e5cd,
                row,
                0,
            );
        }
        save_review(&dir, name, &draws);
    }
    pub(crate) fn save_review(dir: &std::ffi::OsStr, name: &str, draws: &DrawList) {
        let mut raster = crate::raster::Rasterizer::default();
        let pixels = raster
            .render(
                draws,
                1200,
                660,
                crate::framebuffer::ScreenMapping::new((1200, 660), None),
            )
            .unwrap();
        let mut ppm = b"P6\n1200 660\n255\n".to_vec();
        ppm.extend(pixels);
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(
            std::path::PathBuf::from(dir).join(format!("{name}.ppm")),
            ppm,
        )
        .unwrap();
    }
}
