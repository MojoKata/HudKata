//! The window server's list of windows (`CGWindowListCopyWindowInfo`): which are on the screen, front
//! to back, their numbers, owners, levels and frames, in points from the main display's top left.

use hudkata_core::driver::Pid;
use hudkata_core::geometry::Rect;
use objc2::rc::Retained;
use objc2_core_graphics::{CGWindowListCopyWindowInfo, CGWindowListOption, kCGNullWindowID};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString};

/// One window, as the window server lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    /// Its number.
    pub number: u32,
    /// Its owner.
    pub owner: Pid,
    /// Its owner's name.
    pub owner_name: String,
    /// Its level: 0 for an app's ordinary windows.
    pub layer: i64,
    /// Its opacity.
    pub alpha: f64,
    /// Its frame.
    pub frame: Rect,
}

fn number(
    d: &NSDictionary<NSString, objc2::runtime::AnyObject>,
    key: &str,
) -> Option<Retained<NSNumber>> {
    let v = d.objectForKey(&NSString::from_str(key))?;
    v.downcast::<NSNumber>().ok()
}

fn list(option: CGWindowListOption) -> Vec<Listed> {
    let Some(array) = CGWindowListCopyWindowInfo(option, kCGNullWindowID) else {
        return Vec::new();
    };
    // SAFETY: a CFArray of CFDictionaries is toll-free bridged to an NSArray of NSDictionaries.
    let array: &NSArray<NSDictionary<NSString, objc2::runtime::AnyObject>> = unsafe {
        &*(&*array as *const _ as *const NSArray<NSDictionary<NSString, objc2::runtime::AnyObject>>)
    };
    let mut out = Vec::with_capacity(array.count());
    for d in array.iter() {
        let Some(bounds) = d.objectForKey(&NSString::from_str("kCGWindowBounds")) else {
            continue;
        };
        let Ok(bounds) = bounds.downcast::<NSDictionary>() else {
            continue;
        };
        // SAFETY: the bounds dictionary's keys are strings, its values numbers.
        let bounds: &NSDictionary<NSString, objc2::runtime::AnyObject> = unsafe {
            &*(&*bounds as *const NSDictionary
                as *const NSDictionary<NSString, objc2::runtime::AnyObject>)
        };
        let f = |k| number(bounds, k).map(|n| n.doubleValue()).unwrap_or(0.0);
        let owner_name = d
            .objectForKey(&NSString::from_str("kCGWindowOwnerName"))
            .and_then(|v| v.downcast::<NSString>().ok())
            .map(|s| s.to_string())
            .unwrap_or_default();
        out.push(Listed {
            number: number(&d, "kCGWindowNumber")
                .map(|n| n.unsignedIntValue())
                .unwrap_or(0),
            owner: number(&d, "kCGWindowOwnerPID")
                .map(|n| n.intValue())
                .unwrap_or(0),
            owner_name,
            layer: number(&d, "kCGWindowLayer")
                .map(|n| n.longLongValue())
                .unwrap_or(0),
            alpha: number(&d, "kCGWindowAlpha")
                .map(|n| n.doubleValue())
                .unwrap_or(1.0),
            frame: Rect::new(f("X"), f("Y"), f("Width"), f("Height")),
        });
    }
    out
}

/// The windows on the screen, front to back, but the desktop's.
pub fn on_screen() -> Vec<Listed> {
    list(CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements)
}

/// Every window, on any Space, minimized or not.
pub fn all() -> Vec<Listed> {
    list(CGWindowListOption::OptionAll)
}

/// Two frames within `slack` points of each other, corner and size.
pub fn near(a: Rect, b: Rect, slack: f64) -> bool {
    (a.x - b.x).abs() < slack
        && (a.y - b.y).abs() < slack
        && (a.w - b.w).abs() < slack
        && (a.h - b.h).abs() < slack
}
