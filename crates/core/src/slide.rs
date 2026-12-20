//! The slide (R4): the edges, where a HUD shows and where it goes out of sight, a slide's clock and
//! easing, and reversing one.
//!
//! Frames are in points, with the origin at the top left and y growing downwards, as Accessibility,
//! ScreenCaptureKit, Win32 and X11 all give them. A slide's place is its progress: 0 just beyond
//! the edge, out of sight, and 1 shown, docked (R4.4).

use std::time::Duration;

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
}

/// The edge a HUD slides from (R4.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Edge {
    /// The top, the default.
    #[default]
    Top,
    /// The bottom.
    Bottom,
    /// The left.
    Left,
    /// The right.
    Right,
}

impl Edge {
    /// Where a window `w` by `h` shows (R4.4): flush with this edge of `area`, centered along it.
    /// `area` is the part of the display the window shows in: below the menu bar, for the top of a
    /// display that has one (R4.2.2).
    pub fn docked(self, w: f64, h: f64, area: Rect) -> Rect {
        let (cx, cy) = (area.x + (area.w - w) / 2.0, area.y + (area.h - h) / 2.0);
        match self {
            Edge::Top => Rect::new(cx, area.y, w, h),
            Edge::Bottom => Rect::new(cx, area.y + area.h - h, w, h),
            Edge::Left => Rect::new(area.x, cy, w, h),
            Edge::Right => Rect::new(area.x + area.w - w, cy, w, h),
        }
    }

    /// Where `shown` starts sliding in from, and ends sliding out: just beyond this edge of `area`,
    /// along the line square to it (R4.2).
    pub fn beyond(self, shown: Rect, area: Rect) -> Rect {
        match self {
            Edge::Top => Rect {
                y: area.y - shown.h,
                ..shown
            },
            Edge::Bottom => Rect {
                y: area.y + area.h,
                ..shown
            },
            Edge::Left => Rect {
                x: area.x - shown.w,
                ..shown
            },
            Edge::Right => Rect {
                x: area.x + area.w,
                ..shown
            },
        }
    }
}

/// Which way a HUD slides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Into view.
    In,
    /// Out of sight.
    Out,
}

impl Direction {
    /// The other way.
    pub fn reversed(self) -> Self {
        match self {
            Direction::In => Direction::Out,
            Direction::Out => Direction::In,
        }
    }

    /// The progress a slide this way ends at.
    pub fn target(self) -> f64 {
        match self {
            Direction::In => 1.0,
            Direction::Out => 0.0,
        }
    }

    /// How far along a slide this way is, at `t` of its time (0 to 1) (R4.3): sliding in eases
    /// out, fast then settling; sliding out eases in. The curves are the system's own `easeOut`
    /// and `easeIn`, as CSS and Core Animation define them (cubic Béziers with the control points
    /// (0, 0), (0.58, 1) and (0.42, 0), (1, 1)), so a slide the compositor runs and the core's
    /// idea of where it is agree.
    pub fn ease(self, t: f64) -> f64 {
        match self {
            Direction::In => bezier(0.0, 0.0, 0.58, 1.0, t),
            Direction::Out => bezier(0.42, 0.0, 1.0, 1.0, t),
        }
    }
}

/// A cubic Bézier timing curve from (0, 0) to (1, 1) through the control points (`x1`, `y1`) and
/// (`x2`, `y2`), at `t`: its y where its x is `t`. With both x in 0–1, x only grows, so halving
/// finds it.
fn bezier(x1: f64, y1: f64, x2: f64, y2: f64, t: f64) -> f64 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let at = |p1: f64, p2: f64, s: f64| {
        let u = 1.0 - s;
        3.0 * u * u * s * p1 + 3.0 * u * s * s * p2 + s * s * s
    };
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..50 {
        let mid = (lo + hi) / 2.0;
        if at(x1, x2, mid) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    at(y1, y2, (lo + hi) / 2.0)
}

/// How long a whole slide takes (R4.3): 200 ms by default, 0 to 1000 ms; 0 shows and hides a HUD at
/// once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlideDuration(Duration);

impl SlideDuration {
    /// The longest a slide can be set to take.
    pub const MAX: Duration = Duration::from_millis(1000);

    /// `d`, if it is no longer than [`Self::MAX`].
    pub fn new(d: Duration) -> Option<Self> {
        (d <= Self::MAX).then_some(Self(d))
    }

    /// The duration.
    pub fn get(self) -> Duration {
        self.0
    }
}

impl Default for SlideDuration {
    fn default() -> Self {
        Self(Duration::from_millis(200))
    }
}

