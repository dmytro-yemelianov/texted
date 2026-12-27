use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const FACE: &str = "format = 1\nid = \"t\"\nname = \"T\"\nversion = \"1\"\nlicense = \"MIT\"\n[pen]\nx_height = 0.3\nbaseline = 0.76\nslant = 0.2\nhair = 0.03\n";

fn hand(args: &[&Path]) -> (Option<i32>, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_hand"))
        .args(args)
        .output()
        .unwrap();
    let text = [done.stdout, done.stderr].concat();
    (done.status.code(), String::from_utf8(text).unwrap())
}
fn folder(name: &str, letters: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::create_dir_all(folder.join("letters")).unwrap();
    fs::write(folder.join("face.toml"), FACE).unwrap();
    fs::write(folder.join("letters/a.txt"), letters).unwrap();
    folder
}

#[test]
fn a_face_is_checked_and_drawn() {
    let face = folder(
        "small-hand",
        "letter а  width 1  entry 0,0.5  exit base\n  form plain\n    0,0.5 0.3,1 0.5,0 0.8,0.1",
    );
    let (code, text) = hand(&["check".as_ref(), &face]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.ends_with("T: 1 characters, 0 faults\n"), "{text}");
    let out = face.join("sheet.png");
    let (code, text) = hand(&["sheet".as_ref(), &face, &out]);
    assert_eq!(code, Some(0), "{text}");
    assert!(fs::read(&out).unwrap().starts_with(b"\x89PNG"));
    // A slip of the hand does not overwrite the face.
    let (code, text) = hand(&["sheet".as_ref(), &face, &face.join("face.toml")]);
    assert_eq!(code, Some(2), "{text}");
    assert_eq!(fs::read_to_string(face.join("face.toml")).unwrap(), FACE);
}
#[test]
fn a_letter_that_runs_into_others_is_shown() {
    let post = "  width 1\n  form plain\n    0.5,0 0.5,1\n";
    let posts: String = "абвг"
        .chars()
        .map(|c| format!("letter {c}{post}"))
        .collect();
    let tight = "letter е  width 1\n  form tight\n    -0.45,0 -0.45,1 0.5,1\n";
    let face = folder("tight-hand", &(posts + tight));
    let out = face.join("proof.png");
    let (code, text) = hand(&["proof".as_ref(), &face, &out]);
    assert_eq!(code, Some(0), "{text}");
    let line = "1. «е» form tight, crowded after other letters, ";
    assert!(text.starts_with(line), "{text}");
    assert!(text.contains("T: 1 suspects\n"), "{text}");
    assert!(fs::read(&out).unwrap().starts_with(b"\x89PNG"));
}
#[test]
fn a_mistake_is_named_by_file_and_line() {
    let face = folder(
        "broken-hand",
        "letter а  width 1\n  form plain\n    0,0 1;1",
    );
    let (code, text) = hand(&["check".as_ref(), &face]);
    assert_eq!(code, Some(2));
    assert!(text.contains("a.txt:3: «1;1»"), "{text}");
}
#[test]
fn tracing_keeps_the_index() {
    let folder = folder("traced", "");
    let mut page = tiny_skia::Pixmap::new(60, 60).unwrap();
    page.fill(tiny_skia::Color::WHITE);
    let ink = tiny_skia::Rect::from_xywh(28., 10., 4., 40.).unwrap();
    page.fill_rect(ink, &Default::default(), Default::default(), None);
    page.save_png(folder.join("page.png")).unwrap();
    let index = folder.join("index.txt");
    let post = "letter і  box 20,5 40,55  base 50\n  30,12 30,48\n";
    let text = format!("page page.png  unit 20\n{post}");
    fs::write(&index, &text).unwrap();
    let out = folder.join("letters/і.txt");
    let (code, said) = hand(&["trace".as_ref(), &index, &out]);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.ends_with("1 forms, 0 lost\n"), "{said}");
    assert!(fs::read_to_string(&out)
        .unwrap()
        .contains("letter і  width 1.000"));
    let (code, said) = hand(&["trace".as_ref(), &index, &index]);
    assert_eq!(code, Some(2), "{said}");
    assert_eq!(fs::read_to_string(&index).unwrap(), text);
    // What cannot be read is named, and the rest is read all the same.
    fs::write(
        &index,
        format!("{text}letter о  box 0,0 20,55  base 50\n  5,12 5,48\n"),
    )
    .unwrap();
    let (code, said) = hand(&["trace".as_ref(), &index, &out]);
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said.contains("index.txt:4: «о»: no ink near 5,12"),
        "{said}"
    );
    assert!(said.contains("1 forms, 1 lost\n"), "{said}");
}
#[test]
fn a_text_becomes_a_picture_of_handwriting() {
    let out = std::env::temp_dir().join(format!("suviy-write-{}.svg", std::process::id()));
    let write = |hand: &str, out: &std::path::Path| {
        std::process::Command::new(env!("CARGO_BIN_EXE_hand"))
            .args(["write", hand, "Люба Маріє!"])
            .arg(out)
            .output()
            .unwrap()
    };
    assert!(write("chancery", &out).status.success());
    let built_in = std::fs::read_to_string(&out).unwrap();
    assert!(built_in.starts_with("<svg ") && built_in.ends_with("</svg>\n"));
    // The same face from its folder writes the same.
    assert!(write("../suviy-hand/hands/chancery", &out).status.success());
    assert_eq!(std::fs::read_to_string(&out).unwrap(), built_in);
    std::fs::remove_file(&out).unwrap();
    assert!(!write("nobody", &out).status.success());
    assert!(!write("chancery", &out.with_extension("gif"))
        .status
        .success());
}
#[test]
fn a_text_becomes_a_picture_of_real_paper() {
    let out = std::env::temp_dir().join(format!("suviy-paper-{}.png", std::process::id()));
    let write = |options: &str| {
        let made = std::process::Command::new(env!("CARGO_BIN_EXE_hand"))
            .args(["write", "cursive", "Ой"])
            .arg(&out)
            .args(options.split_whitespace())
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&made.stderr).into_owned();
        (made.status.success(), said)
    };
    let mut files = Vec::new();
    for options in [
        "",
        "--ink india --stock newsprint",
        "--tool gel",
        "--tool ballpoint --quality dying",
        "--tool pencil_2b --paper grid",
    ] {
        let (done, said) = write(&format!("--dpi 300 {options}"));
        assert!(done, "{options}: {said}");
        let file = std::fs::read(&out).unwrap();
        std::fs::remove_file(&out).unwrap();
        assert!(file.starts_with(b"\x89PNG"));
        // 300 points to an inch are 11811 to a metre.
        let metre = 11811u32.to_be_bytes();
        let size = file.windows(4).position(|w| w == b"pHYs").unwrap() + 4;
        assert_eq!(file[size..size + 9], [&metre[..], &metre, &[1]].concat());
        assert!(!files.contains(&file), "{options}");
        files.push(file);
    }
    for (options, why) in [
        ("--stock silk", "no paper \"silk\""),
        ("--ink milk", "no ink \"milk\""),
        ("--quality odd", "no quality \"odd\""),
        ("--dpi 5", "dpi"),
    ] {
        let (done, said) = write(options);
        assert!(!done && said.contains(why), "{options}: {said}");
        assert!(!out.exists());
    }
    // A JPEG file knows its size in print too.
    let out = out.with_extension("jpg");
    let made = std::process::Command::new(env!("CARGO_BIN_EXE_hand"))
        .args(["write", "cursive", "Ой"])
        .arg(&out)
        .args(["--dpi", "300"])
        .status()
        .unwrap();
    assert!(made.success());
    let file = std::fs::read(&out).unwrap();
    std::fs::remove_file(&out).unwrap();
    assert!(file.starts_with(b"\xff\xd8\xff"));
    // One point to an inch is 1, then 300 across and down.
    let head = file.windows(5).position(|w| w == b"JFIF\0").unwrap() + 7;
    assert_eq!(file[head..head + 5], [1, 1, 44, 1, 44]);
}
#[test]
fn an_arm_writes_on_a_page() {
    let out = std::env::temp_dir().join(format!("suviy-arm-{}.html", std::process::id()));
    let write = |more: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_hand"))
            .args(["write", "cursive", "Мамо"])
            .arg(&out)
            .args(more)
            .output()
            .unwrap()
    };
    assert!(write(&["--side", "left_hook", "--pace", "1.5"])
        .status
        .success());
    let page = std::fs::read_to_string(&out).unwrap();
    assert!(page.contains("\"hook\":true") && !page.contains("/*DATA*/"));
    std::fs::remove_file(&out).unwrap();
    assert!(!write(&["--side", "third"]).status.success());
    assert!(!write(&["--pace", "quick"]).status.success());
}
