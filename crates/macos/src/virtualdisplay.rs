//! A display that exists only in software, for the end-to-end tests with two displays (CoreGraphics'
//! private `CGVirtualDisplay`, which HudKata itself never uses), and where it sits.

use std::ffi::c_void;

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2_core_foundation::CGSize;
use objc2_core_graphics::{
    CGBeginDisplayConfiguration, CGCompleteDisplayConfiguration, CGConfigureDisplayOrigin,
    CGConfigureOption, CGDisplayConfigRef,
};
use objc2_foundation::{NSArray, NSString};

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

    /// Lets it go: unplugged, once the system no longer lists it, then a second for its reconfiguration
    /// to settle (at most 10 seconds in all). WindowServer destroys a display after it's let go, and
    /// one made before that is done can get the same id: in a VMware Fusion guest (Dec 25), that
    /// crashed WindowServer, ending the session. A display unplugged by hand is gone before the next
    /// is plugged in, as this has it.
    pub fn unplug(self) {
        let id = self.id;
        drop(self.display);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(9);
        while online().contains(&id) && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

/// The online displays' ids, active or not.
fn online() -> Vec<u32> {
    use objc2_core_graphics::CGGetOnlineDisplayList;
    let mut ids = [0u32; 16];
    let mut n = 0u32;
    // SAFETY: room for 16 ids, and the count.
    unsafe { CGGetOnlineDisplayList(16, ids.as_mut_ptr(), &mut n) };
    ids[..n as usize].to_vec()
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
