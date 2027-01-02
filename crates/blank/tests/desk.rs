//! Makes blanks and fills them in, as a window or an agent would.
use blank::{open, Call, Host};
use lopdf::{dictionary, Dictionary, Document, Object, Stream};
use serde_json::{json, Value};
use std::{fs, path::PathBuf};

fn host() -> Host {
    open("/nowhere".as_ref()).unwrap()
}
fn ask(host: &Host, command: &str, args: Value) -> Result<Value, String> {
    let call = Call {
        command: command.into(),
        args,
        ..Call::default()
    };
    host.call(call).map(|r| r.value)
}
fn done(host: &Host, command: &str, args: Value) -> Value {
    ask(host, command, args).unwrap_or_else(|e| panic!("{command}: {e}"))
}
fn place(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("blank-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join(name);
    let _ = fs::remove_file(&path);
    path
}
fn templates(host: &Host) -> Vec<String> {
    let about = host.about();
    let all = about["panels"]["form"]["templates"].as_array().unwrap();
    all.iter()
        .map(|t| t["id"].as_str().unwrap().into())
        .collect()
}
fn names(read: &Value) -> Vec<&str> {
    let zones = read["zones"].as_array().unwrap();
    zones.iter().map(|z| z["name"].as_str().unwrap()).collect()
}

#[test]
fn every_template_fits_its_sheet_and_its_zones_come_back_from_the_pdf() {
    let host = host();
    for template in templates(&host) {
        done(&host, "form_template", json!({"template": template}));
        let info = done(&host, "pages_info", json!({}));
        let size = [0, 1].map(|i| info["size"][i].as_f64().unwrap());
        let pages = info["pages"].as_array().unwrap();
        assert_eq!(
            pages.len(),
            if template == "f1" { 2 } else { 1 },
            "{template}"
        );
        let path = place(&format!("{template}.pdf"));
        done(&host, "export_pdf", json!({"path": path}));
        let read = done(&host, "fill_read", json!({"path": path}));
        for page in pages {
            let zones = page["zones"].as_array().unwrap();
            let rects: Vec<[f64; 4]> = zones
                .iter()
                .map(|z| [0, 1, 2, 3].map(|i| z["rect"][i].as_f64().unwrap()))
                .collect();
            for (i, a) in rects.iter().enumerate() {
                let inside =
                    a[0] > 0. && a[1] > 0. && a[0] + a[2] < size[0] && a[1] + a[3] < size[1];
                assert!(inside, "{template}: {}", zones[i]);
                for (j, b) in rects.iter().enumerate().skip(i + 1) {
                    let apart = a[0] + a[2] <= b[0] + 0.01
                        || b[0] + b[2] <= a[0] + 0.01
                        || a[1] + a[3] <= b[1] + 0.01
                        || b[1] + b[3] <= a[1] + 0.01;
                    assert!(
                        apart,
                        "{template}: {} over {}",
                        zones[i]["name"], zones[j]["name"]
                    );
                }
            }
            for zone in zones.iter().filter(|z| z["way"] != "stamp") {
                let name = zone["name"].as_str().unwrap();
                let found = read["zones"].as_array().unwrap();
                let found = found
                    .iter()
                    .find(|f| f["name"] == name)
                    .unwrap_or_else(|| panic!("{name}"));
                assert_eq!(found["ours"], true);
                assert_eq!(found["hint"], zone["hint"]);
                // One with several places tells of the first.
                let places = pages.iter().flat_map(|p| p["zones"].as_array().unwrap());
                if zone["way"] == "lines" && places.filter(|z| z["name"] == name).count() == 1 {
                    assert_eq!(found["write"]["letter"], zone["letter"]);
                    // The field of a single line is lower, but stands on the same line.
                    let edges = |r: &Value| {
                        let r = [0, 1, 2, 3].map(|i| r[i].as_f64().unwrap());
                        [r[0], r[2], r[1] + r[3]]
                    };
                    for (a, b) in edges(&found["rect"]).into_iter().zip(edges(&zone["rect"])) {
                        assert!((a - b).abs() < 0.03, "{name}: {a} and {b}");
                    }
                }
            }
        }
    }
}
#[test]
fn a_blank_is_written_by_hand_and_the_rest_stays_to_be_filled() {
    let host = host();
    done(&host, "form_template", json!({"template": "questionnaire"}));
    let (blank, full) = (place("form.pdf"), place("full.pdf"));
    done(&host, "export_pdf", json!({"path": blank}));
    let values = json!({
        "surname": "Коваленко", "name": "Марія", "born": "1990-03-08", "sex": "жін.",
        "code": "1234567890", "agree": true, "phone": "+380 67 123 45 67",
        "about": "Люблю сніг, потяги й тишу. Пишу листи від руки.",
    });
    let told = done(
        &host,
        "fill_write",
        json!({"path": blank, "to": full, "values": values}),
    );
    assert_eq!(told["required_left"], json!(["sign"]));
    assert_eq!(told["missing_letters"], "");
    let read = done(&host, "fill_read", json!({"path": full}));
    let left = names(&read);
    assert!(left.contains(&"sign") && left.contains(&"address") && left.contains(&"date.day"));
    for gone in ["surname", "born.day", "sex", "code", "agree"] {
        assert!(!left.contains(&gone), "{gone}");
    }
    // Ink is there: far more lines than the blank has.
    let drawn = |path: &PathBuf| {
        let doc = Document::load(path).unwrap();
        let page = *doc.get_pages().values().next().unwrap();
        doc.get_page_content(page).len()
    };
    assert!(drawn(&full) > 3 * drawn(&blank));
}
#[test]
fn nothing_is_saved_when_a_value_is_wrong() {
    let host = host();
    done(&host, "form_template", json!({"template": "questionnaire"}));
    let (blank, full) = (place("wrong.pdf"), place("wrong-full.pdf"));
    done(&host, "export_pdf", json!({"path": blank}));
    for (values, why) in [
        (json!({"code": "12345678901"}), "11 characters for 10 boxes"),
        (json!({"code": "12a"}), "digits only"),
        (
            json!({"surname": "дуже довге прізвище ".repeat(20)}),
            "does not fit",
        ),
        (json!({"about": "багато слів ".repeat(200)}), "does not fit"),
        (json!({"sex": "інше"}), "choose one of"),
        (json!({"agree": "так"}), "true or false"),
        (json!({"sign": "Марія"}), "for a person to sign"),
        (json!({"nothing": "?"}), "there is no zone nothing"),
        (json!({"born": "1990-13-08"}), "a date looks like"),
        (json!({"date": "1990-03-08"}), "20 printed before"),
        (json!({"date.day": "123"}), "2 are the most"),
    ] {
        let wish = json!({"path": blank, "to": full, "values": values});
        let error = ask(&host, "fill_write", wish).unwrap_err();
        assert!(error.contains(why), "{error}");
        assert!(!full.exists());
    }
}
/// A form as other programs make them, with a name typed into it.
fn foreign() -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let (tree, page) = (doc.new_object_id(), doc.new_object_id());
    let field = |doc: &mut Document, more: Dictionary, at: [i64; 4]| {
        let mut all = dictionary! {"Type" => "Annot", "Subtype" => "Widget", "Rect" => at.map(Object::from).to_vec()};
        all.extend(&more);
        doc.add_object(all)
    };
    let typed = Object::string_literal(
        [
            &[0xfe, 0xff][..],
            &"Олена"
                .encode_utf16()
                .flat_map(u16::to_be_bytes)
                .collect::<Vec<_>>(),
        ]
        .concat(),
    );
    let name = field(
        &mut doc,
        dictionary! {"FT" => "Tx", "T" => Object::string_literal("name"), "V" => typed},
        [100, 700, 300, 722],
    );
    let look = doc.add_object(Stream::new(dictionary! {"Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), 9.into(), 9.into()]}, Vec::new()));
    let agree = field(
        &mut doc,
        dictionary! {"FT" => "Btn", "T" => Object::string_literal("agree"), "AS" => "Off", "AP" => dictionary! {"N" => dictionary! {"On" => look, "Off" => look}}},
        [100, 660, 112, 672],
    );
    // It leaves another scale behind, as some programs do.
    let content = doc.add_object(Stream::new(
        Dictionary::new(),
        b"0.5 0 0 0.5 0 0 cm".to_vec(),
    ));
    doc.set_object(page, dictionary! {"Type" => "Page", "Parent" => tree, "Contents" => content, "Annots" => vec![name.into(), agree.into()]});
    doc.set_object(tree, dictionary! {"Type" => "Pages", "Count" => 1, "Kids" => vec![page.into()], "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()]});
    let root = doc.add_object(dictionary! {"Type" => "Catalog", "Pages" => tree, "AcroForm" => dictionary! {"Fields" => vec![name.into(), agree.into()]}});
    doc.trailer.set("Root", root);
    let mut data = Vec::new();
    doc.save_to(&mut data).unwrap();
    data
}
#[test]
fn a_form_of_another_program_is_filled_in_too() {
    let host = host();
    let (form, full) = (place("foreign.pdf"), place("foreign-full.pdf"));
    fs::write(&form, foreign()).unwrap();
    let read = done(&host, "fill_read", json!({"path": form}));
    assert_eq!(read["zones"][0]["value"], "Олена");
    assert_eq!(read["zones"][0]["ours"], false);
    let wish = json!({"path": form, "to": full, "values": {"agree": true}});
    let told = done(&host, "fill_write", wish);
    // What was typed is written by hand; the box, which the form draws itself, is ticked.
    assert_eq!(told["written"], json!(["name", "agree"]));
    let read = done(&host, "fill_read", json!({"path": full}));
    assert_eq!(names(&read), ["agree"]);
    assert_eq!(read["zones"][0]["value"], true);
    // An empty text takes what was typed away and leaves the field.
    let wish = json!({"path": form, "to": full, "replace": true, "values": {"name": ""}});
    done(&host, "fill_write", wish);
    let read = done(&host, "fill_read", json!({"path": full}));
    assert_eq!(read["zones"][0]["value"], Value::Null);
}
#[test]
fn blocks_are_added_moved_and_taken_back() {
    let host = host();
    let ids = done(
        &host,
        "form_add",
        json!({"blocks": [{"kind": "line"}, {"kind": "line"}, {"kind": "date"}]}),
    );
    assert_eq!(ids["ids"], json!(["line1", "line2", "date1"]));
    done(&host, "form_move", json!({"ids": ["date1"], "after": ""}));
    done(
        &host,
        "form_change",
        json!({"id": "line1", "new_id": "who", "label": "Хто"}),
    );
    done(&host, "form_remove", json!({"ids": ["line2"]}));
    let order = |host: &Host| -> Vec<String> {
        let form = done(host, "form_get", json!({}));
        let blocks = form["blocks"].as_array().unwrap();
        blocks
            .iter()
            .map(|b| b["id"].as_str().unwrap().into())
            .collect()
    };
    assert_eq!(order(&host), ["date1", "who"]);
    done(&host, "desk_undo", json!({}));
    assert_eq!(order(&host), ["date1", "who", "line2"]);
    for (command, args) in [
        (
            "form_add",
            json!({"blocks": [{"kind": "line", "id": "who"}]}),
        ),
        (
            "form_add",
            json!({"blocks": [{"kind": "choice", "options": ["так"]}]}),
        ),
        (
            "form_add",
            json!({"blocks": [{"kind": "line", "colour": "red"}]}),
        ),
        ("form_change", json!({"id": "who", "span": 13})),
        ("form_move", json!({"ids": ["who"], "after": "who"})),
        ("form_set", json!({"hand": "nobody"})),
    ] {
        assert!(
            ask(&host, command, args.clone()).is_err(),
            "{command} {args}"
        );
    }
    assert_eq!(order(&host), ["date1", "who", "line2"]);
}
#[test]
fn small_blanks_share_a_sheet_in_print() {
    let host = host();
    for (template, copies) in [("postcard", 4), ("f1", 2), ("application", 1)] {
        done(&host, "form_template", json!({"template": template}));
        let path = place(&format!("print-{template}.pdf"));
        let told = done(&host, "export_pdf", json!({"path": path, "print": true}));
        assert_eq!(told["copies"], copies, "{template}");
        assert_eq!(told["fields"], 0);
        assert!(ask(&host, "fill_read", json!({"path": path})).is_err());
    }
}

/// Apple's programs write the state of a box as a string into the widget, and put one look in
/// place of all its states.
#[test]
fn ticks_by_apples_programs_are_read() {
    let host = host();
    done(&host, "form_template", json!({"template": "questionnaire"}));
    let (blank, ticked) = (place("apple.pdf"), place("apple-ticked.pdf"));
    done(&host, "export_pdf", json!({"path": blank}));
    let mut doc = Document::load(&blank).unwrap();
    let look = doc.add_object(Stream::new(Dictionary::new(), b"q Q".to_vec()));
    for object in doc.objects.values_mut() {
        let Ok(widget) = object.as_dict_mut() else {
            continue;
        };
        let states = widget.get(b"AP").and_then(Object::as_dict);
        let states = states.and_then(|a| a.get(b"N")).and_then(Object::as_dict);
        let Some(on) = ["o3", "Yes"]
            .into_iter()
            .find(|s| states.as_ref().is_ok_and(|n| n.has(s.as_bytes())))
        else {
            continue;
        };
        widget.set("V", Object::string_literal(on));
        widget.set("AP", dictionary! {"N" => look});
    }
    doc.save(&ticked).unwrap();
    let read = done(&host, "fill_read", json!({"path": ticked}));
    let value = |name: &str| {
        let zones = read["zones"].as_array().unwrap();
        zones.iter().find(|z| z["name"] == name).unwrap()["value"].clone()
    };
    assert_eq!(value("education"), "магістр");
    assert_eq!(value("agree"), true);
    assert_eq!(value("sex"), Value::Null);
    // What was ticked can be taken back too.
    let clean = place("apple-clean.pdf");
    let values = json!({"education": "", "agree": false});
    done(
        &host,
        "fill_write",
        json!({"path": ticked, "to": clean, "values": values}),
    );
    let read = done(&host, "fill_read", json!({"path": clean}));
    for zone in read["zones"].as_array().unwrap() {
        assert!(
            [json!(null), json!(false)].contains(&zone["value"]),
            "{zone}"
        );
    }
    let values = json!({"education": "фахова"});
    done(
        &host,
        "fill_write",
        json!({"path": clean, "to": clean, "replace": true, "values": values}),
    );
}

/// Appendix 1 to the rules of order 360, as it is since order 1333 of 21 July 2023, without its
/// lines to write on and without "(друкується на зворотному боці рецептурного бланка)", which
/// says where the rest goes.
const F1: &str = "Прізвище, ініціали та вік пацієнта Назва та кількість виписаних лікарських засобів Рецепт № (дата виписування рецепта) лінія відрізу \
Форма рецептурного бланка № 1 (ф-1) для виписування лікарських засобів, що відпускаються за повну вартість, безоплатно або з доплатою \
Найменування закладу охорони здоров’я або прізвище, ім’я, по батькові (за наявності) ФОП \
Місцезнаходження закладу охорони здоров’я або ФОП* \
Код за ЄДРПОУ / Реєстраційний номер облікової картки платника податків** \
Номер та дата видачі ліцензії на провадження господарської діяльності з медичної практики або рішення органу ліцензування про видачу ліцензії на провадження господарської діяльності з медичної практики \
Медична документація ф-1 РЕЦЕПТ № дорослий, дитячий (потрібне підкреслити) (дата виписування рецепта) \
За повну вартість Безоплатно джерело фінансування З доплатою джерело фінансування \
Прізвище, ініціали та вік пацієнта Прізвище та ініціали медичного працівника Rp: Rp: Rp: Додаткова інформація \
Підпис медичного працівника та печатка*** \
Рецепт дійсний протягом тридцяти / дев’яноста календарних днів (потрібне підкреслити) \
Штамп аптеки № лікарської форми індивідуального виготовлення Перевірив Відпустив Прийняв Виготовив \
* Місце проживання (місце провадження діяльності) ФОП. \
** Для фізичних осіб, які через свої релігійні переконання відмовились від прийняття реєстраційного номера облікової картки платника податків та повідомили про це відповідний контролюючий орган і мають відмітку у паспорті, зазначаються серія (за наявності) та номер паспорта. \
*** Паперовий рецепт, що виписується лікарем, засвідчується підписом та особистою печаткою лікаря. Паперовий рецепт, що виписується фельдшером, засвідчується підписом фельдшера із зазначенням його посади та печаткою амбулаторії або центру первинної медичної (медико-санітарної) допомоги.";

#[test]
fn f1_has_every_word_of_the_standard_and_no_other() {
    let host = host();
    done(&host, "form_template", json!({"template": "f1"}));
    let form = done(&host, "form_get", json!({}));
    let labels = form["blocks"].as_array().unwrap().iter();
    let labels: Vec<_> = labels.map(|b| b["label"].as_str().unwrap()).collect();
    let words = |text: &str| {
        text.split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert_eq!(words(&labels.join(" ")), words(F1));
    assert_eq!(
        [&form["hints"], &form["stars"]],
        [&json!(false), &json!(false)]
    );
}
#[test]
fn f1_is_filled_in_as_the_rules_say() {
    let host = host();
    done(&host, "form_template", json!({"template": "f1"}));
    let (blank, full) = (place("f1-form.pdf"), place("f1-full.pdf"));
    done(&host, "export_pdf", json!({"path": blank}));
    let values = json!({
        "number": "000123", "date": "2027-01-02", "patient": "Коваленко М. І., 36 р.",
        "age": "дорослий", "payment": "З доплатою", "term": "дев’яноста",
    });
    let wish = json!({"path": blank, "to": full, "values": values});
    done(&host, "fill_write", wish);
    let read = done(&host, "fill_read", json!({"path": full}));
    let left = names(&read);
    for gone in ["number", "date.day", "patient", "age", "payment", "term"] {
        assert!(!left.contains(&gone), "{gone}");
    }
    for person in ["sign", "checked", "handed", "received", "made"] {
        assert!(left.contains(&person), "{person}");
        let wish = json!({"path": blank, "to": full, "replace": true, "values": {person: "я"}});
        assert!(ask(&host, "fill_write", wish).is_err());
    }
}
#[test]
fn blanks_are_numbered_in_print() {
    let host = host();
    done(&host, "form_template", json!({"template": "f1"}));
    let path = place("numbered.pdf");
    let wish = json!({"path": path, "print": true, "number": "АБ 000099", "sheets": 3});
    let told = done(&host, "export_pdf", wish);
    // Two to a sheet, each with its back.
    assert_eq!([&told["pages"], &told["copies"]], [&json!(6), &json!(2)]);
    assert_eq!(told["last_number"], "АБ 000104");
    for wrong in [
        json!({"print": true, "number": "без"}),
        json!({"number": "1"}),
        json!({"print": true, "sheets": 501}),
        json!({"print": true, "number": "123456789012345678"}),
    ] {
        let mut wish = json!({"path": path, "replace": true});
        wish.as_object_mut()
            .unwrap()
            .extend(wrong.as_object().unwrap().clone());
        assert!(ask(&host, "export_pdf", wish).is_err(), "{wrong}");
    }
}
