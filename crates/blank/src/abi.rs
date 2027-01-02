//! What the window needs besides `desk.h`: see `blank.h`.
// Safety, for all functions: a `Host` comes from `blank_new`; texts are valid and end with a zero.
#![allow(clippy::missing_safety_doc)]
use rukopys_kernel::Host;
use std::{
    ffi::{c_char, CStr},
    path::Path,
};

/// Null only if the program itself is at fault.
#[no_mangle]
pub unsafe extern "C" fn blank_new(hands: *const c_char) -> *mut Host {
    let hands = match hands.is_null() {
        true => "",
        false => unsafe { CStr::from_ptr(hands) }.to_str().unwrap_or(""),
    };
    let host = crate::open(Path::new(hands));
    host.map_or(std::ptr::null_mut(), |h| Box::into_raw(Box::new(h)))
}
/// See [`crate::sheets`]. Null if it cannot be laid out. `blank_drop_sheets` frees it.
#[no_mangle]
pub unsafe extern "C" fn blank_sheets(host: *const Host, length: *mut usize) -> *mut u8 {
    let data = crate::sheets(unsafe { &*host }).unwrap_or_default();
    let data = data.into_boxed_slice();
    unsafe { *length = data.len() };
    match data.is_empty() {
        true => std::ptr::null_mut(),
        false => Box::into_raw(data).cast(),
    }
}
#[no_mangle]
pub unsafe extern "C" fn blank_drop_sheets(data: *mut u8, length: usize) {
    if !data.is_null() {
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(data, length)) });
    }
}
