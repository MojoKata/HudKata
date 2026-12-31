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

/// Whether a compositing manager runs on the screen: one owns its `_NET_WM_CM_S<screen>` selection,
/// as EWMH has it (KWin, Muffin, xfwm4 and Marco compositing; Openbox never).
pub fn compositing(x: &X) -> bool {
    let name = format!("_NET_WM_CM_S{}", x.screen);
    let owner = x
        .conn
        .intern_atom(false, name.as_bytes())
        .ok()
        .and_then(|c| c.reply().ok())
        .and_then(|a| x.conn.get_selection_owner(a.atom).ok())
        .and_then(|c| c.reply().ok())
        .map(|r| r.owner);
    owner.is_some_and(|o| o != x11rb::NONE)
}

/// Makes sure `top` draws into a pixmap of its own, for its picture to be named. A compositing
/// manager has every top-level window do so; without one, as under Openbox, none does, so HudKata
/// redirects `top` itself, automatically: the X server goes on drawing it on the screen as before,
/// and into its pixmap too (Composite's `RedirectWindow`, which lasts while HudKata runs). Each
/// window is asked once.
pub fn redirect(x: &X, top: Window) -> Result<(), Error> {
    let mut done = x
        .redirected
        .lock()
        .map_err(|_| "the redirected windows' lock")?;
    if done.contains(&top) || compositing(x) {
        return Ok(());
    }
    x.conn
        .composite_redirect_window(top, x11rb::protocol::composite::Redirect::AUTOMATIC)?
        .check()?;
    done.insert(top);
    Ok(())
}

/// `top` no longer redirected by HudKata, as far as it knows: a frame the window manager destroys
/// as it lets a window go (A4.1), whose id may be another window's later, to be redirected anew.
pub fn forget(x: &X, top: Window) {
    if let Ok(mut done) = x.redirected.lock() {
        done.remove(&top);
    }
}

/// The picture of `w`'s top-level window (its frame, the window manager's decorations included).
pub fn picture(x: &X, w: Window) -> Result<Picture, Error> {
    let top = x.top_level(w).ok_or("no top-level window")?;
    redirect(x, top)?;
    let pixmap = x.conn.generate_id()?;
    x.conn.composite_name_window_pixmap(top, pixmap)?;
    // Read, or not, the pixmap named goes.
    let read = read(x, pixmap);
    x.conn.free_pixmap(pixmap)?;
    x.conn.flush()?;
    read
}

/// What `pixmap` holds, read back from the X server: a held picture's, for the tests.
pub fn read(x: &X, pixmap: u32) -> Result<Picture, Error> {
    let g = x.conn.get_geometry(pixmap)?.reply()?;
    let image = x
        .conn
        .get_image(ImageFormat::Z_PIXMAP, pixmap, 0, 0, g.width, g.height, !0)?
        .reply()?;
    Ok(Picture {
        size: (g.width, g.height),
        pixels: image.data,
        opaque: g.depth != 32,
    })
}

/// The widest a smoothing filter gets, in the source's pixels: a window made smaller than this many
/// times over is smoothed as if made only this much smaller.
const WIDEST: f64 = 8.0;

/// A tent filter for a picture made `k` times its size (below 1, smaller), for XRender's
/// `convolution` filter: its width and height, then its weights, row by row, all 16.16 fixed point,
/// adding up to 1. Each source pixel weighs in by how near it is, within `1 / k` pixels, so a large
/// window made small averages what it covers rather than skipping it; none for `k` of 1 or more,
/// which bilinear filtering does well.
pub fn tent(k: f64) -> Option<Vec<i32>> {
    if !(k > 0.0 && k < 1.0) {
        return None;
    }
    let r = (1.0 / k).min(WIDEST);
    let reach = (r - 1e-9).floor() as i32;
    let row: Vec<f64> = (-reach..=reach)
        .map(|i| 1.0 - f64::from(i).abs() / r)
        .collect();
    let sum: f64 = row.iter().sum();
    let n = row.len();
    let mut out = Vec::with_capacity(2 + n * n);
    out.push((n as i32) << 16);
    out.push((n as i32) << 16);
    let mut total = 0;
    for a in &row {
        for b in &row {
            let w = (a * b / (sum * sum) * 65536.0).round() as i32;
            out.push(w);
            total += w;
        }
    }
    // What rounding left over, to the middle weight, so they add up to 1 exactly.
    out[2 + n * n / 2] += 65536 - total;
    Some(out)
}

/// XRender's picture formats, asked once, to make window pictures smaller on the X server.
pub struct Scaler {
    formats: x11rb::protocol::render::QueryPictFormatsReply,
    argb: x11rb::protocol::render::Pictformat,
}

impl Scaler {
    /// The X server's formats; none without XRender, or with no 32-bit ARGB format.
    pub fn new(x: &X) -> Result<Self, Error> {
        use x11rb::protocol::render::{ConnectionExt as _, PictType};
        let formats = x.conn.render_query_pict_formats()?.reply()?;
        let argb = formats
            .formats
            .iter()
            .find(|f| {
                let d = &f.direct;
                f.type_ == PictType::DIRECT
                    && f.depth == 32
                    && (d.alpha_shift, d.alpha_mask) == (24, 0xff)
                    && (d.red_shift, d.red_mask) == (16, 0xff)
                    && (d.green_shift, d.green_mask) == (8, 0xff)
                    && (d.blue_shift, d.blue_mask) == (0, 0xff)
            })
            .map(|f| f.id)
            .ok_or("no ARGB format")?;
        Ok(Self { formats, argb })
    }

