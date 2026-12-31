//! Drawing HudKata's own windows on X11 (A4.1): shapes with `tiny-skia`, text with `cosmic-text` in
//! the system's fonts, into a canvas that a [`crate::panel::Panel`] shows. Everything is drawn in
//! points from the canvas's top left, y down, and the canvas has the desktop's scale's pixels a point
//! (R6.6, [`crate::scale`]), so at 2 a shape or a glyph is drawn with twice the pixels, crisp, not a
//! picture at 1 made larger; at 1 a point is a pixel. Angles are as the core's rings have them,
//! counterclockwise from 3 o'clock with y up, so a point at radius `r` and angle `a` from a center
//! `(cx, cy)` is `(cx + r cos a, cy - r sin a)`.

use cosmic_text::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping, SwashCache, Weight};
use hudkata_core::geometry::Rect;
use tiny_skia::{
    FillRule, FilterQuality, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, PixmapPaint,
    Stroke, Transform,
};

use crate::scale::Scale;

/// A color: red, green, blue, and alpha, each 0–255.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    /// From a hex `0xRRGGBB`, opaque.
    pub const fn hex(rgb: u32) -> Self {
        Self((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 255)
    }

    /// Blended toward white by `f` (0 to 1).
    pub fn lighter(self, f: f64) -> Self {
        let l = |c: u8| (c as f64 + (255.0 - c as f64) * f).round() as u8;
        Self(l(self.0), l(self.1), l(self.2), self.3)
    }

    fn paint(self) -> Paint<'static> {
        let mut p = Paint::default();
        p.set_color_rgba8(self.0, self.1, self.2, self.3);
        p.anti_alias = true;
        p
    }
}

/// HUD mode's navy (R10.2).
pub const NAVY: Rgba = Rgba::hex(0x192137);
/// The HUD window's mark's orange.
pub const ORANGE: Rgba = Rgba(255, 140, 26, 255);

/// The fonts, and the glyphs drawn so far: made once, as finding the system's fonts takes a while.
pub struct Fonts {
    system: FontSystem,
    cache: SwashCache,
}

impl Default for Fonts {
    fn default() -> Self {
        Self::new()
    }
}

impl Fonts {
    /// The system's fonts.
    pub fn new() -> Self {
        Self {
            system: FontSystem::new(),
            cache: SwashCache::new(),
        }
    }
}

/// A canvas to draw on, in points, at a scale.
pub struct Canvas {
    /// Its pixels, premultiplied RGBA: its points times its scale.
    pub pixmap: Pixmap,
    /// Its size in points.
    size: (u32, u32),
    scale: Scale,
}

/// The points of an arc round `(cx, cy)` of radius `r`, from angle `a0` to `a1`, a point a degree.
fn arc_points(cx: f64, cy: f64, r: f64, a0: f64, a1: f64) -> Vec<(f32, f32)> {
    let steps = (((a1 - a0).abs().to_degrees()).ceil() as usize).max(2);
    (0..=steps)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f64 / steps as f64;
            ((cx + r * a.cos()) as f32, (cy - r * a.sin()) as f32)
        })
        .collect()
}

/// A ring's sector: between radii `r0` and `r1`, from angle `a0` to `a1`, round `(cx, cy)`.
pub fn sector(cx: f64, cy: f64, r0: f64, r1: f64, a0: f64, a1: f64) -> Option<Path> {
    let mut pb = PathBuilder::new();
    let outer = arc_points(cx, cy, r1, a0, a1);
    let inner = arc_points(cx, cy, r0, a1, a0);
    let (x, y) = outer[0];
    pb.move_to(x, y);
    for (x, y) in outer.iter().skip(1).chain(inner.iter()) {
        pb.line_to(*x, *y);
    }
    pb.close();
    pb.finish()
}

/// A rectangle with corners rounded by `r`; `corners` says which: top left, top right, bottom
/// right, bottom left.
pub fn rounded(x: f64, y: f64, w: f64, h: f64, r: f64, corners: [bool; 4]) -> Option<Path> {
    use std::f64::consts::{FRAC_PI_2, PI};
    let mut pts: Vec<(f32, f32)> = Vec::new();
    let mut corner = |on: bool, cx: f64, cy: f64, a0: f64, px: f64, py: f64| {
        if on {
            pts.extend(arc_points(cx, cy, r, a0, a0 - FRAC_PI_2));
        } else {
            pts.push((px as f32, py as f32));
        }
    };
    corner(corners[0], x + r, y + r, PI, x, y);
    corner(corners[1], x + w - r, y + r, FRAC_PI_2, x + w, y);
    corner(corners[2], x + w - r, y + h - r, 0.0, x + w, y + h);
    corner(corners[3], x + r, y + h - r, -FRAC_PI_2, x, y + h);
    let mut pb = PathBuilder::new();
    pb.move_to(pts[0].0, pts[0].1);
    for (px, py) in &pts[1..] {
        pb.line_to(*px, *py);
    }
    pb.close();
    pb.finish()
}

