//! The single-tap prefix's key (R3.6), taken from the apps: a Carbon hot key, the system's own way to
//! give a key to one app, which hands HudKata its press and its release and no app the key. Scroll
//! Lock is F14 on a Mac and Pause F15, as a PC keyboard sends them there and Apple's extended
//! keyboards label them. Pressed with a modifier, the key isn't taken: a shortcut, not the prefix.

use std::cell::Cell;
use std::ffi::c_void;
use std::ptr;
use std::time::Duration;

use hudkata_core::driver::Event;
use hudkata_core::prefix::Solo;

use crate::dispatch::post;

type OSStatus = i32;
type EventTargetRef = *mut c_void;
type EventHandlerRef = *mut c_void;
type EventHandlerCallRef = *mut c_void;
type EventRef = *mut c_void;
type EventHotKeyRef = *mut c_void;
type Handler = extern "C" fn(EventHandlerCallRef, EventRef, *mut c_void) -> OSStatus;

#[repr(C)]
struct EventTypeSpec {
    class: u32,
    kind: u32,
}

#[repr(C)]
struct EventHotKeyId {
    signature: u32,
    id: u32,
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> EventTargetRef;
    fn InstallEventHandler(
        target: EventTargetRef,
        handler: Handler,
        count: u32,
        types: *const EventTypeSpec,
        data: *mut c_void,
        out: *mut EventHandlerRef,
    ) -> OSStatus;
    fn RegisterEventHotKey(
        code: u32,
        modifiers: u32,
        id: EventHotKeyId,
        target: EventTargetRef,
        options: u32,
        out: *mut EventHotKeyRef,
    ) -> OSStatus;
    fn UnregisterEventHotKey(key: EventHotKeyRef) -> OSStatus;
    fn GetEventKind(event: EventRef) -> u32;
    fn GetEventTime(event: EventRef) -> f64;
}

/// `keyb`: the keyboard's events.
const KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
const PRESSED: u32 = 5;
const RELEASED: u32 = 6;
/// `HKat`: HudKata's hot keys.
const SIGNATURE: u32 = u32::from_be_bytes(*b"HKat");
/// The virtual keycodes of F14 and F15.
const F14: u32 = 0x6B;
const F15: u32 = 0x71;

thread_local! {
    static HANDLER: Cell<bool> = const { Cell::new(false) };
    static TAKEN: Cell<Option<(Solo, EventHotKeyRef)>> = const { Cell::new(None) };
}

extern "C" fn handle(_: EventHandlerCallRef, event: EventRef, _: *mut c_void) -> OSStatus {
    // SAFETY: the event the system hands the handler, for the call.
    let kind = unsafe { GetEventKind(event) };
    // SAFETY: the same. Its time, seconds since the system started, as an `NSEvent`'s: the tap is
    // timed by when the key moved, not by when the core gets to it (R3.6).
    let time = unsafe { GetEventTime(event) };
    if let Some((key, _)) = TAKEN.get() {
        let at = Duration::try_from_secs_f64(time).unwrap_or_default();
        post(Event::Solo(key, kind == PRESSED, at));
    }
    0
}

/// Takes `key` from the apps, giving back the one taken before; none, gives it back. On the main
/// thread.
pub fn take(key: Option<Solo>) {
    if let Some((_, taken)) = TAKEN.take() {
        // SAFETY: a hot key this registered.
        unsafe { UnregisterEventHotKey(taken) };
    }
    let Some(key) = key else { return };
    // SAFETY: Carbon's calls, on the main thread, each with what it asks for.
    unsafe {
        let target = GetApplicationEventTarget();
        if !HANDLER.get() {
            let types = [
                EventTypeSpec {
                    class: KEYBOARD,
                    kind: PRESSED,
                },
                EventTypeSpec {
                    class: KEYBOARD,
                    kind: RELEASED,
                },
            ];
            let mut out = ptr::null_mut();
            if InstallEventHandler(target, handle, 2, types.as_ptr(), ptr::null_mut(), &mut out)
                == 0
            {
                HANDLER.set(true);
            }
        }
        let code = match key {
            Solo::ScrollLock => F14,
            Solo::Pause => F15,
        };
        let id = EventHotKeyId {
            signature: SIGNATURE,
            id: 1,
        };
        let mut out = ptr::null_mut();
        if RegisterEventHotKey(code, 0, id, target, 0, &mut out) == 0 {
            TAKEN.set(Some((key, out)));
        }
    }
}