/// One slide, timed from its start (R4.5): where it is follows the easing from the start time
/// alone, so a late frame never slows it down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slide {
    direction: Direction,
    start: Duration,
    length: Duration,
    from: f64,
}

impl Slide {
    /// A whole slide `direction`, from the other end, started at `start` (any clock's time, as long
    /// as every time given to this slide is on that clock).
    pub fn new(direction: Direction, start: Duration, duration: SlideDuration) -> Self {
        Self {
            direction,
            start,
            length: duration.get(),
            from: direction.reversed().target(),
        }
    }

    /// Which way it goes.
    pub fn direction(&self) -> Direction {
        self.direction
    }

    /// Its progress at `now`: 0 beyond the edge, 1 shown.
    pub fn progress(&self, now: Duration) -> f64 {
        let to = self.direction.target();
        if self.length.is_zero() {
            return to;
        }
        let t = now.saturating_sub(self.start).as_secs_f64() / self.length.as_secs_f64();
        match t {
            0.0 => self.from,
            1.0.. => to,
            _ => self.from + (to - self.from) * self.direction.ease(t),
        }
    }

    /// Whether it is over at `now`.
    pub fn finished(&self, now: Duration) -> bool {
        now.saturating_sub(self.start) >= self.length
    }

    /// The window's frame at `now`, from `beyond` (progress 0) to `shown` (progress 1).
    pub fn frame(&self, now: Duration, beyond: Rect, shown: Rect) -> Rect {
        beyond.toward(shown, self.progress(now))
    }

