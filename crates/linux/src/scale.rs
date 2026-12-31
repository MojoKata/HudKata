//! The desktop's display scale on X11 (R6.6, A4.1): `Xft.dpi` over 96, from the root window's X
//! resources (`RESOURCE_MANAGER`), as KDE, GNOME and Cinnamon set it; none set, 1. One scale for the
//! whole desktop, every display.
//!
//! The driver works in points, as the macOS driver does: the core's sizes (the HUD window's 64 x
//! 108, the rings, the menus) are points, and so are the frames, displays and pointer it hands the
//! core. Everything X measures is pixels, so every measure crosses here, once, at the driver's edge:
//! pixels = points x the scale. At 1 a point is a pixel, and nothing changes.

use hudkata_core::geometry::Rect;
use hudkata_core::places::Display;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};

use crate::x::X;

/// The `Xft.dpi` of a desktop at 1: X's own 96 dots an inch.
pub const BASE_DPI: f64 = 96.0;

/// The largest scale taken: past it, a value is taken as a mistake, and 1 used.
pub const MOST: f64 = 4.0;

/// The desktop's scale: how many pixels a point is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale(f64);

impl Default for Scale {
    fn default() -> Self {
        Self::ONE
    }
}

impl Scale {
    /// A point a pixel.
    pub const ONE: Self = Self(1.0);

    /// `factor` pixels a point. One under 1 (a desktop whose fonts are set smaller, not its windows),
    /// past [`MOST`], or no number at all is 1.
    pub fn new(factor: f64) -> Self {
        if factor.is_finite() && (1.0..=MOST).contains(&factor) {
            Self(factor)
        } else {
            Self::ONE
        }
    }

    /// The scale an `Xft.dpi` of `dpi` sets.
    pub fn of_dpi(dpi: f64) -> Self {
        Self::new(dpi / BASE_DPI)
    }

    /// The scale X resources set (`RESOURCE_MANAGER`'s text, a resource a line, `name: value`): its
    /// `Xft.dpi`, the last one if it is named twice; none, 1.
    pub fn of_resources(text: &str) -> Self {
        text.lines()
            .filter(|l| !l.trim_start().starts_with('!'))
            .filter_map(|l| l.split_once(':'))
            .filter(|(name, _)| name.trim() == "Xft.dpi")
            .filter_map(|(_, value)| value.trim().parse::<f64>().ok())
            .next_back()
            .map_or(Self::ONE, Self::of_dpi)
    }

    /// The scale the desktop sets, read from the root window's X resources now.
    pub fn read(x: &X) -> Self {
        x.conn
            .get_property(
                false,
                x.root,
                AtomEnum::RESOURCE_MANAGER,
                AtomEnum::STRING,
                0,
                u32::MAX / 4,
            )
            .ok()
            .and_then(|c| c.reply().ok())
            .map_or(Self::ONE, |r| {
                Self::of_resources(&String::from_utf8_lossy(&r.value))
            })
    }

    /// How many pixels a point is.
    pub fn factor(self) -> f64 {
        self.0
    }

    /// `px` pixels in points.
    pub fn points(self, px: f64) -> f64 {
        px / self.0
    }

    /// `pt` points in pixels, unrounded.
    pub fn pixels(self, pt: f64) -> f64 {
        pt * self.0
    }

    /// A place on the screen in pixels, in points.
    pub fn point(self, px: (f64, f64)) -> (f64, f64) {
        (self.points(px.0), self.points(px.1))
    }

    /// A rectangle in pixels, in points.
    pub fn rect_points(self, r: Rect) -> Rect {
        Rect::new(
            self.points(r.x),
            self.points(r.y),
            self.points(r.w),
            self.points(r.h),
        )
    }

    /// A rectangle in points, in whole pixels: each of its sides rounded, so one that came from
    /// pixels goes back to the same pixels. At 1, the rectangle itself, as X has always been given
    /// it.
    pub fn rect_pixels(self, r: Rect) -> Rect {
        if self == Self::ONE {
            return r;
        }
        Rect::new(
            self.pixels(r.x).round(),
            self.pixels(r.y).round(),
            self.pixels(r.w).round(),
            self.pixels(r.h).round(),
        )
    }

    /// A panel's corner at `pt` points in pixels, as X takes a window's place: cut toward 0, as
    /// [`crate::panel::Panel`] cuts it, but a hair's rounding error, as `(1092.8 - 620) x 1.25` has,
    /// kept from cutting a whole pixel off. At 1, `pt` itself, for the panel to cut as it always has.
    pub fn corner(self, pt: f64) -> f64 {
        if self == Self::ONE {
            return pt;
        }
        let px = self.pixels(pt);
        (px + px.signum() * 1e-6).trunc()
    }

    /// A canvas's side of `pt` whole points in whole pixels: up, so nothing drawn is cut.
    pub fn side(self, pt: u32) -> u32 {
        (self.pixels(f64::from(pt)) - 1e-6).ceil().max(1.0) as u32
    }

