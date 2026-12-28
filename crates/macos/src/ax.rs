//! Other apps' windows through Accessibility (A2.2), and an observer that tells HudKata a window
//! moved or was resized (A2.8), its notifications delivered on the main run loop.

use std::ffi::c_void;
use std::ptr::{self, NonNull};

use hudkata_core::geometry::Rect;
use objc2_application_services::{AXError, AXObserver, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{
    CFRetained, CFRunLoop, CFString, CFType, CGPoint, CGRect, CGSize, kCFRunLoopDefaultMode,
};

use crate::convert;

/// An Accessibility call that failed, with the call's name and its error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AxFailed {
    /// What was asked.
    pub call: &'static str,
    /// What Accessibility answered.
    pub error: i32,
}

impl std::fmt::Display for AxFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} failed: AXError {}", self.call, self.error)
    }
}

impl std::error::Error for AxFailed {}

pub(crate) fn check(call: &'static str, error: AXError) -> Result<(), AxFailed> {
    if error == AXError::Success {
        Ok(())
    } else {
        Err(AxFailed {
            call,
            error: error.0,
        })
    }
}

/// Whether this process has Accessibility.
pub fn trusted() -> bool {
    // SAFETY: no arguments; it only reads this process's grant.
    unsafe { objc2_application_services::AXIsProcessTrusted() }
}

/// A window of another app.
pub struct Window(CFRetained<AXUIElement>);

impl Window {
    /// The window of app `pid` that has the focus, or the app's main window.
    pub fn focused(pid: libc::pid_t) -> Result<Self, AxFailed> {
        // SAFETY: any pid makes an element; a wrong one only fails the calls made on it.
        let app = unsafe { AXUIElement::new_application(pid) };
        let value =
            attribute(&app, "AXFocusedWindow").or_else(|_| attribute(&app, "AXMainWindow"))?;
        let window = value.downcast::<AXUIElement>().map_err(|_| AxFailed {
            call: "AXFocusedWindow is a window",
            error: 0,
        })?;
        Ok(Self(window))
    }

    /// Its frame.
    pub fn frame(&self) -> Result<Rect, AxFailed> {
        let origin: CGPoint = value(&*attribute(&self.0, "AXPosition")?, AXValueType::CGPoint)?;
        let size: CGSize = value(&*attribute(&self.0, "AXSize")?, AXValueType::CGSize)?;
        Ok(convert::rect(CGRect { origin, size }))
    }

    /// Asks its app to move it, so its top left is at (`x`, `y`).
    pub fn set_position(&self, x: f64, y: f64) -> Result<(), AxFailed> {
        let to = CGPoint::new(x, y);
        // SAFETY: `to` is a CGPoint, as AXValueType::CGPoint says.
        let value = unsafe { AXValue::new(AXValueType::CGPoint, NonNull::from(&to).cast()) }
            .ok_or(AxFailed {
                call: "AXValueCreate",
                error: 0,
            })?;
        let name = CFString::from_static_str("AXPosition");
        // SAFETY: AXPosition takes an AXValue of a CGPoint.
        check("set AXPosition", unsafe {
            self.0.set_attribute_value(&name, &value)
        })
    }

    pub(crate) fn element(&self) -> &AXUIElement {
        &self.0
    }
}

pub(crate) fn attribute(
    element: &AXUIElement,
    name: &'static str,
) -> Result<CFRetained<CFType>, AxFailed> {
    let name_cf = CFString::from_static_str(name);
    let mut out: *const CFType = ptr::null();
    // SAFETY: `out` is a valid place for the value, which the call returns retained.
    let error = unsafe { element.copy_attribute_value(&name_cf, NonNull::from(&mut out)) };
    check(name, error)?;
    let out = NonNull::new(out.cast_mut()).ok_or(AxFailed {
        call: name,
        error: 0,
    })?;
    // SAFETY: a Copy call returns a +1 reference, now ours.
    Ok(unsafe { CFRetained::from_raw(out) })
}

