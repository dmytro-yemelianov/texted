//! The faces that come with the engine: the text in `hands/`.
use crate::{Face, Source};
use std::sync::OnceLock;

macro_rules! face {
    ($(#[$doc:meta])* $view:vis $name:ident, $read:ident, [$($letters:literal),*]) => {
        $(#[$doc])*
        $view fn $name() -> &'static Face {
            static FACE: OnceLock<Face> = OnceLock::new();
            macro_rules! file {
                ($file:literal) => {
                    (
                        concat!(stringify!($name), "/", $file),
                        include_str!(concat!("../hands/", stringify!($name), "/", $file)),
                    )
                };
            }
            FACE.get_or_init(|| {
                Face::$read(&Source {
                    face: file!("face.toml"),
                    rules: file!("rules.toml"),
                    letters: &[$(file!($letters)),*],
                })
                .unwrap_or_else(|error| panic!("a built-in face is broken: {error}"))
            })
        }
    };
}
face!(
    /// «Канцелярський»: a joined, pressure-written hand after Lucas Materot's copybook.
    pub chancery, read, [
        "letters/ukrainian.txt",
        "letters/ukrainian-capitals.txt",
        "letters/latin.txt",
        "letters/latin-capitals.txt",
        "letters/signs.txt"
    ]
);
face!(
    /// «Бастарда»: a lively joined hand after Materot, written with a broad nib.
    pub bastarda, read, [
        "letters/ukrainian.txt",
        "letters/ukrainian-capitals.txt",
        "letters/latin.txt",
        "letters/latin-capitals.txt",
        "letters/signs.txt"
    ]
);
face!(
    /// «Почерк»: the plain school hand. [`crate::cursive`] writes it.
    pub(crate) cursive, parse, [
        "letters/ukrainian.txt",
        "letters/latin.txt",
        "letters/cyrillic.txt",
        "letters/capitals.txt",
        "letters/digits.txt",
        "letters/signs.txt",
        "letters/accents.txt"
    ]
);

#[cfg(test)]
mod tests {
    #[test]
    fn every_face_writes_the_same_characters() {
        let letters = "абвгґдеєжзиіїйклмнопрстуфхцчшщьюяabcdefghijklmnopqrstuvwxyz";
        let all = [letters, &letters.to_uppercase(), "0123456789.,!?:;-–—()«»"].concat();
        for face in [super::chancery(), super::bastarda()] {
            for ch in all.chars() {
                assert!(face.has(ch), "{} lacks {ch}", face.name);
                for (seed, speed) in [(0, 0.), (1, 1.)] {
                    let layers = face.render(ch, Default::default(), seed, 32., speed);
                    assert!(!layers.is_empty(), "{} {ch}", face.name);
                }
            }
        }
    }
}
