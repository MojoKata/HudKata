//! Other apps' windows through Accessibility (A2.2), each known by one [`WindowRef`] for as long as
//! HudKata runs; their frames, titles and documents; moving, sizing, raising them; and observers that
//! post their moves, resizes and closing, and their apps' focus moving, as events (A2.8).

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::{self, NonNull};

use hudkata_core::driver::{Event, Pid, Window, WindowRef};
use hudkata_core::geometry::Rect;
use objc2_application_services::{AXObserver, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFRetained, CFRunLoop, CFString, CFType, CGPoint, CGRect, CGSize,
    kCFRunLoopDefaultMode,
};

use crate::ax::{attribute, value};
use crate::{convert, dispatch};

struct Watch {
    observer: CFRetained<AXObserver>,
    app_observed: bool,
}

#[derive(Default)]
struct Registry {
    elements: Vec<(WindowRef, CFRetained<AXUIElement>)>,
    next: u64,
    watches: HashMap<Pid, Watch>,
    watched: HashMap<WindowRef, Pid>,
}

thread_local! {
    static REGISTRY: RefCell<Registry> = RefCell::new(Registry { next: 1, ..Registry::default() });
}

/// The reference for `element`: the one it had, or a new one.
fn reference(element: CFRetained<AXUIElement>) -> WindowRef {
    REGISTRY.with(|r| {
        let mut r = r.borrow_mut();
        let el: &CFType = &element;
        if let Some((w, _)) = r.elements.iter().find(|(_, e)| {
            let e: &CFType = e;
            e == el
        }) {
            return *w;
        }
        let w = WindowRef(r.next);
        r.next += 1;
        r.elements.push((w, element));
        w
    })
}

/// The element for `w`.
fn element(w: WindowRef) -> Option<CFRetained<AXUIElement>> {
    REGISTRY.with(|r| {
        r.borrow()
            .elements
            .iter()
            .find(|(x, _)| *x == w)
            .map(|(_, e)| e.clone())
    })
}

fn app_element(pid: Pid) -> CFRetained<AXUIElement> {
    // SAFETY: any pid makes an element; a wrong one only fails the calls made on it.
    let app = unsafe { AXUIElement::new_application(pid) };
    // An app that hangs mustn't hang HudKata.
    // SAFETY: a timeout on this element only.
    unsafe { app.set_messaging_timeout(0.5) };
    app
}

fn as_element(v: CFRetained<CFType>) -> Option<CFRetained<AXUIElement>> {
    v.downcast::<AXUIElement>().ok()
}

fn string(el: &AXUIElement, name: &'static str) -> Option<String> {
    attribute(el, name)
        .ok()?
        .downcast::<CFString>()
        .ok()
        .map(|s| s.to_string())
}

fn boolean(el: &AXUIElement, name: &'static str) -> Option<bool> {
    attribute(el, name)
        .ok()?
        .downcast::<CFBoolean>()
        .ok()
        .map(|b| b.as_bool())
}

fn frame_of(el: &AXUIElement) -> Option<Rect> {
    let origin: CGPoint = value(&*attribute(el, "AXPosition").ok()?, AXValueType::CGPoint).ok()?;
    let size: CGSize = value(&*attribute(el, "AXSize").ok()?, AXValueType::CGSize).ok()?;
    Some(convert::rect(CGRect { origin, size }))
}

fn pid_of(el: &AXUIElement) -> Option<Pid> {
    let mut pid: Pid = 0;
    // SAFETY: `pid` is a valid place for the answer.
    let e = unsafe { el.pid(NonNull::from(&mut pid)) };
    (e == objc2_application_services::AXError::Success).then_some(pid)
}

/// The app that has the keyboard: a panel can take it without its app being the active one.
pub fn keyboard_app() -> Option<Pid> {
    // SAFETY: the system-wide element, with a short timeout.
    let system = unsafe { AXUIElement::new_system_wide() };
    unsafe { system.set_messaging_timeout(0.2) };
    let app = as_element(attribute(&system, "AXFocusedApplication").ok()?)?;
    pid_of(&app)
}

/// `app`'s focused window, or else its main window.
pub fn focused_window(app: Pid) -> Option<WindowRef> {
    let a = app_element(app);
    let w = attribute(&a, "AXFocusedWindow")
        .or_else(|_| attribute(&a, "AXMainWindow"))
        .ok()?;
    as_element(w).map(reference)
}

