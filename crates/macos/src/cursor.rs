//! The cursor over HudKata's own panels while another app is the active one (A2.11). The window
//! server ignores a cursor set by an app that isn't the active one unless its connection has the
//! private property "SetsCursorInBackground". There is no public way, so the calls are looked up at
//! run time: a macOS without them only loses the cursor.

use std::ffi::{CStr, c_void};

use objc2_core_foundation::{CFBoolean, CFString, CFType};

/// Why the property wasn't set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CursorFailed {
    /// The private calls aren't in this macOS.
    NotFound,
    /// The window server's error.
    Error(i32),
}

impl std::fmt::Display for CursorFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CursorFailed::NotFound => write!(f, "CGSSetConnectionProperty not found"),
            CursorFailed::Error(e) => write!(f, "CGSSetConnectionProperty failed: {e}"),
        }
    }
}

impl std::error::Error for CursorFailed {}

type DefaultConnection = unsafe extern "C" fn() -> i32;
type SetProperty = unsafe extern "C" fn(i32, i32, &CFString, &CFType) -> i32;

const CORE_GRAPHICS: &CStr = c"/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics";

fn symbol(handle: *mut c_void, name: &CStr) -> Option<*mut c_void> {
    // SAFETY: a valid handle from dlopen, and a NUL-terminated name.
    let found = unsafe { libc::dlsym(handle, name.as_ptr()) };
    (!found.is_null()).then_some(found)
}

/// Lets this process set the cursor while it isn't the active app.
pub fn allow_in_background() -> Result<(), CursorFailed> {
    // SAFETY: loading a system framework this process already links.
    let handle = unsafe { libc::dlopen(CORE_GRAPHICS.as_ptr(), libc::RTLD_NOW) };
    if handle.is_null() {
        return Err(CursorFailed::NotFound);
    }
    let default = symbol(handle, c"_CGSDefaultConnection").ok_or(CursorFailed::NotFound)?;
    let set = symbol(handle, c"CGSSetConnectionProperty").ok_or(CursorFailed::NotFound)?;
    // SAFETY: the two private calls' signatures, as the window server has had them for years.
    let (default, set) = unsafe {
        (
            std::mem::transmute::<*mut c_void, DefaultConnection>(default),
            std::mem::transmute::<*mut c_void, SetProperty>(set),
        )
    };
    let name = CFString::from_static_str("SetsCursorInBackground");
    let yes = CFBoolean::new(true);
    // SAFETY: this process's own connection, a property name, and a CFBoolean.
    let error = unsafe {
        let connection = default();
        set(connection, connection, &name, yes)
    };
    if error == 0 {
        Ok(())
    } else {
        Err(CursorFailed::Error(error))
    }
}
