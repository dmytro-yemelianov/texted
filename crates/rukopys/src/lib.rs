//! Rukopys: sheets written by hand. The kernel holds the document; here are its modules, and
//! the
//! [`Host`] through which a window and agents reach the same desk.
//!
//! | Module | Its slice | What it does |
//! |---|---|---|
//! | `text` | what is written | changes and marks words |
//! | `look` | how it is written | settings and presets |
//! | `pages` | none | sheets, and pictures of them |
//! | `fill` | none | writes by hand into the zones of a blank |
//! | `file` | where it is kept | opens and saves; it comes with the kernel |
//! | `export` | none | PDF, SVG, JPEG |
mod abi;
mod export;
mod look;
mod pages;
mod press;
mod text;
use press::Press;
use rukopys_kernel::{home, Module};
pub use rukopys_kernel::{App, Call, Host};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use suviy_live::{hands::Hands, Shape};

pub const APP: App = App {
    name: "Rukopys",
    extension: "rukopys",
    variable: "RUKOPYS_FOLDER",
};
/// Where Suviy keeps hands, which are shared with it.
pub fn hands_folder() -> PathBuf {
    home().join("Library/Application Support/Texted/hands")
}
/// A desk with a new document. `hands` is a folder with faces of one's own; it need not exist.
pub fn open(hands: &Path) -> Result<Host, String> {
    let (hands, faults) = Hands::open(hands);
    let hands = Arc::new(hands);
    let press = Arc::new(Press::new(hands.clone()));
    let modules = || -> Vec<Box<dyn Module>> {
        vec![
            Box::new(text::Texts),
            Box::new(look::Looks::new(&hands)),
            Box::new(pages::Pages {
                press: press.clone(),
            }),
            Box::new(blank::Fill::new(hands.clone())),
            Box::new(export::Export {
                press: press.clone(),
            }),
        ]
    };
    Host::new(APP, modules, faults, press.clone())
}
/// The ink of a sheet for a window to fill, as far as the pen comes in `seconds`, or what
/// was rubbed out. Ribbons are their count of points and the points; dots are 1, their
/// middle and their radius.
pub fn ink(host: &Host, page: usize, seconds: f64, trace: bool) -> Result<Vec<f32>, String> {
    let press = host.part::<Arc<Press>>().ok_or("no press")?;
    let layout = press.lay(&host.state())?;
    let sheet = layout.sheet(page)?;
    let shapes = match trace {
        true => layout.trace(sheet),
        false => layout.ink(sheet, seconds),
    };
    let mut out = Vec::new();
    for shape in shapes {
        match shape {
            Shape::Ribbon(points) => {
                out.push(points.len() as f32);
                out.extend(points.into_iter().flatten());
            }
            Shape::Dot([x, y], r) => out.extend([1., x, y, r]),
        }
    }
    Ok(out)
}
