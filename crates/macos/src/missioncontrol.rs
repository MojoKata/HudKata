//! Mission Control, through the Dock's Accessibility tree ("mc.spaces.list", "mc.spaces.add"), for
//! the end-to-end tests: one more Space, and going to one (R6.3). Each step waits for what it needs,
//! polling, up to [`DEADLINE`]: the Dock can be slow to open Mission Control (in the Intel VM, Dec 25,
//! it spent 4 seconds drawing a new Space's wallpaper first), and a step taken before it has opened,
//! or closed, goes astray: a toggle sent too soon had it open and close Mission Control at once.
//! Mission Control is open while the Dock has its Spaces' list.

use std::time::{Duration, Instant};

use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_application_services::AXUIElement;
use objc2_core_foundation::{CFArray, CFRetained, CFString, Type};
use objc2_foundation::{NSString, NSURL};

use crate::ax::attribute;
use crate::private::symbol;

/// The longest any step waits for Mission Control: far past the few seconds it can take, so only a
/// failure reaches it.
pub const DEADLINE: Duration = Duration::from_secs(30);

/// What `found` gives, polled until it gives something, up to [`DEADLINE`].
fn wait_for<T>(mut found: impl FnMut() -> Option<T>) -> Option<T> {
    let end = Instant::now() + DEADLINE;
    loop {
        if let Some(t) = found() {
            return Some(t);
        }
        if Instant::now() >= end {
            return None;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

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

/// Mission Control opened or closed, as its app does: the Dock does it once it can.
fn toggle() {
    let url = NSURL::fileURLWithPath(&NSString::from_str(
        "/System/Applications/Mission Control.app",
    ));
    NSWorkspace::sharedWorkspace().openURL(&url);
}

/// The Spaces' list, there while Mission Control is open.
fn list() -> Option<CFRetained<AXUIElement>> {
    control("mc.spaces.list")
}

fn is_open() -> bool {
    list().is_some()
}

/// Mission Control open: asked once, unless it is open already, then waited for. Never asked again
/// once the wait runs out, as one asked late would close it.
fn open() -> Result<(), &'static str> {
    if !is_open() {
        toggle();
    }
    wait_for(list)
        .map(|_| ())
        .ok_or("Mission Control didn't open")
}

/// Mission Control closed: asked once, unless it is closed already, then waited for.
fn close() -> Result<(), &'static str> {
    if is_open() {
        toggle();
    }
    wait_for(|| (!is_open()).then_some(())).ok_or("Mission Control didn't close")
}

fn press(e: &AXUIElement) -> bool {
    // SAFETY: AXPress is a button's action.
    let e = unsafe { e.perform_action(&CFString::from_static_str("AXPress")) };
    e == objc2_application_services::AXError::Success
}

/// The Space the user is on, as the window server has it (its private `CGSGetActiveSpace`, on this
/// process's connection); none if this macOS hasn't the calls.
pub fn active_space() -> Option<u64> {
    type Connection = unsafe extern "C" fn() -> i32;
    type ActiveSpace = unsafe extern "C" fn(i32) -> u64;
    let connection = symbol(c"CGSMainConnectionID").or_else(|| symbol(c"_CGSDefaultConnection"))?;
    let active = symbol(c"CGSGetActiveSpace")?;
    // SAFETY: the two private calls' signatures, as the window server has had them for years; the
    // connection is this process's own.
    let space = unsafe {
        let connection = std::mem::transmute::<*mut std::ffi::c_void, Connection>(connection);
        let active = std::mem::transmute::<*mut std::ffi::c_void, ActiveSpace>(active);
        active(connection())
    };
    (space != 0).then_some(space)
}

/// One more Space, by Mission Control's +: how many there are then; or what didn't come, waited for.
pub fn add() -> Result<usize, &'static str> {
    open()?;
    let count = || list().map(|l| children(&l).len());
    let added = match (count(), wait_for(|| control("mc.spaces.add"))) {
        (Some(had), Some(plus)) if press(&plus) => {
            wait_for(|| count().filter(|&n| n > had)).ok_or("Mission Control's Spaces didn't grow")
        }
        (Some(_), Some(_)) => Err("Mission Control's + didn't take the press"),
        (_, None) => Err("Mission Control has no +"),
        (None, _) => Err("Mission Control's Spaces gone"),
    };
    let closed = close();
    let n = added?;
    closed.map(|()| n)
}

/// To Space `i`, from 0, from another Space, as a click on it in Mission Control; done once the
/// window server has another Space active and Mission Control has closed (a Space pressed closes
/// it), or what didn't come, waited for.
pub fn go(i: usize) -> Result<(), &'static str> {
    let from = active_space().ok_or("the active Space can't be read (CGSGetActiveSpace)")?;
    open()?;
    let Some(space) = wait_for(|| list().and_then(|l| children(&l).into_iter().nth(i))) else {
        let _ = close();
        return Err("Mission Control has no such Space");
    };
    if !press(&space) {
        let _ = close();
        return Err("the Space didn't take the press");
    }
    // Not closed by a toggle: one sent while it closes would open it again.
    let went = wait_for(|| active_space().filter(|&s| s != from))
        .map(|_| ())
        .ok_or("the active Space didn't change");
    let closed = wait_for(|| (!is_open()).then_some(()))
        .map(|_| ())
        .ok_or("Mission Control didn't close");
    went.and(closed)
}
