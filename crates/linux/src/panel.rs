//! HudKata's own windows on X11 (A4.1): override-redirect, so the window manager leaves them alone,
//! in a 32-bit visual, so the compositor shows them clear where nothing is drawn, each showing a
//! [`Canvas`]. One that takes no clicks has no input shape.

use hudkata_core::geometry::Rect;
use x11rb::connection::Connection;
use x11rb::protocol::shape::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{
    ClipOrdering, ColormapAlloc, ConfigureWindowAux, ConnectionExt as _, CreateGCAux,
    CreateWindowAux, EventMask, ImageFormat, StackMode, Window, WindowClass,
};

use crate::draw::Canvas;
use crate::x::{Error, X};

/// A window of HudKata's, and where it is; [`Panel::destroy`] lets it go, with its colormap and
/// graphics context.
pub struct Panel {
    /// Its window.
    pub window: Window,
    /// Its colormap, for its 32-bit visual.
    pub colormap: u32,
    /// Its graphics context, to put pixels with.
    pub gc: u32,
    /// Where it is, in pixels from the screen's top left.
    pub frame: Rect,
}

impl Panel {
    /// A panel at `frame`, not yet shown; `clicks`: whether it takes the mouse's presses.
    pub fn new(x: &X, frame: Rect, clicks: bool) -> Result<Self, Error> {
        let visual = x.argb_visual().ok_or("no 32-bit visual")?;
        let colormap = x.conn.generate_id()?;
        let window = x.conn.generate_id()?;
        let gc = x.conn.generate_id()?;
        x.conn
            .create_colormap(ColormapAlloc::NONE, colormap, x.root, visual)?;
        let events = if clicks {
            EventMask::BUTTON_PRESS
                | EventMask::BUTTON_RELEASE
                | EventMask::POINTER_MOTION
                | EventMask::LEAVE_WINDOW
        } else {
            EventMask::NO_EVENT
        };
        let panel = Self {
            window,
            colormap,
            gc,
            frame,
        };
        let made = (|| -> Result<(), Error> {
            x.conn.create_window(
                32,
                window,
                x.root,
                frame.x as i16,
                frame.y as i16,
                frame.w as u16,
                frame.h as u16,
                0,
                WindowClass::INPUT_OUTPUT,
                visual,
                &CreateWindowAux::new()
                    .override_redirect(1)
                    .background_pixel(0)
                    .border_pixel(0)
                    .colormap(colormap)
                    .event_mask(events),
            )?;
            if !clicks {
                x.conn.shape_rectangles(
                    shape::SO::SET,
                    shape::SK::INPUT,
                    ClipOrdering::UNSORTED,
                    window,
                    0,
                    0,
                    &[],
                )?;
            }
            x.conn.create_gc(gc, window, &CreateGCAux::new())?;
            x.conn.flush()?;
            Ok(())
        })();
        match made {
            Ok(()) => Ok(panel),
            // Failing part way, nothing it made is left.
            Err(e) => {
                panel.destroy(x);
                Err(e)
            }
        }
    }

    /// Takes the mouse's presses only within `rects` (pixels, from its own top left): a frame takes
    /// them on its strips and its tab, and lets the window inside have its own.
    pub fn take_clicks_in(&self, x: &X, rects: &[Rect]) -> Result<(), Error> {
        let r: Vec<x11rb::protocol::xproto::Rectangle> = rects
            .iter()
            .map(|r| x11rb::protocol::xproto::Rectangle {
                x: r.x.round() as i16,
                y: r.y.round() as i16,
                width: r.w.round() as u16,
                height: r.h.round() as u16,
            })
            .collect();
        x.conn.shape_rectangles(
            shape::SO::SET,
            shape::SK::INPUT,
            ClipOrdering::UNSORTED,
            self.window,
            0,
            0,
            &r,
        )?;
        x.conn.flush()?;
        Ok(())
    }

    /// Moves and sizes it to `frame`.
    pub fn place(&mut self, x: &X, frame: Rect) -> Result<(), Error> {
        self.frame = frame;
        x.conn.configure_window(
            self.window,
            &ConfigureWindowAux::new()
                .x(frame.x as i32)
                .y(frame.y as i32)
                .width(frame.w as u32)
                .height(frame.h as u32),
        )?;
        x.conn.flush()?;
        Ok(())
    }

    /// Shows `canvas` in it, above every other window.
    pub fn show(&self, x: &X, canvas: &Canvas) -> Result<(), Error> {
        self.raise(x)?;
        let (w, h) = (canvas.pixmap.width() as u16, canvas.pixmap.height() as u16);
        self.put(x, (w, h), &canvas.bgra())
    }

    /// Puts it on the screen, above every other window, showing what it showed last.
    pub fn raise(&self, x: &X) -> Result<(), Error> {
        x.conn.map_window(self.window)?;
        x.conn.configure_window(
            self.window,
            &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
        )?;
        Ok(())
    }

    /// Draws `data`, `size` pixels as [`Canvas::bgra`] has them, in it as it is: a frame of an
    /// animation, its window already shown.
    pub fn put(&self, x: &X, size: (u16, u16), data: &[u8]) -> Result<(), Error> {
        let (w, h) = size;
        // In bands, each well under the X server's largest request.
        let band = (60_000 / (w as usize * 4)).max(1) as u16;
        let mut y = 0;
        while y < h {
            let rows = band.min(h - y);
            let from = y as usize * w as usize * 4;
            let to = from + rows as usize * w as usize * 4;
            x.conn.put_image(
                ImageFormat::Z_PIXMAP,
                self.window,
                self.gc,
                w,
                rows,
                0,
                y as i16,
                0,
                32,
                &data[from..to],
            )?;
            y += rows;
        }
        x.conn.flush()?;
        Ok(())
    }

    /// Takes it off the screen.
    pub fn hide(&self, x: &X) -> Result<(), Error> {
        x.conn.unmap_window(self.window)?;
        x.conn.flush()?;
        Ok(())
    }

    /// Lets it go: off the screen, its window destroyed, and its graphics context and colormap freed,
    /// which the X server keeps for as long as HudKata is connected otherwise.
    pub fn destroy(self, x: &X) {
        let _ = x.conn.unmap_window(self.window);
        let _ = x.conn.destroy_window(self.window);
        let _ = x.conn.free_gc(self.gc);
        let _ = x.conn.free_colormap(self.colormap);
        let _ = x.conn.flush();
    }
}
