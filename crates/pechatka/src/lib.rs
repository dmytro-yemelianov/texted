//! Pechatka: rubber stamps, and what they leave on paper.
//!
//! | Module | Its slice | What it does |
//! |---|---|---|
//! | `design` | the shape of the stamp and its parts | adds and changes them |
//! | `print` | rubber, ink, hand and paper | changes them |
//! | `look` | none | pictures of the drawing, the print and the rubber |
//! | `export` | none | prints as pictures, the drawing for an engraver |
//! | `file` | where it is kept | opens and saves; it comes with the kernel |
//!
//! How rubber, ink and paper behave is in the crate `suviy-ink`.
mod abi;
mod design;
mod draw;
mod export;
mod font;
mod look;
mod print;
mod solid;
mod templates;
mod tiles;
mod trace;
mod wheels;
use rukopys_kernel::Module;
pub use rukopys_kernel::{App, Call, Host};

pub const APP: App = App {
    name: "Pechatka",
    extension: "pechatka",
    variable: "PECHATKA_FOLDER",
};
/// A desk with an empty stamp.
pub fn open() -> Result<Host, String> {
    let modules = || -> Vec<Box<dyn Module>> {
        vec![
            Box::new(design::Designs),
            Box::new(print::Prints),
            Box::new(look::Looks),
            Box::new(export::Export),
        ]
    };
    Host::new(APP, modules, Vec::new(), ())
}
