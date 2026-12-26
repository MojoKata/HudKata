//! A display that exists only in software, for the end-to-end tests with two displays (CoreGraphics'
//! private `CGVirtualDisplay`, which HudKata itself never uses), and where it sits.

use std::ffi::c_void;
use std::time::{Duration, Instant};

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2_core_foundation::CGSize;
use objc2_core_graphics::{
    CGBeginDisplayConfiguration, CGCancelDisplayConfiguration, CGCompleteDisplayConfiguration,
    CGConfigureDisplayOrigin, CGConfigureOption, CGDisplayConfigRef,
};
use objc2_foundation::{NSArray, NSString};

use crate::private::symbol;

unsafe extern "C" {
    static _dispatch_main_q: c_void;
}

/// A display in software, there while this is kept.
pub struct VirtualDisplay {
    display: Retained<AnyObject>,
    /// Its display id.
    pub id: u32,
}

fn class(name: &std::ffi::CStr) -> Option<&'static AnyClass> {
    AnyClass::get(name)
}

impl VirtualDisplay {
    /// A display `w` × `h` points, known by `serial` (its maker and model are fixed), at 60 Hz; none
    /// if this macOS can't make one.
    pub fn new(w: u32, h: u32, serial: u32) -> Option<Self> {
        let (d, s, m, v) = (
            class(c"CGVirtualDisplayDescriptor")?,
            class(c"CGVirtualDisplaySettings")?,
            class(c"CGVirtualDisplayMode")?,
            class(c"CGVirtualDisplay")?,
        );
        // SAFETY (each message below): the private classes' own selectors, as CoreGraphics has had them
        // since macOS 11; each object made here is kept until it is let go.
        unsafe {
            let desc: Retained<AnyObject> = msg_send![d, new];
            let queue = &raw const _dispatch_main_q as *mut AnyObject;
            let _: () = msg_send![&*desc, setQueue: queue];
            let name = NSString::from_str("HudKata test display");
            let _: () = msg_send![&*desc, setName: &*name];
            let _: () = msg_send![&*desc, setMaxPixelsWide: w];
            let _: () = msg_send![&*desc, setMaxPixelsHigh: h];
            let _: () = msg_send![&*desc, setSizeInMillimeters: CGSize::new(w as f64 * 0.25, h as f64 * 0.25)];
            let _: () = msg_send![&*desc, setProductID: 0x1234u32];
            let _: () = msg_send![&*desc, setVendorID: 0x3456u32];
            let _: () = msg_send![&*desc, setSerialNum: serial];
            let display: Option<Retained<AnyObject>> =
                msg_send![msg_send![v, alloc], initWithDescriptor: &*desc];
            let display = display?;
            let settings: Retained<AnyObject> = msg_send![s, new];
            let _: () = msg_send![&*settings, setHiDPI: 0u32];
            let mode: Retained<AnyObject> =
                msg_send![msg_send![m, alloc], initWithWidth: w, height: h, refreshRate: 60.0f64];
            let modes = NSArray::from_retained_slice(&[mode]);
            let _: () = msg_send![&*settings, setModes: &*modes];
            let ok: bool = msg_send![&*display, applySettings: &*settings];
            if !ok {
                return None;
            }
            let id: u32 = msg_send![&*display, displayID];
            Some(Self { display, id })
        }
    }

    /// Puts its top left at (x, y), in points from the main display's top left; the system's error.
    pub fn place(&self, x: i32, y: i32) -> i32 {
        let mut config: CGDisplayConfigRef = std::ptr::null_mut();
        // SAFETY: a configuration begun, changed and completed, or let go.
        unsafe {
            let e = CGBeginDisplayConfiguration(&mut config);
            if e.0 != 0 {
                return e.0;
            }
            let e = CGConfigureDisplayOrigin(config, self.id, x, y);
            if e.0 != 0 {
                return e.0;
            }
            CGCompleteDisplayConfiguration(config, CGConfigureOption::ForSession).0
        }
    }

