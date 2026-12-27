//! The reader's own hand: letters written on the screen, kept beside the settings as a face.
use crate::hands::library::{self, HandId};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use suviy_hand::{
    own::{Alphabet, Track, ID},
    Face,
};
use texted_io::{IoManager, LineEnding};

/// The letters to write, in groups, the most useful first.
pub const LETTERS: [&str; 5] = [
    "абвгґдеєжзиіїйклмнопрстуфхцчшщьюя",
    "АБВГҐДЕЄЖЗИІЇЙКЛМНОПРСТУФХЦЧШЩЮЯ",
    "0123456789.,!?-—:;()«»’",
    "abcdefghijklmnopqrstuvwxyz",
    "ABCDEFGHIJKLMNOPQRSTUVWXYZ",
];
/// What a hand can be shown by, once it has the letters.
const PHRASES: [&str; 8] = [
    "Мамо, пишу тобі з дороги",
    "пишу своєю рукою",
    "моя рука",
    "молоко",
    "мама",
    "вода",
    "баба",
    "абв",
];

pub(super) fn folder(settings: &Path) -> PathBuf {
    settings.with_file_name("hands")
}
pub(super) fn id() -> HandId {
    HandId::new(ID)
}
pub(super) fn face() -> Option<Arc<Face>> {
    library::face(id())
}
/// The letters as they are being written.
pub struct Own {
    root: PathBuf,
    alphabet: Alphabet,
}
impl Own {
    /// `settings` is the file the settings are in.
    pub fn open(settings: &Path) -> Self {
        let root = folder(settings);
        let file = root.join(ID).join("pen.json");
        let kept = std::fs::read_to_string(&file).ok();
        let alphabet = kept.map(|text| Alphabet::read(&text));
        if let Some(Err(_)) = alphabet {
            // Someone's writing is never overwritten, even when it cannot be read.
            let _ = std::fs::rename(&file, file.with_file_name("pen-unread.json"));
        }
        Self {
            root,
            alphabet: alphabet.and_then(Result::ok).unwrap_or_default(),
        }
    }
    pub fn takes(&self, ch: char) -> usize {
        self.alphabet.takes(ch)
    }
    pub fn add(&mut self, ch: char, tracks: Vec<Track>) -> Result<(), String> {
        let before = self.alphabet.clone();
        if !self.alphabet.add(ch, tracks) {
            return Err("Цю літеру не вдалося прочитати".into());
        }
        self.keep(before)
    }
    /// Forgets the latest writing of a letter.
    pub fn take_back(&mut self, ch: char) -> Result<(), String> {
        let before = self.alphabet.clone();
        if !self.alphabet.take_back(ch) {
            return Ok(());
        }
        self.keep(before)
    }
    /// Saves, or goes back to `before`, so that the screen shows what the disk has.
    fn keep(&mut self, before: Alphabet) -> Result<(), String> {
        let saved = self.save();
        if saved.is_err() {
            self.alphabet = before;
        }
        saved
    }
    fn save(&self) -> Result<(), String> {
        let folder = self.root.join(ID);
        let write = |name: &str, text: &str| {
            IoManager::save_atomic(folder.join(name), text, false, LineEnding::Lf)
        };
        let all = || {
            std::fs::create_dir_all(folder.join("letters"))?;
            write("pen.json", &self.alphabet.to_json())?;
            if self.alphabet.is_empty() {
                // Without its passport the folder is no face.
                return match std::fs::remove_file(folder.join("face.toml")) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                    _ => Ok(()),
                };
            }
            write("letters/pen.txt", &self.alphabet.letters())?;
            write("face.toml", &self.alphabet.passport())
        };
        if !self.alphabet.is_empty() {
            self.alphabet.face().map_err(|e| e.to_string())?;
        }
        all().map_err(|e| format!("Літеру не збережено: {e}"))?;
        library::refresh(&self.root);
        Ok(())
    }
    /// The hand as it is now, and words it has the letters for.
    pub fn sample(&self) -> Option<(Face, String)> {
        let face = self.alphabet.face().ok()?;
        let has = |text: &&&str| text.chars().all(|c| c == ' ' || face.has(c));
        let phrase = PHRASES.iter().find(has).map(|p| p.to_string());
        let text = phrase.unwrap_or_else(|| {
            let all = LETTERS.iter().flat_map(|group| group.chars());
            all.filter(|c| face.has(*c)).take(8).collect()
        });
        Some((face, text))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn stroke(shift: f32) -> Vec<Track> {
        vec![vec![
            [shift, 1., 1.],
            [0.1, 0.2, 1.],
            [0.3, 0., 1.],
            [0.6, 0.3, 1.],
        ]]
    }
    #[test]
    fn letters_are_kept_and_make_a_hand() {
        let root = library::tests::folder("own");
        let settings = root.join("appearance.json");
        let mut own = Own::open(&settings);
        assert!(own.sample().is_none());
        own.add('а', stroke(0.)).unwrap();
        own.add('м', stroke(0.1)).unwrap();
        own.add('м', stroke(0.2)).unwrap();
        assert!(own.add('м', vec![]).is_err());
        assert_eq!(own.sample().unwrap().1, "мама");
        let again = Own::open(&settings);
        assert_eq!((again.takes('а'), again.takes('м')), (1, 2));
        assert_eq!(
            Face::open(&root.join("hands").join(ID))
                .unwrap()
                .chars()
                .len(),
            2
        );

        for ch in ['а', 'м', 'м'] {
            own.take_back(ch).unwrap();
        }
        assert!(!root.join("hands").join(ID).join("face.toml").exists());

        let file = root.join("hands").join(ID).join("pen.json");
        std::fs::write(&file, "broken").unwrap();
        let mut own = Own::open(&settings);
        own.add('а', stroke(0.)).unwrap();
        let old = std::fs::read_to_string(file.with_file_name("pen-unread.json"));
        assert_eq!(old.unwrap(), "broken");
        std::fs::remove_dir_all(root).unwrap();
    }
}
