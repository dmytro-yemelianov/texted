//! What the window needs besides `desk.h`: see `rukopys.h`.
// Safety, for all functions: a `Host` comes from `rukopys_new`; texts are valid and end with a
// zero. A host may be used from many threads.
#![allow(clippy::missing_safety_doc)]
use crate::{ink, open};
use rukopys_kernel::Host;
use std::{
    ffi::{c_char, CStr},
    path::Path,
};

unsafe fn take<'a>(text: *const c_char) -> &'a str {
    if text.is_null() {
        return "";
    }
    unsafe { CStr::from_ptr(text) }.to_str().unwrap_or("")
}
/// Null only if the program itself is at fault.
#[no_mangle]
pub unsafe extern "C" fn rukopys_new(hands: *const c_char) -> *mut Host {
    let host = open(Path::new(unsafe { take(hands) }));
    host.map_or(std::ptr::null_mut(), |h| Box::into_raw(Box::new(h)))
}
/// The ink of a sheet; see [`ink`]. Null if there is none. `rukopys_drop_ink` frees it.
#[no_mangle]
pub unsafe extern "C" fn rukopys_ink(
    host: *const Host,
    page: usize,
    seconds: f64,
    trace: bool,
    length: *mut usize,
) -> *mut f32 {
    let ink = ink(unsafe { &*host }, page, seconds, trace);
    let ink = ink.unwrap_or_default().into_boxed_slice();
    unsafe { *length = ink.len() };
    match ink.is_empty() {
        true => std::ptr::null_mut(),
        false => Box::into_raw(ink).cast(),
    }
}
#[no_mangle]
pub unsafe extern "C" fn rukopys_drop_ink(ink: *mut f32, length: usize) {
    if !ink.is_null() {
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ink, length)) });
    }
}
