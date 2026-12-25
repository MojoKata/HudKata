//! Mission Control, through the Dock's Accessibility tree ("mc.spaces.list", "mc.spaces.add"), for
//! the end-to-end tests: one more Space, and going to one (R6.3). Mission Control is open while the
//! Dock has its Spaces' list. Each step waits for the state it needs, polling, up to [`DEADLINE`],
//! and a state counts once it has held for [`HOLD`]:
//! - the Dock can be slow to open Mission Control (in the Intel VM, Dec 25, it spent 4 seconds drawing
//!   a new Space's wallpaper first), and a toggle sent too soon had it open and close at once;
//! - the list is there before its Spaces take a press (Apple silicon, Dec 25: a Space pressed as
//!   soon as the list was there was never seen to change the Space), and + refuses one then (the
//!   Intel VM, the same day);
//! - the Dock builds its tree as Mission Control opens and takes it down as it closes, so a single
//!   look can catch it between.

use std::time::{Duration, Instant};

use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_application_services::{AXUIElement, AXValueType};
use objc2_core_foundation::{CFArray, CFRetained, CFString, CGPoint, CGSize, Type};
use objc2_foundation::{NSString, NSURL};

use crate::ax::{attribute, value};
use crate::cg;
use crate::private::symbol;

/// The longest any step waits for Mission Control: far past the few seconds it can take, so only a
/// failure reaches it.
pub const DEADLINE: Duration = Duration::from_secs(30);

/// How long a state of Mission Control must hold, unchanged, to count (see the module's notes).
pub const HOLD: Duration = Duration::from_secs(1);

/// How long a press of a Space is given before it is pressed again: one the Dock wasn't ready for
/// does nothing, and one more of the same Space, if the first was only late, does no harm.
const PRESS_AGAIN: Duration = Duration::from_secs(5);

const POLL: Duration = Duration::from_millis(100);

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
        std::thread::sleep(POLL);
    }
}

/// What `look` gives once it has given the same, and `want` has wanted it, for [`HOLD`]; polled up
/// to [`DEADLINE`], none if it never held.
fn held<T: PartialEq>(mut look: impl FnMut() -> T, want: impl Fn(&T) -> bool) -> Option<T> {
    let end = Instant::now() + DEADLINE;
    let mut since: Option<(T, Instant)> = None;
    loop {
        let now = look();
        let at = Instant::now();
        if !want(&now) {
            since = None;
        } else if let Some((was, from)) = &since
            && *was == now
        {
            if at.duration_since(*from) >= HOLD {
                return Some(now);
            }
        } else {
            since = Some((now, at));
        }
        if at >= end {
            return None;
        }
        std::thread::sleep(POLL);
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

/// An element's frame, in whole points; none if it has none.
fn frame(e: &AXUIElement) -> Option<[i64; 4]> {
    let p: CGPoint = value(&*attribute(e, "AXPosition").ok()?, AXValueType::CGPoint).ok()?;
    let s: CGSize = value(&*attribute(e, "AXSize").ok()?, AXValueType::CGSize).ok()?;
    Some([p.x, p.y, s.width, s.height].map(|v| v.round() as i64))
}

/// The Spaces as Mission Control lays them out: the frame of each; none while it is closed.
fn layout() -> Option<Vec<Option<[i64; 4]>>> {
    list().map(|l| children(&l).iter().map(|s| frame(s)).collect())
}

/// Mission Control open, its Spaces laid out and still: asked once, unless it is open already, then
/// waited for; the Spaces then. Never asked again once the wait runs out, as one asked late would
/// close it.
fn open() -> Result<Vec<Option<[i64; 4]>>, &'static str> {
    if !is_open() {
        toggle();
    }
    held(layout, |l| l.as_ref().is_some_and(|l| !l.is_empty()))
        .flatten()
        .ok_or("Mission Control didn't open, its Spaces laid out and still")
}

/// Mission Control closed, and staying so: asked once, unless it is closed already, then waited for.
fn close() -> Result<(), &'static str> {
    if is_open() {
        toggle();
    }
    closed()
}

/// Mission Control closed, and staying so, waited for.
fn closed() -> Result<(), &'static str> {
    held(is_open, |open| !open)
        .map(|_| ())
        .ok_or("Mission Control didn't close")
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
    let had = open()?.len();
    let added = more_than(had);
    let closed = close();
    let n = added?;
    closed.map(|()| n)
}

/// Mission Control's + pressed until it takes the press, a second apart (the Dock, busy, refuses
/// one), never again once it has (it would add another); then the Spaces, more than `had`, waited
/// for until they hold.
fn more_than(had: usize) -> Result<usize, &'static str> {
    let mut last: Option<Instant> = None;
    wait_for(|| {
        if last.is_some_and(|t| t.elapsed() < HOLD) {
            return None;
        }
        last = Some(Instant::now());
        let plus = control("mc.spaces.add")?;
        press(&plus).then_some(())
    })
    .ok_or("Mission Control's + didn't take a press")?;
    held(
        || list().map(|l| children(&l).len()),
        |n| n.is_some_and(|n| n > had),
    )
    .flatten()
    .ok_or("Mission Control's Spaces didn't grow")
}

/// How [`go`] saw that the user is on another Space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Went {
    /// The window server's active Space ([`active_space`]) is another.
    pub by_space_id: bool,
    /// A window that was on the screen, at an app's own level, is off it, though it is still there
    /// and its app isn't hidden: on the Space left.
    pub by_windows: bool,
}

/// The ordinary windows on the screen: their numbers and owners.
fn ordinary_on_screen() -> Vec<(u32, i32)> {
    cg::on_screen()
        .into_iter()
        .filter(|l| l.layer == 0)
        .map(|l| (l.number, l.owner))
        .collect()
}

/// To Space `i`, from 0, from another Space, as a click on it in Mission Control. Done once
/// Mission Control has closed (a Space pressed closes it) and the user is seen on another Space, by
/// either of two signals (see [`Went`]); or what didn't come, waited for.
pub fn go(i: usize) -> Result<Went, &'static str> {
    let from = active_space();
    let before = ordinary_on_screen();
    if open()?.len() <= i {
        let _ = close();
        return Err("Mission Control has no such Space");
    }
    // Pressed, and again while Mission Control stays open; a single look at it closed is confirmed
    // below, held.
    let end = Instant::now() + DEADLINE;
    let mut last: Option<Instant> = None;
    while is_open() {
        if last.is_none_or(|t| t.elapsed() >= PRESS_AGAIN) {
            if let Some(space) = list().and_then(|l| children(&l).into_iter().nth(i)) {
                press(&space);
            }
            last = Some(Instant::now());
        }
        if Instant::now() >= end {
            return Err("Mission Control stayed open, its Space pressed");
        }
        std::thread::sleep(POLL);
    }
    closed()?;
    wait_for(|| {
        let now = active_space();
        let by_space_id = from.is_some() && now.is_some() && now != from;
        let on = ordinary_on_screen();
        let all: Vec<u32> = cg::all().into_iter().map(|l| l.number).collect();
        let by_windows = before.iter().any(|(n, owner)| {
            !on.iter().any(|(m, _)| m == n)
                && all.contains(n)
                && !crate::windows::app_hidden(*owner)
        });
        (by_space_id || by_windows).then_some(Went {
            by_space_id,
            by_windows,
        })
    })
    .ok_or("neither the active Space nor the windows on the screen changed")
}
