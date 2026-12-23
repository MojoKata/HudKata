//! The overlay (A1.4) on X11: a window of HudKata's over the display, override-redirect so the
//! window manager leaves it alone, in a 32-bit visual so the compositor shows it clear where nothing
//! is drawn, and with no input shape, so every click passes through it. A picture slides in it as a
//! child window whose background is the window's own pixmap, from Composite (A4.1): each frame moves
//! the child, and the X server does the copying, so a frame costs HudKata one request. The child is
//! clipped to the overlay, so to the display (R4.2.1).
//!
//! A picture that may fade (R9.1) is painted: its child, 32-bit as the overlay is, has for its
//! background a pixmap of HudKata's, which XRender fills from the window's pixmap through a mask of
//! one alpha, so each frame of a fade is one composite and one clear of the child, all on the X
//! server, and the alpha is in the pixels, for any compositor to blend. Being the child's
//! background, it is what the X server draws wherever the child shows, as it moves too.

use hudkata_core::geometry::Rect;
use x11rb::connection::Connection;
use x11rb::protocol::composite::ConnectionExt as _;
use x11rb::protocol::render::{self, ConnectionExt as _, CreatePictureAux, PictOp};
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
    visual: Visualid,
    colormap: u32,
    picture: Option<Picture>,
    /// XRender's formats, asked for the first painted picture.
    formats: Option<crate::picture::Scaler>,
}

/// A picture in the overlay: its window, and the pixmap it shows, freed as it goes if the overlay
/// named it or made it; painted, what fades it.
struct Picture {
    window: Window,
    pixmap: u32,
    owned: bool,
    painted: Option<Painted>,
}

/// A painted picture's XRender pictures: the window's pixmap, and the child's background it fills.
struct Painted {
    from: render::Picture,
    to: render::Picture,
    size: (u16, u16),
}

/// A window's picture, held for a slide to come (the core's `PictureRef`): its pixmap, named through
/// Composite, which follows the window while it stays mapped and the same size, and what showing it
/// needs.
#[derive(Clone, Copy, Debug)]
pub struct Held {
    /// The pixmap.
    pub pixmap: u32,
    /// Its depth.
    pub depth: u8,
    /// Its window's visual.
    pub visual: Visualid,
    /// Its size, in pixels.
    pub size: (u16, u16),
}

/// Holds `top`'s picture: its pixmap named, to show in the overlay until [`release`]d.
pub fn hold(x: &X, top: Window) -> Result<Held, Error> {
    let pixmap = x.conn.generate_id()?;
    x.conn.composite_name_window_pixmap(top, pixmap)?;
    let attrs = x.conn.get_window_attributes(top)?.reply()?;
    let g = x.conn.get_geometry(top)?.reply()?;
    Ok(Held {
        pixmap,
        depth: g.depth,
        visual: attrs.visual,
        size: (g.width, g.height),
    })
}

/// Lets a held picture go.
pub fn release(x: &X, held: Held) -> Result<(), Error> {
    x.conn.free_pixmap(held.pixmap)?;
    x.conn.flush()?;
    Ok(())
}

