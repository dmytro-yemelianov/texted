//! Makes stamps and prints them, as a window or an agent would.
use pechatka::{open, Call, Host};
use serde_json::{json, Value};
use std::{fs, path::PathBuf};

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
fn picture(host: &Host, command: &str) -> Vec<u8> {
    let call = Call {
        command: command.into(),
        args: json!({}),
        ..Call::default()
    };
    host.call(call).unwrap().pictures.remove(0).data
}
fn place(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("pechatka-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join(name);
    let _ = fs::remove_file(&path);
    path
}
fn ids(list: &Value) -> Vec<String> {
    let all = list.as_array().unwrap().iter();
    all.map(|t| t["id"].as_str().unwrap().into()).collect()
}

#[test]
fn every_template_stays_within_its_stamp_and_prints() {
    let host = open().unwrap();
    for template in ids(&host.about()["panels"]["design"]["templates"]) {
        done(&host, "design_template", json!({"template": template}));
        let info = done(&host, "design_info", json!({}));
        assert_eq!(info["outside"], json!([]), "{template}");
        let parts = done(&host, "design_get", json!({}))["parts"].clone();
        assert_eq!(
            ids(&info["parts"]),
            ids(&parts),
            "{template}: a part draws nothing"
        );
        assert!(picture(&host, "look_print").starts_with(b"\x89PNG"));
    }
}
#[test]
fn presets_differ_and_the_same_print_comes_again() {
    let host = open().unwrap();
    done(&host, "design_template", json!({"template": "personal"}));
    let mut seen = Vec::new();
    for preset in ids(&host.about()["panels"]["print"]["presets"]) {
        done(&host, "print_preset", json!({"preset": preset}));
        let print = picture(&host, "look_print");
        assert!(print == picture(&host, "look_print"), "{preset}");
        assert!(!seen.contains(&print), "{preset}");
        seen.push(print);
    }
}
#[test]
fn a_part_is_found_where_it_lies() {
    let host = open().unwrap();
    done(&host, "design_template", json!({"template": "company"}));
    let at = |x: f64, y: f64| done(&host, "design_at", json!({"x": x, "y": y}))["id"].clone();
    assert_eq!(at(0., -19.6), "edge");
    assert_eq!(at(0., 7.6), "leaf");
    assert_eq!(at(0., 2.), "middle");
    assert_eq!(at(0., -9.), Value::Null);
}
#[test]
fn parts_are_added_moved_and_undone() {
    let host = open().unwrap();
    let told = done(
        &host,
        "design_add",
        json!({"parts": [{"kind": "text", "label": "А"}, {"kind": "text", "label": "Б"}]}),
    );
    assert_eq!(told["ids"], json!(["text1", "text2"]));
    done(
        &host,
        "design_add",
        json!({"parts": [{"kind": "plate"}], "over": ""}),
    );
    done(
        &host,
        "design_move",
        json!({"ids": ["text1"], "over": "text2"}),
    );
    let order = |host: &Host| ids(&done(host, "design_get", json!({}))["parts"]);
    assert_eq!(order(&host), ["plate1", "text2", "text1"]);
    done(&host, "desk_undo", json!({}));
    assert_eq!(order(&host), ["plate1", "text1", "text2"]);
}
#[test]
fn what_cannot_be_is_refused() {
    let host = open().unwrap();
    for (command, args) in [
        (
            "design_add",
            json!({"parts": [{"kind": "text", "label": "漢"}]}),
        ),
        (
            "design_add",
            json!({"parts": [{"kind": "text", "size": 900}]}),
        ),
        ("design_add", json!({"parts": [{"label": "А"}]})),
        ("design_set", json!({"width": 3000})),
        ("design_change", json!({"id": "nobody", "x": 1})),
        ("print_set", json!({"ink": "milk"})),
        ("print_set", json!({"color": "blue"})),
        ("print_set", json!({"color": "#ёaaaa"})),
        ("export_picture", json!({"path": "/nowhere/a.png"})),
    ] {
        assert!(
            ask(&host, command, args.clone()).is_err(),
            "{command} {args}"
        );
    }
}
#[test]
fn prints_of_a_run_differ_and_no_file_is_lost() {
    let host = open().unwrap();
    done(&host, "design_template", json!({"template": "solid"}));
    let path = place("run.png");
    for i in 1..=3 {
        let _ = place(&format!("run-{i:02}.png"));
    }
    let args = json!({"path": path, "count": 3, "clear": true, "dpi": 200});
    let told = done(&host, "export_picture", args.clone());
    let files: Vec<Vec<u8>> = told["paths"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| fs::read(p.as_str().unwrap()).unwrap())
        .collect();
    assert_eq!(files.len(), 3);
    assert!(files[0] != files[1] && files[1] != files[2]);
    assert!(ask(&host, "export_picture", args).is_err());
}
#[test]
fn the_drawing_for_an_engraver_is_mirrored_and_has_holes() {
    let host = open().unwrap();
    done(&host, "design_template", json!({"template": "solid"}));
    let path = place("solid.svg");
    done(&host, "export_svg", json!({"path": path, "mirror": true}));
    let svg = fs::read_to_string(&path).unwrap();
    for part in ["width=\"44mm\"", "scale(-1 1)", "<mask", "fill=\"#000000\""] {
        assert!(svg.contains(part), "{part}");
    }
}
#[test]
fn a_picture_becomes_a_part_with_its_hole() {
    let path = place("ring.png");
    let side = 120i32;
    let data: Vec<u8> = (0..side * side)
        .map(|i| {
            let far = f64::from(i % side - 60).hypot(f64::from(i / side - 60));
            if (20. ..50.).contains(&far) {
                0
            } else {
                255
            }
        })
        .collect();
    let file = fs::File::create(&path).unwrap();
    let mut encoder = png::Encoder::new(file, side as u32, side as u32);
    encoder.set_color(png::ColorType::Grayscale);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&data).unwrap();
    writer.finish().unwrap();

    let host = open().unwrap();
    done(&host, "design_picture", json!({"path": path, "size": 12}));
    let info = done(&host, "design_info", json!({}));
    let rect = |i: usize| info["parts"][0]["rect"][i].as_f64().unwrap();
    // The ring takes 100 of 120 points.
    assert!(
        (rect(2) - 10.).abs() < 0.2 && (rect(3) - 10.).abs() < 0.2,
        "{info}"
    );
    let svg = place("ring.svg");
    done(&host, "export_svg", json!({"path": svg}));
    let svg = fs::read_to_string(&svg).unwrap();
    assert_eq!(
        svg.matches('M').count(),
        2,
        "an edge outside and one inside"
    );
}
#[test]
fn a_stamp_comes_back_from_its_file() {
    let host = open().unwrap();
    done(&host, "design_template", json!({"template": "exlibris"}));
    done(&host, "print_preset", json!({"preset": "archive"}));
    let path = place("book.pechatka");
    done(&host, "file_save", json!({"path": path}));
    let all = |host: &Host| ["design_get", "print_get"].map(|c| done(host, c, json!({})));
    let other = open().unwrap();
    done(&other, "file_open", json!({"path": path}));
    assert_eq!(all(&host), all(&other));
}
#[test]
fn every_choice_has_a_picture_of_its_own() {
    let host = open().unwrap();
    done(&host, "design_template", json!({"template": "company"}));
    let about = host.about();
    let (design, print) = (&about["panels"]["design"], &about["panels"]["print"]);
    let field = |id: &str| {
        let all = [&design["design"], &design["part"], &print["print"]];
        let mut all = all.into_iter().flat_map(|f| f.as_array().unwrap());
        ids(&all.find(|f| f["id"] == id).unwrap()["choices"])
    };
    let parts = ids(&done(&host, "design_get", json!({}))["parts"]);
    let mut wanted = vec![
        ("template", ids(&design["templates"])),
        ("preset", ids(&print["presets"])),
        ("part", parts),
    ];
    for of in [
        "shape", "font", "align", "sign", "style", "rubber", "ink", "stock", "under",
    ] {
        wanted.push((of, field(of)));
    }
    for (of, ids) in wanted {
        let call = Call {
            command: "look_choices".into(),
            args: json!({"of": of}),
            ..Call::default()
        };
        let reply = host.call(call).unwrap();
        assert_eq!(reply.value["ids"], json!(ids), "{of}");
        let seen: std::collections::BTreeSet<_> = reply.pictures.iter().map(|p| &p.data).collect();
        assert_eq!(seen.len(), ids.len(), "{of}: two look the same");
    }
}
