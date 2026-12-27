//! The user's own faces: folders next to the settings, read again whenever a file changes.
//!
//! Disk is only touched on the watching thread. The window asks for changes as it ticks.
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError, RwLock},
    time::{Duration, SystemTime},
};
use suviy_hand::Face;

const MOST_FACES: usize = 64;
const MOST_FILES: usize = 256;
const PAUSE: Duration = Duration::from_millis(700);

/// What a folder looked like when it was read: names, sizes and times of its files.
type Stamp = Vec<(PathBuf, u64, Option<SystemTime>)>;
#[derive(Clone)]
struct Own {
    face: Arc<Face>,
    name: &'static str,
    /// Counts the readings, so that a window can tell a new one.
    reading: u64,
}
#[derive(Default)]
struct Folder {
    stamp: Stamp,
    id: Option<HandId>,
}
/// Something to tell the user.
#[derive(Debug, PartialEq)]
pub(crate) enum News {
    Updated(&'static str),
    Broken(String),
}
#[derive(Default)]
struct Library {
    folders: BTreeMap<PathBuf, Folder>,
    faces: BTreeMap<HandId, Own>,
    readings: u64,
}

/// The id of a face. Settings are copied around freely, so it is a number that stands for
/// a word kept for good. Such words are short and few.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HandId(u16);
static WORDS: RwLock<Vec<&'static str>> = RwLock::new(Vec::new());
impl HandId {
    pub(crate) fn new(text: &str) -> Self {
        let mut words = WORDS.write().unwrap_or_else(PoisonError::into_inner);
        let known = words.iter().position(|w| *w == text);
        let at = known.unwrap_or_else(|| {
            // Nobody has this many faces; a file made up to say so gets a wrong one.
            if words.len() < usize::from(u16::MAX) {
                words.push(Box::leak(text.into()));
            }
            words.len() - 1
        });
        Self(at as u16)
    }
    pub(crate) fn as_str(self) -> &'static str {
        WORDS.read().unwrap_or_else(PoisonError::into_inner)[self.0 as usize]
    }
}
impl std::fmt::Debug for HandId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.as_str())
    }
}
fn stamp(folder: &Path) -> Stamp {
    let letters = std::fs::read_dir(folder.join("letters"));
    let letters = letters.into_iter().flatten().flatten().map(|e| e.path());
    let mut files: Vec<_> = ["face.toml", "rules.toml"]
        .map(|f| folder.join(f))
        .into_iter()
        .chain(letters.take(MOST_FILES))
        .filter_map(|path| {
            let about = path.symlink_metadata().ok()?;
            Some((path, about.len(), about.modified().ok()))
        })
        .collect();
    files.sort();
    files
}
/// Folders that hold a face.
fn folders(root: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(root).into_iter().flatten().flatten();
    let mut found: Vec<_> = entries
        .map(|e| e.path())
        .filter(|p| p.join("face.toml").exists())
        .take(MOST_FACES)
        .collect();
    found.sort();
    found
}
impl Library {
    /// Reads what changed under `root`. A face that no longer reads stays as it was.
    fn scan(&mut self, root: &Path) -> Vec<News> {
        let found = folders(root);
        let gone: Vec<_> = self
            .folders
            .keys()
            .filter(|f| !found.contains(f))
            .cloned()
            .collect();
        for folder in gone {
            let old = self.folders.remove(&folder);
            if let Some(id) = old.and_then(|f| f.id) {
                self.faces.remove(&id);
            }
        }
        let mut news = Vec::new();
        for path in found {
            let stamp = stamp(&path);
            let old = self.folders.entry(path.clone()).or_default();
            if old.stamp == stamp {
                continue;
            }
            old.stamp = stamp;
            let before = old.id;
            let face = match Face::open(&path) {
                Ok(face) => face,
                Err(mut error) => {
                    // The folder's own name says enough.
                    if let Ok(short) = Path::new(&error.file).strip_prefix(root) {
                        error.file = short.display().to_string();
                    }
                    news.push(News::Broken(error.to_string()));
                    continue;
                }
            };
            let id = HandId::new(&face.id);
            if before != Some(id) && self.faces.contains_key(&id) {
                let folder = path.file_name().unwrap_or_default().to_string_lossy();
                news.push(News::Broken(format!(
                    "{folder}: id «{}» уже зайнятий",
                    face.id
                )));
                continue;
            }
            if let Some(before) = before.filter(|b| *b != id) {
                self.faces.remove(&before);
            }
            self.folders.entry(path).or_default().id = Some(id);
            self.readings += 1;
            let own = Own {
                name: HandId::new(&face.name).as_str(),
                face: Arc::new(face),
                reading: self.readings,
            };
            if before.is_some() {
                news.push(News::Updated(own.name));
            }
            self.faces.insert(id, own);
        }
        news
    }
}

/// What the window sees.
static FACES: RwLock<BTreeMap<HandId, Own>> = RwLock::new(BTreeMap::new());
static NEWS: Mutex<Vec<News>> = Mutex::new(Vec::new());