    /// A display as X measures it, in pixels, in points, with this scale.
    pub fn display(self, d: Display) -> Display {
        Display {
            frame: self.rect_points(d.frame),
            usable: self.rect_points(d.usable),
            scale: self.0,
            ..d
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCALES: [f64; 5] = [1.0, 1.25, 1.5, 2.0, 3.0];

    /// R6.6: the scale is `Xft.dpi` over 96, as KDE, GNOME and Cinnamon set it among the X resources.
    #[test]
    fn the_scale_is_xft_dpi_over_96() {
        let kde = "Xcursor.size:\t48\nXcursor.theme:\tbreeze_cursors\nXft.antialias:\t1\nXft.dpi:\t192\nXft.hinting:\t1\n";
        assert_eq!(Scale::of_resources(kde), Scale(2.0));
        assert_eq!(Scale::of_resources("Xft.dpi: 120"), Scale(1.25));
        assert_eq!(Scale::of_resources("Xft.dpi:144\n"), Scale(1.5));
        assert_eq!(Scale::of_resources("Xft.dpi:\t96"), Scale::ONE);
        // Named twice, as an `xrdb -merge` can leave it: the last.
        assert_eq!(
            Scale::of_resources("Xft.dpi: 96\nXft.dpi: 192\n"),
            Scale(2.0)
        );
    }

    /// R6.6: no `Xft.dpi`, or one that says nothing usable, is a scale of 1.
    #[test]
    fn no_xft_dpi_is_a_scale_of_one() {
        assert_eq!(Scale::of_resources(""), Scale::ONE);
        assert_eq!(Scale::of_resources("Xft.antialias:\t1\n"), Scale::ONE);
        assert_eq!(Scale::of_resources("! Xft.dpi: 192\n"), Scale::ONE);
        assert_eq!(Scale::of_resources("Xft.dpi: lots"), Scale::ONE);
        assert_eq!(Scale::of_resources("Xft.dpip: 192"), Scale::ONE);
        assert_eq!(Scale::of_resources("Xft.dpi: 72"), Scale::ONE, "under 1");
        assert_eq!(Scale::of_resources("Xft.dpi: 0"), Scale::ONE);
        assert_eq!(Scale::of_resources("Xft.dpi: 9600"), Scale::ONE, "past 4");
        assert_eq!(Scale::new(f64::NAN), Scale::ONE);
        assert_eq!(Scale::default(), Scale::ONE);
    }

    /// R6.6: pixels are points times the scale, and pixels made points go back to the same pixels.
    #[test]
    fn pixels_are_points_times_the_scale() {
        for s in SCALES.map(Scale::new) {
            for px in [0.0, 1.0, 7.0, 64.0, 1080.0, 1921.0, -300.0] {
                assert!((s.pixels(s.points(px)) - px).abs() < 1e-9, "{px} at {s:?}");
                assert!((s.points(px) * s.factor() - px).abs() < 1e-9);
            }
            let r = Rect::new(1855.0, -217.0, 801.0, 599.0);
            assert_eq!(s.rect_pixels(s.rect_points(r)), r, "at {s:?}");
            assert_eq!(s.point((10.0, 20.0)), (s.points(10.0), s.points(20.0)));
        }
    }

    /// R6.6: at 2, the HUD window's 64 x 108 points are 128 x 216 pixels, a 3840 x 2160 display is
    /// 1920 x 1080 points, and its scale is 2.
    #[test]
    fn at_two_a_point_is_two_pixels() {
        let s = Scale::new(2.0);
        let hud = Rect::new(1856.0, 972.0, 64.0, 108.0);
        assert_eq!(s.rect_pixels(hud), Rect::new(3712.0, 1944.0, 128.0, 216.0));
        let d = s.display(Display {
            key: "DP-1".into(),
            name: "DP-1".into(),
            frame: Rect::new(0.0, 0.0, 3840.0, 2160.0),
            usable: Rect::new(0.0, 0.0, 3840.0, 2088.0),
            scale: 1.0,
        });
        assert_eq!(d.frame, Rect::new(0.0, 0.0, 1920.0, 1080.0));
        assert_eq!(d.usable, Rect::new(0.0, 0.0, 1920.0, 1044.0));
        assert_eq!((d.scale, d.key.as_str()), (2.0, "DP-1"));
    }

    /// R6.6: at 1 nothing changes: a point is a pixel, and a canvas's side its points.
    #[test]
    fn at_one_a_point_is_a_pixel() {
        let s = Scale::ONE;
        let r = Rect::new(12.5, 7.0, 64.0, 108.0);
        assert_eq!(s.rect_points(r), r);
        assert_eq!(s.rect_pixels(r), r, "as X has always been given it");
        assert_eq!(s.corner(12.5), 12.5);
        assert_eq!(s.point((3.5, 4.0)), (3.5, 4.0));
        for pt in [1, 64, 108, 620] {
            assert_eq!(s.side(pt), pt);
        }
    }

    /// R6.6: a canvas's side is its points in whole pixels, rounded up so nothing is cut.
    #[test]
    fn a_canvas_side_is_rounded_up_to_whole_pixels() {
        assert_eq!(Scale::new(2.0).side(64), 128);
        assert_eq!(Scale::new(1.25).side(64), 80);
        assert_eq!(Scale::new(1.25).side(81), 102);
        assert_eq!(Scale::new(1.5).side(1), 2);
        assert_eq!(Scale::new(2.0).side(0), 1, "never none");
    }

    /// R6.6: a panel's corner is its points in whole pixels, cut as X cuts a place, a rounding
    /// error's hair short of a pixel still that pixel, so the HUD window's corner stays the display's.
    #[test]
    fn a_panels_corner_is_whole_pixels() {
        let s = Scale::new(1.25);
        // A 1366-pixel display at 1.25 is 1092.8 points; HUD mode's 620 points from its right edge.
        let left = s.corner(1092.8 - 620.0);
        assert_eq!(left, 591.0);
        assert_eq!(left + f64::from(s.side(620)), 1366.0);
        assert_eq!(s.corner(10.3), 12.0);
        assert_eq!(s.corner(-10.3), -12.0);
        assert_eq!(Scale::new(2.0).corner(928.0), 1856.0);
    }
}