pub(crate) fn value<T: Default>(value: &CFType, kind: AXValueType) -> Result<T, AxFailed> {
    let value = value.downcast_ref::<AXValue>().ok_or(AxFailed {
        call: "an AXValue",
        error: 0,
    })?;
    let mut out = T::default();
    // SAFETY: `kind` is the type whose value `T` holds (CGPoint, CGSize).
    let ok = unsafe { value.value(kind, NonNull::from(&mut out).cast()) };
    if ok {
        Ok(out)
    } else {
        Err(AxFailed {
            call: "AXValueGetValue",
            error: 0,
        })
    }
}

/// Tells HudKata when a window moves or is resized (`kAXMovedNotification`,
/// `kAXResizedNotification`), through its app's Accessibility, on the main run loop (A2.8): so the
/// thread that created it must run that loop (as an app's main thread does) for it to be called.
pub struct Observer {
    observer: CFRetained<AXObserver>,
    // Boxed so its address, given to Accessibility as the callback's refcon, stays put.
    _handler: Box<Handler>,
}

type Handler = Box<dyn FnMut(&str)>;

unsafe extern "C-unwind" fn notified(
    _observer: NonNull<AXObserver>,
    _element: NonNull<AXUIElement>,
    notification: NonNull<CFString>,
    refcon: *mut c_void,
) {
    // SAFETY: refcon is the address of the observer's boxed handler, which outlives the observer's
    // run loop source; the notification is a CFString Accessibility holds for the call.
    let (handler, name) = unsafe { (&mut *refcon.cast::<Handler>(), notification.as_ref()) };
    handler(&name.to_string());
}

impl Observer {
    /// Calls `handler` with the notification's name (`AXMoved`, `AXResized`) each time `window`, of
    /// app `pid`, moves or is resized.
    pub fn new(
        pid: libc::pid_t,
        window: &Window,
        handler: impl FnMut(&str) + 'static,
    ) -> Result<Self, AxFailed> {
        let mut raw: *mut AXObserver = ptr::null_mut();
        // SAFETY: `notified` has AXObserverCallback's signature; `raw` is a valid place for the
        // observer, returned retained.
        check("AXObserverCreate", unsafe {
            AXObserver::create(pid, Some(notified), NonNull::from(&mut raw))
        })?;
        let raw = NonNull::new(raw).ok_or(AxFailed {
            call: "AXObserverCreate",
            error: 0,
        })?;
        // SAFETY: a Create call returns a +1 reference, now ours.
        let observer = unsafe { CFRetained::from_raw(raw) };
        let mut handler: Box<Handler> = Box::new(Box::new(handler));
        let refcon: *mut Handler = &mut *handler;
        for name in ["AXMoved", "AXResized"] {
            let name_cf = CFString::from_static_str(name);
            // SAFETY: refcon points at the boxed handler, kept alive in the returned Observer.
            check("AXObserverAddNotification", unsafe {
                observer.add_notification(window.element(), &name_cf, refcon.cast())
            })?;
        }
        let main = CFRunLoop::main().ok_or(AxFailed {
            call: "CFRunLoopGetMain",
            error: 0,
        })?;
        // SAFETY: the source belongs to the observer, which is kept alive with it.
        let source = unsafe { observer.run_loop_source() };
        // SAFETY: reading a constant CFString CoreFoundation defines.
        main.add_source(Some(&source), unsafe { kCFRunLoopDefaultMode });
        Ok(Self {
            observer,
            _handler: handler,
        })
    }
}

impl Drop for Observer {
    fn drop(&mut self) {
        if let Some(main) = CFRunLoop::main() {
            // SAFETY: the source added in `new`; removed before the handler it calls is freed.
            let source = unsafe { self.observer.run_loop_source() };
            main.remove_source(Some(&source), unsafe { kCFRunLoopDefaultMode });
        }
    }
}

/// Runs the current thread's run loop for at most `seconds`, or until `done` says so, checking it
/// after each source the loop handles.
pub fn run_until(seconds: f64, mut done: impl FnMut() -> bool) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs_f64(seconds);
    while !done() {
        let left = end
            .saturating_duration_since(std::time::Instant::now())
            .as_secs_f64();
        if left <= 0.0 {
            break;
        }
        // SAFETY: reading a constant CFString CoreFoundation defines.
        CFRunLoop::run_in_mode(unsafe { kCFRunLoopDefaultMode }, left.min(0.05), true);
    }
}

