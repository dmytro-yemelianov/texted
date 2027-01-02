//! The hands that come with the engine and those in the folder Suviy keeps them in.
use std::{path::Path, sync::Arc};
use suviy_hand::{hands, Face};
use suviy_live::{Live, Options};

#[derive(Default)]
pub struct Hands {
    own: Vec<(String, Arc<Face>)>,
}
impl Hands {
    /// Also gives what is wrong with the faces that could not be read.
    pub fn open(folder: &Path) -> (Self, Vec<String>) {
        let (mut own, mut faults) = (Vec::new(), Vec::new());
        let folders = std::fs::read_dir(folder).into_iter().flatten().flatten();
        let mut folders: Vec<_> = folders.map(|f| f.path()).collect();
        folders.sort();
        for path in folders.iter().filter(|p| p.join("face.toml").is_file()) {
            match Face::open(path) {
                Ok(face) if built_in().iter().all(|b| b.id != face.id) => {
                    own.push((face.id.clone(), Arc::new(face)));
                }
                Ok(face) => faults.push(format!("{} is built in already", face.id)),
                Err(error) => faults.push(error.to_string()),
            }
        }
        (Self { own }, faults)
    }
    /// Their names, and what they are called.
    pub fn list(&self) -> impl Iterator<Item = (&str, &str)> {
        let built_in = built_in().into_iter().map(|f| (&*f.id, &*f.name));
        built_in.chain(self.own.iter().map(|(id, f)| (id.as_str(), &*f.name)))
    }
    pub fn has(&self, id: &str) -> bool {
        self.list().any(|hand| hand.0 == id)
    }
    /// The height of a small letter as a share of the size.
    pub fn x_height(&self, id: &str) -> f32 {
        self.face(id).x_height()
    }
    /// How far below the top of a row its line is, as a share of the size.
    pub fn baseline(&self, id: &str) -> f32 {
        self.face(id).baseline()
    }
    fn face(&self, id: &str) -> &Face {
        let own = self.own.iter().find(|h| h.0 == id).map(|h| &*h.1);
        let built_in = || built_in().into_iter().find(|f| f.id == id);
        own.or_else(built_in).unwrap_or(hands::cursive())
    }
    /// A writer with the hand `id`, or with the school hand if it is not on this Mac.
    pub fn writer(&self, id: &str, mut options: Options) -> Result<Live, String> {
        let mut live = Live::default();
        if let Some((_, face)) = self.own.iter().find(|h| h.0 == id) {
            live.set_face(face.clone());
            options.hand = "own".into();
        } else if self.has(id) {
            options.hand = id.into();
        }
        live.set(options)?;
        Ok(live)
    }
}
fn built_in() -> [&'static Face; 3] {
    [hands::cursive(), hands::chancery(), hands::bastarda()]
}
