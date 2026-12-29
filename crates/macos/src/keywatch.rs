//! The modifier changes the window server passes through the session, seen by an event tap of the
//! end-to-end tests' own: whether a prefix the test posted went through at all, whatever
//! HudKata's monitors made of it. In the Intel VM (Dec 28, run 52399358769) HudKata saw no prefix
//! for 90 s with Finder half activated; this tells a press the system never passed on from one
//! HudKata's monitors missed. It keeps only which modifiers were held and when, never a key.

use std::collections::VecDeque;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;

use objc2_core_foundation::{CFMachPort, CFRunLoop, kCFRunLoopCommonModes};
use objc2_core_graphics::{
    CGEvent, CGEventFlags, CGEventMask, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement,
    CGEventTapProxy, CGEventType,
};

/// How many of the latest changes are kept.
pub const KEPT: usize = 32;

static SEEN: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());

static COUNT: AtomicUsize = AtomicUsize::new(0);

/// How many changes the tap has seen in all, kept or not: a run's figure that it worked.
pub fn count() -> usize {
    COUNT.load(Ordering::Relaxed)
}

fn keep(line: String) {
    COUNT.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut seen) = SEEN.lock() {
        if seen.len() == KEPT {
            seen.pop_front();
        }
        seen.push_back(line);
    }
}

/// The modifiers held, by name, as HudKata's report names them ("cmd+shift", "none").
fn held(f: CGEventFlags) -> String {
    let names: Vec<&str> = [
        (CGEventFlags::MaskCommand, "cmd"),
        (CGEventFlags::MaskControl, "ctrl"),
        (CGEventFlags::MaskAlternate, "option"),
        (CGEventFlags::MaskShift, "shift"),
        (CGEventFlags::MaskSecondaryFn, "fn"),
    ]
    .iter()
    .filter(|(m, _)| f.0 & m.0 != 0)
    .map(|(_, n)| *n)
    .collect();
    if names.is_empty() {
        "none".into()
    } else {
        names.join("+")
    }
}

unsafe extern "C-unwind" fn seen(
    _proxy: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    _user: *mut c_void,
) -> *mut CGEvent {
    // SAFETY: the event, valid for the call.
    let e = unsafe { event.as_ref() };
    // When it came, by the uptime clock: the event's own timestamp counts nanoseconds on one Mac
    // and the machine's ticks on another.
    let ms = uptime_ms();
    if kind == CGEventType::FlagsChanged {
        keep(format!("{} at {ms} ms", held(CGEvent::flags(Some(e)))));
    } else {
        // The system turned the tap off (it was too slow, or by the user's input): noted, as what
        // came after went unseen.
        keep(format!("tap turned off ({}) at {ms} ms", kind.0));
    }
    event.as_ptr()
}

/// Starts the tap on a thread of its own; which kind the system gave, if any. A listen-only tap
/// needs Input Monitoring; failing that, an ordinary one, which Accessibility allows, passes every
/// event on as it came.
pub fn start() -> Option<&'static str> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mask: CGEventMask = 1 << CGEventType::FlagsChanged.0;
        let tap = |options| {
            // SAFETY: `seen` has the callback's signature and keeps nothing of its arguments; no
            // user data.
            unsafe {
                CGEvent::tap_create(
                    CGEventTapLocation::SessionEventTap,
                    CGEventTapPlacement::HeadInsertEventTap,
                    options,
                    mask,
                    Some(seen),
                    std::ptr::null_mut(),
                )
            }
        };
        let given = tap(CGEventTapOptions::ListenOnly)
            .map(|p| (p, "listen-only"))
            .or_else(|| tap(CGEventTapOptions::Default).map(|p| (p, "passing events on")));
        let (Some((port, kind)), Some(run_loop)) = (given, CFRunLoop::current()) else {
            let _ = tx.send(None);
            return;
        };
        let source = CFMachPort::new_run_loop_source(None, Some(&port), 0);
        // SAFETY: a mode the system defines.
        run_loop.add_source(source.as_deref(), unsafe { kCFRunLoopCommonModes });
        let _ = tx.send(Some(kind));
        CFRunLoop::run();
    });
    rx.recv().ok().flatten()
}

/// The changes seen since `ms` (since the system started, as [`uptime_ms`] has it).
pub fn since(ms: u64) -> Vec<String> {
    let Ok(seen) = SEEN.lock() else {
        return Vec::new();
    };
    seen.iter()
        .filter(|l| {
            l.rsplit(" at ")
                .next()
                .and_then(|t| t.trim_end_matches(" ms").parse::<u64>().ok())
                .is_some_and(|t| t >= ms)
        })
        .cloned()
        .collect()
}

/// Milliseconds since the system started: the clock of events' timestamps, the tap's and HudKata's
/// report's `keys` alike.
pub fn uptime_ms() -> u64 {
    (objc2_foundation::NSProcessInfo::processInfo().systemUptime() * 1000.0) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_names_the_modifiers_as_hudkatas_report_does() {
        assert_eq!(held(CGEventFlags(0)), "none");
        assert_eq!(held(CGEventFlags::MaskCommand), "cmd");
        assert_eq!(
            held(CGEventFlags(
                CGEventFlags::MaskCommand.0 | CGEventFlags::MaskShift.0
            )),
            "cmd+shift"
        );
    }

    #[test]
    fn since_keeps_what_came_from_then() {
        keep("cmd at 100 ms".into());
        keep("none at 200 ms".into());
        let from = since(150);
        assert!(from.contains(&"none at 200 ms".to_string()));
        assert!(!from.contains(&"cmd at 100 ms".to_string()));
    }
}
