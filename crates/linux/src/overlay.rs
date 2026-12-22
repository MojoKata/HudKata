//! The overlay (A1.4) on X11: a window of HudKata's over the display, override-redirect so the
//! window manager leaves it alone, in a 32-bit visual so the compositor shows it clear where nothing
//! is drawn, and with no input shape, so every click passes through it. A picture slides in it as a
//! child window whose background is the window's own pixmap, from Composite (A4.1): each frame moves
//! the child, and the X server does the copying, so a frame costs HudKata one request. The child is
//! clipped to the overlay, so to the display (R4.2.1).

use hudkata_core::geometry::Rect;
use x11rb::connection::Connection;
use x11rb::protocol::composite::ConnectionExt as _;
use x11rb::protocol::shape::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{
    ClipOrdering, ColormapAlloc, ConfigureWindowAux, ConnectionExt as _, CreateWindowAux,
    StackMode, Visualid, Window, WindowClass,
};

use crate::x::{Error, X};

/// The overlay, and the picture showing in it, if one is.
pub struct Overlay {
    window: Window,
    area: Rect,
    picture: Option<Picture>,
}

/// A picture in the overlay: its window, and the pixmap it shows, held until it goes.
struct Picture {
    window: Window,
    pixmap: u32,
}

/// The screen's 32-bit TrueColor visual, for windows that are clear where nothing is drawn.
fn argb_visual(x: &X) -> Option<Visualid> {
    let screen = x.conn.setup().roots.iter().find(|s| s.root == x.root)?;
    screen
        .allowed_depths
        .iter()
        .filter(|d| d.depth == 32)
        .flat_map(|d| d.visuals.iter())
        .find(|v| v.class == x11rb::protocol::xproto::VisualClass::TRUE_COLOR)
        .map(|v| v.visual_id)
}

impl Overlay {
    /// An overlay over `area` (pixels, the screen's top left), not yet shown.
    pub fn new(x: &X, area: Rect) -> Result<Self, Error> {
        let visual = argb_visual(x).ok_or("no 32-bit visual")?;
        let colormap = x.conn.generate_id()?;
        x.conn
            .create_colormap(ColormapAlloc::NONE, colormap, x.root, visual)?;
        let window = x.conn.generate_id()?;
        x.conn.create_window(
            32,
            window,
            x.root,
            area.x as i16,
            area.y as i16,
            area.w as u16,
            area.h as u16,
            0,
            WindowClass::INPUT_OUTPUT,
            visual,
            &CreateWindowAux::new()
                .override_redirect(1)
                .background_pixel(0)
                .border_pixel(0)
                .colormap(colormap),
        )?;
        // No input shape: clicks go to the windows below.
        x.conn.shape_rectangles(
            shape::SO::SET,
            shape::SK::INPUT,
            ClipOrdering::UNSORTED,
            window,
            0,
            0,
            &[],
        )?;
        x.conn.flush()?;
        Ok(Self {
            window,
            area,
            picture: None,
        })
    }

    /// The overlay's window.
    pub fn window(&self) -> Window {
        self.window
    }

    /// Shows `w`'s top-level window's picture at `at` (pixels, the screen's top left), above every
    /// other window. The picture is the window's pixmap as it is now, named through Composite, and
    /// stays as it is while the window goes out of sight.
    pub fn show(&mut self, x: &X, top: Window, at: Rect) -> Result<(), Error> {
        self.hide_picture(x)?;
        let pixmap = x.conn.generate_id()?;
        x.conn.composite_name_window_pixmap(top, pixmap)?;
        let attrs = x.conn.get_window_attributes(top)?.reply()?;
        let depth = x.conn.get_geometry(top)?.reply()?.depth;
        let colormap = x.conn.generate_id()?;
        x.conn
            .create_colormap(ColormapAlloc::NONE, colormap, x.root, attrs.visual)?;
        let window = x.conn.generate_id()?;
        x.conn.create_window(
            depth,
            window,
            self.window,
            (at.x - self.area.x) as i16,
            (at.y - self.area.y) as i16,
            at.w as u16,
            at.h as u16,
            0,
            WindowClass::INPUT_OUTPUT,
            attrs.visual,
            &CreateWindowAux::new()
                .background_pixmap(pixmap)
                .border_pixel(0)
                .colormap(colormap),
        )?;
        x.conn.map_window(window)?;
        x.conn.map_window(self.window)?;
        x.conn.configure_window(
            self.window,
            &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
        )?;
        x.conn.flush()?;
        self.picture = Some(Picture { window, pixmap });
        Ok(())
    }

    /// The picture's window, while one shows.
    pub fn picture_window(&self) -> Option<Window> {
        self.picture.as_ref().map(|p| p.window)
    }

    /// Moves the picture to `at`'s corner (pixels, the screen's top left): one frame of a slide.
    pub fn move_to(&self, x: &X, at: Rect) -> Result<(), Error> {
        if let Some(p) = &self.picture {
            x.conn.configure_window(
                p.window,
                &ConfigureWindowAux::new()
                    .x((at.x - self.area.x).round() as i32)
                    .y((at.y - self.area.y).round() as i32),
            )?;
            x.conn.flush()?;
        }
        Ok(())
    }

    fn hide_picture(&mut self, x: &X) -> Result<(), Error> {
        if let Some(p) = self.picture.take() {
            x.conn.destroy_window(p.window)?;
            x.conn.free_pixmap(p.pixmap)?;
        }
        Ok(())
    }

    /// Takes the picture away, and the overlay off the screen.
    pub fn hide(&mut self, x: &X) -> Result<(), Error> {
        self.hide_picture(x)?;
        x.conn.unmap_window(self.window)?;
        x.conn.flush()?;
        Ok(())
    }

    /// Whether the overlay takes clicks: none, with no input shape.
    pub fn takes_clicks(&self, x: &X) -> Result<bool, Error> {
        let r = x
            .conn
            .shape_get_rectangles(self.window, shape::SK::INPUT)?
            .reply()?;
        Ok(!r.rectangles.is_empty())
    }
}
