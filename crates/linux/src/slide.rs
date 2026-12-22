//! A slide on X11 (R4.2, A1.5, A4.1): X11 has no compositor animation to hand it to, so HudKata moves
//! the picture in its overlay each frame itself, the core's [`Slide`] saying where. Out of sight, a
//! window is parked past every display: KWin lets it go there (A4.1), and it stays mapped, so its
//! picture is current when it slides back in; while it's there, it's left out of the taskbar, the
//! pager and the window switcher ([`X::set_listed`]). The handover (A1.5): sliding out, the picture shows at
//! the window's frame before the window is parked; sliding in, the window is back at its frame, and
//! drawn there, before the picture goes.

use std::time::{Duration, Instant};

use hudkata_core::geometry::Rect;
use hudkata_core::slide::{Direction, Edge, Slide, SlideDuration};
use x11rb::protocol::xproto::{ConnectionExt as _, Window};

use crate::overlay::Overlay;
use crate::x::{Error, X};

/// A frame's length at 60 Hz, the virtual display's rate: the slide's clock until it follows the
/// display's own refresh.
pub const FRAME: Duration = Duration::from_micros(16_667);

/// What a slide measured.
#[derive(Debug, Default)]
pub struct Measured {
    /// Each frame's time since the one before, in milliseconds.
    pub intervals: Vec<f64>,
    /// Where the picture was at each frame.
    pub positions: Vec<Rect>,
}

/// Where `w` goes out of sight: past the right of every display (the root window's right covers
/// them all), at the height it had.
pub fn parked(x: &X, shown: Rect) -> (i32, i32) {
    (x.size.0 as i32 + 100, shown.y as i32)
}

/// Waits until every request so far has reached the X server.
fn sync(x: &X) -> Result<(), Error> {
    x.conn.get_input_focus()?.reply()?;
    Ok(())
}

fn animate(
    x: &X,
    overlay: &Overlay,
    direction: Direction,
    duration: SlideDuration,
    beyond: Rect,
    shown: Rect,
) -> Result<Measured, Error> {
    let start = Instant::now();
    let slide = Slide::new(direction, Duration::ZERO, duration);
    let mut m = Measured::default();
    let mut last = start;
    let mut next = start;
    loop {
        let now = start.elapsed();
        let at = slide.frame(now, beyond, shown);
        overlay.move_to(x, at)?;
        let t = Instant::now();
        if !m.positions.is_empty() {
            m.intervals.push((t - last).as_secs_f64() * 1000.0);
        }
        last = t;
        m.positions.push(at);
        if slide.finished(now) {
            return Ok(m);
        }
        next += FRAME;
        if let Some(wait) = next.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
    }
}

/// Slides `w`, shown at `shown`, out of `edge` of `area` (pixels): its picture shown where it is,
/// the window parked, the picture slid past the edge, the overlay taken away.
pub fn slide_out(
    x: &X,
    overlay: &mut Overlay,
    w: Window,
    shown: Rect,
    edge: Edge,
    area: Rect,
    duration: SlideDuration,
) -> Result<Measured, Error> {
    let top = x.top_level(w).ok_or("no top-level window")?;
    overlay.show(x, top, shown)?;
    sync(x)?;
    let (px, py) = parked(x, shown);
    x.move_to(w, px, py)?;
    x.set_listed(w, false)?;
    let m = animate(
        x,
        overlay,
        Direction::Out,
        duration,
        edge.beyond(shown, area),
        shown,
    )?;
    overlay.hide(x)?;
    Ok(m)
}

/// Slides `w`, parked, into `shown` from `edge` of `area`: its picture, current as it's mapped,
/// slid in from past the edge; the window put back at `shown`; the picture taken away once the window
/// is there.
pub fn slide_in(
    x: &X,
    overlay: &mut Overlay,
    w: Window,
    shown: Rect,
    edge: Edge,
    area: Rect,
    duration: SlideDuration,
) -> Result<Measured, Error> {
    let top = x.top_level(w).ok_or("no top-level window")?;
    let beyond = edge.beyond(shown, area);
    overlay.show(x, top, beyond)?;
    let m = animate(x, overlay, Direction::In, duration, beyond, shown)?;
    x.move_to(w, shown.x as i32, shown.y as i32)?;
    x.set_listed(w, true)?;
    let end = Instant::now() + Duration::from_secs(2);
    while Instant::now() < end && x.frame(w) != Some(shown) {
        std::thread::sleep(Duration::from_millis(5));
    }
    // A frame for the compositor to draw it there.
    std::thread::sleep(FRAME);
    overlay.hide(x)?;
    Ok(m)
}
