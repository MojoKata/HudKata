//! CoreGraphics' private calls (the window server's, which CoreGraphics re-exports from SkyLight),
//! looked up at run time: a macOS without one goes without it, rather than failing to start, and a
//! build doesn't depend on symbols the SDK doesn't list.

use std::ffi::{CStr, c_void};

const CORE_GRAPHICS: &CStr = c"/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics";

/// The address of CoreGraphics' call `name`; none if this macOS hasn't it.
pub(crate) fn symbol(name: &CStr) -> Option<*mut c_void> {
    // SAFETY: loading a system framework this process already links.
    let handle = unsafe { libc::dlopen(CORE_GRAPHICS.as_ptr(), libc::RTLD_NOW) };
    if handle.is_null() {
        return None;
    }
    // SAFETY: a valid handle from dlopen, and a NUL-terminated name.
    let found = unsafe { libc::dlsym(handle, name.as_ptr()) };
    (!found.is_null()).then_some(found)
}
