//! What the window needs besides `desk.h`: see `pechatka.h`.
use rukopys_kernel::Host;

/// Null only if the program itself is at fault.
#[no_mangle]
pub extern "C" fn pechatka_new() -> *mut Host {
    crate::open().map_or(std::ptr::null_mut(), |h| Box::into_raw(Box::new(h)))
}
