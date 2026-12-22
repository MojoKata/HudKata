//! A window's picture (R5, A4.1): with a compositing window manager, as KWin is, each top-level
//! window draws into a pixmap of its own (the Composite extension), which can be named and read
//! whether or not other windows cover it.

use x11rb::connection::Connection;
use x11rb::protocol::composite::ConnectionExt as _;
use x11rb::protocol::xproto::{ConnectionExt as _, ImageFormat, Window};

use crate::x::{Error, X};

/// A picture of a window: its size in pixels, and its pixels, 4 bytes each (blue, green, red, then
/// alpha or unused), row by row.
pub struct Picture {
    /// Width and height.
    pub size: (u16, u16),
    /// The pixels.
    pub pixels: Vec<u8>,
    /// Whether its window is opaque (24 bits: its fourth byte is unused, not alpha).
    pub opaque: bool,
}

impl Picture {
    /// Saves it as a PNG at `path`, for a person to look at.
    pub fn save_png(&self, path: &std::path::Path) -> Result<(), Error> {
        let mut data = self.pixels.clone();
        for p in data.as_chunks_mut::<4>().0 {
            p.swap(0, 2);
            if self.opaque {
                p[3] = 255;
            }
        }
        let size =
            tiny_skia::IntSize::from_wh(self.size.0 as u32, self.size.1 as u32).ok_or("no size")?;
        let pixmap = tiny_skia::Pixmap::from_vec(data, size).ok_or("not its size")?;
        pixmap.save_png(path)?;
        Ok(())
    }

    /// How many different colors it has, up to `most`: a blank picture has one.
    pub fn colors(&self, most: usize) -> usize {
        let mut seen = std::collections::HashSet::new();
        for p in self.pixels.as_chunks::<4>().0 {
            seen.insert([p[0], p[1], p[2]]);
            if seen.len() >= most {
                break;
            }
        }
        seen.len()
    }
}

/// What `w` itself shows now, read back from the X server: for the tests, a picture in HudKata's
/// overlay.
pub fn shown(x: &X, w: Window) -> Result<Picture, Error> {
    let g = x.conn.get_geometry(w)?.reply()?;
    let image = x
        .conn
        .get_image(ImageFormat::Z_PIXMAP, w, 0, 0, g.width, g.height, !0)?
        .reply()?;
    Ok(Picture {
        size: (g.width, g.height),
        pixels: image.data,
        opaque: g.depth != 32,
    })
}

/// The picture of `w`'s top-level window (its frame, the window manager's decorations included).
pub fn picture(x: &X, w: Window) -> Result<Picture, Error> {
    let top = x.top_level(w).ok_or("no top-level window")?;
    let pixmap = x.conn.generate_id()?;
    x.conn.composite_name_window_pixmap(top, pixmap)?;
    let g = x.conn.get_geometry(pixmap)?.reply()?;
    let image = x
        .conn
        .get_image(ImageFormat::Z_PIXMAP, pixmap, 0, 0, g.width, g.height, !0)?
        .reply();
    x.conn.free_pixmap(pixmap)?;
    x.conn.flush()?;
    let image = image?;
    Ok(Picture {
        size: (g.width, g.height),
        pixels: image.data,
        opaque: g.depth != 32,
    })
}