/// `app`'s windows, as Accessibility lists them: on the Space the user is on.
pub fn windows(app: Pid) -> Vec<WindowRef> {
    let a = app_element(app);
    let Ok(list) = attribute(&a, "AXWindows") else {
        return Vec::new();
    };
    let Ok(list) = list.downcast::<CFArray>() else {
        return Vec::new();
    };
    // SAFETY: AXWindows is an array of elements.
    let list: CFRetained<CFArray<AXUIElement>> = unsafe { CFRetained::cast_unchecked(list) };
    list.iter().map(reference).collect()
}

/// Whether one of `app`'s windows on the display at `display` (its middle there) is in full screen,
/// on a Space of its own, as Accessibility says (`AXFullScreen`, R6.4): the app's own word, never a
/// frame's size, so an app that fills the display some other way isn't.
pub fn full_screen_on(app: Pid, display: Rect) -> bool {
    windows(app).into_iter().any(|w| {
        element(w).is_some_and(|el| {
            boolean(&el, "AXFullScreen") == Some(true)
                && frame_of(&el).is_some_and(|f| {
                    let (x, y) = (f.x + f.w / 2.0, f.y + f.h / 2.0);
                    x >= display.x
                        && x < display.x + display.w
                        && y >= display.y
                        && y < display.y + display.h
                })
        })
    })
}

/// What `w` is now; none, it has gone.
pub fn window(w: WindowRef) -> Option<Window> {
    let el = element(w)?;
    let frame = frame_of(&el)?;
    Some(Window {
        app: pid_of(&el)?,
        frame,
        title: string(&el, "AXTitle").unwrap_or_default(),
        document: string(&el, "AXDocument"),
        minimized: boolean(&el, "AXMinimized").unwrap_or(false),
        secondary: false,
    })
}

/// Moves `w`.
pub fn set_position(w: WindowRef, x: f64, y: f64) {
    let Some(el) = element(w) else { return };
    let p = CGPoint::new(x, y);
    // SAFETY: a CGPoint, as AXValueType::CGPoint says.
    let Some(v) = (unsafe { AXValue::new(AXValueType::CGPoint, NonNull::from(&p).cast()) }) else {
        return;
    };
    // SAFETY: AXPosition takes an AXValue of a CGPoint.
    unsafe { el.set_attribute_value(&CFString::from_static_str("AXPosition"), &v) };
}

/// Sizes `w`.
pub fn set_size(w: WindowRef, width: f64, height: f64) {
    let Some(el) = element(w) else { return };
    let s = CGSize::new(width, height);
    // SAFETY: a CGSize, as AXValueType::CGSize says.
    let Some(v) = (unsafe { AXValue::new(AXValueType::CGSize, NonNull::from(&s).cast()) }) else {
        return;
    };
    // SAFETY: AXSize takes an AXValue of a CGSize.
    unsafe { el.set_attribute_value(&CFString::from_static_str("AXSize"), &v) };
}

/// Minimizes `w` or not.
pub fn set_minimized(w: WindowRef, on: bool) {
    let Some(el) = element(w) else { return };
    // SAFETY: AXMinimized takes a CFBoolean.
    unsafe {
        el.set_attribute_value(
            &CFString::from_static_str("AXMinimized"),
            CFBoolean::new(on),
        )
    };
}

/// Brings `w` to the front of its app's windows.
pub fn raise(w: WindowRef) {
    let Some(el) = element(w) else { return };
    // SAFETY: AXRaise is a window's action.
    unsafe { el.perform_action(&CFString::from_static_str("AXRaise")) };
}

/// Whether `app` is hidden, as Accessibility has it.
pub fn app_hidden(app: Pid) -> bool {
    boolean(&app_element(app), "AXHidden").unwrap_or(false)
}

/// Hides `app` or shows it, through Accessibility, which plays no animation.
pub fn set_app_hidden(app: Pid, on: bool) {
    let a = app_element(app);
    // SAFETY: AXHidden takes a CFBoolean.
    unsafe { a.set_attribute_value(&CFString::from_static_str("AXHidden"), CFBoolean::new(on)) };
}

