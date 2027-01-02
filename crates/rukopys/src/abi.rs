//! The C interface for the window: see `rukopys.h`. Texts are UTF-8 with a zero at the end.
// Safety, for all functions: a `Host` comes from `rukopys_new`; texts are valid and end with a
// zero. A host may be used from many threads.
#![allow(clippy::missing_safety_doc)]
use crate::Host;
use std::{
    ffi::{c_char, c_void, CStr, CString},
    path::Path,
};

unsafe fn take<'a>(text: *const c_char) -> &'a str {
    if text.is_null() {
        return "";
    }
    unsafe { CStr::from_ptr(text) }.to_str().unwrap_or("")
}
fn give(text: String) -> *mut c_char {
    CString::new(text).map_or(std::ptr::null_mut(), CString::into_raw)
}
/// Null when all is well, or what is wrong.
fn answer(result: Result<(), String>) -> *mut c_char {
    result.err().map_or(std::ptr::null_mut(), give)
}
/// Null only if the program itself is at fault.
#[no_mangle]
pub unsafe extern "C" fn rukopys_new(hands: *const c_char) -> *mut Host {
    let host = Host::new(Path::new(unsafe { take(hands) }));
    host.map_or(std::ptr::null_mut(), |h| Box::into_raw(Box::new(h)))
}
#[no_mangle]
pub unsafe extern "C" fn rukopys_drop(text: *mut c_char) {
    if !text.is_null() {
        drop(unsafe { CString::from_raw(text) });
    }
}
#[no_mangle]
pub unsafe extern "C" fn rukopys_call(host: *const Host, call: *const c_char) -> *mut c_char {
    give(unsafe { &*host }.answer(unsafe { take(call) }).to_string())
}
/// The ink of a sheet; see `Host::ink`. Null if there is none. `rukopys_drop_ink` frees it.
#[no_mangle]
pub unsafe extern "C" fn rukopys_ink(
    host: *const Host,
    page: usize,
    seconds: f64,
    trace: bool,
    length: *mut usize,
) -> *mut f32 {
    let ink = unsafe { &*host }.ink(page, seconds, trace);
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
#[no_mangle]
pub unsafe extern "C" fn rukopys_keep(host: *const Host, path: *const c_char) -> *mut c_char {
    answer(unsafe { &*host }.keep(Path::new(unsafe { take(path) })))
}
#[no_mangle]
pub unsafe extern "C" fn rukopys_recall(host: *const Host, path: *const c_char) -> *mut c_char {
    answer(unsafe { &*host }.recall(Path::new(unsafe { take(path) })))
}
#[no_mangle]
pub unsafe extern "C" fn rukopys_serve(host: *const Host, path: *const c_char) -> *mut c_char {
    answer(unsafe { &*host }.serve(Path::new(unsafe { take(path) })))
}
/// `told` is called with `with` and the revision after each change, on any thread.
#[no_mangle]
pub unsafe extern "C" fn rukopys_watch(
    host: *const Host,
    told: extern "C" fn(*mut c_void, u64),
    with: *mut c_void,
) {
    struct With(*mut c_void);
    // The caller promises that it may be used from any thread.
    unsafe impl Send for With {}
    unsafe impl Sync for With {}
    let with = With(with);
    unsafe { &*host }.watch(move |revision| {
        let With(with) = &with;
        told(*with, revision);
    });
}
