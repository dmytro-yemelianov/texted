//! What a person and an agent do with sheets, from outside.
use rukopys::{ink, open, Call, Host};
use rukopys_kernel::ask;
use serde_json::{json, Value};
use std::{io::BufReader, os::unix::net::UnixStream, path::PathBuf};

fn host() -> Host {
    open("/nowhere".as_ref()).unwrap()
}
fn call(command: &str, args: Value) -> Call {
    Call {
        command: command.into(),
        args,
        by: "agent".into(),
        ..Call::default()
    }
}
fn done(host: &Host, command: &str, args: Value) -> Value {
    let reply = host.call(call(command, args));
    reply.unwrap_or_else(|e| panic!("{command}: {e}")).value
}
/// A folder of its own for each test.
fn folder(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("rk-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}
const LINE: &str = "Весна прийшла раптово, і сніг зліз із даху за одну ніч. ";

#[test]
fn a_long_text_takes_sheets_and_loses_no_letter() {
    let host = host();
    let text = LINE.repeat(80);
    done(&host, "look_set", json!({"format": "a5"}));
    done(&host, "text_set", json!({"text": text}));
    let info = done(&host, "pages_info", json!({}));
    let pages = info["pages"].as_array().unwrap();
    assert!(pages.len() > 2, "{}", pages.len());
    let rows = pages.iter().flat_map(|p| p["rows"].as_array().unwrap());
    let words: Vec<_> = rows
        .flat_map(|r| r.as_str().unwrap().split_whitespace())
        .collect();
    assert_eq!(words, text.split_whitespace().collect::<Vec<_>>());
    assert_eq!(info["missing"], "");
}
#[test]
fn ink_before_a_change_stays_where_it_is() {
    let host = host();
    done(&host, "look_set", json!({"format": "a6", "margin": 10}));
    done(&host, "text_set", json!({"text": LINE.repeat(40)}));
    let old = ink(&host, 1, f64::INFINITY, false).unwrap();
    done(
        &host,
        "text_set",
        json!({"text": LINE.repeat(40) + "Кінець."}),
    );
    assert_eq!(old, ink(&host, 1, f64::INFINITY, false).unwrap());
    // What is kept between calls never differs from what is written anew.
    let fresh = self::host();
    let state = done(&host, "desk_state", json!({}));
    let folder = folder("same");
    let path = folder.join("a.rukopys");
    done(&host, "file_save", json!({"path": path}));
    done(&fresh, "file_open", json!({"path": path}));
    assert_eq!(
        state["document"]["text"],
        done(&fresh, "desk_state", json!({}))["document"]["text"]
    );
    let count = done(&host, "pages_info", json!({}))["pages"]
        .as_array()
        .unwrap()
        .len();
    for page in 1..=count {
        let ink = |h: &Host| ink(h, page, f64::INFINITY, false).unwrap();
        assert!(ink(&host) == ink(&fresh), "sheet {page}");
    }
}
#[test]
fn ink_stays_on_its_sheet() {
    let host = host();
    for paper in ["plain", "lines", "grid"] {
        for hand in ["cursive", "chancery", "bastarda"] {
            let look = json!({"format": "a6", "paper": paper, "hand": hand, "margin": 15});
            done(&host, "look_set", look);
            done(&host, "text_set", json!({"text": LINE.repeat(30)}));
            let info = done(&host, "pages_info", json!({}));
            assert_eq!(
                info["ruling"].as_array().unwrap().is_empty(),
                paper == "plain"
            );
            let ink = rukopys::ink(&host, 1, f64::INFINITY, false).unwrap();
            let mut at = 0;
            while at < ink.len() {
                let count = ink[at] as usize;
                for p in ink[at + 1..at + 1 + 2 * count].chunks(2) {
                    let inside = (0. ..105.).contains(&p[0]) && (0. ..148.).contains(&p[1]);
                    assert!(inside, "{hand} on {paper}: {p:?}");
                }
                at += if count == 1 { 4 } else { 1 + 2 * count };
            }
        }
    }
}
#[test]
fn an_agent_works_on_the_sheet_the_person_has_open() {
    let host = host();
    let folder = folder("socket");
    let path = folder.join("desk.sock");
    host.serve(&path).unwrap();
    assert!(self::host().serve(&path).is_err());
    let (tell, told) = std::sync::mpsc::channel();
    let tell = std::sync::Mutex::new(tell);
    host.watch(move |revision| tell.lock().unwrap().send(revision).unwrap());

    let mut agent = BufReader::new(UnixStream::connect(&path).unwrap());
    let about = ask(&mut agent, &call("about", Value::Null)).unwrap();
    assert!(about["ok"]["commands"].as_array().unwrap().len() > 15);
    let set = call("text_set", json!({"text": "Люба Маріє!"}));
    let answer = ask(&mut agent, &set).unwrap();
    assert_eq!(answer["revision"], 1);
    assert_eq!(told.recv().unwrap(), 1);
    assert_eq!(done(&host, "text_get", json!({}))["text"], "Люба Маріє!");
    // The person writes on; the agent does not write over it unseen.
    let person = Call {
        by: "person".into(),
        ..call("text_set", json!({"text": "Люба Маріє! Пишу"}))
    };
    host.call(person).unwrap();
    let late = Call {
        if_revision: Some(1),
        ..set
    };
    assert!(ask(&mut agent, &late).unwrap()["error"].is_string());
    let look = call("pages_look", json!({}));
    let look = ask(&mut agent, &look).unwrap();
    assert_eq!(look["pictures"][0]["mime"], "image/png");
}
#[test]
fn words_are_replaced_and_marked_only_where_it_is_clear() {
    let host = host();
    done(&host, "text_set", json!({"text": "так, так і ні"}));
    let twice = call("text_replace", json!({"find": "так", "with": "ні"}));
    assert!(host.call(twice).unwrap_err().contains('2'));
    done(&host, "text_style", json!({"find": "ні", "style": "ring"}));
    assert_eq!(
        done(&host, "text_get", json!({}))["text"],
        "так, так і ((ні))"
    );
    done(&host, "desk_undo", json!({}));
    assert_eq!(done(&host, "text_get", json!({}))["text"], "так, так і ні");
}
#[test]
fn sheets_go_out_and_no_file_is_lost() {
    let host = host();
    let folder = folder("out");
    done(&host, "text_set", json!({"text": LINE.repeat(60)}));
    done(&host, "look_set", json!({"format": "a5", "paper": "grid"}));
    for (command, name, head) in [
        ("export_pdf", "a.pdf", &b"%PDF"[..]),
        ("export_svg", "a.svg", b"<svg"),
        ("export_picture", "a.jpg", &[0xff, 0xd8]),
    ] {
        let path = folder.join(name);
        let wish = json!({"path": path, "dpi": 200, "real": false});
        let wish = match command {
            "export_svg" => json!({ "path": path }),
            _ => wish,
        };
        done(&host, command, wish.clone());
        assert!(std::fs::read(&path).unwrap().starts_with(head), "{name}");
        assert!(host.call(call(command, wish)).is_err(), "wrote over {name}");
    }
    let wrong = call("export_pdf", json!({"path": folder.join("a.txt")}));
    assert!(host.call(wrong).is_err());
    let near = call("export_pdf", json!({"path": "a.pdf"}));
    assert!(host.call(near).is_err());
    let left = std::fs::read_dir(&folder).unwrap().count();
    assert_eq!(left, 3, "a part of a file is left");
}
#[test]
fn opening_and_closing_lose_nothing() {
    let host = host();
    let folder = folder("files");
    let path = folder.join("лист.rukopys");
    let saved = |host: &Host| done(host, "file_info", json!({}))["saved"].clone();
    assert_eq!(saved(&host), true);
    done(&host, "text_set", json!({"text": "Перший"}));
    assert_eq!(saved(&host), false);
    done(&host, "file_save", json!({"path": path}));
    assert_eq!(saved(&host), true);
    done(&host, "text_set", json!({"text": "Перший, далі"}));
    done(&host, "file_open", json!({"path": path}));
    assert_eq!(done(&host, "text_get", json!({}))["text"], "Перший");
    done(&host, "desk_undo", json!({}));
    assert_eq!(done(&host, "text_get", json!({}))["text"], "Перший, далі");

    let draft = folder.join("draft.json");
    host.keep(&draft).unwrap();
    let next = self::host();
    next.recall(&draft).unwrap();
    assert_eq!(done(&next, "text_get", json!({}))["text"], "Перший, далі");
    assert_eq!(done(&next, "file_info", json!({}))["path"], json!(path));
    assert_eq!(saved(&next), false);
    assert!(next.call(call("desk_undo", json!({}))).is_err());
}
