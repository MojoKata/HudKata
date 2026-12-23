//! What the system tells HudKata, posted as events: the modifiers and keys anywhere, for the prefix
//! (A2.1: event monitors, which need Accessibility and drop nothing); mouse presses elsewhere, for a
//! HUD's frame (R4.9); another Space (R6.3), the displays changing (R6.5, R10.1), an app quitting
//! (R2.3), logging out or shutting down (R7.3), Accessibility's Reduce motion turned on or off
//! (R9.1); and Ctrl+C in a terminal.

use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use block2::RcBlock;
use hudkata_core::driver::Event;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2_app_kit::{NSEvent, NSEventMask, NSRunningApplication, NSWorkspace};
use objc2_foundation::{
    NSNotification, NSNotificationCenter, NSNotificationName, NSObjectProtocol, NSOperationQueue,
};

use crate::dispatch::post;
use crate::{displays, draw, timers};

static INTERRUPTED: AtomicBool = AtomicBool::new(false);

extern "C" fn interrupted(_: libc::c_int) {
    INTERRUPTED.store(true, Ordering::SeqCst);
}

/// What HudKata listens to, kept for as long as it runs.
pub struct Monitors {
    _monitors: Vec<Retained<AnyObject>>,
    _observers: Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
}

fn observe(
    center: &NSNotificationCenter,
    name: &NSNotificationName,
    f: impl Fn(&NSNotification) + 'static,
) -> Retained<ProtocolObject<dyn NSObjectProtocol>> {
    let block = RcBlock::new(move |n: NonNull<NSNotification>| {
        // SAFETY: the notification, valid for the call.
        f(unsafe { n.as_ref() });
    });
    // SAFETY: on the main queue, so the block runs on the main thread.
    unsafe {
        center.addObserverForName_object_queue_usingBlock(
            Some(name),
            None,
            Some(&NSOperationQueue::mainQueue()),
            &block,
        )
    }
}

fn flags(e: &NSEvent) {
    // At the event's own time, seconds since the system started: the prefix's taps are timed by when
    // the keys moved, not by when the core, busy, gets to them (R3.6).
    let at = Duration::try_from_secs_f64(e.timestamp()).unwrap_or_default();
    post(Event::Flags(draw::modifiers(e.modifierFlags()), at));
}

/// The system's Reduce motion (R9.1), in System Settings › Accessibility › Display, as it is now.
fn reduce_motion() {
    post(Event::ReduceMotion(
        NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion(),
    ));
}

/// Starts listening.
pub fn start(mtm: MainThreadMarker) -> Monitors {
    let mut monitors = Vec::new();
    let global_flags = RcBlock::new(|e: NonNull<NSEvent>| flags(unsafe { e.as_ref() }));
    let global_key = RcBlock::new(|_e: NonNull<NSEvent>| post(Event::KeyDown));
    let global_press = RcBlock::new(move |_e: NonNull<NSEvent>| {
        let p = NSEvent::mouseLocation();
        let h = displays::main_height(mtm);
        post(Event::MouseDown(p.x, h - p.y));
    });
    let local_flags = RcBlock::new(|e: NonNull<NSEvent>| -> *mut NSEvent {
        flags(unsafe { e.as_ref() });
        e.as_ptr()
    });
    let local_key = RcBlock::new(|e: NonNull<NSEvent>| -> *mut NSEvent {
        post(Event::KeyDown);
        e.as_ptr()
    });
    for (mask, block) in [
        (NSEventMask::FlagsChanged, &global_flags),
        (NSEventMask::KeyDown, &global_key),
    ] {
        if let Some(m) = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, block) {
            monitors.push(m);
        }
    }
    let presses = NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown;
    if let Some(m) = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(presses, &global_press)
    {
        monitors.push(m);
    }
    for (mask, block) in [
        (NSEventMask::FlagsChanged, &local_flags),
        (NSEventMask::KeyDown, &local_key),
    ] {
        // SAFETY: each handler returns the event it was given.
        if let Some(m) =
            unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, block) }
        {
            monitors.push(m);
        }
    }
    let ws = NSWorkspace::sharedWorkspace().notificationCenter();
    let app = NSNotificationCenter::defaultCenter();
    // SAFETY: names AppKit defines.
    let observers = unsafe {
        vec![
            observe(
                &ws,
                objc2_app_kit::NSWorkspaceActiveSpaceDidChangeNotification,
                |_| post(Event::SpaceChanged),
            ),
            observe(
                &ws,
                objc2_app_kit::NSWorkspaceDidTerminateApplicationNotification,
                |n| {
                    let key = objc2_app_kit::NSWorkspaceApplicationKey;
                    let gone = n
                        .userInfo()
                        .and_then(|i| i.objectForKey(key))
                        .and_then(|a| a.downcast::<NSRunningApplication>().ok())
                        .map(|a| a.processIdentifier());
                    if let Some(pid) = gone {
                        post(Event::AppQuit(pid));
                    }
                },
            ),
            // Logging out, restarting or shutting down: every window back first (R7.3).
            observe(
                &ws,
                objc2_app_kit::NSWorkspaceWillPowerOffNotification,
                |_| post(Event::Quit),
            ),
            observe(
                &app,
                objc2_app_kit::NSApplicationDidChangeScreenParametersNotification,
                |_| post(Event::DisplaysChanged),
            ),
            // Accessibility's display options changed: Reduce motion among them (R9.1).
            observe(
                &ws,
                objc2_app_kit::NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification,
                |_| reduce_motion(),
            ),
        ]
    };
    // As it is as HudKata starts; then each change.
    reduce_motion();
    // Ctrl+C in a terminal: every window back, then quit.
    // SAFETY: the handler only sets an atomic flag.
    unsafe { libc::signal(libc::SIGINT, interrupted as *const () as libc::sighandler_t) };
    timers::every(0.2, || {
        if INTERRUPTED.swap(false, Ordering::SeqCst) {
            post(Event::Quit);
        }
    });
    Monitors {
        _monitors: monitors,
        _observers: observers,
    }
}
