//! The still of a window, with its own shadow, 1:1 (A2.4): ScreenCaptureKit's `SCScreenshotManager`,
//! with a display filter that includes only the window, over its frame and a margin for its shadow,
//! on the system's clear color. ScreenCaptureKit answers later, on a thread of its own; the caller
//! waits for that answer, for a time at most, as a capture that can't be taken never answers.

use std::ptr::NonNull;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::AllocAnyThread;
use objc2::rc::Retained;
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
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
    pub window: CGRect,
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

fn rect(x: f64, y: f64, w: f64, h: f64) -> CGRect {
    CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))
}

fn distance(a: CGRect, b: CGRect) -> f64 {
    (a.origin.x - b.origin.x).abs()
        + (a.origin.y - b.origin.y).abs()
        + (a.size.width - b.size.width).abs()
        + (a.size.height - b.size.height).abs()
}

fn intersects(a: CGRect, b: CGRect) -> bool {
    a.origin.x < b.origin.x + b.size.width
        && b.origin.x < a.origin.x + a.size.width
        && a.origin.y < b.origin.y + b.size.height
        && b.origin.y < a.origin.y + a.size.height
}

/// A still of the window of app `pid` whose frame is nearest `frame` (Accessibility's), with its
/// shadow, at `scale` pixels a point, waiting at most `timeout` for it. Only a window in view can be
/// captured (A2.4).
pub fn still(
    pid: libc::pid_t,
    frame: CGRect,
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
    let window = rect(
        SHADOW_MARGIN,
        SHADOW_MARGIN,
        frame.size.width,
        frame.size.height,
    );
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
    frame: CGRect,
    scale: f64,
    tx: mpsc::Sender<Answer>,
) -> Result<(), StillFailed> {
    // SAFETY (each call below): plain getters and setters of ScreenCaptureKit's objects, on
    // objects it gave or that were made here.
    let windows = unsafe { content.windows() };
    let mine: Vec<Retained<SCWindow>> = windows
        .iter()
        .filter(|w| unsafe {
            w.owningApplication().is_some_and(|a| a.processID() == pid)
                && w.windowLayer() == 0
                && w.isOnScreen()
        })
        .collect();
    let window = mine
        .into_iter()
        .min_by(|a, b| unsafe { distance(a.frame(), frame).total_cmp(&distance(b.frame(), frame)) })
        .ok_or(StillFailed::NoWindow)?;
    let displays = unsafe { content.displays() };
    let display = displays
        .iter()
        .find(|d| intersects(unsafe { d.frame() }, frame))
        .or_else(|| displays.iter().next())
        .ok_or(StillFailed::NoWindow)?;
    let display_frame = unsafe { display.frame() };

    let included = NSArray::from_retained_slice(&[window]);
    let filter = unsafe {
        SCContentFilter::initWithDisplay_includingWindows(
            SCContentFilter::alloc(),
            &display,
            &included,
        )
    };
    let m = SHADOW_MARGIN;
    let area = rect(
        frame.origin.x - m,
        frame.origin.y - m,
        frame.size.width + 2.0 * m,
        frame.size.height + 2.0 * m,
    );
    let config = unsafe { SCStreamConfiguration::new() };
    // The system's constant: a color made for the configuration can be freed before
    // ScreenCaptureKit reads it, and crash it (A2.4).
    // SAFETY: reading a constant CFString CoreGraphics defines.
    let clear = CGColor::constant_color(Some(unsafe { kCGColorClear }))
        .ok_or_else(|| StillFailed::Capture("no clear color".into()))?;
    unsafe {
        config.setSourceRect(rect(
            area.origin.x - display_frame.origin.x,
            area.origin.y - display_frame.origin.y,
            area.size.width,
            area.size.height,
        ));
        config.setWidth((area.size.width * scale).round() as usize);
        config.setHeight((area.size.height * scale).round() as usize);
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
