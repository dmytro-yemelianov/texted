//! Blank: paper forms with zones to write in. Each zone says how to write there: to a person on
//! paper, to any PDF reader, and to a program that writes by hand.
//!
//! | Module | Its slice | What it does |
//! |---|---|---|
//! | `form` | the blocks of the blank | adds and changes them |
//! | `pages` | none | sheets, where zones are, pictures |
//! | `export` | none | a PDF with fields, or sheets to print |
//! | `fill` | none | reads the zones of a PDF and writes into them by hand |
//! | `file` | where it is kept | opens and saves; it comes with the kernel |
//!
//! `fill` needs nothing of the others, so Rukopys has it too.
mod abi;
mod fill;
mod font;
mod form;
mod layout;
mod pages;
mod pdf;
mod templates;
pub use fill::Fill;
use rukopys_kernel::{home, Module};
pub use rukopys_kernel::{App, Call, Host};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use suviy_live::hands::Hands;

pub const APP: App = App {
    name: "Blank",
    extension: "blank",
    variable: "BLANK_FOLDER",
};
/// Where Suviy keeps hands, which are shared with it.
pub fn hands_folder() -> PathBuf {
    home().join("Library/Application Support/Texted/hands")
}
/// A desk with an empty blank. `hands` is a folder with faces of one's own; it need not exist.
pub fn open(hands: &Path) -> Result<Host, String> {
    let (hands, faults) = Hands::open(hands);
    let hands = Arc::new(hands);
    let modules = || -> Vec<Box<dyn Module>> {
        let list = hands.list().map(|(a, b)| (a.to_owned(), b.to_owned()));
        vec![
            Box::new(form::Forms {
                hands: list.collect(),
            }),
            Box::new(pages::Pages),
            Box::new(pdf::Export),
            Box::new(Fill::new(hands.clone())),
        ]
    };
    Host::new(APP, modules, faults, ())
}
/// The blank as it is now, as a PDF without fields, for a window to show.
pub fn sheets(host: &Host) -> Result<Vec<u8>, String> {
    Ok(pdf::plain(&form::read(&host.state())?)?.data)
}
