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
