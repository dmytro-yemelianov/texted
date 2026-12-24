use super::*;
use texted_buffer::{
    paragraphs::{ParagraphRole, ParagraphStyle},
    TextBuffer,
};
fn section() -> ParagraphStyle {
    ParagraphStyle {
        role: ParagraphRole::Section,
        new_page: true,
        seed: None,
    }
}
fn ink(_: char) -> Option<Rect> {
    Some(Rect {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
    })
}
fn pages(snapshot: &BufferSnapshot, spec: PageSpec) -> Vec<PageScene> {
    let mut cursor = PageCursor::default();
    let mut result = Vec::new();
    loop {
        let scene = layout_page(snapshot, spec, 0.5, cursor, &|| false, ink).unwrap();
        assert!(!scene.glyphs.is_empty());
        assert!(scene
            .glyphs
            .iter()
            .all(|g| g.hit.y + g.hit.h <= scene.text.y + scene.text.h + 0.01));
        let next = scene.next;
        result.push(scene);
        if let Some(next) = next {
            assert!(next.scalar > cursor.scalar);
            cursor = next;
        } else {
            break;
        }
        assert!(result.len() < 100);
    }
    result
}
fn three(new_page: bool) -> TextBuffer {
    let text="Ранок\n\nСвітло приходить до тихого саду.\n\nПолудень\n\nЛистя поволі торкається сторінки.\n\nВечір\n\nОстаннє слово залишається з нами.";
    let mut buffer = TextBuffer::from_string(text.into());
    for title in ["Ранок", "Полудень", "Вечір"] {
        let at = text[..text.find(title).unwrap()].chars().count();
        buffer
            .set_paragraph_style(
                at,
                Some(ParagraphStyle {
                    new_page,
                    ..section()
                }),
            )
            .unwrap();
    }
    buffer
}
#[test]
fn three_sections_have_distinct_stable_headpieces_initials_and_finials() {
    for new_page in [true, false] {
        let mut buffer = three(new_page);
        let spec = PageSpec {
            closing_ornament: true,
            opening_divider: false,
            ..Default::default()
        };
        let scenes = pages(&buffer.create_snapshot(), spec);
        assert_eq!(scenes.len(), if new_page { 3 } else { 1 });
        let ornaments: Vec<_> = scenes
            .iter()
            .flat_map(|s| s.section_ornaments.iter())
            .collect();
        let seeds: Vec<_> = ornaments
            .iter()
            .filter(|o| !o.closing)
            .map(|o| o.seed)
            .collect();
        assert_eq!(seeds.len(), 3);
        assert_ne!(seeds[0], seeds[1]);
        assert_ne!(seeds[1], seeds[2]);
        assert_eq!(ornaments.iter().filter(|o| o.closing).count(), 3);
        assert_eq!(
            scenes
                .iter()
                .flat_map(|s| &s.glyphs)
                .filter(|g| g.initial)
                .count(),
            3
        );
        let glyphs: Vec<_> = scenes.iter().flat_map(|s| &s.glyphs).collect();
        let source = buffer.create_snapshot();
        let seen: Vec<_> = glyphs
            .iter()
            .flat_map(|g| g.source.clone())
            .filter(|p| !source.content.char(*p).is_whitespace())
            .collect();
        let expected: Vec<_> = source
            .content
            .chars()
            .enumerate()
            .filter(|(_, c)| !c.is_whitespace())
            .map(|(p, _)| p)
            .collect();
        assert_eq!(seen, expected);
        let prior = source.paragraphs.clone();
        buffer.insert(0, "Передмова\n\n");
        let edited = pages(&buffer.create_snapshot(), spec);
        let after: Vec<_> = edited
            .iter()
            .flat_map(|s| &s.section_ornaments)
            .filter(|o| !o.closing)
            .map(|o| o.seed)
            .collect();
        assert_eq!(after, seeds);
        buffer.undo();
        assert_eq!(buffer.create_snapshot().paragraphs, prior);
        assert_eq!(pages(&buffer.create_snapshot(), spec), scenes);
        buffer.redo();
        assert_eq!(pages(&buffer.create_snapshot(), spec), edited);
    }
}
#[test]
fn heading_stays_with_following_body_at_every_near_bottom_position() {
    for lines in 25..50 {
        let prefix = "рядок\n".repeat(lines);
        let text=format!("{prefix}\nЗаголовок\n\nНаступний абзац має залишатися поруч із заголовком.\nЦе другий рядок.");
        let mut buffer = TextBuffer::from_string(text.clone());
        let at = text[..text.find("Заголовок").unwrap()].chars().count();
        buffer
            .set_paragraph_style(
                at,
                Some(ParagraphStyle {
                    role: ParagraphRole::Heading,
                    new_page: false,
                    seed: None,
                }),
            )
            .unwrap();
        let body = text[..text.find("Наступний").unwrap()].chars().count();
        let scenes = pages(
            &buffer.create_snapshot(),
            PageSpec {
                initial_lines: 0,
                opening_divider: false,
                ..Default::default()
            },
        );
        let heading_page = scenes
            .iter()
            .position(|s| s.glyphs.iter().any(|g| g.source.start == at))
            .unwrap();
        assert!(
            scenes[heading_page]
                .glyphs
                .iter()
                .any(|g| g.source.start == body),
            "orphan heading after {lines} lines"
        );
    }
}
#[test]
fn explicit_body_overrides_global_opening_and_section_break_never_makes_blank_page() {
    let mut buffer = TextBuffer::from_string("Звичайний текст\n\nРозділ\n\nІнший текст".into());
    buffer
        .set_paragraph_style(
            0,
            Some(ParagraphStyle {
                role: ParagraphRole::Body,
                new_page: false,
                seed: None,
            }),
        )
        .unwrap();
    buffer.set_paragraph_style(18, Some(section())).unwrap();
    let scenes = pages(
        &buffer.create_snapshot(),
        PageSpec {
            opening: Opening::Illuminated,
            ..Default::default()
        },
    );
    assert_eq!(scenes.len(), 2);
    assert!(scenes[0].headpiece.is_none());
    assert!(scenes[0].glyphs.iter().all(|g| g.role == GlyphRole::Body));
    assert_eq!(scenes[1].section_ornaments.len(), 1);
    assert!(scenes[1].glyphs.iter().any(|g| g.initial));
}

