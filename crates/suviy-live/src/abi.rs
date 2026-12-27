//! The C interface, which is also what a browser calls: see `web/live.js` and `live.h`.
//!
//! Every text is UTF-8 with a zero at its end. A text that a function returns belongs to the
//! caller, who gives it back to `live_drop`.
// Safety, for all functions: a `Live` comes from `live_new` and is used by one thread at a
// time until `live_free`; texts are valid and end with a zero, or are null.
#![allow(clippy::missing_safety_doc)]
use crate::{Live, Real, Style, Tool, HANDS};
use serde::Deserialize;
use std::ffi::{c_char, CStr, CString};
use suviy_hand::{Face, Source};

/// A face as texts, for a caller that has no folders.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Files {
    face: String,
    #[serde(default)]
    rules: String,
    letters: Vec<String>,
}
fn give(text: String) -> *mut c_char {
    // Only a text with a zero inside fails, and then the part before it would mislead.
    CString::new(text).map_or(std::ptr::null_mut(), CString::into_raw)
}
unsafe fn take<'a>(text: *const c_char) -> Result<&'a str, String> {
    if text.is_null() {
        return Ok("");
    }
    let text = unsafe { CStr::from_ptr(text) };
    text.to_str().map_err(|_| "the text is not UTF-8".into())
}
/// Null when all is well, or what is wrong.
fn answer(result: Result<(), String>) -> *mut c_char {
    result.err().map_or(std::ptr::null_mut(), give)
}
#[no_mangle]
pub extern "C" fn live_new() -> *mut Live {
    Box::into_raw(Box::default())
}
#[no_mangle]
pub unsafe extern "C" fn live_free(live: *mut Live) {
    if !live.is_null() {
        drop(unsafe { Box::from_raw(live) });
    }
}
#[no_mangle]
pub unsafe extern "C" fn live_drop(text: *mut c_char) {
    if !text.is_null() {
        drop(unsafe { CString::from_raw(text) });
    }
}
/// Room for a text the caller writes itself, `length` bytes with the zero; for a browser,
/// which has no memory of its own to point to. `live_take_back` frees it.
#[no_mangle]
pub extern "C" fn live_room(length: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; length].into_boxed_slice()).cast()
}
#[no_mangle]
pub unsafe extern "C" fn live_take_back(room: *mut u8, length: usize) {
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(room, length)) });
}
/// The names of the hands, as a JSON list.
#[no_mangle]
pub extern "C" fn live_hands() -> *mut c_char {
    give(serde_json::to_string(&HANDS).unwrap_or_default())
}
/// Sets how to write, as the JSON of `Options`; what is left out returns to its default.
#[no_mangle]
pub unsafe extern "C" fn live_set(live: *mut Live, options: *const c_char) -> *mut c_char {
    answer(unsafe { take(options) }.and_then(|text| {
        let options = serde_json::from_str(text).map_err(|e| e.to_string())?;
        unsafe { &mut *live }.set(options)
    }))
}
/// Writes with a face of the caller's own: `{"face": "…", "rules": "…", "letters": ["…"]}`,
/// the texts of the files in its folder.
#[no_mangle]
pub unsafe extern "C" fn live_set_face(live: *mut Live, files: *const c_char) -> *mut c_char {
    answer(unsafe { take(files) }.and_then(|text| {
        let files: Files = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let letters: Vec<_> = files
            .letters
            .iter()
            .map(|text| ("letters", text.as_str()))
            .collect();
        let face = Face::read(&Source {
            face: ("face.toml", &files.face),
            rules: ("rules.toml", &files.rules),
            letters: &letters,
        });
        unsafe { &mut *live }.set_face(face.map_err(|e| e.to_string())?);
        Ok(())
    }))
}
/// Makes the text `text`; letters it shares with the old one stay as they are written.
#[no_mangle]
pub unsafe extern "C" fn live_set_text(live: *mut Live, text: *const c_char) -> *mut c_char {
    answer(unsafe { take(text) }.map(|text| unsafe { &mut *live }.set_text(text)))
}
/// Puts `text` in place of the characters from `from` to `to`.
#[no_mangle]
pub unsafe extern "C" fn live_replace(
    live: *mut Live,
    from: usize,
    to: usize,
    text: *const c_char,
) -> *mut c_char {
    answer(unsafe { take(text) }.map(|text| unsafe { &mut *live }.replace(from..to, text)))
}
/// The same for a text with signs around what stands out, such as `~~struck out~~`.
#[no_mangle]
pub unsafe extern "C" fn live_set_marked(live: *mut Live, text: *const c_char) -> *mut c_char {
    answer(unsafe { take(text) }.map(|text| unsafe { &mut *live }.set_marked(text)))
}
/// The styles as JSON: each name with the signs before and after.
#[no_mangle]
pub extern "C" fn live_styles() -> *mut c_char {
    let all = Style::ALL.map(|(_, name, [open, close])| [name, open, close]);
    give(serde_json::to_string(&all).unwrap_or_default())
}
/// Gives the characters from `from` to `to` the style called `name`, or takes it away.
#[no_mangle]
pub unsafe extern "C" fn live_style(
    live: *mut Live,
    from: usize,
    to: usize,
    name: *const c_char,
    on: bool,
) -> *mut c_char {
    answer(unsafe { take(name) }.and_then(|name| {
        let style = Style::named(name).ok_or(format!("there is no style \"{name}\""))?;
        unsafe { &mut *live }.style(from..to, style, on);
        Ok(())
    }))
}
#[no_mangle]
pub unsafe extern "C" fn live_text(live: *const Live) -> *mut c_char {
    give(unsafe { &*live }.text())
}
/// The page as JSON: its size, rows, strokes with their time, and what is missing.
#[no_mangle]
pub unsafe extern "C" fn live_page(live: *mut Live) -> *mut c_char {
    give(serde_json::to_string(unsafe { &mut *live }.page()).unwrap_or_default())
}
/// The ink as an SVG path to be filled, as far as the pen comes in `seconds`.
#[no_mangle]
pub unsafe extern "C" fn live_path(live: *mut Live, seconds: f64) -> *mut c_char {
    give(unsafe { &mut *live }.path(seconds))
}
/// The names of what a hand can write with, as a JSON list.
#[no_mangle]
pub extern "C" fn live_tools() -> *mut c_char {
    give(serde_json::to_string(&Tool::ALL).unwrap_or_default())
}
/// The grain of the tool as an SVG `<pattern>` called `id`, or an empty text for a pen that
/// covers the paper evenly.
#[no_mangle]
pub unsafe extern "C" fn live_grain(live: *mut Live, id: *const c_char) -> *mut c_char {
    let grain = unsafe { take(id) }.map(|id| unsafe { &mut *live }.grain(id));
    give(grain.ok().flatten().unwrap_or_default())
}
#[no_mangle]
pub unsafe extern "C" fn live_svg(live: *mut Live) -> *mut c_char {
    give(unsafe { &mut *live }.svg())
}
/// The ink at the moment `now` while the text is typed. `moving`, if not null, tells whether
/// to ask again for the next frame.
#[no_mangle]
pub unsafe extern "C" fn live_frame(live: *mut Live, now: f64, moving: *mut bool) -> *mut c_char {
    let (path, still) = unsafe { &mut *live }.frame(now);
    if !moving.is_null() {
        unsafe { *moving = still };
    }
    give(path)
}
/// A picture: rows of points with red, green, blue and cover, a byte each.
#[repr(C)]
pub struct LivePicture {
    /// Goes back to `live_take_back` with `length`.
    pub data: *mut u8,
    pub length: usize,
    pub width: u32,
    pub height: u32,
    /// Its place around the field, in the unit of the options: left, top, width and height.
    pub place: [f32; 4],
}
/// The whole text as a real pen leaves it. `real` is the JSON of `Real`; `sheet` tells whether to
/// show the paper too or only the ink, to lay over a form.
#[no_mangle]
pub unsafe extern "C" fn live_picture(
    live: *mut Live,
    real: *const c_char,
    sheet: bool,
    out: *mut LivePicture,
) -> *mut c_char {
    answer(unsafe { take(real) }.and_then(|text| {
        let real: Real = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let written = unsafe { &mut *live }.on_paper(&real)?;
        let [width, height] = written.sheet.size().map(|v| v as u32);
        let data = if sheet {
            let picture = written.sheet.picture();
            picture
                .chunks_exact(3)
                .flat_map(|p| [p[0], p[1], p[2], 255])
                .collect()
        } else {
            written.sheet.ink()
        };
        let data = data.into_boxed_slice();
        let length = data.len();
        let picture = LivePicture {
            data: Box::into_raw(data).cast(),
            length,
            width,
            height,
            place: written.place,
        };
        // A browser gives a room of bytes, wherever it is.
        unsafe { out.write_unaligned(picture) };
        Ok(())
    }))
}
/// How an arm moves while it writes the text, as JSON for `web/arm.html`; `out` takes the text.
/// Lengths are in millimetres.
#[no_mangle]
pub unsafe extern "C" fn live_arm(
    live: *mut Live,
    real: *const c_char,
    out: *mut *mut c_char,
) -> *mut c_char {
    answer(unsafe { take(real) }.and_then(|text| {
        let real: Real = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let moves = unsafe { &mut *live }.arm(&real)?;
        unsafe { out.write_unaligned(give(moves)) };
        Ok(())
    }))
}
