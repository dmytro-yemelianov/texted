//! The faces that come with the engine: the text in `hands/`.
use crate::{Face, Source};
use std::sync::OnceLock;

macro_rules! face {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        pub fn $name() -> &'static Face {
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
                .unwrap_or_else(|error| panic!("a built-in face is broken: {error}"))
            })
        }
    };
}
face!(
    /// «Канцелярський»: a joined, pressure-written hand after Lucas Materot's copybook.
    chancery
);
face!(
    /// «Бастарда»: Materot's upright, unjoined hand for long reading, written with a broad nib.
    bastarda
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