#[test]
fn finials_fit_at_page_boundaries_for_supported_spacing() {
    for margin_mm in [18, 22, 36] {
        for font_points in [8, 12, 20] {
            for leading_percent in [120, 150, 200] {
                let spec = PageSpec {
                    margin_mm,
                    font_points,
                    initial_lines: 0,
                    closing_ornament: true,
                    opening_divider: false,
                    typography: Typography {
                        leading_percent,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let em = f32::from(font_points);
                let leading = em * f32::from(leading_percent) / 100.0;
                let height = A4[1] - 2.0 * f32::from(margin_mm) * PT_PER_MM;
                let capacity = ((height - em) / leading).floor() as usize + 1;
                for n in capacity - 3..=capacity + 2 {
                    let text = "рядок\n".repeat(n);
                    let buffer = TextBuffer::from_string(text.clone());
                    let scenes = pages(&buffer.create_snapshot(), spec);
                    assert!(scenes.last().unwrap().closing.is_some(),
                        "finial disappeared: margin={margin_mm}, em={font_points}, leading={leading_percent}, rows={n}");
                    assert_eq!(scenes.iter().filter(|p| p.closing.is_some()).count(), 1);
                    assert_eq!(
                        scenes
                            .iter()
                            .flat_map(|p| &p.glyphs)
                            .filter(|g| g.ch == 'р')
                            .count(),
                        n
                    );
                }
            }
        }
    }
}

#[test]
fn consecutive_headings_stay_with_the_following_initial_and_body() {
    for initial_lines in [0, 4] {
        for lines in 15..45 {
            let text = format!("{}\nЧастина перша\n\nРозділ про сад\nДругий рядок заголовка\n\nЇжак береже тишу.\nНаступний рядок оповіді.\nЩе один рядок.\nОстанній рядок.", "рядок\n".repeat(lines));
            let mut buffer = TextBuffer::from_string(text.clone());
            let headings: Vec<_> = ["Частина перша", "Розділ про сад"]
                .into_iter()
                .map(|s| text[..text.find(s).unwrap()].chars().count())
                .collect();
            for at in &headings {
                buffer
                    .set_paragraph_style(
                        *at,
                        Some(ParagraphStyle {
                            role: ParagraphRole::Heading,
                            new_page: false,
                            seed: None,
                        }),
                    )
                    .unwrap();
            }
            let body = text[..text.find("Їжак").unwrap()].chars().count();
            let scenes = pages(
                &buffer.create_snapshot(),
                PageSpec {
                    initial_lines,
                    initial_every_paragraph: true,
                    opening_divider: false,
                    ..Default::default()
                },
            );
            for heading in headings {
                let page = scenes
                    .iter()
                    .find(|s| s.glyphs.iter().any(|g| g.source.start == heading))
                    .unwrap();
                assert!(
                    page.glyphs.iter().any(|g| g.source.start == body),
                    "orphan heading at {heading}, after {lines} rows, initial {initial_lines}"
                );
            }
        }
    }
}

#[test]
fn oversized_heading_can_continue_without_blank_pages_or_lost_text() {
    let text = format!(
        "Передмова.\n\n{}\n\nЇжак береже тишу.\nДругий рядок оповіді.",
        "Довгий заголовок ".repeat(300)
    );
    let mut buffer = TextBuffer::from_string(text.clone());
    buffer
        .set_paragraph_style(
            "Передмова.\n\n".chars().count(),
            Some(ParagraphStyle {
                role: ParagraphRole::Heading,
                new_page: false,
                seed: None,
            }),
        )
        .unwrap();
    let snapshot = buffer.create_snapshot();
    let scenes = pages(
        &snapshot,
        PageSpec {
            font_points: 20,
            margin_mm: 36,
            opening_divider: false,
            ..Default::default()
        },
    );
    assert!(scenes.len() > 2);
    let source: String = scenes
        .iter()
        .flat_map(|s| &s.glyphs)
        .flat_map(|g| snapshot.content.slice(g.source.clone()).chars())
        .filter(|c| !c.is_whitespace())
        .collect();
    assert_eq!(
        source,
        text.chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
    );
}
