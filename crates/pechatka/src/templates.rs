//! Stamps to begin with. All names on them are made up.
use crate::design::Design;
use serde_json::{json, Value};

/// The id, the title and what makes it.
type Template = (&'static str, &'static str, fn() -> Value);
pub const ALL: [Template; 10] = [
    ("company", "Кругла фірмова", company),
    ("personal", "Особиста майстра", personal),
    ("paid", "«Оплачено»", paid),
    ("solid", "Суцільна «Копія»", solid),
    ("received", "Вхідний із датою", received),
    ("references", "Трикутна «Для довідок»", references),
    ("exlibris", "Екслібрис", exlibris),
    ("numbering", "Нумератор", numbering),
    ("typeset", "Набірний штамп", typeset),
    ("postmark", "Поштовий штемпель", postmark),
];
pub fn get(id: &str) -> Result<Design, String> {
    let found = ALL.iter().find(|t| t.0 == id);
    let (_, _, make) = found.ok_or_else(|| format!("there is no template {id}"))?;
    serde_json::from_value(make()).map_err(|e| e.to_string())
}
fn company() -> Value {
    json!({"title": "Кругла фірмова", "shape": "round", "width": 40, "height": 40, "parts": [
        {"id": "edge", "kind": "ring", "width": 0.9},
        {"id": "thin", "kind": "ring", "inset": 1.4, "width": 0.2},
        {"id": "name", "kind": "arc", "inset": 2.5, "size": 2.5, "label": "МАЙСТЕРНЯ «ЗЕЛЕНИЙ РАВЛИК»", "spread": 214},
        {"id": "town", "kind": "arc", "inset": 2.5, "size": 2.5, "label": "М. ВИГАДАНЕ", "at": 180, "foot": true, "spread": 84},
        {"id": "star1", "kind": "sign", "size": 2.2, "x": -14, "y": 8.8},
        {"id": "star2", "kind": "sign", "size": 2.2, "x": 14, "y": 8.8},
        {"id": "inner", "kind": "ring", "inset": 6.3, "width": 0.35},
        {"id": "small", "kind": "arc", "inset": 7.3, "size": 1.6, "label": "ТОВАРИСТВО З ДОБРИМИ НАМІРАМИ", "font": "sans", "spread": 250},
        {"id": "middle", "kind": "text", "label": "ДЛЯ\nДОКУМЕНТІВ", "size": 2.6, "leading": 4.1, "room": 17},
        {"id": "leaf", "kind": "sign", "sign": "leaf", "size": 3.2, "y": 7.6}
    ]})
}
fn personal() -> Value {
    json!({"title": "Особиста майстра", "shape": "round", "width": 30, "height": 30, "parts": [
        {"id": "edge", "kind": "ring", "width": 0.7},
        {"id": "name", "kind": "arc", "inset": 1.7, "size": 2.1, "label": "ЗРАЗКОВА ОЛЕНА ІВАНІВНА", "font": "narrow_bold", "spread": 235},
        {"id": "star", "kind": "sign", "size": 2, "y": 12.3},
        {"id": "inner", "kind": "ring", "inset": 4.9, "width": 0.25},
        {"id": "middle", "kind": "text", "label": "МАЙСТЕР\nКЕРАМІКИ", "size": 2.3, "leading": 3.9, "room": 16}
    ]})
}
fn paid() -> Value {
    json!({"title": "Оплачено", "shape": "rect", "width": 56, "height": 22, "corner": 1.5, "parts": [
        {"id": "edge", "kind": "ring", "width": 1.1, "style": "double"},
        {"id": "word", "kind": "text", "label": "ОПЛАЧЕНО", "size": 6.2, "y": -2.6, "spacing": 0.3, "room": 48},
        {"id": "date", "kind": "text", "label": "«____» ______________ 20___ р.", "font": "sans", "size": 2.1, "y": 5.6, "room": 46}
    ]})
}
fn solid() -> Value {
    json!({"title": "Копія", "shape": "rect", "width": 44, "height": 15, "corner": 2.5, "parts": [
        {"id": "plate", "kind": "plate"},
        {"id": "frame", "kind": "ring", "inset": 1, "width": 0.3, "cut": true},
        {"id": "word", "kind": "text", "label": "КОПІЯ", "size": 6.4, "spacing": 1.2, "cut": true}
    ]})
}
fn received() -> Value {
    json!({"title": "Вхідний", "shape": "rect", "width": 50, "height": 28, "corner": 0.5, "parts": [
        {"id": "edge", "kind": "ring", "width": 0.6},
        {"id": "name", "kind": "text", "label": "МАЙСТЕРНЯ «ЗЕЛЕНИЙ РАВЛИК»", "font": "narrow_bold", "size": 2.3, "y": -9.9, "room": 46},
        {"id": "line1", "kind": "line", "y": -7, "length": 48.8, "width": 0.3},
        {"id": "word", "kind": "text", "label": "ОТРИМАНО", "size": 3.1, "y": -3.3, "spacing": 0.5},
        {"id": "date", "kind": "date", "font": "mono", "size": 3.4, "y": 3, "spacing": 0.3},
        {"id": "line2", "kind": "line", "y": 7.6, "length": 48.8, "width": 0.3},
        {"id": "number", "kind": "number", "label": "Вх. № ", "font": "mono", "size": 2.4, "y": 10.6}
    ]})
}
fn references() -> Value {
    json!({"title": "Для довідок", "shape": "triangle", "width": 45, "height": 39, "parts": [
        {"id": "edge", "kind": "ring", "width": 0.8},
        {"id": "inner", "kind": "ring", "inset": 4.4, "width": 0.25},
        {"id": "left", "kind": "text", "label": "МАЙСТЕРНЯ", "font": "narrow_bold", "size": 1.9, "angle": -60, "x": -8.9, "y": 1.35},
        {"id": "right", "kind": "text", "label": "«РАВЛИК»", "font": "narrow_bold", "size": 1.9, "angle": 60, "x": 8.9, "y": 1.35},
        {"id": "foot", "kind": "text", "label": "М. ВИГАДАНЕ", "font": "narrow_bold", "size": 1.9, "y": 16.9},
        {"id": "middle", "kind": "text", "label": "ДЛЯ\nДОВІДОК", "size": 2.3, "leading": 3.8, "y": 8}
    ]})
}
fn exlibris() -> Value {
    json!({"title": "Екслібрис", "shape": "round", "width": 46, "height": 34, "parts": [
        {"id": "edge", "kind": "ring", "width": 1.1, "style": "dotted"},
        {"id": "line", "kind": "ring", "inset": 2, "width": 0.3},
        {"id": "top", "kind": "text", "label": "EX LIBRIS", "font": "serif_bold", "size": 3.2, "spacing": 0.5, "y": -6.4},
        {"id": "flower1", "kind": "sign", "sign": "flower", "size": 2.8, "x": -16.2},
        {"id": "flower2", "kind": "sign", "sign": "flower", "size": 2.8, "x": 16.2},
        {"id": "name", "kind": "text", "label": "Марія Зразкова", "font": "hand", "size": 4.6, "y": 0.4, "room": 25.5},
        {"id": "rule", "kind": "line", "length": 18, "width": 0.3, "y": 5.1},
        {"id": "foot", "kind": "text", "label": "з домашньої книгозбірні", "font": "book", "size": 1.9, "y": 8.5}
    ]})
}
fn postmark() -> Value {
    json!({"title": "Поштовий штемпель", "shape": "round", "width": 28, "height": 28, "parts": [
        {"id": "edge", "kind": "ring", "width": 0.45},
        {"id": "inner", "kind": "ring", "inset": 4.6, "width": 0.3},
        {"id": "town", "kind": "arc", "inset": 1.35, "size": 2.3, "label": "ВИГАДАНЕ", "font": "sans", "spread": 130},
        {"id": "post", "kind": "arc", "inset": 1.35, "size": 2.3, "label": "ПОШТА МРІЙ", "font": "sans", "at": 180, "foot": true, "spread": 130},
        {"id": "date", "kind": "date", "format": "short", "font": "mono", "size": 2.5, "room": 15, "edges": false},
        {"id": "hour", "kind": "text", "label": "14", "font": "mono", "size": 2, "y": -4.6},
        {"id": "star", "kind": "sign", "size": 2, "y": 4.8}
    ]})
}
fn numbering() -> Value {
    json!({"title": "Нумератор", "shape": "rect", "width": 34, "height": 12, "corner": 0.5, "parts": [
        {"id": "number", "kind": "number", "label": "№ ", "font": "mono", "size": 4.6, "spacing": 0.3, "play": 0.6}
    ]})
}
fn typeset() -> Value {
    json!({"title": "Набірний", "shape": "rect", "width": 46, "height": 20, "corner": 0.5, "parts": [
        {"id": "words", "kind": "text", "label": "ЗРАЗКОВА КНИГАРНЯ\nвул. Вигадана, 7\nтел. 000-00-00", "font": "serif_bold", "size": 2.3, "leading": 5.6, "room": 42, "typeset": true, "play": 0.7}
    ]})
}