    /// Turned off, as a display unplugged is gone to the apps, though it is still made: once it has
    /// left the active displays; or why not, after [`DEADLINE`]. Unplugged and plugged back is this
    /// and [`Self::reconnect`], not a display let go and another made: WindowServer's teardown of
    /// one let go waits for the next change of displays, and a display made then (the same id, as
    /// it is made the same) is hit by it, which in a VMware Fusion guest (Dec 25) crashed
    /// WindowServer, ending the session.
    pub fn disconnect(&self) -> Result<(), String> {
        self.enable(false)?;
        wait_for(|| !active(self.id))
            .then_some(())
            .ok_or_else(|| format!("display {:#x} still active after {DEADLINE:?}", self.id))
    }

    /// Turned on again after [`Self::disconnect`]: once it is among the active displays again; or
    /// why not, after [`DEADLINE`].
    pub fn reconnect(&self) -> Result<(), String> {
        self.enable(true)?;
        wait_for(|| active(self.id))
            .then_some(())
            .ok_or_else(|| format!("display {:#x} not active after {DEADLINE:?}", self.id))
    }

    /// On or off, by the window server's private `CGSConfigureDisplayEnabled`, in a configuration
    /// for this session (looked up at run time, like the other private calls of this crate).
    fn enable(&self, on: bool) -> Result<(), String> {
        type Enable = unsafe extern "C" fn(CGDisplayConfigRef, u32, bool) -> i32;
        let call = symbol(c"CGSConfigureDisplayEnabled")
            .ok_or("CGSConfigureDisplayEnabled isn't in this macOS")?;
        // SAFETY: its signature, `CGError CGSConfigureDisplayEnabled(CGDisplayConfigRef,
        // CGDirectDisplayID, bool)`, as the window server has had it for years.
        let call = unsafe { std::mem::transmute::<*mut c_void, Enable>(call) };
        let mut config: CGDisplayConfigRef = std::ptr::null_mut();
        // SAFETY: a configuration begun, changed and completed, or cancelled.
        let e = unsafe {
            let e = CGBeginDisplayConfiguration(&mut config);
            if e.0 != 0 {
                return Err(format!("CGBeginDisplayConfiguration: {}", e.0));
            }
            let e = call(config, self.id, on);
            if e != 0 {
                CGCancelDisplayConfiguration(config);
                return Err(format!("CGSConfigureDisplayEnabled: {e}"));
            }
            CGCompleteDisplayConfiguration(config, CGConfigureOption::ForSession).0
        };
        if e == 0 {
            Ok(())
        } else {
            Err(format!("CGCompleteDisplayConfiguration: {e}"))
        }
    }

    /// Lets it go: unplugged. The last a test does with displays: see [`Self::disconnect`].
    pub fn unplug(self) {
        drop(self.display);
    }
}

/// The longest a display is waited for, on or off: far past the second or two it takes, so only a
/// failure reaches it.
pub const DEADLINE: Duration = Duration::from_secs(30);

/// Whether `done` came, polled, up to [`DEADLINE`].
fn wait_for(mut done: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + DEADLINE;
    while !done() {
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}

/// Whether display `id` is among the active displays.
fn active(id: u32) -> bool {
    frames().iter().any(|(d, _)| *d == id)
}

/// The active displays' frames, as CoreGraphics has them (points from the main display's top left),
/// without AppKit, whose list a process with no app loop doesn't keep up to date; the main first.
pub fn frames() -> Vec<(u32, hudkata_core::geometry::Rect)> {
    use objc2_core_graphics::{CGDisplayBounds, CGGetActiveDisplayList, CGMainDisplayID};
    let mut ids = [0u32; 16];
    let mut n = 0u32;
    // SAFETY: room for 16 ids, and the count.
    unsafe { CGGetActiveDisplayList(16, ids.as_mut_ptr(), &mut n) };
    let main = CGMainDisplayID();
    let mut out: Vec<(u32, hudkata_core::geometry::Rect)> = ids[..n as usize]
        .iter()
        .map(|&id| {
            let b = CGDisplayBounds(id);
            (
                id,
                hudkata_core::geometry::Rect::new(
                    b.origin.x,
                    b.origin.y,
                    b.size.width,
                    b.size.height,
                ),
            )
        })
        .collect();
    out.sort_by_key(|(id, _)| *id != main);
    out
}
