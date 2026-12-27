//! The editor for the Swift app in `apps/ios`, through the functions of `suviy.h`.
//! Every function but the wake callback belongs to the main thread.
use std::{
    ffi::{c_char, c_void, CStr, CString, OsStr},
    os::unix::ffi::OsStrExt,
    path::PathBuf,
    ptr,
    sync::Arc,
};
use suviy_live::{Live, Options, Shape};
use texted_app::embedded::{self, own::Own, Reader};
#[repr(C)]
pub struct SuviyNext {
    pub again: bool,
    pub after: f64,
}
/// # Safety
/// `text` must be a C string or null.
unsafe fn path(text: *const c_char) -> Option<PathBuf> {
    // Safety: promised by the caller.
    (!text.is_null()).then(|| OsStr::from_bytes(unsafe { CStr::from_ptr(text) }.to_bytes()).into())
}
fn text(value: String) -> *mut c_char {
    CString::new(value.replace('\0', " ")).map_or(ptr::null_mut(), CString::into_raw)
}
/// Opens a file for reading on a `CAMetalLayer`; null and a message in `error` if it cannot draw.
///
/// # Safety
/// `layer` must be a live `CAMetalLayer`, the strings C strings, `error` null or writable.
/// `wake(id)` is called from any thread, also while the reader closes.
#[no_mangle]
pub unsafe extern "C" fn suviy_open(
    layer: *mut c_void,
    width: u32,
    height: u32,
    scale: f64,
    settings: *const c_char,
    file: *const c_char,
    wake: extern "C" fn(u64),
    id: u64,
    error: *mut *mut c_char,
) -> *mut Reader {
    // Safety: promised by the caller, as below.
    let paths = unsafe { path(settings).zip(path(file)) };
    let result = match paths {
        Some((settings, file)) => unsafe {
            let wake = Arc::new(move || wake(id));
            Reader::on_layer(layer, (width, height), scale, settings, file, wake)
        },
        None => Err("No file was given".into()),
    };
    match result {
        Ok(reader) => Box::into_raw(Box::new(reader)),
        Err(message) => {
            if !error.is_null() {
                unsafe { *error = text(message) };
            }
            ptr::null_mut()
        }
    }
}
/// # Safety
/// `reader` must come from `suviy_open` and not be used again.
#[no_mangle]
pub unsafe extern "C" fn suviy_close(reader: *mut Reader) {
    if !reader.is_null() {
        // Safety: promised by the caller.
        drop(unsafe { Box::from_raw(reader) });
    }
}
/// A rectangle in pixels.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SuviyBox {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}
impl From<[f32; 4]> for SuviyBox {
    fn from([x, y, width, height]: [f32; 4]) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}