    /// The slide back from where this one is at `now` (R4.6), taking the time a whole slide of
    /// `duration` would take in proportion to the distance left.
    pub fn reverse(&self, now: Duration, duration: SlideDuration) -> Slide {
        let from = self.progress(now);
        let direction = self.direction.reversed();
        let distance = (direction.target() - from).abs();
        Slide {
            direction,
            start: now,
            length: duration.get().mul_f64(distance),
            from,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    const AREA: Rect = Rect::new(0.0, 25.0, 1440.0, 875.0); // below a 25-point menu bar

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn docked_is_flush_and_centered() {
        assert_eq!(
            Edge::Top.docked(600.0, 400.0, AREA),
            Rect::new(420.0, 25.0, 600.0, 400.0)
        );
        assert_eq!(
            Edge::Bottom.docked(600.0, 400.0, AREA),
            Rect::new(420.0, 500.0, 600.0, 400.0)
        );
        assert_eq!(
            Edge::Left.docked(600.0, 400.0, AREA),
            Rect::new(0.0, 262.5, 600.0, 400.0)
        );
        assert_eq!(
            Edge::Right.docked(600.0, 400.0, AREA),
            Rect::new(840.0, 262.5, 600.0, 400.0)
        );
    }

    #[test]
    fn beyond_is_just_past_the_edge_square_to_it() {
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            let shown = edge.docked(600.0, 400.0, AREA);
            let out = edge.beyond(shown, AREA);
            assert_eq!(
                (out.w, out.h),
                (shown.w, shown.h),
                "{edge:?} keeps its size"
            );
            match edge {
                Edge::Top => assert_eq!((out.x, out.y + out.h), (shown.x, AREA.y)),
                Edge::Bottom => assert_eq!((out.x, out.y), (shown.x, AREA.y + AREA.h)),
                Edge::Left => assert_eq!((out.x + out.w, out.y), (AREA.x, shown.y)),
                Edge::Right => assert_eq!((out.x, out.y), (AREA.x + AREA.w, shown.y)),
            }
        }
    }

    #[test]
    fn the_default_edge_is_the_top() {
        assert_eq!(Edge::default(), Edge::Top);
    }

    #[test]
    fn easing_starts_and_ends_at_the_ends() {
        for d in [Direction::In, Direction::Out] {
            assert!(close(d.ease(0.0), 0.0) && close(d.ease(1.0), 1.0), "{d:?}");
            assert!(
                close(d.ease(-1.0), 0.0) && close(d.ease(2.0), 1.0),
                "{d:?} clamps"
            );
        }
    }

    #[test]
    fn sliding_in_eases_out_and_sliding_out_eases_in() {
        for t in [0.1, 0.25, 0.5, 0.75, 0.9] {
            assert!(Direction::In.ease(t) > t, "in at {t} is ahead");
            assert!(Direction::Out.ease(t) < t, "out at {t} is behind");
            // The two curves are each other turned half round.
            assert!((Direction::Out.ease(t) - (1.0 - Direction::In.ease(1.0 - t))).abs() < 1e-9);
        }
    }

    #[test]
    fn easing_only_grows() {
        for d in [Direction::In, Direction::Out] {
            let steps: Vec<f64> = (0..=100).map(|i| d.ease(f64::from(i) / 100.0)).collect();
            assert!(steps.windows(2).all(|w| w[1] >= w[0]), "{d:?}");
        }
    }

    #[test]
    fn ease_out_matches_core_animation_at_its_midpoint() {
        // easeOut (0, 0, 0.58, 1) at x = 0.5: y = 0.68464..., solved apart from this code.
        assert!((Direction::In.ease(0.5) - 0.684_643).abs() < 1e-6);
    }

    #[test]
    fn durations_run_from_0_to_1000_ms_with_200_the_default() {
        assert_eq!(SlideDuration::default().get(), ms(200));
        assert_eq!(
            SlideDuration::new(ms(0)).map(SlideDuration::get),
            Some(ms(0))
        );
        assert_eq!(
            SlideDuration::new(ms(1000)).map(SlideDuration::get),
            Some(ms(1000))
        );
        assert_eq!(SlideDuration::new(ms(1001)), None);
    }

    #[test]
    fn a_slide_follows_the_clock_from_its_start() {
        let slide = Slide::new(Direction::In, ms(1000), SlideDuration::default());
        assert_eq!(slide.direction(), Direction::In);
        assert_eq!(slide.progress(ms(900)), 0.0, "before its start");
        assert_eq!(slide.progress(ms(1000)), 0.0);
        assert!(close(slide.progress(ms(1100)), Direction::In.ease(0.5)));
        assert_eq!(slide.progress(ms(1200)), 1.0);
        assert_eq!(slide.progress(ms(5000)), 1.0, "after its end");
        assert!(!slide.finished(ms(1199)));
        assert!(slide.finished(ms(1200)));
    }

    #[test]
    fn sliding_out_goes_from_shown_to_beyond() {
        let slide = Slide::new(Direction::Out, ms(0), SlideDuration::default());
        assert_eq!(slide.progress(ms(0)), 1.0);
        assert!(close(
            slide.progress(ms(50)),
            1.0 - Direction::Out.ease(0.25)
        ));
        assert_eq!(slide.progress(ms(200)), 0.0);
    }

    #[test]
    fn no_time_shows_and_hides_at_once() {
        let zero = SlideDuration::new(ms(0)).unwrap();
        let slide = Slide::new(Direction::In, ms(500), zero);
        assert_eq!(slide.progress(ms(500)), 1.0);
        assert!(slide.finished(ms(500)));
        assert_eq!(
            Slide::new(Direction::Out, ms(500), zero).progress(ms(500)),
            0.0
        );
    }

    #[test]
    fn the_frame_moves_from_beyond_to_shown_at_its_size() {
        let shown = Edge::Top.docked(600.0, 400.0, AREA);
        let beyond = Edge::Top.beyond(shown, AREA);
        let slide = Slide::new(Direction::In, ms(0), SlideDuration::default());
        assert_eq!(slide.frame(ms(0), beyond, shown), beyond);
        assert_eq!(slide.frame(ms(200), beyond, shown), shown);
        let mid = slide.frame(ms(100), beyond, shown);
        assert_eq!((mid.x, mid.w, mid.h), (shown.x, shown.w, shown.h));
        assert!(beyond.y < mid.y && mid.y < shown.y);
    }

    #[test]
    fn reversing_goes_back_from_where_it_is_in_the_time_left_in_proportion() {
        let full = SlideDuration::default();
        let slide = Slide::new(Direction::In, ms(0), full);
        let at = slide.progress(ms(100));
        let back = slide.reverse(ms(100), full);
        assert_eq!(back.direction(), Direction::Out);
        assert!(close(back.progress(ms(100)), at), "no jump");
        let length = full.get().mul_f64(at);
        assert!(!back.finished(ms(100) + length - ms(1)));
        assert!(back.finished(ms(100) + length));
        assert_eq!(back.progress(ms(100) + length), 0.0);
    }

    #[test]
    fn reversing_a_finished_slide_is_a_whole_slide_back() {
        let full = SlideDuration::default();
        let back = Slide::new(Direction::Out, ms(0), full).reverse(ms(300), full);
        assert_eq!(back.direction(), Direction::In);
        assert_eq!(back.progress(ms(300)), 0.0);
        assert!(!back.finished(ms(499)));
        assert_eq!(back.progress(ms(500)), 1.0);
    }
}
