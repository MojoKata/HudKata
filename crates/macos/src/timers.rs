//! Timers on the main run loop.

use std::cell::RefCell;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_foundation::NSTimer;

thread_local! {
    static KEPT: RefCell<Vec<Retained<NSTimer>>> = const { RefCell::new(Vec::new()) };
}

/// Runs `f` once, `seconds` from now, on the main run loop.
pub fn after(seconds: f64, f: impl Fn() + 'static) {
    let block = RcBlock::new(move |t: std::ptr::NonNull<NSTimer>| {
        f();
        // SAFETY: the timer that fired, valid for the call.
        let t = unsafe { t.as_ref() };
        KEPT.with(|k| k.borrow_mut().retain(|x| !std::ptr::eq(&**x, t)));
    });
    // SAFETY: scheduled on this, the main, thread's run loop, so the block runs here.
    let t =
        unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(seconds, false, &block) };
    KEPT.with(|k| k.borrow_mut().push(t));
}

/// Runs `f` every `seconds`, for as long as HudKata runs.
pub fn every(seconds: f64, f: impl Fn() + 'static) {
    let block = RcBlock::new(move |_t| f());
    // SAFETY: as above.
    let t = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(seconds, true, &block) };
    KEPT.with(|k| k.borrow_mut().push(t));
}
