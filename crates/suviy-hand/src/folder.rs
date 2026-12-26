//! A face in a folder on disk.
use crate::{Error, Face, Source};
use std::{fs, path::Path};

const LARGEST_FILE: u64 = 1 << 20;
const MOST_FILES: usize = 64;

fn error(path: &Path, message: impl ToString) -> Error {
    Error {
        file: path.display().to_string(),
        line: None,
        message: message.to_string(),
    }
}
/// The text of one file. Folders may come from strangers, so links and devices are refused.
fn text(path: &Path) -> Result<(String, String), Error> {
    let about = fs::symlink_metadata(path).map_err(|e| error(path, e))?;
    if !about.is_file() {
        return Err(error(path, "is not an ordinary file"));
    }
    if about.len() > LARGEST_FILE {
        return Err(error(path, "is too large"));
    }
    let text = fs::read_to_string(path).map_err(|e| error(path, e))?;
    Ok((path.display().to_string(), text))
}
impl Face {
    /// Opens a folder with `face.toml`, `letters/*.txt` and, if the face has any,
    /// `rules.toml`.
    pub fn open(folder: &Path) -> Result<Self, Error> {
        let face = text(&folder.join("face.toml"))?;
        let rules = folder.join("rules.toml");
        let rules = match fs::symlink_metadata(&rules) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Default::default(),
            _ => text(&rules)?,
        };
        let letters = folder.join("letters");
        let mut paths = Vec::new();
        for entry in fs::read_dir(&letters).map_err(|e| error(&letters, e))? {
            let path = entry.map_err(|e| error(&letters, e))?.path();
            if path.extension().is_some_and(|e| e == "txt") {
                paths.push(path);
            }
            if paths.len() > MOST_FILES {
                return Err(error(&letters, "has too many files"));
            }
        }
        paths.sort();
        let letters: Vec<_> = paths.iter().map(|p| text(p)).collect::<Result<_, _>>()?;
        let letters: Vec<_> = letters
            .iter()
            .map(|(file, text)| (file.as_str(), text.as_str()))
            .collect();
        Self::read(&Source {
            face: (&face.0, &face.1),
            rules: (&rules.0, &rules.1),
            letters: &letters,
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::{hands, Face};
    use std::path::Path;

    #[test]
    fn the_built_in_faces_open_from_their_folders() {
        for built_in in [hands::cursive(), hands::chancery(), hands::bastarda()] {
            let hands = Path::new(env!("CARGO_MANIFEST_DIR")).join("hands");
            let face = Face::open(&hands.join(&built_in.id)).unwrap();
            assert_eq!(face.chars(), built_in.chars());
        }
        let Err(error) = Face::open(Path::new("no such face")) else {
            panic!("opened nothing")
        };
        assert!(error.to_string().contains("face.toml"), "{error}");
    }
}