#[repr(C)]
pub struct SuviyRange {
    pub start: usize,
    pub end: usize,
}
/// # Safety
/// `text` must be a C string or null.
unsafe fn words(text: *const c_char) -> String {
    if text.is_null() {
        return String::new();
    }
    // Safety: promised by the caller.
    unsafe { CStr::from_ptr(text) }
        .to_string_lossy()
        .into_owned()
}
/// Declares functions that borrow the reader.
macro_rules! readers {
    ($($(#[$note:meta])* $name:ident($reader:ident $(, $arg:ident: $kind:ty)*) $(-> $out:ty)? $body:block)+) => {$(
        $(#[$note])*
        ///
        /// # Safety
        /// `reader` must be open.
        #[no_mangle]
        pub unsafe extern "C" fn $name(reader: *mut Reader $(, $arg: $kind)*) $(-> $out)? {
            // Safety: promised by the caller.
            let $reader = unsafe { &mut *reader };
            $body
        }
    )+};
}
readers! {
    /// Does what is due, draws if anything changed, and says when to call again.
    suviy_frame(reader) -> SuviyNext {
        let next = reader.frame();
        SuviyNext { again: next.again, after: next.after }
    }
    /// The layer has another size in pixels.
    suviy_resize(reader, width: u32, height: u32) { reader.resize(width, height) }
    /// Moves the page up by `dy` pixels; false at that end of the text.
    suviy_scroll(reader, dy: f64) -> bool { reader.scroll(dy) }
    /// The size of letters in percent.
    suviy_zoom(reader) -> u16 { reader.zoom() }
    suviy_set_zoom(reader, percent: u16) { reader.set_zoom(percent) }
    /// Whether a pen writes each new letter, or letters appear at once.
    suviy_set_pen(reader, writes: bool) { reader.set_pen(writes) }
    /// Whether someone writes now; the signs of styles show around the caret only then.
    suviy_set_editing(reader, editing: bool) { reader.page().set_editing(editing) }
    suviy_set_dark(reader, dark: bool) { reader.set_dark(dark) }
    /// The chosen hand, or -1 if the text is set in something else.
    suviy_hand(reader) -> i32 { reader.hand().map_or(-1, |hand| hand as i32) }
    suviy_set_hand(reader, hand: usize) { reader.set_hand(hand) }
    /// The chosen ink, or -1 for another colour.
    suviy_ink(reader) -> i32 { reader.ink().map_or(-1, |ink| ink as i32) }
    suviy_set_ink(reader, ink: usize) { reader.set_ink(ink) }
    /// What the hand writes with: its own pen first, then ballpoint, gel and pencils.
    suviy_tool(reader) -> usize { reader.tool() }
    suviy_set_tool(reader, tool: usize) { reader.set_tool(tool) }
    /// Plain, lines or squares.
    suviy_ruling(reader) -> usize { reader.ruling() }
    suviy_set_ruling(reader, ruling: usize) { reader.set_ruling(ruling) }
    /// 1 for warm paper, 0 for white, -1 for another colour.
    suviy_warm(reader) -> i32 { reader.warm().map_or(-1, i32::from) }
    suviy_set_warm(reader, warm: bool) { reader.set_warm(warm) }
    /// How far capitals sweep out, or -1 if this hand's capitals do not.
    suviy_flourishes(reader) -> i32 { reader.flourishes().map_or(-1, |sweeps| sweeps as i32) }
    suviy_set_flourishes(reader, sweeps: usize) { reader.set_flourishes(sweeps) }
    /// An ink on this paper, 0xRRGGBB.
    suviy_ink_colour(reader, ink: usize) -> u32 { reader.ink_colour(ink) }
    /// The paper's colour, 0xRRGGBB.
    suviy_paper(reader) -> u32 { reader.paper() }
    /// Whether the app is in front; motion rests otherwise.
    suviy_set_active(reader, active: bool) { reader.set_active(active) }
    /// How much of the text lies above the page, from 0 to 1.
    suviy_progress(reader) -> f32 { reader.progress() }
    /// Whether the file lacks something of the text.
    suviy_unsaved(reader) -> bool { reader.page().unsaved() }
    /// The file at `path`, a C string, now holds the bytes `suviy_contents` gave last.
    suviy_written(reader, path_: *const c_char) {
        // Safety: promised by the caller.
        if let Some(file) = unsafe { path(path_) } { reader.page().written(file) }
    }
    /// The file at `path`, a C string, was replaced by another program or device.
    suviy_reread(reader, path_: *const c_char) {
        // Safety: promised by the caller.
        if let Some(file) = unsafe { path(path_) } { reader.page().reread(file) }
    }
    /// Places in the text count UTF-16 units. Edits are done when these functions return.
    suviy_length(reader) -> usize { reader.page().len() }
    /// The text between two places; free it with `suviy_free`.
    suviy_text(reader, start: usize, end: usize) -> *mut c_char {
        text(reader.page().text_in(start..end))
    }
    suviy_selected(reader) -> SuviyRange {
        let range = reader.page().selected();
        SuviyRange { start: range.start, end: range.end }
    }
    suviy_select(reader, start: usize, end: usize) -> bool { reader.page().select(start..end) }
    /// Writes in place of the selection. `letters` must be a C string or null.
    suviy_write(reader, letters: *const c_char) -> bool {
        // Safety: promised by the caller.
        let letters = unsafe { words(letters) };
        reader.page().write(&letters)
    }
    /// Erases the selection or the letter before the caret.
    suviy_erase(reader) -> bool { reader.page().erase() }
    /// Puts `letters`, a C string or null, in place of a range.
    suviy_replace(reader, start: usize, end: usize, letters: *const c_char) -> bool {
        // Safety: promised by the caller.
        let letters = unsafe { words(letters) };
        reader.page().replace(start..end, &letters)
    }
    /// What a style drawn by hand is called, or null after the last; free it with `suviy_free`.
    suviy_style_name(reader, style: usize) -> *mut c_char {
        let name = reader.page().styles().get(style);
        name.map_or(ptr::null_mut(), |name| text(name.to_string()))
    }
    /// Puts a style on the selection or the word at the caret, or takes it away.
    suviy_style(reader, style: usize) -> bool { reader.page().style(style) }
    /// Takes every style from the selection or the stretch the caret stands in.
    suviy_clear_styles(reader) -> bool { reader.page().clear_styles() }
    /// The styles of the selection or at the caret, a bit for each.
    suviy_styles_here(reader) -> u32 { reader.page().styles_here().0.into() }
    /// Whether any of the selection has a style to clear.
    suviy_styled(reader) -> bool { reader.page().styles_here().1 }
    suviy_can_undo(reader) -> bool { reader.page().history().0 }
    suviy_can_redo(reader) -> bool { reader.page().history().1 }
    suviy_undo(reader) -> bool { reader.page().undo(true) }
    suviy_redo(reader) -> bool { reader.page().undo(false) }
    suviy_caret(reader, at: usize) -> SuviyBox { reader.page().caret_box(at).into() }
    /// The visible rows of a range: fills `boxes`, writable for `room` of them, and says how many.
    suviy_boxes(reader, start: usize, end: usize, boxes: *mut SuviyBox, room: usize) -> usize {
        let found = reader.page().boxes(start..end);
        let count = found.len().min(room);
        for (i, one) in found.into_iter().take(count).enumerate() {
            // Safety: promised by the caller.
            unsafe { boxes.add(i).write(one.into()) };
        }
        count
    }
    suviy_nearest(reader, x: f32, y: f32) -> usize { reader.page().nearest(x, y) }
    /// The shell covers the page's last pixels, for example with a keyboard.
    suviy_cover(reader, pixels: f32) { reader.page().cover(pixels) }
    /// Brings the caret into the free part of the page; true if the page moved.
    suviy_reveal(reader) -> bool { reader.page().reveal() }
    /// A message to show, or null; free it with `suviy_free`.
    suviy_take_error(reader) -> *mut c_char {
        reader.take_error().map_or(ptr::null_mut(), text)
    }
}
/// What a hand is called, or null after the last; free it with `suviy_free`.
#[no_mangle]
pub extern "C" fn suviy_hand_name(hand: usize) -> *mut c_char {
    embedded::hand(hand).map_or(ptr::null_mut(), |(_, name)| text(name.into()))
}
/// Functions that name the choices of a list; null after the last. Free it with `suviy_free`.
macro_rules! names {
    ($($name:ident: $of:path)+) => {$(
        #[no_mangle]
        pub extern "C" fn $name(index: usize) -> *mut c_char {
            $of(index).map_or(ptr::null_mut(), |name| text(name.into()))
        }
    )+};
}
names! {
    suviy_ink_name: embedded::ink_name
    suviy_tool_name: embedded::tool_name
    suviy_ruling_name: embedded::ruling_name
    suviy_flourishes_name: embedded::flourishes_name
}
/// Gives `take` a letter written by a tool: how much ink lies on each pixel, from 0 to 255,
/// row by row. The line is `size` pixels high.
///
/// # Safety
/// `take(context, ink, width, height)` must only read the ink during the call.
#[no_mangle]
pub unsafe extern "C" fn suviy_tool_sample(
    tool: usize,
    size: f32,
    context: *mut c_void,
    take: extern "C" fn(*mut c_void, *const u8, usize, usize),
) {
    if let Some((width, height, ink)) = embedded::tool_sample(tool, size) {
        take(context, ink.as_ptr(), width as usize, height as usize);
    }
}
/// The outlines of a hand's own name, written by it with letters of this size.
fn sample(hand: usize, size: f32) -> Vec<Vec<[f32; 2]>> {
    let Some((id, name)) = embedded::hand(hand) else {
        return Vec::new();
    };
    let Some(own) = embedded::own_hand(hand) else {
        return outlines(id.into(), None, name, size);
    };
    outlines(String::new(), Some(own), name, size)
}
fn outlines(
    hand: String,
    face: Option<Arc<suviy_live::Face>>,
    text: &str,
    size: f32,
) -> Vec<Vec<[f32; 2]>> {
    let hand = if face.is_some() {
        suviy_live::HANDS[0].into()
    } else {
        hand
    };
    let options = Options {
        hand,
        size,
        life: 0.,
        ..Default::default()
    };
    let Ok(mut live) = Live::new(options) else {
        return Vec::new();
    };
    if let Some(face) = face {
        live.set_face(face);
    }
    live.set_text(text);
    let shapes = live.page().shapes(|_| 1.);
    let outline = |shape| match shape {
        Shape::Ribbon(points) => points,
        Shape::Dot([x, y], r) => (0..16)
            .map(|step| (step as f32 * std::f32::consts::TAU / 16.).sin_cos())
            .map(|(sin, cos)| [x + r * cos, y + r * sin])
            .collect(),
    };
    shapes.into_iter().map(outline).collect()
}
/// Gives `take` each closed outline of a hand's name, `count` pairs of x and y, to be filled
/// together. The line's height is `size`.
///
/// # Safety
/// `take(context, points, count)` must only read the points during the call.
#[no_mangle]
pub unsafe extern "C" fn suviy_sample(
    hand: usize,
    size: f32,
    context: *mut c_void,
    take: extern "C" fn(*mut c_void, *const f32, usize),
) {
    for points in sample(hand, size) {
        take(context, points.as_ptr().cast(), points.len());
    }
}
/// Opens the letters of the reader's own hand, kept beside the `settings` file.
///
/// # Safety
/// `settings` must be a C string.
#[no_mangle]
pub unsafe extern "C" fn suviy_own_open(settings: *const c_char) -> *mut Own {
    // Safety: promised by the caller.
    let path = unsafe { path(settings) };
    path.map_or(ptr::null_mut(), |p| Box::into_raw(Box::new(Own::open(&p))))
}
/// # Safety
/// `own` must come from `suviy_own_open` and not be used again.
#[no_mangle]
pub unsafe extern "C" fn suviy_own_close(own: *mut Own) {
    if !own.is_null() {
        // Safety: promised by the caller.
        drop(unsafe { Box::from_raw(own) });
    }
}
/// The letters to write, groups on lines of their own; free it with `suviy_free`.
#[no_mangle]
pub extern "C" fn suviy_own_letters() -> *mut c_char {
    text(embedded::own::LETTERS.join("\n"))
}
/// How often a letter is written.
///
/// # Safety
/// `own` must come from `suviy_own_open`, as below.
#[no_mangle]
pub unsafe extern "C" fn suviy_own_takes(own: *const Own, letter: u32) -> usize {
    let letter = char::from_u32(letter);
    // Safety: promised by the caller.
    let own = unsafe { own.as_ref() };
    own.zip(letter).map_or(0, |(own, ch)| own.takes(ch))
}
fn trouble(result: Result<(), String>) -> *mut c_char {
    result.map_or_else(text, |()| ptr::null_mut())
}
/// Keeps one writing of a letter: `lengths[..tracks]` tells how many points each track has,
/// `points` holds x, y and pressure of all of them. Null, or why it is not kept.
///
/// # Safety
/// The arrays must be as long as this says.
#[no_mangle]
pub unsafe extern "C" fn suviy_own_add(
    own: *mut Own,
    letter: u32,
    points: *const [f32; 3],
    lengths: *const usize,
    tracks: usize,
) -> *mut c_char {
    // Safety: promised by the caller.
    let own = unsafe { own.as_mut() };
    let (Some(own), Some(ch)) = (own, char::from_u32(letter)) else {
        return ptr::null_mut();
    };
    if points.is_null() || lengths.is_null() {
        return ptr::null_mut();
    }
    let lengths = unsafe { std::slice::from_raw_parts(lengths, tracks) };
    let all = unsafe { std::slice::from_raw_parts(points, lengths.iter().sum()) };
    let mut rest = all.iter().copied();
    let tracks = lengths.iter().map(|n| rest.by_ref().take(*n).collect());
    trouble(own.add(ch, tracks.collect()))
}
/// Forgets the latest writing of a letter. Null, or why it could not.
///
/// # Safety
/// `own` must come from `suviy_own_open`.
#[no_mangle]
pub unsafe extern "C" fn suviy_own_take_back(own: *mut Own, letter: u32) -> *mut c_char {
    // Safety: promised by the caller.
    let own = unsafe { own.as_mut() };
    let pair = own.zip(char::from_u32(letter));
    trouble(pair.map_or(Ok(()), |(own, ch)| own.take_back(ch)))
}
/// Words by the hand as it is now, as `suviy_sample` gives them.
///
/// # Safety
/// `take(context, points, count)` must only read the points during the call.
#[no_mangle]
pub unsafe extern "C" fn suviy_own_sample(
    own: *const Own,
    size: f32,
    context: *mut c_void,
    take: extern "C" fn(*mut c_void, *const f32, usize),
) {
    // Safety: promised by the caller.
    let own = unsafe { own.as_ref() };
    if let Some((face, words)) = own.and_then(Own::sample) {
        for points in outlines(String::new(), Some(face.into()), &words, size) {
            take(context, points.as_ptr().cast(), points.len());
        }
    }
}
/// Gives the file's bytes to `take`, which must copy them, and says whether the old encoding
/// could not hold the text, so that they are UTF-8. False in `done`: there is nothing to write.
///
/// # Safety
/// `reader` must be open, `done` writable; `take(context, bytes, length)` is called at most once.
#[no_mangle]
pub unsafe extern "C" fn suviy_contents(
    reader: *mut Reader,
    context: *mut c_void,
    take: extern "C" fn(*mut c_void, *const u8, usize),
    done: *mut bool,
) -> bool {
    // Safety: promised by the caller, as below.
    let result = unsafe { &mut *reader }.page().contents();
    unsafe { *done = result.is_ok() };
    let Ok((bytes, changed)) = result else {
        return false;
    };
    take(context, bytes.as_ptr(), bytes.len());
    changed
}
/// # Safety
/// `value` must be a string this library returned, or null.
#[no_mangle]
pub unsafe extern "C" fn suviy_free(value: *mut c_char) {
    if !value.is_null() {
        // Safety: promised by the caller.
        drop(unsafe { CString::from_raw(value) });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_hand_writes_its_own_name() {
        let hands: Vec<_> = (0..).map_while(embedded::hand).collect();
        assert_eq!(hands.len(), suviy_live::HANDS.len());
        for hand in 0..hands.len() {
            let points: Vec<_> = sample(hand, 30.).concat();
            let right = points.iter().map(|p| p[0]).fold(0., f32::max);
            assert!((40. ..400.).contains(&right), "{hand}: {right}");
        }
        assert!(sample(hands.len(), 30.).is_empty());
    }
    #[test]
    fn every_tool_has_a_name_and_a_sample() {
        let tools = (0..).map_while(embedded::tool_name).count();
        assert_eq!(tools, 7);
        for tool in 0..tools {
            let (width, height, ink) = embedded::tool_sample(tool, 60.).unwrap();
            assert_eq!(ink.len(), (width * height) as usize);
            assert!(ink.iter().any(|&i| i > 100), "{tool}");
        }
        assert!(embedded::tool_sample(tools, 60.).is_none());
    }
}
