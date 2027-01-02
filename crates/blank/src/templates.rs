//! Blanks to begin with.
use crate::form::Form;
use serde_json::{json, Value};

pub struct Template {
    pub id: &'static str,
    pub title: &'static str,
    make: fn() -> Value,
}
pub const ALL: [Template; 4] = [
    Template {
        id: "application",
        title: "Заява",
        make: application,
    },
    Template {
        id: "questionnaire",
        title: "Анкета",
        make: questionnaire,
    },
    Template {
        id: "postcard",
        title: "Листівка",
        make: postcard,
    },
    Template {
        id: "f1",
        title: "Рецептурний бланк ф-1",
        make: f1,
    },
];
pub fn get(id: &str) -> Result<Form, String> {
    let found = ALL.iter().find(|t| t.id == id);
    let made = found.ok_or_else(|| format!("there is no template {id}"))?;
    serde_json::from_value((made.make)()).map_err(|e| format!("{id}: {e}"))
}
fn application() -> Value {
    json!({
        "title": "Заява", "margin": 20, "blocks": [
            {"id": "gap", "kind": "space", "span": 6, "height": 1},
            {"id": "to", "kind": "lines", "span": 6, "lines": 2, "label": "Кому", "hint": "посада, прізвище та ініціали в давальному відмінку", "required": true},
            {"id": "gap2", "kind": "space", "span": 6, "height": 1},
            {"id": "from", "kind": "lines", "span": 6, "lines": 2, "label": "Від кого", "hint": "прізвище, ім’я, по батькові в родовому відмінку", "required": true},
            {"id": "gap3", "kind": "space", "span": 6, "height": 1},
            {"id": "phone", "kind": "line", "span": 6, "label": "Телефон", "only": "any"},
            {"id": "gap4", "kind": "space", "height": 8},
            {"id": "heading", "kind": "title", "label": "ЗАЯВА"},
            {"id": "text", "kind": "lines", "lines": 12, "label": "Прошу", "hint": "суть прохання та підстава", "required": true},
            {"id": "papers", "kind": "lines", "lines": 2, "label": "Додатки", "hint": "назви документів і кількість аркушів"},
            {"id": "gap5", "kind": "space", "height": 6},
            {"id": "date", "kind": "date", "span": 6, "label": "дата", "place": "below", "required": true},
            {"id": "sign", "kind": "sign", "span": 6, "label": "підпис", "place": "below", "required": true}
        ]
    })
}
fn questionnaire() -> Value {
    json!({
        "title": "Анкета", "blocks": [
            {"id": "heading", "kind": "title", "label": "АНКЕТА"},
            {"id": "how", "kind": "text", "size": "small", "align": "center", "label": "Пишіть розбірливо, синьою або чорною ручкою. Поля із зірочкою обов’язкові."},
            {"id": "rule", "kind": "rule"},
            {"id": "surname", "kind": "line", "label": "Прізвище", "required": true},
            {"id": "name", "kind": "line", "span": 6, "label": "Ім’я", "required": true},
            {"id": "patronymic", "kind": "line", "span": 6, "label": "По батькові"},
            {"id": "born", "kind": "date", "span": 7, "label": "Дата народження", "full_year": true, "required": true},
            {"id": "sex", "kind": "choice", "span": 5, "label": "Стать", "options": ["жін.", "чол."]},
            {"id": "code", "kind": "cells", "span": 7, "cells": 10, "only": "digits", "label": "РНОКПП", "hint": "10 цифр, по одній у клітинці"},
            {"id": "index", "kind": "cells", "span": 5, "cells": 5, "only": "digits", "label": "Індекс"},
            {"id": "address", "kind": "lines", "lines": 2, "label": "Адреса", "hint": "місто, вулиця, будинок, квартира"},
            {"id": "phone", "kind": "line", "span": 6, "label": "Телефон", "hint": "з кодом: +380…", "required": true},
            {"id": "mail", "kind": "line", "span": 6, "label": "Пошта"},
            {"id": "education", "kind": "choice", "label": "Освіта", "options": ["середня", "фахова", "бакалавр", "магістр", "доктор філософії"]},
            {"id": "about", "kind": "lines", "lines": 6, "label": "Про себе"},
            {"id": "agree", "kind": "check", "label": "Даю згоду на обробку моїх персональних даних", "required": true},
            {"id": "date", "kind": "date", "span": 6, "label": "дата", "place": "below"},
            {"id": "sign", "kind": "sign", "span": 6, "label": "підпис", "place": "below", "required": true}
        ]
    })
}
fn postcard() -> Value {
    json!({
        "title": "Листівка", "paper": "a6", "landscape": true, "margin": 9, "text": 8, "gap": 2, "blocks": [
            {"id": "to", "kind": "line", "label": "Кому", "required": true},
            {"id": "city", "kind": "line", "span": 7, "label": "Місто"},
            {"id": "code", "kind": "cells", "span": 5, "cells": 5, "only": "digits", "label": "Індекс", "line": 7},
            {"id": "text", "kind": "lines", "lines": 6, "label": "", "hint": "", "line": 9}
        ]
    })
}
/// The form ф-1, word for word as appendix 1 to the rules of order 360 of the Ministry of Health
/// has it since order 1333 of 21 July 2023; the last edition seen is that of 12 June 2026.
/// Nothing else may be printed on it (section III, 2), so there are no stars and no hints: what
/// the rules say of each zone is in its field only.
fn f1() -> Value {
    let patient = "прізвище, ініціали та вік пацієнта, якому виписується рецепт";
    let number = "номер рецепта, друкарським способом";
    let date = "дата виписування рецепта: число, місяць, рік";
    let pay = "Оплата: підкреслити одне";
    let program = "бюджетна програма, за рахунок якої лікарський засіб відпускається безоплатно або з доплатою";
    let drug = "звернення до фармацевтичного працівника: назва, форма випуску, доза, кількість і спосіб застосування";
    let pharmacist = "прізвище, ініціали та підпис фармацевтичного працівника";
    let rp = |id: &str| json!({"id": id, "kind": "lines", "lines": 3, "bar": true, "label": "Rp:", "hint": drug});
    let blocks = vec![
        json!({"id": "stub_patient", "kind": "line", "group": "patient", "label": "Прізвище, ініціали та вік пацієнта", "hint": patient, "required": true}),
        json!({"id": "stub_drugs", "kind": "line", "place": "above", "label": "Назва та кількість виписаних лікарських засобів", "hint": "назви із зазначенням форм випуску та виписаної кількості", "required": true}),
        json!({"id": "stub_number", "kind": "line", "span": 5, "group": "number", "printed": true, "label": "Рецепт №", "hint": number, "required": true}),
        json!({"id": "stub_gap", "kind": "space", "span": 2, "height": 1}),
        json!({"id": "stub_date", "kind": "date", "span": 5, "group": "date", "hint": date, "required": true}),
        json!({"id": "stub_gap2", "kind": "space", "span": 7, "height": 1}),
        json!({"id": "stub_caption", "kind": "text", "span": 5, "size": "small", "align": "center", "label": "(дата виписування рецепта)"}),
        json!({"id": "cut", "kind": "rule", "dotted": true, "size": "small", "label": "лінія відрізу"}),
        json!({"id": "heading", "kind": "text", "align": "center", "bold": true, "label": "Форма\nрецептурного бланка № 1 (ф-1) для виписування лікарських засобів,\nщо відпускаються за повну вартість, безоплатно або з доплатою"}),
        json!({"id": "clinic", "kind": "line", "place": "above", "label": "Найменування закладу охорони здоров’я або прізвище, ім’я, по батькові (за наявності) ФОП", "required": true}),
        json!({"id": "address", "kind": "line", "label": "Місцезнаходження закладу охорони здоров’я або ФОП*", "hint": "для ФОП — місце проживання (місце провадження діяльності)", "required": true}),
        json!({"id": "code", "kind": "line", "place": "above", "label": "Код за ЄДРПОУ / Реєстраційний номер облікової картки платника податків**", "hint": "за відмови від номера через релігійні переконання — серія (за наявності) та номер паспорта", "required": true}),
        json!({"id": "license", "kind": "line", "place": "above", "label": "Номер та дата видачі ліцензії на провадження господарської діяльності з медичної практики або рішення органу ліцензування про видачу ліцензії на провадження господарської діяльності з медичної практики", "required": true}),
        json!({"id": "document", "kind": "text", "align": "end", "label": "Медична документація ф-1"}),
        json!({"id": "main_number", "kind": "line", "span": 5, "group": "number", "printed": true, "bold": true, "label": "РЕЦЕПТ №", "hint": number, "required": true}),
        json!({"id": "gap", "kind": "space", "span": 2, "height": 1}),
        json!({"id": "main_date", "kind": "date", "span": 5, "group": "date", "hint": date, "required": true}),
        json!({"id": "age", "kind": "choice", "span": 7, "mark": "underline", "label": "дорослий, дитячий (потрібне підкреслити)", "options": ["дорослий", "дитячий"], "hint": "дорослий — від 18 років, дитячий — до 18 років", "required": true}),
        json!({"id": "caption", "kind": "text", "span": 5, "size": "small", "align": "center", "label": "(дата виписування рецепта)"}),
        json!({"id": "full", "kind": "choice", "group": "payment", "mark": "underline", "label": "За повну вартість", "options": ["За повну вартість"], "hint": pay, "required": true}),
        json!({"id": "free", "kind": "choice", "span": 3, "group": "payment", "mark": "underline", "label": "Безоплатно", "options": ["Безоплатно"], "hint": pay, "required": true}),
        json!({"id": "free_program", "kind": "line", "span": 9, "label": "джерело фінансування", "hint": program}),
        json!({"id": "paid", "kind": "choice", "span": 3, "group": "payment", "mark": "underline", "label": "З доплатою", "options": ["З доплатою"], "hint": pay, "required": true}),
        json!({"id": "paid_program", "kind": "line", "span": 9, "label": "джерело фінансування", "hint": program}),
        json!({"id": "main_patient", "kind": "line", "group": "patient", "label": "Прізвище, ініціали та вік пацієнта", "hint": patient, "required": true}),
        json!({"id": "doctor", "kind": "line", "label": "Прізвище та ініціали медичного працівника", "required": true}),
        rp("rp1"),
        json!({"id": "between1", "kind": "rule"}),
        rp("rp2"),
        json!({"id": "between2", "kind": "rule"}),
        rp("rp3"),
        json!({"id": "extra", "kind": "line", "label": "Додаткова інформація", "hint": "номер страхового поліса (за наявності) та інформація для виконання державних, регіональних або місцевих програм"}),
        json!({"id": "sign", "kind": "sign", "ruled": false, "line": 8, "label": "Підпис медичного працівника та печатка***", "required": true}),
        json!({"id": "term", "kind": "choice", "mark": "underline", "label": "Рецепт дійсний протягом тридцяти / дев’яноста календарних днів (потрібне підкреслити)", "options": ["тридцяти", "дев’яноста"], "required": true}),
        json!({"id": "back", "kind": "page"}),
        json!({"id": "back_gap", "kind": "space", "span": 6, "height": 30}),
        json!({"id": "pharmacy", "kind": "stamp", "span": 6, "height": 30, "ruled": false, "label": "Штамп аптеки"}),
        json!({"id": "made_number", "kind": "line", "line": 7, "label": "№ лікарської форми індивідуального виготовлення"}),
        json!({"id": "checked", "kind": "sign", "span": 6, "line": 8, "label": "Перевірив", "hint": pharmacist}),
        json!({"id": "handed", "kind": "sign", "span": 6, "line": 8, "label": "Відпустив", "hint": pharmacist}),
        json!({"id": "received", "kind": "sign", "span": 6, "line": 8, "label": "Прийняв", "hint": pharmacist}),
        json!({"id": "made", "kind": "sign", "span": 6, "line": 8, "label": "Виготовив", "hint": pharmacist}),
        json!({"id": "back_gap2", "kind": "space", "height": 6}),
        json!({"id": "notes", "kind": "rule", "span": 3}),
        json!({"id": "note1", "kind": "text", "label": "* Місце проживання (місце провадження діяльності) ФОП."}),
        json!({"id": "note2", "kind": "text", "label": "** Для фізичних осіб, які через свої релігійні переконання відмовились від прийняття реєстраційного номера облікової картки платника податків та повідомили про це відповідний контролюючий орган і мають відмітку у паспорті, зазначаються серія (за наявності) та номер паспорта."}),
        json!({"id": "note3", "kind": "text", "label": "*** Паперовий рецепт, що виписується лікарем, засвідчується підписом та особистою печаткою лікаря. Паперовий рецепт, що виписується фельдшером, засвідчується підписом фельдшера із зазначенням його посади та печаткою амбулаторії або центру первинної медичної (медико-санітарної) допомоги."}),
    ];
    json!({
        "title": "Рецептурний бланк № 1 (ф-1)", "paper": "a5", "margin": 8, "text": 7.5, "gap": 0.6,
        "line": 5.3, "letter": 1.7, "hints": false, "stars": false, "tool": "ballpoint", "blocks": blocks
    })
}
