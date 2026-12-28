//! Keys and the mouse as a person would press them, through the HID event tap, for the end-to-end
//! tests (DEVELOP.md, "Tests"): the prefix's taps, keys, clicks and drags.

use std::time::Duration;

use objc2_core_foundation::CGPoint;
use objc2_core_graphics::{
    CGEvent, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation, CGEventType,
    CGMouseButton,
};

/// Key codes the tests press.
pub mod code {
    /// Command.
    pub const CMD: u16 = 55;
    /// Option.
    pub const OPTION: u16 = 58;
    /// Esc.
    pub const ESCAPE: u16 = 53;
    /// Return.
    pub const RETURN: u16 = 36;
    /// ⌫.
    pub const DELETE: u16 = 51;
    /// ↑.
    pub const UP: u16 = 126;
    /// ↓.
    pub const DOWN: u16 = 125;
    /// ←.
    pub const LEFT: u16 = 123;
    /// →.
    pub const RIGHT: u16 = 124;
    /// The digits 1 to 9 and 0.
    pub const DIGITS: [u16; 10] = [18, 19, 20, 21, 23, 22, 26, 28, 25, 29];
    /// Q.
    pub const Q: u16 = 12;
    /// Tab.
    pub const TAB: u16 = 48;
}

fn source() -> Option<objc2_core_foundation::CFRetained<CGEventSource>> {
    CGEventSource::new(CGEventSourceStateID::HIDSystemState)
}

fn sleep(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// A modifier tapped alone: pressed and let go (Command by default).
pub fn tap(key: u16) {
    let flag = if key == code::OPTION {
        CGEventFlags::MaskAlternate
    } else {
        CGEventFlags::MaskCommand
    };
    let s = source();
    for down in [true, false] {
        let e = CGEvent::new_keyboard_event(s.as_deref(), key, down);
        CGEvent::set_type(e.as_deref(), CGEventType::FlagsChanged);
        CGEvent::set_flags(e.as_deref(), if down { flag } else { CGEventFlags(0) });
        CGEvent::post(CGEventTapLocation::HIDEventTap, e.as_deref());
        sleep(40);
    }
}

/// A modifier tapped twice, at a person's pace.
pub fn double_tap(key: u16) {
    tap(key);
    sleep(90);
    tap(key);
}

/// The prefix: Cmd, Cmd. It is complete as the second tap is let go; what it opens comes after, so
/// a caller waits on that (HUD mode open, its HUD window holding the keyboard), not on a time.
pub fn prefix() {
    double_tap(code::CMD);
}

/// A key pressed and let go, with `flags`.
pub fn key(code: u16, flags: CGEventFlags) {
    let s = source();
    for down in [true, false] {
        let e = CGEvent::new_keyboard_event(s.as_deref(), code, down);
        CGEvent::set_flags(e.as_deref(), flags);
        CGEvent::post(CGEventTapLocation::HIDEventTap, e.as_deref());
        sleep(30);
    }
}

fn mouse(kind: CGEventType, at: (f64, f64), button: CGMouseButton) {
    let e = CGEvent::new_mouse_event(source().as_deref(), kind, CGPoint::new(at.0, at.1), button);
    CGEvent::post(CGEventTapLocation::HIDEventTap, e.as_deref());
}

/// A click at `at` (points from the main display's top left).
pub fn click(at: (f64, f64)) {
    mouse(CGEventType::MouseMoved, at, CGMouseButton::Left);
    sleep(60);
    mouse(CGEventType::LeftMouseDown, at, CGMouseButton::Left);
    sleep(60);
    mouse(CGEventType::LeftMouseUp, at, CGMouseButton::Left);
    sleep(100);
}

/// The mouse moved to `at`, in two steps, as a hand would: onto it, and a point further.
pub fn hover(at: (f64, f64)) {
    mouse(
        CGEventType::MouseMoved,
        (at.0 - 3.0, at.1 + 3.0),
        CGMouseButton::Left,
    );
    sleep(60);
    mouse(CGEventType::MouseMoved, at, CGMouseButton::Left);
    sleep(100);
}

/// Where the mouse is, as the window server has it (points from the main display's top left).
pub fn mouse_at() -> Option<(f64, f64)> {
    let e = CGEvent::new(None)?;
    let p = CGEvent::location(Some(&e));
    Some((p.x, p.y))
}

/// A right click at `at`.
pub fn right_click(at: (f64, f64)) {
    mouse(CGEventType::MouseMoved, at, CGMouseButton::Right);
    sleep(60);
    mouse(CGEventType::RightMouseDown, at, CGMouseButton::Right);
    sleep(60);
    mouse(CGEventType::RightMouseUp, at, CGMouseButton::Right);
    sleep(100);
}

/// A drag from `from` to `to`, in `steps`.
pub fn drag(from: (f64, f64), to: (f64, f64), steps: u32) {
    mouse(CGEventType::MouseMoved, from, CGMouseButton::Left);
    sleep(60);
    mouse(CGEventType::LeftMouseDown, from, CGMouseButton::Left);
    sleep(80);
    for i in 1..=steps {
        let t = i as f64 / steps as f64;
        let p = (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
        mouse(CGEventType::LeftMouseDragged, p, CGMouseButton::Left);
        sleep(16);
    }
    sleep(60);
    mouse(CGEventType::LeftMouseUp, to, CGMouseButton::Left);
    sleep(100);
}