fn publish(library: &Library, news: Vec<News>) {
    *FACES.write().unwrap_or_else(PoisonError::into_inner) = library.faces.clone();
    let mut waiting = NEWS.lock().unwrap_or_else(PoisonError::into_inner);
    // Only the latest matter to someone who was away.
    let extra = (waiting.len() + news.len()).saturating_sub(16);
    let extra = extra.min(waiting.len());
    waiting.drain(..extra);
    waiting.extend(news);
}
/// Next to the settings, so that a trial copy with settings of its own has its own faces.
pub(crate) fn default_path() -> Option<PathBuf> {
    Some(crate::preferences::default_path()?.with_file_name("hands"))
}
/// Reads the faces under `root` once, for a shell that knows when they change.
pub(crate) fn refresh(root: &Path) {
    static LIBRARY: Mutex<Option<Library>> = Mutex::new(None);
    let mut library = LIBRARY.lock().unwrap_or_else(PoisonError::into_inner);
    let library = library.get_or_insert_default();
    // The writer sees the letters appear, so only trouble is news.
    let news = library.scan(root).into_iter();
    let news = news
        .filter(|news| matches!(news, News::Broken(_)))
        .collect();
    publish(library, news);
}
/// Reads the faces under `root` and keeps watching them.
pub(crate) fn watch(root: PathBuf) {
    let mut library = Library::default();
    let news = library.scan(&root);
    publish(&library, news);
    let watching = move || loop {
        std::thread::sleep(PAUSE);
        let known = (library.readings, library.faces.len());
        let news = library.scan(&root);
        if !news.is_empty() || known != (library.readings, library.faces.len()) {
            publish(&library, news);
        }
    };
    let thread = std::thread::Builder::new().name("hands".into());
    if let Err(error) = thread.spawn(watching) {
        eprintln!("Handwriting faces will not refresh: {error}");
    }
}
fn own(id: HandId) -> Option<Own> {
    let faces = FACES.read().unwrap_or_else(PoisonError::into_inner);
    faces.get(&id).cloned()
}
pub(crate) fn face(id: HandId) -> Option<Arc<Face>> {
    Some(own(id)?.face)
}
pub(crate) fn name(id: HandId) -> Option<&'static str> {
    Some(own(id)?.name)
}
/// Changes whenever the face is read again, appears or goes away.
pub(crate) fn reading(id: HandId) -> u64 {
    own(id).map_or(0, |own| own.reading)
}
pub(crate) fn ids() -> Vec<HandId> {
    let faces = FACES.read().unwrap_or_else(PoisonError::into_inner);
    faces.keys().copied().collect()
}
pub(crate) fn news() -> Vec<News> {
    std::mem::take(&mut *NEWS.lock().unwrap_or_else(PoisonError::into_inner))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::fs;

    pub(crate) const FACE: &str = "format = 1\nid = \"ID\"\nname = \"Моя рука\"\nversion = \"1\"\nlicense = \"MIT\"\n[pen]\nx_height = 0.3\nbaseline = 0.76\nslant = 0.2\nhair = 0.03\n";
    /// An empty folder for one test.
    pub(crate) fn folder(name: &str) -> PathBuf {
        let name = format!("suviy-hands-{name}-{}", std::process::id());
        let root = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }
    pub(crate) fn letters(width: f32) -> String {
        format!("letter а  width {width}\n  form plain\n    0,0 0.3,1 0.5,0")
    }
    pub(crate) fn save(root: &Path, folder: &str, id: &str, letters: &str) {
        let folder = root.join(folder);
        fs::create_dir_all(folder.join("letters")).unwrap();
        fs::write(folder.join("face.toml"), FACE.replace("ID", id)).unwrap();
        fs::write(folder.join("letters/a.txt"), letters).unwrap();
    }
    /// Lets a test put a face where the window looks for it.
    pub(crate) fn publish_face(root: &Path) -> impl FnMut() + '_ {
        let mut library = Library::default();
        move || {
            library.scan(root);
            let mut faces = FACES.write().unwrap();
            faces.extend(library.faces.clone());
        }
    }
    fn width(library: &Library, id: &str) -> f32 {
        let face = &library.faces[&HandId::new(id)].face;
        (face.advance('а', Default::default()).unwrap() / 0.3 * 100.).round() / 100.
    }
    #[test]
    fn faces_follow_their_files() {
        let root = folder("faces");
        let root = root.as_path();
        let mut library = Library::default();
        assert!(library.scan(&root.join("nothing here")).is_empty());
        save(root, "mine", "mine", &letters(1.));
        assert_eq!(library.scan(root), []);
        assert_eq!(width(&library, "mine"), 1.);
        let reading = library.readings;
        assert_eq!(library.scan(root), []);
        assert_eq!(library.readings, reading, "nothing changed");

        save(root, "mine", "mine", &letters(1.25));
        assert_eq!(library.scan(root), [News::Updated("Моя рука")]);
        assert_eq!(width(&library, "mine"), 1.25);

        // A slip keeps the last good face and says where it is.
        save(root, "mine", "mine", "letter а  width oops");
        let news = library.scan(root);
        assert_eq!(
            news,
            [News::Broken(
                "mine/letters/a.txt:1: «oops» is no number".into()
            )]
        );
        assert_eq!(width(&library, "mine"), 1.25);
        assert_eq!(library.scan(root), [], "said once");

        // Two folders cannot share an id, and a renamed face leaves its old one.
        save(root, "other", "mine", &letters(2.));
        assert!(matches!(&library.scan(root)[..], [News::Broken(m)] if m.contains("зайнятий")));
        assert_eq!(width(&library, "mine"), 1.25);
        save(root, "mine", "renamed", &letters(1.5));
        library.scan(root);
        assert_eq!(width(&library, "renamed"), 1.5);
        assert!(!library.faces.contains_key(&HandId::new("mine")));
        fs::remove_dir_all(root.join("mine")).unwrap();
        library.scan(root);
        assert!(library.faces.is_empty());
        fs::remove_dir_all(root).unwrap();
    }
}
