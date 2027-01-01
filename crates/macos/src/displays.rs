//! The displays, in points from the main display's top left (Accessibility's coordinates), and where
//! the Dock is.

use hudkata_core::driver::DockSeen;
use hudkata_core::geometry::Rect;
use hudkata_core::places::{self, Display};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSRunningApplication, NSScreen};
#[allow(deprecated)]
use objc2_core_graphics::CGDisplayIsCaptured;
use objc2_core_graphics::{
    CGDisplayBounds, CGDisplayIsOnline, CGDisplayModelNumber, CGDisplaySerialNumber,
    CGDisplayVendorNumber,
};
use objc2_foundation::{NSNumber, NSRect, NSString};

use crate::ax;

/// The main display's height: AppKit's frames grow up from its bottom, Accessibility's down from its
/// top.
pub fn main_height(mtm: MainThreadMarker) -> f64 {
    NSScreen::screens(mtm)
        .iter()
        .next()
        .map(|s| s.frame().size.height)
        .unwrap_or(0.0)
}

/// An AppKit frame as Accessibility's.
pub fn to_ax(r: NSRect, main_height: f64) -> Rect {
    Rect::new(
        r.origin.x,
        main_height - (r.origin.y + r.size.height),
        r.size.width,
        r.size.height,
    )
}

/// An Accessibility frame as AppKit's.
pub fn to_appkit(r: Rect, main_height: f64) -> NSRect {
    NSRect::new(
        objc2_foundation::NSPoint::new(r.x, main_height - (r.y + r.h)),
        objc2_foundation::NSSize::new(r.w, r.h),
    )
}

fn display_id(s: &NSScreen) -> u32 {
    let desc = s.deviceDescription();
    desc.objectForKey(&NSString::from_str("NSScreenNumber"))
        .and_then(|v| v.downcast::<NSNumber>().ok())
        .map(|n| n.unsignedIntValue())
        .unwrap_or(0)
}

/// Screen `s`'s frame and usable area (Accessibility's coordinates), where the window server has
/// its display (`CGDisplayBounds`), in whose coordinates Accessibility places and reads other apps'
/// windows: AppKit's screen list can lag it (`places::at_server_frame`). A display the window
/// server doesn't know keeps AppKit's.
fn frames(s: &NSScreen, main_height: f64) -> (Rect, Rect) {
    let listed = (
        to_ax(s.frame(), main_height),
        to_ax(s.visibleFrame(), main_height),
    );
    let b = CGDisplayBounds(display_id(s));
    if b.size.width <= 0.0 || b.size.height <= 0.0 {
        return listed;
    }
    let server = Rect::new(b.origin.x, b.origin.y, b.size.width, b.size.height);
    places::at_server_frame(listed.0, listed.1, server)
}

/// The maker, model and serial the system answers for a display id that names no display.
const NO_DISPLAY: (u32, u32, u32) = (u32::MAX, u32::MAX, u32::MAX);

/// Whether a screen AppKit lists is still a display (R6.5): AppKit can go on listing a display some
/// seconds after it is gone, its id no longer online and answering [`NO_DISPLAY`] (seen in the
/// Intel VM, Dec 28, after a display was unplugged). A window an app puts there is out of sight.
fn still_there(id: u32, numbers: (u32, u32, u32)) -> bool {
    CGDisplayIsOnline(id) && numbers != NO_DISPLAY
}

/// The displays, the main one first. A screen AppKit lists whose display is gone is left out, so a
/// window on it is on no display, and docks on the main one (R6.5); all are kept should none be left.
pub fn displays(mtm: MainThreadMarker) -> Vec<Display> {
    let h = main_height(mtm);
    let all: Vec<(Display, bool)> = NSScreen::screens(mtm)
        .iter()
        .map(|s| {
            let id = display_id(&s);
            // What knows a display again: its maker, model and serial; the system's own id for one
            // with none of them.
            let (v, m, n) = (
                CGDisplayVendorNumber(id),
                CGDisplayModelNumber(id),
                CGDisplaySerialNumber(id),
            );
            let key = if v == 0 && m == 0 && n == 0 {
                format!("display-{id}")
            } else {
                format!("{v:x}-{m:x}-{n:x}")
            };
            let (frame, usable) = frames(&s, h);
            let d = Display {
                key,
                name: s.localizedName().to_string(),
                frame,
                usable,
                scale: s.backingScaleFactor(),
            };
            (d, still_there(id, (v, m, n)))
        })
        .collect();
    if all.iter().any(|(_, there)| *there) {
        all.into_iter()
            .filter(|(_, t)| *t)
            .map(|(d, _)| d)
            .collect()
    } else {
        all.into_iter().map(|(d, _)| d).collect()
    }
}

/// Whether an app has captured `d` (`CGDisplayIsCaptured`), as a game or a presentation may, so no
/// other app's window shows on it (R6.4, A2.6). Apple marks the call deprecated, with nothing in its
/// place that says it; it still answers.
#[allow(deprecated)]
pub fn captured(mtm: MainThreadMarker, d: &Display) -> bool {
    let h = main_height(mtm);
    NSScreen::screens(mtm)
        .iter()
        .any(|s| frames(&s, h).0 == d.frame && CGDisplayIsCaptured(display_id(&s)))
}

/// The Dock's bar, as Accessibility has it (an AXList among the Dock's children): shown, if it is on
/// a display; hidden, its bar off them all. Unread when the Dock gives no bar: it isn't running (it
/// restarts), it doesn't answer, or its bar is between layouts, as it may be while it changes (an
/// app hidden, the Dock moved). Unread isn't hidden, so the HUD window doesn't go flush under a
/// Dock that is there (R10.1): the core takes the Dock as last seen, unless the corner's display
/// keeps no room for one in its visible frame (`places::corner_keeps_dock_room`; its threshold,
/// and what an auto-hidden Dock keeps, need a real Mac's check, #48's checklist).
pub fn dock(mtm: MainThreadMarker) -> DockSeen {
    let dock = NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(
        "com.apple.dock",
    ));
    let Some(pid) = dock
        .iter()
        .find(|a| !a.isTerminated())
        .map(|a| a.processIdentifier())
    else {
        return DockSeen::Unread;
    };
    let Ok(bars) = ax::children_frames(pid, "AXList") else {
        return DockSeen::Unread;
    };
    if bars.is_empty() {
        return DockSeen::Unread;
    }
    let screens: Vec<Rect> = displays(mtm).into_iter().map(|d| d.frame).collect();
    bars.into_iter()
        .find(|f| f.w > 20.0 && f.h > 20.0 && screens.iter().any(|s| s.intersects(*f)))
        .map_or(DockSeen::Hidden, DockSeen::Shown)
}

/// The pixels a point of the display holding most of `r`.
pub fn scale_at(mtm: MainThreadMarker, r: Rect) -> f64 {
    let all = displays(mtm);
    hudkata_core::places::display_holding(&all, r)
        .map(|d| d.scale)
        .unwrap_or(2.0)
}
