//! The editor for the Swift app in `apps/ios`, through the functions of `suviy.h`.
//! Every function but the wake callback belongs to the main thread.
use std::{
    ffi::{c_char, c_void, CStr, CString, OsStr},
    os::unix::ffi::OsStrExt,
    path::PathBuf,
    ptr,
    sync::Arc,
};
use texted_app::embedded::Reader;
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
    suviy_set_dark(reader, dark: bool) { reader.set_dark(dark) }
    /// The paper's colour, 0xRRGGBB.
    suviy_paper(reader) -> u32 { reader.paper() }
    /// Whether the app is in front; motion rests otherwise.
    suviy_set_active(reader, active: bool) { reader.set_active(active) }
    /// How much of the text lies above the page, from 0 to 1.
    suviy_progress(reader) -> f32 { reader.progress() }
    /// A message to show, or null; free it with `suviy_free`.
    suviy_take_error(reader) -> *mut c_char {
        reader.take_error().map_or(ptr::null_mut(), text)
    }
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