impl Overlay {
    /// An overlay over `area` (pixels, the screen's top left), not yet shown.
    pub fn new(x: &X, area: Rect) -> Result<Self, Error> {
        let visual = x.argb_visual().ok_or("no 32-bit visual")?;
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
            visual,
            colormap,
            picture: None,
            formats: None,
        })
    }

    /// The part of the screen it covers.
    pub fn area(&self) -> Rect {
        self.area
    }

    /// Where the picture is, while one shows.
    pub fn picture_at(&self, x: &X) -> Option<Rect> {
        let p = self.picture.as_ref()?;
        let g = x.conn.get_geometry(p.window).ok()?.reply().ok()?;
        Some(Rect::new(
            self.area.x + g.x as f64,
            self.area.y + g.y as f64,
            g.width as f64,
            g.height as f64,
        ))
    }

    /// The overlay's window.
    pub fn window(&self) -> Window {
        self.window
    }

    /// Shows `w`'s top-level window's picture at `at` (pixels, the screen's top left), above every
    /// other window. The picture is the window's pixmap as it is now, named through Composite, and
    /// stays as it is while the window goes out of sight.
    pub fn show(&mut self, x: &X, top: Window, at: Rect) -> Result<(), Error> {
        let held = hold(x, top)?;
        self.show_held(x, &held, at)?;
        if let Some(p) = self.picture.as_mut() {
            p.owned = true;
        }
        Ok(())
    }

    /// Shows `held` at `at` (pixels, the screen's top left), above every other window; it stays
    /// the caller's to [`release`].
    pub fn show_held(&mut self, x: &X, held: &Held, at: Rect) -> Result<(), Error> {
        self.hide_picture(x)?;
        let (pixmap, depth) = (held.pixmap, held.depth);
        let colormap = x.conn.generate_id()?;
        x.conn
            .create_colormap(ColormapAlloc::NONE, colormap, x.root, held.visual)?;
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
            held.visual,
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
        self.picture = Some(Picture {
            window,
            pixmap,
            owned: false,
            painted: None,
        });
        Ok(())
    }

    /// Shows `held` at `at` (pixels, the screen's top left), above every other window, painted
    /// with `alpha` (0 clear, 1 whole), to fade ([`Self::set_alpha`]); it stays the caller's to
    /// [`release`]. An error, with no XRender format for it: nothing shows.
    pub fn show_painted(&mut self, x: &X, held: &Held, at: Rect, alpha: f64) -> Result<(), Error> {
        self.hide_picture(x)?;
        if self.formats.is_none() {
            self.formats = Some(crate::picture::Scaler::new(x)?);
        }
        let formats = self.formats.as_ref().expect("asked");
        let format = formats
            .format_of(held.visual)
            .ok_or("no format for its visual")?;
        let size = (at.w as u16, at.h as u16);
        if size.0 == 0 || size.1 == 0 {
            return Err("no size".into());
        }
        let pixmap = x.conn.generate_id()?;
        x.conn
            .create_pixmap(32, pixmap, self.window, size.0, size.1)?;
        let from = x.conn.generate_id()?;
        x.conn
            .render_create_picture(from, held.pixmap, format, &CreatePictureAux::new())?;
        let to = x.conn.generate_id()?;
        x.conn
            .render_create_picture(to, pixmap, formats.argb(), &CreatePictureAux::new())?;
        let painted = Painted { from, to, size };
        painted.paint(x, alpha)?;
        let window = x.conn.generate_id()?;
        x.conn.create_window(
            32,
            window,
            self.window,
            (at.x - self.area.x) as i16,
            (at.y - self.area.y) as i16,
            size.0,
            size.1,
            0,
            WindowClass::INPUT_OUTPUT,
            self.visual,
            &CreateWindowAux::new()
                .background_pixmap(pixmap)
                .border_pixel(0)
                .colormap(self.colormap),
        )?;
        x.conn.map_window(window)?;
        x.conn.map_window(self.window)?;
        x.conn.configure_window(
            self.window,
            &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
        )?;
        x.conn.flush()?;
        self.picture = Some(Picture {
            window,
            pixmap,
            owned: true,
            painted: Some(painted),
        });
        Ok(())
    }

    /// The painted picture with `alpha` (0 clear, 1 whole): one frame of a fade (R9.1). A picture
    /// not painted stays as it is.
    pub fn set_alpha(&self, x: &X, alpha: f64) -> Result<(), Error> {
        if let Some(p) = &self.picture
            && let Some(painted) = &p.painted
        {
            painted.paint(x, alpha)?;
            // The child drawn again from its background, now faded.
            x.conn.clear_area(false, p.window, 0, 0, 0, 0)?;
            x.conn.flush()?;
        }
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
            if let Some(painted) = &p.painted {
                x.conn.render_free_picture(painted.from)?;
                x.conn.render_free_picture(painted.to)?;
            }
            x.conn.destroy_window(p.window)?;
            if p.owned {
                x.conn.free_pixmap(p.pixmap)?;
            }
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

impl Painted {
    /// The window's picture into the background at `alpha`, replacing what was there: XRender's
    /// `Src` through a mask of that one alpha, so the pixels are the window's, premultiplied by it.
    fn paint(&self, x: &X, alpha: f64) -> Result<(), Error> {
        let mask = x.conn.generate_id()?;
        let a = (alpha.clamp(0.0, 1.0) * 65535.0).round() as u16;
        x.conn.render_create_solid_fill(
            mask,
            render::Color {
                red: 0,
                green: 0,
                blue: 0,
                alpha: a,
            },
        )?;
        x.conn.render_composite(
            PictOp::SRC,
            self.from,
            mask,
            self.to,
            0,
            0,
            0,
            0,
            0,
            0,
            self.size.0,
            self.size.1,
        )?;
        x.conn.render_free_picture(mask)?;
        Ok(())
    }
}
