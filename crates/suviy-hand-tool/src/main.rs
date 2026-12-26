//! `hand check` and `hand sheet`: what the author of a face needs besides a text editor.
mod sheet;
use std::{path::Path, process::ExitCode};
use suviy_hand::Face;

const USAGE: &str = "\
hand check FOLDER            find mistakes in a face
hand sheet FOLDER [OUT.png]  draw its letters, joins and words";

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let words: Vec<_> = args.iter().map(|a| a.to_string_lossy()).collect();
    let words: Vec<_> = words.iter().map(|w| w.as_ref()).collect();
    let done = match words[..] {
        ["check", _] => check(Path::new(&args[1])),
        ["sheet", _] => sheet(Path::new(&args[1]), None),
        ["sheet", _, _] => sheet(Path::new(&args[1]), Some(Path::new(&args[2]))),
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
    if out.extension().is_none_or(|e| e != "png") {
        return Err(format!("{}: a sheet is a .png", out.display()));
    }
    let png = sheet::draw(&face)?;
    std::fs::write(out, png).map_err(|e| format!("{}: {e}", out.display()))?;
    println!("{}", out.display());
    Ok(true)
}