/// The frames of `pid`'s children with `role` (the Dock's bar is its AXList); an error if its
/// children, or the frame of one with `role`, can't be read. Asked on the main thread, each call
/// waits half a second at most: an app that doesn't answer mustn't hang HudKata.
pub fn children_frames(pid: libc::pid_t, role: &'static str) -> Result<Vec<Rect>, AxFailed> {
    // SAFETY: any pid makes an element.
    let app = unsafe { AXUIElement::new_application(pid) };
    // SAFETY: a timeout on this element only.
    unsafe { app.set_messaging_timeout(0.5) };
    let children = attribute(&app, "AXChildren")?;
    let Ok(children) = children.downcast::<objc2_core_foundation::CFArray>() else {
        return Err(AxFailed {
            call: "AXChildren",
            error: 0,
        });
    };
    // SAFETY: AXChildren is an array of elements.
    let children: CFRetained<objc2_core_foundation::CFArray<AXUIElement>> =
        unsafe { CFRetained::cast_unchecked(children) };
    let mut out = Vec::new();
    for child in children.iter() {
        let is = attribute(&child, "AXRole")
            .ok()
            .and_then(|r| r.downcast::<CFString>().ok())
            .is_some_and(|r| r.to_string() == role);
        if !is {
            continue;
        }
        let p = attribute(&child, "AXPosition")?;
        let s = attribute(&child, "AXSize")?;
        let origin = value::<CGPoint>(&p, AXValueType::CGPoint)?;
        let size = value::<CGSize>(&s, AXValueType::CGSize)?;
        out.push(convert::rect(CGRect { origin, size }));
    }
    Ok(out)
}

/// Whether `pid` shows an element with `role` named `name` (its AXTitle or AXDescription), anywhere
/// in its windows: looked for breadth first, at most 4000 elements, each call waiting half a second
/// at most. For the end-to-end tests, to click a button once it is there.
pub fn shows(pid: libc::pid_t, role: &str, name: &str) -> bool {
    find(pid, role, name).is_some()
}

/// Where that element is, as [`shows`] finds it: its frame (points, y down), to click it.
pub fn place(pid: libc::pid_t, role: &str, name: &str) -> Option<Rect> {
    let e = find(pid, role, name)?;
    let origin: CGPoint = value(&*attribute(&e, "AXPosition").ok()?, AXValueType::CGPoint).ok()?;
    let size: CGSize = value(&*attribute(&e, "AXSize").ok()?, AXValueType::CGSize).ok()?;
    Some(convert::rect(CGRect { origin, size }))
}

/// The element [`shows`] looks for.
fn find(pid: libc::pid_t, role: &str, name: &str) -> Option<CFRetained<AXUIElement>> {
    let text = |e: &AXUIElement, attr: &'static str| {
        attribute(e, attr)
            .ok()
            .and_then(|v| v.downcast::<CFString>().ok())
            .map(|s| s.to_string())
    };
    // SAFETY: any pid makes an element.
    let app = unsafe { AXUIElement::new_application(pid) };
    // SAFETY: a timeout on this element only.
    unsafe { app.set_messaging_timeout(0.5) };
    let mut queue = std::collections::VecDeque::from([app]);
    let mut seen = 0;
    while let Some(e) = queue.pop_front() {
        seen += 1;
        if seen > 4000 {
            return None;
        }
        if text(&e, "AXRole").as_deref() == Some(role)
            && (text(&e, "AXTitle").as_deref() == Some(name)
                || text(&e, "AXDescription").as_deref() == Some(name))
        {
            return Some(e);
        }
        let Ok(children) = attribute(&e, "AXChildren") else {
            continue;
        };
        let Ok(children) = children.downcast::<objc2_core_foundation::CFArray>() else {
            continue;
        };
        // SAFETY: AXChildren is an array of elements.
        let children: CFRetained<objc2_core_foundation::CFArray<AXUIElement>> =
            unsafe { CFRetained::cast_unchecked(children) };
        queue.extend(children.iter());
    }
    None
}
