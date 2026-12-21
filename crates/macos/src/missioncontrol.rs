//! Mission Control, through the Dock's Accessibility tree ("mc", "mc.spaces.list", "mc.spaces.add"),
//! for the end-to-end tests: one more Space, and going to one (R6.3).

use std::time::Duration;

use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_application_services::AXUIElement;
use objc2_core_foundation::{CFArray, CFRetained, CFString, Type};
use objc2_foundation::{NSString, NSURL};

use crate::ax::attribute;

fn children(e: &AXUIElement) -> Vec<CFRetained<AXUIElement>> {
    let Ok(c) = attribute(e, "AXChildren") else {
        return Vec::new();
    };
    let Ok(c) = c.downcast::<CFArray>() else {
        return Vec::new();
    };
    // SAFETY: AXChildren is an array of elements.
    let c: CFRetained<CFArray<AXUIElement>> = unsafe { CFRetained::cast_unchecked(c) };
    c.iter().collect()
}

fn find(id: &str, e: &AXUIElement, depth: usize) -> Option<CFRetained<AXUIElement>> {
    let mine = attribute(e, "AXIdentifier")
        .ok()
        .and_then(|v| v.downcast::<CFString>().ok())
        .map(|s| s.to_string());
    if mine.as_deref() == Some(id) {
        return Some(e.retain());
    }
    if depth >= 6 {
        return None;
    }
    children(e).iter().find_map(|c| find(id, c, depth + 1))
}

fn control(id: &str) -> Option<CFRetained<AXUIElement>> {
    let dock = NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(
        "com.apple.dock",
    ));
    let pid = dock.iter().next()?.processIdentifier();
    // SAFETY: any pid makes an element.
    let app = unsafe { AXUIElement::new_application(pid) };
    find(id, &app, 0)
}

fn toggle() {
    let url = NSURL::fileURLWithPath(&NSString::from_str(
        "/System/Applications/Mission Control.app",
    ));
    NSWorkspace::sharedWorkspace().openURL(&url);
    std::thread::sleep(Duration::from_millis(1500));
}

fn press(e: &AXUIElement) -> bool {
    // SAFETY: AXPress is a button's action.
    let e = unsafe { e.perform_action(&CFString::from_static_str("AXPress")) };
    e == objc2_application_services::AXError::Success
}

/// One more Space; how many there are then, or none if Mission Control couldn't be driven.
pub fn add() -> Option<usize> {
    toggle();
    let Some(plus) = control("mc.spaces.add") else {
        toggle();
        return None;
    };
    press(&plus);
    std::thread::sleep(Duration::from_millis(1000));
    let n = control("mc.spaces.list").map(|l| children(&l).len());
    toggle();
    n
}

/// To Space `i`, from 0, as a click on it in Mission Control.
pub fn go(i: usize) -> bool {
    toggle();
    let all = control("mc.spaces.list")
        .map(|l| children(&l))
        .unwrap_or_default();
    let Some(space) = all.get(i) else {
        toggle();
        return false;
    };
    let pressed = press(space);
    std::thread::sleep(Duration::from_millis(2000));
    pressed
}
