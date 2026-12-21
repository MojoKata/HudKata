//! The still of a window, with its own shadow, 1:1 (A2.4): ScreenCaptureKit's `SCScreenshotManager`,
//! with a display filter that includes only the window, over its frame and a margin for its shadow,
//! on the system's clear color. ScreenCaptureKit answers later, on a thread of its own; the caller
//! waits for that answer, for a time at most, as a capture that can't be taken never answers.

use std::ptr::NonNull;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use block2::RcBlock;
use hudkata_core::geometry::{self, Rect};
use objc2::AllocAnyThread;
use objc2::rc::Retained;

use crate::convert;
use objc2_core_foundation::CFRetained;
use objc2_core_graphics::{CGColor, CGImage, kCGColorClear};
use objc2_foundation::{NSArray, NSError};
use objc2_screen_capture_kit::{
    SCContentFilter, SCScreenshotManager, SCShareableContent, SCStreamConfiguration, SCWindow,
};

/// The margin around the window's frame that its shadow falls in, in points.
pub const SHADOW_MARGIN: f64 = 60.0;

/// A picture: a `CGImage`, which can be handed between threads, as Quartz images are immutable.
pub struct Image(pub CFRetained<CGImage>);

// SAFETY: a CGImage can't be changed once made, and Quartz lets any thread read it.
unsafe impl Send for Image {}

impl Image {
    /// Its width, in pixels.
    pub fn width(&self) -> usize {
        CGImage::width(Some(&self.0))
    }

    /// Its height, in pixels.
    pub fn height(&self) -> usize {
        CGImage::height(Some(&self.0))
    }
}

/// A still, and where it came from.
pub struct Still {
    /// The picture: the window and its shadow, on a clear background.
    pub image: Image,
    /// Where the window is in it, in points from its top left.
    pub window: Rect,
    /// How long the capture itself took, from asking `SCScreenshotManager` to its answer: without
    /// finding the window in ScreenCaptureKit's content first.
    pub capture: Duration,
    /// Whether ScreenCaptureKit answered on the main thread (it doesn't: A1.1 asks whether the
    /// answer can be carried back in Rust).
    pub answered_on_main: bool,
}

/// Why there's no still.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StillFailed {
    /// No answer in the time given.
    TimedOut,
    /// No window of the app on screen, or no display.
    NoWindow,
    /// ScreenCaptureKit's error.
    Capture(String),
}

impl std::fmt::Display for StillFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StillFailed::TimedOut => write!(f, "no answer in time"),
            StillFailed::NoWindow => write!(f, "no such window on screen"),
            StillFailed::Capture(e) => write!(f, "ScreenCaptureKit: {e}"),
        }
    }
}

impl std::error::Error for StillFailed {}

type Answer = Result<(Image, Duration, bool), StillFailed>;

fn on_main_thread() -> bool {
    // SAFETY: no arguments; it only asks which thread this is.
    unsafe { libc::pthread_main_np() != 0 }
}

fn failure(error: *mut NSError) -> StillFailed {
    // SAFETY: ScreenCaptureKit hands an NSError, or null, for the call.
    match unsafe { error.as_ref() } {
        Some(e) => StillFailed::Capture(e.localizedDescription().to_string()),
        None => StillFailed::Capture("no picture and no error".into()),
    }
}

/// A still of the window of app `pid` whose frame is nearest `frame` (Accessibility's), with its
/// shadow, at `scale` pixels a point, waiting at most `timeout` for it. Only a window in view can be
/// captured (A2.4).
pub fn still(
    pid: libc::pid_t,
    frame: Rect,
    scale: f64,
    timeout: Duration,
) -> Result<Still, StillFailed> {
    let (tx, rx) = mpsc::channel::<Answer>();
    let shareable = RcBlock::new(
        move |content: *mut SCShareableContent, error: *mut NSError| {
            // SAFETY: ScreenCaptureKit hands the content, or null with an error, for the call.
            let Some(content) = (unsafe { content.as_ref() }) else {
                let _ = tx.send(Err(failure(error)));
                return;
            };
            match capture(content, pid, frame, scale, tx.clone()) {
                Ok(()) => {}
                Err(e) => {
                    let _ = tx.send(Err(e));
                }
            }
        },
    );
    // SAFETY: the block has the handler's signature, and is kept by ScreenCaptureKit until called.
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(
            false, true, &shareable,
        );
    }
    let (image, capture, answered_on_main) = match rx.recv_timeout(timeout) {
        Ok(answer) => answer?,
        Err(_) => return Err(StillFailed::TimedOut),
    };
    let window = Rect::new(SHADOW_MARGIN, SHADOW_MARGIN, frame.w, frame.h);
    Ok(Still {
        image,
        window,
        capture,
        answered_on_main,
    })
}

fn capture(
    content: &SCShareableContent,
    pid: libc::pid_t,
    frame: Rect,
    scale: f64,
    tx: mpsc::Sender<Answer>,
) -> Result<(), StillFailed> {
    // SAFETY (each call below): plain getters and setters of ScreenCaptureKit's objects, on
    // objects it gave or that were made here.
    let windows = unsafe { content.windows() };
    let mut mine: Vec<Retained<SCWindow>> = windows
        .iter()
        .filter(|w| unsafe {
            w.owningApplication().is_some_and(|a| a.processID() == pid)
                && w.windowLayer() == 0
                && w.isOnScreen()
        })
        .collect();
    let frames: Vec<Rect> = mine
        .iter()
        .map(|w| convert::rect(unsafe { w.frame() }))
        .collect();
    let window = mine.swap_remove(geometry::nearest(&frames, frame).ok_or(StillFailed::NoWindow)?);
    let displays: Vec<_> = unsafe { content.displays() }.iter().collect();
    let frames: Vec<Rect> = displays
        .iter()
        .map(|d| convert::rect(unsafe { d.frame() }))
        .collect();
    let on = geometry::display_for(&frames, frame).ok_or(StillFailed::NoWindow)?;
    let (display, display_frame) = (&displays[on], frames[on]);

    let included = NSArray::from_retained_slice(&[window]);
    let filter = unsafe {
        SCContentFilter::initWithDisplay_includingWindows(
            SCContentFilter::alloc(),
            display,
            &included,
        )
    };
    let area = frame.outset(SHADOW_MARGIN);
    let config = unsafe { SCStreamConfiguration::new() };
    // The system's constant: a color made for the configuration can be freed before
    // ScreenCaptureKit reads it, and crash it (A2.4).
    // SAFETY: reading a constant CFString CoreGraphics defines.
    let clear = CGColor::constant_color(Some(unsafe { kCGColorClear }))
        .ok_or_else(|| StillFailed::Capture("no clear color".into()))?;
    unsafe {
        config.setSourceRect(convert::cg(area.offset_from(display_frame)));
        config.setWidth((area.w * scale).round() as usize);
        config.setHeight((area.h * scale).round() as usize);
        config.setBackgroundColor(&clear);
        config.setShowsCursor(false);
    }
    let asked = Instant::now();
    let done = RcBlock::new(move |image: *mut CGImage, error: *mut NSError| {
        let answer = match NonNull::new(image) {
            // SAFETY: the image is valid for the call; retained to keep it.
            Some(image) => Ok((
                Image(unsafe { CFRetained::retain(image) }),
                asked.elapsed(),
                on_main_thread(),
            )),
            None => Err(failure(error)),
        };
        let _ = tx.send(answer);
    });
    // SAFETY: the block has the handler's signature, and is kept by ScreenCaptureKit until called.
    unsafe {
        SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(
            &filter,
            &config,
            Some(&done),
        );
    }
    Ok(())
}