unsafe extern "C-unwind" fn notified(
    _observer: NonNull<AXObserver>,
    _element: NonNull<AXUIElement>,
    notification: NonNull<CFString>,
    refcon: *mut c_void,
) {
    // SAFETY: the notification is a CFString Accessibility holds for the call.
    let name = unsafe { notification.as_ref() }.to_string();
    let w = WindowRef(refcon as u64);
    let event = match name.as_str() {
        "AXMoved" => Event::Moved(w),
        "AXResized" => Event::Resized(w),
        "AXUIElementDestroyed" => Event::Closed(w),
        // The app's own notifications carry its pid as their refcon's high bit set.
        _ => Event::FocusMoved((refcon as u64 & 0x7fff_ffff) as Pid),
    };
    dispatch::post(event);
}

const APP_FLAG: u64 = 1 << 62;

/// Tells HudKata of `w` moving, resizing and closing, and of its app's focus moving (R2.6, R4.7).
pub fn watch(w: WindowRef) {
    let Some(el) = element(w) else { return };
    let Some(pid) = pid_of(&el) else { return };
    REGISTRY.with(|r| {
        let mut r = r.borrow_mut();
        if let std::collections::hash_map::Entry::Vacant(slot) = r.watches.entry(pid) {
            let mut raw: *mut AXObserver = ptr::null_mut();
            // SAFETY: `notified` has AXObserverCallback's signature; `raw` is a valid place.
            let e = unsafe { AXObserver::create(pid, Some(notified), NonNull::from(&mut raw)) };
            let Some(raw) =
                NonNull::new(raw).filter(|_| e == objc2_application_services::AXError::Success)
            else {
                return;
            };
            // SAFETY: a Create call returns a +1 reference.
            let observer = unsafe { CFRetained::from_raw(raw) };
            if let Some(main) = CFRunLoop::main() {
                // SAFETY: the observer's source, on the main run loop, kept with it.
                let source = unsafe { observer.run_loop_source() };
                main.add_source(Some(&source), unsafe { kCFRunLoopDefaultMode });
            }
            slot.insert(Watch {
                observer,
                app_observed: false,
            });
        }
        let watch = r.watches.get_mut(&pid).expect("just made");
        for name in ["AXMoved", "AXResized", "AXUIElementDestroyed"] {
            // SAFETY: the refcon is the window's reference, a number.
            unsafe {
                watch.observer.add_notification(
                    &el,
                    &CFString::from_static_str(name),
                    w.0 as *mut c_void,
                )
            };
        }
        if !watch.app_observed {
            let app = app_element(pid);
            for name in [
                "AXFocusedWindowChanged",
                "AXApplicationActivated",
                "AXApplicationDeactivated",
            ] {
                let refcon = (APP_FLAG | pid as u64) as *mut c_void;
                // SAFETY: the refcon is the app's pid, flagged.
                unsafe {
                    watch
                        .observer
                        .add_notification(&app, &CFString::from_static_str(name), refcon)
                };
            }
            watch.app_observed = true;
        }
        r.watched.insert(w, pid);
    });
}

/// Stops telling HudKata of `w`.
pub fn unwatch(w: WindowRef) {
    let Some(el) = element(w) else { return };
    REGISTRY.with(|r| {
        let mut r = r.borrow_mut();
        let Some(pid) = r.watched.remove(&w) else {
            return;
        };
        if let Some(watch) = r.watches.get(&pid) {
            for name in ["AXMoved", "AXResized", "AXUIElementDestroyed"] {
                // SAFETY: removing what `watch` added.
                unsafe {
                    watch
                        .observer
                        .remove_notification(&el, &CFString::from_static_str(name))
                };
            }
        }
        if !r.watched.values().any(|p| *p == pid)
            && let Some(watch) = r.watches.remove(&pid)
            && let Some(main) = CFRunLoop::main()
        {
            // SAFETY: the source added in `watch`, removed with its observer.
            let source = unsafe { watch.observer.run_loop_source() };
            main.remove_source(Some(&source), unsafe { kCFRunLoopDefaultMode });
        }
    });
}

/// Closes `w` as a person would, by its close button (the end-to-end tests).
pub fn close(w: WindowRef) -> bool {
    let Some(el) = element(w) else { return false };
    let Some(button) = attribute(&el, "AXCloseButton").ok().and_then(as_element) else {
        return false;
    };
    // SAFETY: AXPress is a button's action.
    let e = unsafe { button.perform_action(&CFString::from_static_str("AXPress")) };
    e == objc2_application_services::AXError::Success
}