/// HudKata's mark, about `r` round, centered on `(cx, cy)`: a visor's arc over a window docked to its
/// edge, and a chevron (the Mac's, y down).
pub fn mark(cx: f64, cy: f64, r: f64) -> Option<Path> {
    let a = |d: f64| d.to_radians();
    let mut pb = PathBuilder::new();
    let visor = arc_points(cx, cy + r * 0.1, r, a(20.0), a(160.0));
    pb.move_to(visor[0].0, visor[0].1);
    for (x, y) in &visor[1..] {
        pb.line_to(*x, *y);
    }
    if let Some(body) = rounded(
        cx - r * 0.62,
        cy - r * 0.42,
        r * 1.24,
        r * 0.8,
        r * 0.12,
        [true; 4],
    ) {
        pb.push_path(&body);
    }
    let line = |pb: &mut PathBuilder, pts: &[(f64, f64)]| {
        pb.move_to(pts[0].0 as f32, pts[0].1 as f32);
        for (x, y) in &pts[1..] {
            pb.line_to(*x as f32, *y as f32);
        }
    };
    line(
        &mut pb,
        &[
            (cx - r * 0.62, cy - r * 0.16),
            (cx + r * 0.62, cy - r * 0.16),
        ],
    );
    line(
        &mut pb,
        &[
            (cx - r * 0.3, cy + r * 0.78),
            (cx, cy + r * 0.55),
            (cx + r * 0.3, cy + r * 0.78),
        ],
    );
    pb.finish()
}

impl Canvas {
    /// A clear canvas, `w` by `h` pixels: at a scale of 1, a point a pixel.
    pub fn new(w: u32, h: u32) -> Option<Self> {
        Self::scaled(w, h, Scale::ONE)
    }

    /// A clear canvas, `w` by `h` points, at `scale`: its pixmap is its points times the scale, in
    /// whole pixels ([`Scale::side`]).
    pub fn scaled(w: u32, h: u32, scale: Scale) -> Option<Self> {
        let (w, h) = (w.max(1), h.max(1));
        Some(Self {
            pixmap: Pixmap::new(scale.side(w), scale.side(h))?,
            size: (w, h),
            scale,
        })
    }

    /// Its scale: how many of its pixels a point is.
    pub fn scale(&self) -> Scale {
        self.scale
    }

    /// Its size in points.
    pub fn size(&self) -> (f64, f64) {
        (f64::from(self.size.0), f64::from(self.size.1))
    }

    /// Where it goes on the screen with its top left at `at` (points): in whole pixels, its own size.
    pub fn frame_at(&self, at: (f64, f64)) -> Rect {
        Rect::new(
            self.scale.corner(at.0),
            self.scale.corner(at.1),
            f64::from(self.pixmap.width()),
            f64::from(self.pixmap.height()),
        )
    }

    /// From its points to its pixels.
    pub fn transform(&self) -> Transform {
        let s = self.scale.factor() as f32;
        Transform::from_scale(s, s)
    }

    /// Fills `path` with `color`.
    pub fn fill(&mut self, path: &Path, color: Rgba) {
        let ts = self.transform();
        self.pixmap
            .fill_path(path, &color.paint(), FillRule::EvenOdd, ts, None);
    }

