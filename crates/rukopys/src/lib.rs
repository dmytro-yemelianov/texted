//! Rukopys: sheets written by hand. The kernel holds the document; here are its modules, and
//! the [`Host`] through which a window and agents reach the same desk.
//!
//! | Module | Its slice | What it does |
//! |---|---|---|
//! | `text` | what is written | changes and marks words |
//! | `look` | how it is written | settings and presets |
//! | `pages` | none | sheets, and pictures of them |
//! | `file` | where it is kept | opens and saves |
//! | `export` | none | PDF, SVG, JPEG |
mod abi;
mod export;
mod files;
mod hands;
mod host;
mod look;
mod pages;
mod press;
mod text;
pub use host::{ask, Host};
pub use rukopys_kernel::Call;
