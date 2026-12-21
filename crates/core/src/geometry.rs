//! Frames, and choosing among them: which window is the one HudKata knew, which display a frame is on.
//!
//! Frames are in points, with the origin at the top left of the main display and y growing
//! downwards, as Accessibility, ScreenCaptureKit, Win32 and X11 all give them.

/// A rectangle, in points, from its top-left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    /// Left.
    pub x: f64,
    /// Top.
    pub y: f64,
    /// Width.
    pub w: f64,
    /// Height.
    pub h: f64,
}

impl Rect {
    /// A rectangle at (`x`, `y`), `w` by `h`.
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    /// The rectangle `t` of the way from `self` to `to`, its size unchanged (R4.2).
    pub fn toward(self, to: Rect, t: f64) -> Rect {
        Rect {
            x: self.x + (to.x - self.x) * t,
            y: self.y + (to.y - self.y) * t,
            ..self
        }
    }

    /// Whether the two share any area: rectangles that only touch don't.
    pub fn intersects(self, other: Rect) -> bool {
        self.x < other.x + other.w
            && other.x < self.x + self.w
            && self.y < other.y + other.h
            && other.y < self.y + self.h
    }

    /// Whether `other` lies wholly inside this one.
    pub fn contains(self, other: Rect) -> bool {
        other.x >= self.x
            && other.y >= self.y
            && other.x + other.w <= self.x + self.w
            && other.y + other.h <= self.y + self.h
    }

    /// The rectangle, measured from `origin`'s top left instead of the main display's: a frame on a
    /// display, in that display's own points.
    pub fn offset_from(self, origin: Rect) -> Rect {
        Rect {
            x: self.x - origin.x,
            y: self.y - origin.y,
            ..self
        }
    }

    /// The rectangle grown by `by` on every side.
    pub fn outset(self, by: f64) -> Rect {
        Rect::new(
            self.x - by,
            self.y - by,
            self.w + 2.0 * by,
            self.h + 2.0 * by,
        )
    }

    /// How far apart two frames are: the differences of their corners and sizes, added. Zero only
    /// for the same frame.
    pub fn distance(self, other: Rect) -> f64 {
        (self.x - other.x).abs()
            + (self.y - other.y).abs()
            + (self.w - other.w).abs()
            + (self.h - other.h).abs()
    }
}

/// Which of `frames` is nearest `to` ([`Rect::distance`]), by its place in them; the first of those
/// as near. None when there are none.
pub fn nearest(frames: &[Rect], to: Rect) -> Option<usize> {
    (0..frames.len()).min_by(|&a, &b| frames[a].distance(to).total_cmp(&frames[b].distance(to)))
}

/// Which of the `displays` a window at `frame` is on, by its place in them: the first it
/// intersects, or else the first display. None when there are none.
pub fn display_for(displays: &[Rect], frame: Rect) -> Option<usize> {
    displays
        .iter()
        .position(|d| d.intersects(frame))
        .or_else(|| (!displays.is_empty()).then_some(0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::props;
    use proptest::prelude::*;

    const MAIN: Rect = Rect::new(0.0, 0.0, 1440.0, 900.0);
    const RIGHT: Rect = Rect::new(1440.0, 0.0, 1920.0, 1080.0);

    #[test]
    fn rectangles_that_only_touch_dont_intersect() {
        assert!(!MAIN.intersects(RIGHT));
        assert!(MAIN.intersects(Rect::new(1439.0, 10.0, 10.0, 10.0)));
        assert!(!MAIN.intersects(Rect::new(10.0, 900.0, 10.0, 10.0)));
    }

    #[test]
    fn a_rectangle_contains_itself_and_what_lies_inside() {
        assert!(MAIN.contains(MAIN));
        assert!(MAIN.contains(Rect::new(10.0, 10.0, 100.0, 100.0)));
        assert!(!MAIN.contains(Rect::new(1400.0, 10.0, 100.0, 100.0)));
        assert!(!MAIN.contains(Rect::new(10.0, -1.0, 100.0, 100.0)));
    }

    #[test]
    fn outset_grows_every_side() {
        assert_eq!(
            Rect::new(100.0, 50.0, 600.0, 400.0).outset(60.0),
            Rect::new(40.0, -10.0, 720.0, 520.0)
        );
    }

    #[test]
    fn offset_from_measures_from_the_other_top_left() {
        let on_right = Rect::new(1500.0, 40.0, 600.0, 400.0).offset_from(RIGHT);
        assert_eq!(on_right, Rect::new(60.0, 40.0, 600.0, 400.0));
    }

    #[test]
    fn distance_adds_the_differences_of_corner_and_size() {
        let a = Rect::new(10.0, 20.0, 300.0, 200.0);
        assert_eq!(a.distance(a), 0.0);
        assert_eq!(
            a.distance(Rect::new(13.0, 16.0, 310.0, 200.0)),
            3.0 + 4.0 + 10.0
        );
    }

    #[test]
    fn the_nearest_frame_wins_and_the_first_of_equals() {
        let to = Rect::new(100.0, 100.0, 600.0, 400.0);
        let frames = [
            Rect::new(0.0, 0.0, 600.0, 400.0),
            Rect::new(102.0, 100.0, 600.0, 400.0),
            Rect::new(98.0, 100.0, 600.0, 400.0),
        ];
        assert_eq!(nearest(&frames, to), Some(1));
        assert_eq!(nearest(&[], to), None);
    }

    #[test]
    fn a_frame_is_on_the_first_display_it_meets_or_else_the_first() {
        let displays = [MAIN, RIGHT];
        assert_eq!(
            display_for(&displays, Rect::new(1500.0, 10.0, 100.0, 100.0)),
            Some(1)
        );
        assert_eq!(
            display_for(&displays, Rect::new(1400.0, 10.0, 100.0, 100.0)),
            Some(0)
        );
        assert_eq!(
            display_for(&displays, Rect::new(-500.0, -500.0, 10.0, 10.0)),
            Some(0)
        );
        assert_eq!(display_for(&[], MAIN), None);
    }

    fn rect() -> impl Strategy<Value = Rect> {
        (
            -3000.0..3000.0f64,
            -3000.0..3000.0f64,
            1.0..3000.0f64,
            1.0..3000.0f64,
        )
            .prop_map(|(x, y, w, h)| Rect::new(x, y, w, h))
    }

    proptest! {
        #![proptest_config(props::config())]

        #[test]
        fn intersecting_goes_both_ways(a in rect(), b in rect()) {
            prop_assert_eq!(a.intersects(b), b.intersects(a));
        }

        #[test]
        fn a_rectangle_meets_what_it_contains(a in rect(), b in rect()) {
            prop_assert!(!a.contains(b) || a.intersects(b));
        }

        #[test]
        fn no_frame_is_nearer_than_the_nearest(frames in prop::collection::vec(rect(), 1..8), to in rect()) {
            let best = nearest(&frames, to).unwrap();
            for f in &frames {
                prop_assert!(frames[best].distance(to) <= f.distance(to));
            }
        }

        #[test]
        fn toward_keeps_the_size_and_ends_at_either_end(a in rect(), b in rect(), t in 0.0..=1.0f64) {
            let r = a.toward(b, t);
            prop_assert_eq!((r.w, r.h), (a.w, a.h));
            prop_assert_eq!(a.toward(b, 0.0), a);
            let end = a.toward(b, 1.0);
            prop_assert!((end.x - b.x).abs() < 1e-9 && (end.y - b.y).abs() < 1e-9);
        }
    }
}
