//! What the author of a face needs besides a text editor, and `hand write` for everybody else.
mod sheet;
mod trace;
use std::{path::Path, process::ExitCode};
use suviy_hand::{
    proof::{Pair, Trouble},
    Face,
};
use suviy_live::{Live, Options};

const USAGE: &str = "\
hand check FOLDER            find mistakes in a face
hand proof FOLDER [OUT.png]  find letters that sit badly next to others, and draw them
hand sheet FOLDER [OUT.png]  draw its letters, joins and words
hand trace INDEX [OUT.txt]    read letters off scanned pages
hand write HAND TEXT [OUT.svg]  write a text; HAND is a folder, cursive, chancery or bastarda
    --tool pencil_2b --paper grid --size 24 …   the options in crates/suviy-live/README.md";

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let words: Vec<_> = args.iter().map(|a| a.to_string_lossy()).collect();
    let words: Vec<_> = words.iter().map(|w| w.as_ref()).collect();
    let done = match words[..] {
        ["check", _] => check(Path::new(&args[1])),
        ["proof", _] => proof(Path::new(&args[1]), None),
        ["proof", _, _] => proof(Path::new(&args[1]), Some(Path::new(&args[2]))),
        ["sheet", _] => sheet(Path::new(&args[1]), None),
        ["sheet", _, _] => sheet(Path::new(&args[1]), Some(Path::new(&args[2]))),
        ["trace", _] => trace(Path::new(&args[1]), None),
        ["trace", _, _] => trace(Path::new(&args[1]), Some(Path::new(&args[2]))),
        ["write", _, text, ref more @ ..] => {
            // A name of a file is no option.
            let out = more.first().filter(|w| !w.starts_with("--"));
            let from = usize::from(out.is_some());
            options(&more[from..])
                .and_then(|o| write(&args[1], text, out.map(|_| Path::new(&args[3])), o))
        }
        ["help" | "-h" | "--help"] => {
            println!("{USAGE}");
            Ok(true)
        }
        _ => Err(USAGE.into()),
    };
    match done {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
    }
}
/// `--size 24 --tool gel` as the options of a writing.
fn options(words: &[&str]) -> Result<Options, String> {
    let mut all = serde_json::Map::new();
    for pair in words.chunks(2) {
        let (Some(name), Some(value)) = (pair[0].strip_prefix("--"), pair.get(1)) else {
            return Err(format!("{}: expected --option value", pair[0]));
        };
        let value = serde_json::from_str(value).unwrap_or_else(|_| (*value).into());
        all.insert(name.into(), value);
    }
    serde_json::from_value(all.into()).map_err(|e| e.to_string())
}
fn write(
    hand: &std::ffi::OsStr,
    text: &str,
    out: Option<&Path>,
    options: Options,
) -> Result<bool, String> {
    let mut live = Live::new(options.clone())?;
    match hand
        .to_str()
        .filter(|name| suviy_live::HANDS.contains(name))
    {
        Some(name) => live.set(Options {
            hand: name.into(),
            ..options
        })?,
        None => live.set_face(Face::open(Path::new(hand)).map_err(|e| e.to_string())?),
    }
    live.set_marked(text);
    let missing = &live.page().missing;
    if !missing.is_empty() {
        eprintln!("no hand has: {missing}");
    }
    let out = out.unwrap_or(Path::new("written.svg"));
    if out.extension().is_none_or(|e| e != "svg") {
        return Err(format!("{}: a writing is a .svg", out.display()));
    }
    std::fs::write(out, live.svg()).map_err(|e| format!("{}: {e}", out.display()))?;
    println!("{}", out.display());
    Ok(true)
}
/// Whether the face has no faults.
fn check(folder: &Path) -> Result<bool, String> {
    let face = Face::open(folder).map_err(|e| e.to_string())?;
    let report = face.check();
    for fault in &report.faults {
        println!("fault: {fault}");
    }
    for note in &report.notes {
        println!("note: {note}");
    }
    let (letters, faults) = (face.chars().len(), report.faults.len());
    println!("{}: {letters} characters, {faults} faults", face.name);
    Ok(faults == 0)
}
fn sheet(folder: &Path, out: Option<&Path>) -> Result<bool, String> {
    let face = Face::open(folder).map_err(|e| e.to_string())?;
    let named = format!("{}-sheet.png", face.id);
    let out = out.unwrap_or(Path::new(&named));
    save(out, || sheet::draw(&face))
}
/// Suspects are for the author to look at, so they are no failure.
fn proof(folder: &Path, out: Option<&Path>) -> Result<bool, String> {
    /// Pairs named in one line.
    const NAMED: usize = 10;
    let face = Face::open(folder).map_err(|e| e.to_string())?;
    let proof = face.proof();
    let name = |trouble| match trouble {
        Trouble::Crossed => "crossed by a join",
        Trouble::Crowded => "crowded",
        Trouble::Apart => "apart",
    };
    let list = |pairs: &[&Pair]| {
        let named = pairs
            .iter()
            .take(NAMED)
            .map(|p| String::from_iter(p.letters));
        let named = named.collect::<Vec<_>>().join(" ");
        match pairs.len().saturating_sub(NAMED) {
            0 => named,
            more => format!("{named} and {more} more"),
        }
    };
    for (number, s) in proof.suspects.iter().enumerate() {
        let side = if s.second { "after" } else { "before" };
        let [times, all] = s.times;
        println!(
            "{}. «{}» form {}, {} {side} other letters, {times} of {all}: {}",
            number + 1,
            s.letter,
            s.form,
            name(s.trouble),
            list(&s.pairs.iter().collect::<Vec<_>>())
        );
    }
    for trouble in [Trouble::Crossed, Trouble::Crowded, Trouble::Apart] {
        let pairs = proof.others.iter().filter(|(t, _)| *t == trouble);
        let pairs: Vec<_> = pairs.map(|(_, pair)| pair).collect();
        if !pairs.is_empty() {
            println!("now and then {}: {}", name(trouble), list(&pairs));
        }
    }
    println!("{}: {} suspects", face.name, proof.suspects.len());
    match out {
        Some(out) if !proof.suspects.is_empty() => {
            save(out, || sheet::draw_suspects(&face, &proof.suspects))
        }
        _ => Ok(true),
    }
}
fn save(out: &Path, draw: impl FnOnce() -> Result<Vec<u8>, String>) -> Result<bool, String> {
    if out.extension().is_none_or(|e| e != "png") {
        return Err(format!("{}: a sheet is a .png", out.display()));
    }
    std::fs::write(out, draw()?).map_err(|e| format!("{}: {e}", out.display()))?;
    println!("{}", out.display());
    Ok(true)
}
/// Whether every letter of the index could be read.
fn trace(index: &Path, out: Option<&Path>) -> Result<bool, String> {
    let read = trace::read(index)?;
    for lost in &read.lost {
        eprintln!("{lost}");
    }
    let Some(out) = out else {
        print!("{}", read.letters);
        return Ok(read.lost.is_empty());
    };
    // The index is hours of work, and a slip of the hand must not cost it.
    if out.extension().is_none_or(|e| e != "txt")
        || out.canonicalize().ok() == index.canonicalize().ok()
    {
        return Err(format!(
            "{}: letters go to a .txt of their own",
            out.display()
        ));
    }
    std::fs::write(out, &read.letters).map_err(|e| format!("{}: {e}", out.display()))?;
    println!(
        "{}: {} forms, {} lost",
        out.display(),
        read.forms,
        read.lost.len()
    );
    Ok(read.lost.is_empty())
}
