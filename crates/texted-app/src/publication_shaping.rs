//! Bounded LTR OpenType runs for Ukrainian/Latin publication text.
use crate::appearance::VectorFontFamily;
use std::{cell::RefCell, collections::HashMap};
use texted_layout::page::{OutlineGlyph, ShapedCluster, ShapedRun};
use unicode_script::{Script, UnicodeScript};
struct State {
    face: rustybuzz::Face<'static>,
    plans: HashMap<(rustybuzz::Script, bool, bool), rustybuzz::ShapePlan>,
}
impl State {
    fn new(family: VectorFontFamily) -> Self {
        let mut face = rustybuzz::Face::from_slice(crate::outline_font::data(family), 0)
            .expect("embedded OpenType font");
        face.set_variations(&[rustybuzz::Variation {
            tag: rustybuzz::ttf_parser::Tag::from_bytes(b"wght"),
            value: 400.,
        }]);
        Self {
            face,
            plans: HashMap::new(),
        }
    }
}
thread_local! { static STATE: RefCell<HashMap<VectorFontFamily,State>> = RefCell::new(HashMap::new()); }
pub fn shape(text: &str, kerning: bool, ligatures: bool) -> Vec<ShapedRun> {
    shape_with(
        VectorFontFamily::CormorantGaramond,
        text,
        kerning,
        ligatures,
    )
}
pub(crate) fn shape_with(
    family: VectorFontFamily,
    text: &str,
    kerning: bool,
    ligatures: bool,
) -> Vec<ShapedRun> {
    if text.is_empty() || text.chars().count() > 1024 {
        return Vec::new();
    }
    // OpenType features are script-specific. A Ukrainian paragraph must not
    // accidentally shape an embedded Latin word under the Cyrillic script tag.
    let mut result = Vec::new();
    let mut script = None;
    let mut start = 0;
    let mut scalar_start = 0;
    for (scalar, (byte, ch)) in text.char_indices().enumerate() {
        let current = ch.script();
        if matches!(
            current,
            Script::Common | Script::Inherited | Script::Unknown
        ) {
            continue;
        }
        if script.is_some_and(|old| old != current) {
            for mut run in shape_run(family, &text[start..byte], kerning, ligatures) {
                run.source = run.source.start + scalar_start..run.source.end + scalar_start;
                result.push(run);
            }
            start = byte;
            scalar_start = scalar;
        }
        script = Some(current);
    }
    for mut run in shape_run(family, &text[start..], kerning, ligatures) {
        run.source = run.source.start + scalar_start..run.source.end + scalar_start;
        result.push(run);
    }
    result
}
fn shape_run(
    family: VectorFontFamily,
    text: &str,
    kerning: bool,
    ligatures: bool,
) -> Vec<ShapedRun> {
    STATE.with(|state| {
        let mut states = state.borrow_mut();
        let state = states.entry(family).or_insert_with(|| State::new(family));
        let mut buffer = rustybuzz::UnicodeBuffer::new();
        buffer.push_str(text);
        buffer.set_direction(rustybuzz::Direction::LeftToRight);
        buffer.set_language("uk".parse().unwrap());
        buffer.guess_segment_properties();
        let features: Vec<_> = [
            if kerning { "kern=1" } else { "kern=0" },
            if ligatures { "liga=1" } else { "liga=0" },
            if ligatures { "clig=1" } else { "clig=0" },
        ]
        .into_iter()
        .map(|s| s.parse().unwrap())
        .collect();
        let key = (buffer.script(), kerning, ligatures);
        if !state.plans.contains_key(&key) {
            let plan = rustybuzz::ShapePlan::new(
                &state.face,
                buffer.direction(),
                Some(buffer.script()),
                buffer.language().as_ref(),
                &features,
            );
            state.plans.insert(key, plan);
        }
        let shaped = rustybuzz::shape_with_plan(&state.face, &state.plans[&key], buffer);
        let scale = (state.face.ascender() - state.face.descender()) as f32;
        let mut scalar_at = vec![0; text.len() + 1];
        for (scalar, (byte, _)) in text.char_indices().enumerate() {
            scalar_at[byte] = scalar;
        }
        scalar_at[text.len()] = text.chars().count();
        let infos = shaped.glyph_infos();
        let positions = shaped.glyph_positions();
        let mut result = Vec::new();
        let mut at = 0;
        while at < infos.len() {
            let first = at;
            let byte = infos[at].cluster as usize;
            at += 1;
            while at < infos.len() && infos[at].cluster == infos[first].cluster {
                at += 1;
            }
            let end = if at < infos.len() {
                infos[at].cluster as usize
            } else {
                text.len()
            };
            if end <= byte || !text.is_char_boundary(byte) || !text.is_char_boundary(end) {
                return Vec::new();
            }
            let mut pen = 0.0;
            let mut glyphs = Vec::new();
            for i in first..at {
                glyphs.push(OutlineGlyph {
                    id: infos[i].glyph_id as u16,
                    x: pen + positions[i].x_offset as f32 / scale,
                    y: -(positions[i].y_offset as f32) / scale,
                });
                pen += positions[i].x_advance as f32 / scale;
            }
            result.push(ShapedRun {
                source: scalar_at[byte]..scalar_at[end],
                cluster: ShapedCluster {
                    advance: pen.max(0.001),
                    glyphs,
                },
            });
        }
        result
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn caveat_shapes_ukrainian_and_contextual_handwriting_without_affecting_publication() {
        let text = "Їжак Єва Ґанок Історія І\u{308} cafe\u{301} office";
        let book = shape(text, true, true);
        let hand = shape_with(VectorFontFamily::Caveat, text, true, true);
        assert_eq!(
            hand.iter()
                .flat_map(|r| r.source.clone())
                .collect::<Vec<_>>(),
            (0..text.chars().count()).collect::<Vec<_>>()
        );
        assert!(hand
            .iter()
            .flat_map(|r| &r.cluster.glyphs)
            .all(|g| g.id != 0));
        assert_ne!(hand, book);
        assert_eq!(book, shape(text, true, true));
        let repeated = shape_with(VectorFontFamily::Caveat, "dddddddd", true, true);
        let variants: std::collections::HashSet<_> = repeated
            .iter()
            .flat_map(|r| &r.cluster.glyphs)
            .map(|g| g.id)
            .collect();
        assert!(
            variants.len() > 1,
            "Caveat contextual alternates should vary repeated letters"
        );
    }
    #[test]
    fn mixed_ukrainian_latin_paragraphs_keep_each_scripts_ligatures() {
        for text in [
            "Україна office affinity",
            "office Україна affinity",
            "Ї cafe\u{301} fluent Ґ",
        ] {
            let a = shape(text, true, true);
            let b = shape(text, true, false);
            assert!(a.len() < b.len(), "{text}");
            assert_eq!(
                a.iter().flat_map(|r| r.source.clone()).collect::<Vec<_>>(),
                (0..text.chars().count()).collect::<Vec<_>>()
            );
        }
    }
    #[test]
    fn kerning_ligatures_and_combining_marks_keep_source_clusters() {
        let width = |runs: Vec<ShapedRun>| runs.iter().map(|r| r.cluster.advance).sum::<f32>();
        assert!(width(shape("AVATAR", true, true)) < width(shape("AVATAR", false, true)));
        let plain = shape("office", true, false);
        let joined = shape("office", true, true);
        assert!(
            joined.len() < plain.len(),
            "font's standard ligatures must be used"
        );
        assert!(joined.iter().any(|g| g.source.len() > 1));
        for text in ["Їжак", "І\u{308}жак", "Єдність", "Ґанок", "cafe\u{301}"] {
            let runs = shape(text, true, true);
            assert_eq!(
                runs.iter()
                    .flat_map(|r| r.source.clone())
                    .collect::<Vec<_>>(),
                (0..text.chars().count()).collect::<Vec<_>>()
            );
            assert!(
                runs.iter()
                    .flat_map(|r| &r.cluster.glyphs)
                    .all(|g| g.id != 0),
                "{text}"
            );
        }
    }
}
