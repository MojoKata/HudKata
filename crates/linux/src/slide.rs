//! A slide on X11 (R4.2, A1.5, A4.1): X11 has no compositor animation to hand it to, so HudKata moves
//! the picture in its overlay each frame itself, the core's [`Slide`] saying where. Out of sight, a
//! window is parked past every display, at the bottom-right corner: KWin lets it go there (A4.1),
//! and what xfwm4 keeps of it on the display is under the HUD window; it stays mapped, so its
//! picture is current when it slides back in; while it's there, it's left out of the taskbar, the
//! pager and the window switcher ([`X::set_listed`]). Where the window manager keeps more of it in
//! view than the HUD window covers (Openbox, Muffin, Marco: the core's
//! [`hudkata_core::places::shows_past_hud_window`]), it's withdrawn instead ([`crate::withdraw`]),
//! and slides back in by a still of it taken as it went. The handover (A1.5): sliding out, the
//! picture shows at the window's frame before the window is parked; sliding in, the window is back
//! at its frame, and drawn there, before the picture goes.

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
    /// A slide in of a window withdrawn: what mapping it back did.
    pub mapped_back: Option<crate::withdraw::MappedBack>,
}

/// Where `w` goes out of sight (R5.2): its corner at the screen's bottom-right corner, so the whole
/// window is past every display; under a window manager that keeps part of a window on the display
/// (xfwm4, Openbox), what it keeps is that corner's, under the HUD window (R5.6), as on the Mac.
pub fn parked(x: &X, _shown: Rect) -> (i32, i32) {
    (x.size.0 as i32, x.size.1 as i32)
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

/// How a window slid out went out of sight (R5.2, A4.1).
pub enum Away {
    /// Parked: moved to the corner, its frame kept there as this, and left out of the taskbar.
    Parked(Option<Rect>),
    /// Withdrawn, the window manager keeping more of it in view than the HUD window covers.
    Withdrawn {
        /// Its frame as the window manager kept it, parked.
        kept: Option<Rect>,
        /// A still of it, taken before it was withdrawn, for its slide in.
        still: crate::overlay::Held,
        /// Whether the window manager let it go within [`crate::withdraw::LET_GO`].
        let_go: bool,
        /// Whether it's in HudKata's save-set.
        saved: bool,
    },
}

/// Slides `w`, shown at `shown`, out of `edge` of `area` (pixels): its picture shown where it is,
/// the window parked, the picture slid past the edge, the overlay taken away. Where the window
/// manager keeps a parked window in view, more of it than the HUD window covers, it's withdrawn, as
/// the core does (R5.2, A4.1), a still of it taken first: at once, where `parked_in_view`, the
/// driver's answer ([`crate::withdraw::parked_in_view`]), says so; else, that answer "move" or none,
/// moved first, then looked at, and withdrawn if it still shows past the HUD window.
#[allow(clippy::too_many_arguments)]
pub fn slide_out(
    x: &X,
    overlay: &mut Overlay,
    w: Window,
    shown: Rect,
    edge: Edge,
    area: Rect,
    duration: SlideDuration,
    parked_in_view: Option<bool>,
) -> Result<(Measured, Away), Error> {
    let top = x.top_level(w).ok_or("no top-level window")?;
    overlay.show(x, top, shown)?;
    sync(x)?;
    let (px, py) = parked(x, shown);
    let displays = crate::driver::displays(x, crate::scale::Scale::ONE);
    let (kept, withdraws) = match parked_in_view {
        Some(true) => (None, true),
        _ => {
            x.move_to(w, px, py)?;
            let kept = crate::withdraw::kept_at(x, w, (px, py));
            let shows =
                kept.is_some_and(|f| hudkata_core::places::shows_past_hud_window(&displays, f));
            (kept, shows)
        }
    };
    let away = if withdraws {
        let still = crate::overlay::hold_still(x, top)?;
        // Not withdrawn, the still goes: nothing would let it go.
        let (let_go, saved) = crate::withdraw::withdraw(x, w, shown).inspect_err(|_| {
            let _ = crate::overlay::release(x, still);
        })?;
        Away::Withdrawn {
            kept,
            still,
            let_go,
            saved,
        }
    } else {
        x.set_listed(w, false)?;
        Away::Parked(kept)
    };
    let m = animate(
        x,
        overlay,
        Direction::Out,
        duration,
        edge.beyond(shown, area),
        shown,
    )?;
    overlay.hide(x)?;
    Ok((m, away))
}

/// Slides `w`, out of sight as `away` says, into `shown` from `edge` of `area`: its picture slid in
/// from past the edge, current as it's mapped where it was parked, or the still taken as it went
/// where it was withdrawn; the window put back at `shown`, or mapped back there (A4.1); the picture
/// taken away once the window is there.
#[allow(clippy::too_many_arguments)]
pub fn slide_in(
    x: &X,
    overlay: &mut Overlay,
    w: Window,
    shown: Rect,
    edge: Edge,
    area: Rect,
    duration: SlideDuration,
    away: &Away,
) -> Result<Measured, Error> {
    let beyond = edge.beyond(shown, area);
    match away {
        Away::Parked(_) => {
            let top = x.top_level(w).ok_or("no top-level window")?;
            overlay.show(x, top, beyond)?;
        }
        Away::Withdrawn { still, .. } => overlay.show_held(x, still, beyond)?,
    }
    let mut m = animate(x, overlay, Direction::In, duration, beyond, shown)?;
    match away {
        Away::Parked(_) => {
            x.move_to(w, shown.x as i32, shown.y as i32)?;
            x.set_listed(w, true)?;
        }
        Away::Withdrawn { .. } => {
            m.mapped_back = Some(crate::withdraw::map_back_stamped(x, w, shown)?);
        }
    }
    let end = Instant::now() + Duration::from_secs(2);
    while Instant::now() < end && x.frame(w) != Some(shown) {
        std::thread::sleep(Duration::from_millis(5));
    }
    // A frame for the compositor to draw it there.
    std::thread::sleep(FRAME);
    overlay.hide(x)?;
    if let Away::Withdrawn { still, .. } = away {
        crate::overlay::release(x, *still)?;
    }
    Ok(m)
}
