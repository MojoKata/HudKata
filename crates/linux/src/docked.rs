//! Staying docked (R2.6, A4.1): HudKata hears a window move (`ConfigureNotify`, on the window
//! manager's frame) and puts it back on its edge.

use hudkata_core::geometry::Rect;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{ChangeWindowAttributesAux, ConnectionExt as _, EventMask, Window};

use crate::x::{Error, X};

/// Asks to hear `w`'s top-level window move and resize.
pub fn watch(x: &X, w: Window) -> Result<(), Error> {
    let top = x.top_level(w).ok_or("no top-level window")?;
    x.conn.change_window_attributes(
        top,
        &ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY),
    )?;
    x.conn.flush()?;
    Ok(())
}

/// If `e` says `w` moved off `docked`, puts it back: whether it did.
pub fn keep(x: &X, e: &Event, w: Window, docked: Rect) -> Result<bool, Error> {
    let Event::ConfigureNotify(c) = e else {
        return Ok(false);
    };
    if Some(c.window) != x.top_level(w) {
        return Ok(false);
    }
    match x.frame(w) {
        Some(f) if f.x != docked.x || f.y != docked.y => {
            x.move_to(w, docked.x as i32, docked.y as i32)?;
            Ok(true)
        }
        _ => Ok(false),
    }
}