    /// Strokes `path`, `width` points wide, with `color`.
    pub fn stroke(&mut self, path: &Path, color: Rgba, width: f64) {
        let stroke = Stroke {
            width: width as f32,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        let ts = self.transform();
        self.pixmap
            .stroke_path(path, &color.paint(), &stroke, ts, None);
    }

    /// Draws `picture` (its own pixels) made `k` times larger, its top left at `at` (points): an
    /// app's icon, smoothed, from as many of its pixels as the canvas's scale has room for.
    pub fn picture(&mut self, picture: &Pixmap, k: f64, at: (f64, f64)) {
        let paint = PixmapPaint {
            quality: FilterQuality::Bicubic,
            ..PixmapPaint::default()
        };
        let ts = Transform::from_scale(k as f32, k as f32)
            .post_translate(at.0 as f32, at.1 as f32)
            .post_concat(self.transform());
        self.pixmap
            .draw_pixmap(0, 0, picture.as_ref(), &paint, ts, None);
    }

    /// The width `text` takes, `size` points high, bold or not, in points.
    pub fn measure(fonts: &mut Fonts, text: &str, size: f64, bold: bool) -> f64 {
        let buffer = Self::shape(fonts, text, size, bold);
        buffer
            .layout_runs()
            .map(|r| r.line_w as f64)
            .fold(0.0, f64::max)
    }

    fn shape(fonts: &mut Fonts, text: &str, size: f64, bold: bool) -> Buffer {
        let metrics = Metrics::new(size as f32, (size * 1.25) as f32);
        let mut buffer = Buffer::new(&mut fonts.system, metrics);
        let attrs = Attrs::new().family(Family::SansSerif).weight(if bold {
            Weight::BOLD
        } else {
            Weight::NORMAL
        });
        buffer.set_text(text, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut fonts.system, false);
        buffer
    }

    /// Draws `text`, `size` points high, bold or not, in `color`, centered on `(cx, cy)` (points):
    /// shaped at its size in the canvas's pixels, so its glyphs are drawn at the scale, crisp.
    pub fn text(
        &mut self,
        fonts: &mut Fonts,
        text: &str,
        size: f64,
        bold: bool,
        color: Rgba,
        center: (f64, f64),
    ) {
        let s = self.scale;
        let (size, center) = (s.pixels(size), (s.pixels(center.0), s.pixels(center.1)));
        let mut buffer = Self::shape(fonts, text, size, bold);
        let w = buffer
            .layout_runs()
            .map(|r| r.line_w as f64)
            .fold(0.0, f64::max);
        let h = size * 1.25;
        let (ox, oy) = (
            (center.0 - w / 2.0).round() as i32,
            (center.1 - h / 2.0).round() as i32,
        );
        let (cw, ch) = (self.pixmap.width() as i32, self.pixmap.height() as i32);
        let data = self.pixmap.data_mut();
        let ink = cosmic_text::Color::rgba(color.0, color.1, color.2, color.3);
        buffer.draw(&mut fonts.system, &mut fonts.cache, ink, |x, y, w, h, c| {
            let a = c.a() as u32;
            if a == 0 {
                return;
            }
            for dy in 0..h as i32 {
                for dx in 0..w as i32 {
                    let (px, py) = (ox + x + dx, oy + y + dy);
                    if px < 0 || py < 0 || px >= cw || py >= ch {
                        continue;
                    }
                    let i = ((py * cw + px) * 4) as usize;
                    // Premultiplied "over": the glyph's coverage, in its color, on what's there.
                    let src = [
                        c.r() as u32 * a / 255,
                        c.g() as u32 * a / 255,
                        c.b() as u32 * a / 255,
                        a,
                    ];
                    for k in 0..4 {
                        let d = data[i + k] as u32;
                        data[i + k] = (src[k] + d * (255 - a) / 255).min(255) as u8;
                    }
                }
            }
        });
        let _ = &mut buffer;
    }

    /// Its pixels as an X11 32-bit window takes them: premultiplied, blue, green, red, alpha.
    pub fn bgra(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.bgra_into(&mut out);
        out
    }

    /// The same, into `out`, which keeps its room from one frame to the next.
    pub fn bgra_into(&self, out: &mut Vec<u8>) {
        out.clear();
        out.extend_from_slice(self.pixmap.data());
        for p in out.as_chunks_mut::<4>().0 {
            p.swap(0, 2);
        }
    }

    /// The color at `(x, y)`, unpremultiplied: for the tests.
    pub fn at(&self, x: u32, y: u32) -> Option<Rgba> {
        let c = self.pixmap.pixel(x, y)?.demultiply();
        Some(Rgba(c.red(), c.green(), c.blue(), c.alpha()))
    }
}

/// A color darkened toward the night, as a HUD's tab is filled and a taken id is dimmed (R4.9,
/// R10.6): the Mac's `muted`.
pub fn muted(c: Rgba) -> Rgba {
    let mix = |v: u8, dark: f64| (v as f64 * 0.38 + dark * 255.0 * 0.62).round() as u8;
    Rgba(mix(c.0, 0.086), mix(c.1, 0.094), mix(c.2, 0.157), 240)
}

/// A line through `points` with its corners rounded by `r`, open: the frame's line.
pub fn rounded_run(points: &[(f64, f64)], r: f64) -> Option<Path> {
    let mut pb = PathBuilder::new();
    let toward = |from: (f64, f64), to: (f64, f64), by: f64| {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let len = dx.hypot(dy).max(1e-9);
        let k = (by / len).min(0.5);
        (from.0 + dx * k, from.1 + dy * k)
    };
    pb.move_to(points[0].0 as f32, points[0].1 as f32);
    for i in 1..points.len() - 1 {
        let (a, b, c) = (points[i - 1], points[i], points[i + 1]);
        let (p, q) = (toward(b, a, r), toward(b, c, r));
        pb.line_to(p.0 as f32, p.1 as f32);
        pb.quad_to(b.0 as f32, b.1 as f32, q.0 as f32, q.1 as f32);
    }
    let last = points[points.len() - 1];
    pb.line_to(last.0 as f32, last.1 as f32);
    pb.finish()
}

/// A circle round `(cx, cy)` of radius `r`.
pub fn circle(cx: f64, cy: f64, r: f64) -> Option<Path> {
    PathBuilder::from_circle(cx as f32, cy as f32, r as f32)
}

impl Canvas {
    /// Clears `path`'s inside to nothing.
    pub fn clear(&mut self, path: &Path) {
        let p = Paint {
            blend_mode: tiny_skia::BlendMode::Clear,
            anti_alias: true,
            ..Paint::default()
        };
        let ts = self.transform();
        self.pixmap.fill_path(path, &p, FillRule::Winding, ts, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgba = Rgba(230, 20, 20, 255);

    /// R6.6: a canvas at 2 has twice the pixels each way, and its shapes, drawn in points, cover
    /// the same part of it as at 1: a point is two pixels, not a picture at 1 made larger.
    #[test]
    fn a_canvas_at_two_draws_its_points_with_twice_the_pixels() {
        let one = Canvas::new(40, 30).unwrap();
        let mut two = Canvas::scaled(40, 30, Scale::new(2.0)).unwrap();
        assert_eq!((one.pixmap.width(), one.pixmap.height()), (40, 30));
        assert_eq!((two.pixmap.width(), two.pixmap.height()), (80, 60));
        assert_eq!((one.size(), two.size()), ((40.0, 30.0), (40.0, 30.0)));
        // A square from (10, 10) to (20, 20) in points: from (20, 20) to (40, 40) in pixels.
        two.fill(
            &rounded(10.0, 10.0, 10.0, 10.0, 0.0, [false; 4]).unwrap(),
            RED,
        );
        assert_eq!(two.at(21, 21), Some(RED));
        assert_eq!(two.at(39, 39), Some(RED));
        assert_eq!(two.at(41, 41).unwrap().3, 0);
        assert_eq!(two.at(18, 18).unwrap().3, 0);
        // A stroke a point wide is two pixels wide: its edge sharp, not smeared over four.
        let mut line = Canvas::scaled(40, 30, Scale::new(2.0)).unwrap();
        let path = {
            let mut pb = PathBuilder::new();
            pb.move_to(5.0, 15.0);
            pb.line_to(35.0, 15.0);
            pb.finish().unwrap()
        };
        line.stroke(&path, RED, 1.0);
        let covered = (0..60).filter(|y| line.at(40, *y).unwrap().3 > 200).count();
        assert_eq!(covered, 2, "a point's line is two pixels");
    }

    /// R6.6: text at 2 is shaped at twice its size, its glyphs drawn with twice the pixels: it
    /// covers about four times as many.
    #[test]
    fn text_at_two_is_drawn_at_twice_its_size() {
        let mut fonts = Fonts::new();
        let inked = |c: &Canvas| {
            (0..c.pixmap.height())
                .flat_map(|y| (0..c.pixmap.width()).map(move |x| (x, y)))
                .filter(|(x, y)| c.at(*x, *y).is_some_and(|p| p.3 > 128))
                .count()
        };
        let mut one = Canvas::new(60, 30).unwrap();
        one.text(&mut fonts, "HUD 1", 14.0, true, RED, (30.0, 15.0));
        let mut two = Canvas::scaled(60, 30, Scale::new(2.0)).unwrap();
        two.text(&mut fonts, "HUD 1", 14.0, true, RED, (30.0, 15.0));
        let (a, b) = (inked(&one), inked(&two));
        assert!(a > 20, "{a} pixels at 1");
        assert!(b > a * 3 && b < a * 5, "{b} pixels at 2, {a} at 1");
        // Centered on the same point: its middle, in pixels, twice as far from the corner.
        let middle = |c: &Canvas| {
            let xs: Vec<u32> = (0..c.pixmap.height())
                .flat_map(|y| (0..c.pixmap.width()).map(move |x| (x, y)))
                .filter(|(x, y)| c.at(*x, *y).is_some_and(|p| p.3 > 128))
                .map(|(x, _)| x)
                .collect();
            (xs.iter().min().unwrap() + xs.iter().max().unwrap()) as f64 / 2.0
        };
        assert!((middle(&two) - 2.0 * middle(&one)).abs() <= 3.0);
    }

    /// R6.6: a canvas goes on the screen at its top left's points in whole pixels, its own pixels'
    /// size; at 1, where it is in points.
    #[test]
    fn a_canvas_goes_at_its_points_in_pixels() {
        let two = Canvas::scaled(64, 108, Scale::new(2.0)).unwrap();
        assert_eq!(
            two.frame_at((1856.0, 972.0)),
            Rect::new(3712.0, 1944.0, 128.0, 216.0)
        );
        let one = Canvas::new(64, 108).unwrap();
        assert_eq!(
            one.frame_at((1856.0, 972.0)),
            Rect::new(1856.0, 972.0, 64.0, 108.0)
        );
        assert_eq!(one.transform(), Transform::identity());
    }
}