    /// The 32-bit ARGB format.
    pub fn argb(&self) -> x11rb::protocol::render::Pictformat {
        self.argb
    }

    /// The format of a window of `visual`, if the X server has one.
    pub fn format_of(
        &self,
        visual: x11rb::protocol::xproto::Visualid,
    ) -> Option<x11rb::protocol::render::Pictformat> {
        self.formats
            .screens
            .iter()
            .flat_map(|s| s.depths.iter())
            .flat_map(|d| d.visuals.iter())
            .find(|v| v.visual == visual)
            .map(|v| v.format)
    }

    /// The picture in `pixmap` (`size` pixels, a window's of `visual`) made `to` pixels on the X
    /// server, smoothed with a [`tent`] as wide as making it smaller needs, and read back: 32 bits,
    /// premultiplied, its alpha whole where the window has none. Only the smaller picture crosses the
    /// connection.
    pub fn scale(
        &self,
        x: &X,
        pixmap: u32,
        visual: x11rb::protocol::xproto::Visualid,
        size: (u16, u16),
        to: (u16, u16),
    ) -> Result<Picture, Error> {
        use x11rb::protocol::render::{
            ConnectionExt as _, CreatePictureAux, PictOp, Repeat, Transform,
        };
        if size.0 == 0 || size.1 == 0 || to.0 == 0 || to.1 == 0 {
            return Err("no size".into());
        }
        let format = self.format_of(visual).ok_or("no format for its visual")?;
        let (kx, ky) = (
            f64::from(to.0) / f64::from(size.0),
            f64::from(to.1) / f64::from(size.1),
        );
        let fixed = |v: f64| (v * 65536.0).round() as i32;
        let src = x.conn.generate_id()?;
        let out = x.conn.generate_id()?;
        let dst = x.conn.generate_id()?;
        // Its edges padded out, so the filter there doesn't take in clear pixels past them.
        x.conn.render_create_picture(
            src,
            pixmap,
            format,
            &CreatePictureAux::new().repeat(Repeat::PAD),
        )?;
        // Whether the result's pixmap and picture were made, so only what was made is freed.
        let (mut out_made, mut dst_made) = (false, false);
        let made = (|| -> Result<(), Error> {
            // The transform takes the result's points to the source's.
            x.conn.render_set_picture_transform(
                src,
                Transform {
                    matrix11: fixed(1.0 / kx),
                    matrix12: 0,
                    matrix13: 0,
                    matrix21: 0,
                    matrix22: fixed(1.0 / ky),
                    matrix23: 0,
                    matrix31: 0,
                    matrix32: 0,
                    matrix33: fixed(1.0),
                },
            )?;
            let smoothed = tent(kx.min(ky)).is_some_and(|k| {
                x.conn
                    .render_set_picture_filter(src, b"convolution", &k)
                    .ok()
                    .and_then(|c| c.check().ok())
                    .is_some()
            });
            if !smoothed {
                x.conn
                    .render_set_picture_filter(src, b"bilinear", &[])?
                    .check()?;
            }
            x.conn.create_pixmap(32, out, x.root, to.0, to.1)?;
            out_made = true;
            x.conn
                .render_create_picture(dst, out, self.argb, &CreatePictureAux::new())?;
            dst_made = true;
            x.conn.render_composite(
                PictOp::SRC,
                src,
                x11rb::NONE,
                dst,
                0,
                0,
                0,
                0,
                0,
                0,
                to.0,
                to.1,
            )?;
            Ok(())
        })();
        let image = made.and_then(|()| {
            Ok(x.conn
                .get_image(ImageFormat::Z_PIXMAP, out, 0, 0, to.0, to.1, !0)?
                .reply()?)
        });
        let _ = x.conn.render_free_picture(src);
        if dst_made {
            let _ = x.conn.render_free_picture(dst);
        }
        if out_made {
            let _ = x.conn.free_pixmap(out);
        }
        x.conn.flush()?;
        Ok(Picture {
            size: to,
            pixels: image?.data,
            opaque: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn weights(k: &[i32]) -> (usize, Vec<i32>) {
        let n = (k[0] >> 16) as usize;
        assert_eq!(k[1] >> 16, n as i32, "square");
        assert_eq!(k.len(), 2 + n * n);
        (n, k[2..].to_vec())
    }

    /// A4.1, R10.7: the tent adds up to 1, is even about its middle, weighs the middle most, and is
    /// as wide as the picture is made smaller, to a point.
    #[test]
    fn the_tent_is_as_wide_as_the_picture_is_made_smaller() {
        assert_eq!(tent(1.0), None);
        assert_eq!(tent(2.0), None);
        assert_eq!(tent(0.0), None);
        for (k, want) in [
            (0.9, 3),
            (0.6, 3),
            (0.4, 5),
            (0.25, 7),
            (0.2, 9),
            (0.01, 15),
        ] {
            let (n, w) = weights(&tent(k).unwrap());
            assert_eq!(n, want, "{k}");
            assert_eq!(w.iter().sum::<i32>(), 65536, "{k}");
            let rev: Vec<i32> = w.iter().rev().copied().collect();
            assert!(
                w.iter().zip(&rev).all(|(a, b)| (a - b).abs() <= 1),
                "{k}: even"
            );
            assert!(w.iter().all(|v| *v > 0 && *v <= w[n * n / 2]), "{k}");
        }
    }
}
