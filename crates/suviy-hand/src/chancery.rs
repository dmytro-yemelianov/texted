//! «Канцелярський»: a pressure-written chancery hand after Lucas Materot's copybook.
//!
//! The face itself is the text in `hands/chancery`.
use crate::{Face, Source};
use std::sync::OnceLock;

/// The built-in chancery face.
pub fn face() -> &'static Face {
    static FACE: OnceLock<Face> = OnceLock::new();
    macro_rules! file {
        ($name:literal) => {
            ($name, include_str!(concat!("../hands/chancery/", $name)))
        };
    }
    FACE.get_or_init(|| {
        Face::read(&Source {
            face: file!("face.toml"),
            rules: file!("rules.toml"),
            letters: &[
                file!("letters/ukrainian.txt"),
                file!("letters/ukrainian-capitals.txt"),
                file!("letters/latin.txt"),
                file!("letters/latin-capitals.txt"),
                file!("letters/signs.txt"),
            ],
        })
        .unwrap_or_else(|error| panic!("the built-in chancery face is broken: {error}"))
    })
}
