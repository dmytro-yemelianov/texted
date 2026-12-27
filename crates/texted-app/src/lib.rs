//! Window-independent editor controllers and services.
// The iOS shell only reads so far, so much of the editor waits unused there.
#![cfg_attr(target_os = "ios", allow(dead_code))]
extern crate self as texted_app;
pub mod appearance;
pub mod bitmap_fonts;
pub mod buffer_service;
pub mod cell_grid;
pub mod clipboard;
pub mod commands;
pub mod document_stats;
pub mod editing;
pub mod font_library;
pub mod framebuffer;
pub(crate) mod initials;
/// The handwriting as pen strokes, for `scripts/build_handwriting_font.py`.
#[doc(hidden)]
pub fn handwriting_font_source() -> String {
    let space = outline_font::advance(appearance::VectorFontFamily::Caveat, ' ');
    let source = suviy_hand::hands::cursive().font_source(space);
    source.expect("the plain hand fits a font")
}
pub mod input;
pub mod journal;
pub mod lace;
pub mod manuscript;
pub mod preferences;
mod publication_shaping;
pub mod publication_vector;
pub mod search;
pub mod selection;
pub mod visuals;

pub(crate) mod app;
pub(crate) mod appearance_edit;
pub(crate) mod appearance_ui;
pub(crate) mod bounded_cache;
pub(crate) mod chrome;
pub(crate) mod context_menu;
pub(crate) mod cursive;
pub(crate) mod cursor_ui;
pub(crate) mod design;
pub(crate) mod dialog_ui;
pub(crate) mod diary_ui;
pub(crate) mod documents;
pub(crate) mod dropdown;
pub(crate) mod editor_initials;
pub(crate) mod editor_typography;
pub(crate) mod editor_view;
pub mod embedded;
pub(crate) mod events;
pub(crate) mod file_flow;
mod flourish;
pub(crate) mod gpu;
pub(crate) mod graphics;
pub(crate) mod hands;
pub(crate) mod handwriting_store;
pub(crate) mod handwritten_pdf;
pub(crate) mod horizontal_scroll;
pub(crate) mod ink_path;
pub mod keys;
pub(crate) mod kitty;
pub(crate) mod menus;
pub(crate) mod mouse;
pub(crate) mod native_macos;
#[cfg(target_os = "macos")]
mod native_window;
pub(crate) mod outline_font;
pub(crate) mod page_decoration;
pub(crate) mod page_preview;
pub(crate) mod page_worker;
pub(crate) mod presentation;
pub mod publication;
pub(crate) mod publication_output;
pub mod publication_pdf;
pub mod publication_print;
pub mod publication_project;
pub(crate) mod publication_style_ui;
pub mod publication_styles;
pub(crate) mod raster;
pub(crate) mod row_ink;
pub mod runtime;
pub(crate) mod search_ui;
pub(crate) mod session;
pub(crate) mod session_persistence;
pub(crate) mod session_store;
pub(crate) mod status_ui;
pub(crate) mod styles;
pub(crate) mod surface;
pub(crate) mod terminal;
pub(crate) mod terminal_input;
pub(crate) mod terminal_probe;
pub(crate) mod transfers;
pub(crate) mod typing_effects;
pub(crate) mod typing_pace;
pub(crate) mod typing_pen;
pub(crate) mod vector_lace;
pub(crate) mod viewport;
pub mod writing;
use std::sync::Arc;
pub(crate) type Wake = Arc<dyn Fn() + Send + Sync>;
#[derive(Debug, Clone)]
pub(crate) enum AppEvent {
    Document(documents::Action),
    Menu(menus::MenuCommand),
    Quit,
    Wake,
}
