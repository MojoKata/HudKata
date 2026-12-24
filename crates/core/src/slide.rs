//! The slide (R4): the edges, where a HUD shows and where it goes out of sight, a slide's clock and
//! easing, and reversing one.
//!
//! Frames are [`Rect`]s. A slide's place is its progress: 0 just beyond the edge, out of sight, and 1
//! shown, docked (R4.4).

use std::time::Duration;

use crate::geometry::Rect;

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
    /// Every edge, in the order HUD mode's menu lists them (R10.3).
    pub const ALL: [Edge; 4] = [Edge::Left, Edge::Top, Edge::Right, Edge::Bottom];

    /// Its name, as kept (R1.4) and shown: "top", "bottom", "left" or "right".
    pub fn name(self) -> &'static str {
        match self {
            Edge::Top => "top",
            Edge::Bottom => "bottom",
            Edge::Left => "left",
            Edge::Right => "right",
        }
    }

    /// The edge `name` names; none if it names none.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|e| e.name() == name)
    }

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

/// A way a HUD slides (R5.1), best first: a picture of its window in HudKata's overlay, live or
/// still. Moving the window itself, R5.1's first way, comes with the platforms whose compositor
/// does it (A4.2); macOS has only a still (A2.2), Linux on X11 both (A4.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Way {
    /// A live picture: the window as it is now, kept up to date by the system (R5.4).
    Live,
    /// A still picture: the window as it was when it last slid out (R5.4).
    Still,
}

impl Way {
    /// Every way, best first.
    pub const ALL: [Way; 2] = [Way::Live, Way::Still];

    /// Its name, as kept: "live" or "still".
    pub fn name(self) -> &'static str {
        match self {
            Way::Live => "live",
            Way::Still => "still",
        }
    }

    /// The way `name` names; none if it names none.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|w| w.name() == name)
    }

    /// The way a HUD slides (R5.1, R5.5): the first of `ways` (the platform's, best first) that is
    /// no better than `chosen`, the user's choice; none chosen, the best. None at all, and it shows
    /// and hides at once.
    pub fn pick(chosen: Option<Way>, ways: &[Way]) -> Option<Way> {
        ways.iter()
            .copied()
            .find(|&w| chosen.is_none_or(|c| w >= c))
    }
}

/// How long a HUD's fade takes under reduced motion (R9.1), in or out, where its window is, whatever
/// its slide's duration (R4.3); a slide set to take no time still shows and hides it at once.
pub const FADE: Duration = Duration::from_millis(100);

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

    /// How long it takes, from its start.
    pub fn length(&self) -> Duration {
        self.length
    }

    /// How long it has still to go at `now`.
    pub fn left(&self, now: Duration) -> Duration {
        (self.start + self.length).saturating_sub(now)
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

    /// R5.1, R5.5: a HUD slides the best way its platform has, or, chosen, the best no better than
    /// the user's choice; with none, at once.
    #[test]
    fn the_way_is_the_best_the_platform_has_no_better_than_the_one_chosen() {
        let linux = [Way::Live, Way::Still];
        let mac = [Way::Still];
        assert_eq!(Way::pick(None, &linux), Some(Way::Live));
        assert_eq!(Way::pick(Some(Way::Live), &linux), Some(Way::Live));
        assert_eq!(Way::pick(Some(Way::Still), &linux), Some(Way::Still));
        // A live picture asked where there is none: the still, the next one down.
        assert_eq!(Way::pick(Some(Way::Live), &mac), Some(Way::Still));
        assert_eq!(Way::pick(None, &mac), Some(Way::Still));
        // A still asked where there is only a live picture: none further down, at once.
        assert_eq!(Way::pick(Some(Way::Still), &[Way::Live]), None);
        assert_eq!(Way::pick(None, &[]), None);
    }

    /// R5.5: a way reads back from its name, as kept; an unknown name is none.
    #[test]
    fn a_way_reads_back_from_its_name() {
        for w in Way::ALL {
            assert_eq!(Way::from_name(w.name()), Some(w));
        }
        assert_eq!(Way::from_name("move"), None);
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    /// R4.4: a HUD shows flush with its edge, centered along it, at its own size.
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

    /// R4.2: a slide runs from just beyond the edge, square to it.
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

    /// R4.1: the top edge by default.
    #[test]
    fn edges_read_back_by_name() {
        for e in Edge::ALL {
            assert_eq!(Edge::from_name(e.name()), Some(e));
        }
        assert_eq!(Edge::from_name("middle"), None);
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

    /// R4.3: sliding in eases out; sliding out eases in.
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

    /// R4.3: 200 ms by default, 0 to 1000 ms.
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

    /// R4.5: a slide's place follows the easing from its start time alone.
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

    /// R4.2: sliding out goes back the way it came.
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

    /// R4.3: 0 ms shows and hides a HUD at once.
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

    /// R4.2: the window moves straight, and doesn't change size on the way.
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

    /// R4.6: reversing goes back from where it is, in the time left in proportion.
    #[test]
    fn reversing_goes_back_from_where_it_is_in_the_time_left_in_proportion() {
        let full = SlideDuration::default();
        let slide = Slide::new(Direction::In, ms(0), full);
        let at = slide.progress(ms(100));
        let back = slide.reverse(ms(100), full);
        assert_eq!(back.direction(), Direction::Out);
        assert!(close(back.progress(ms(100)), at), "no jump");
        let length = full.get().mul_f64(at);
        assert_eq!(back.length(), length);
        assert_eq!(back.left(ms(100)), length);
        assert_eq!(back.left(ms(100) + length + ms(5)), Duration::ZERO);
        assert!(!back.finished(ms(100) + length - ms(1)));
        assert!(back.finished(ms(100) + length));
        assert_eq!(back.progress(ms(100) + length), 0.0);
    }

    /// R4.6: reversing at the end takes a whole slide.
    #[test]
    fn reversing_a_finished_slide_is_a_whole_slide_back() {
        let full = SlideDuration::default();
        let back = Slide::new(Direction::Out, ms(0), full).reverse(ms(300), full);
        assert_eq!(back.direction(), Direction::In);
        assert_eq!(back.progress(ms(300)), 0.0);
        assert!(!back.finished(ms(499)));
        assert_eq!(back.progress(ms(500)), 1.0);
    }

    mod props {
        use super::*;
        use crate::props;
        use proptest::prelude::*;

        fn direction() -> impl Strategy<Value = Direction> {
            prop_oneof![Just(Direction::In), Just(Direction::Out)]
        }

        fn edge() -> impl Strategy<Value = Edge> {
            prop_oneof![
                Just(Edge::Top),
                Just(Edge::Bottom),
                Just(Edge::Left),
                Just(Edge::Right)
            ]
        }

        fn duration() -> impl Strategy<Value = SlideDuration> {
            (0..=1000u64).prop_map(|n| SlideDuration::new(ms(n)).unwrap())
        }

        proptest! {
            #![proptest_config(props::config())]

            #[test]
            fn progress_stays_between_the_ends(
                d in direction(), start in 0..10_000u64, length in duration(), now in 0..20_000u64,
            ) {
                let p = Slide::new(d, ms(start), length).progress(ms(now));
                prop_assert!((0.0..=1.0).contains(&p), "{p}");
            }

            /// R4.5: a later frame is never further back.
            #[test]
            fn progress_only_moves_toward_the_end(
                d in direction(), length in duration(), a in 0..1500u64, b in 0..1500u64,
            ) {
                let slide = Slide::new(d, ms(0), length);
                let (early, late) = (slide.progress(ms(a.min(b))), slide.progress(ms(a.max(b))));
                match d {
                    Direction::In => prop_assert!(late >= early),
                    Direction::Out => prop_assert!(late <= early),
                }
            }

            /// R4.6: a reversal starts where the slide is, and ends at the other end in its share
            /// of the time. (A slide of 0 ms has no time to share: it reverses at once, R4.3.)
            #[test]
            fn reversing_never_jumps_and_ends_at_the_other_end(
                d in direction(),
                length in (1..=1000u64).prop_map(|n| SlideDuration::new(ms(n)).unwrap()),
                at in 0..1200u64,
            ) {
                let slide = Slide::new(d, ms(0), length);
                let here = slide.progress(ms(at));
                let back = slide.reverse(ms(at), length);
                prop_assert!((back.progress(ms(at)) - here).abs() < 1e-9);
                let left = length.get().mul_f64((d.reversed().target() - here).abs());
                prop_assert!(back.finished(ms(at) + left));
                prop_assert_eq!(back.progress(ms(at) + left), d.reversed().target());
            }

            /// R4.4: a window that fits its area shows inside it, flush with the edge.
            #[test]
            fn a_window_that_fits_docks_inside_its_area(
                e in edge(), w in 1.0..1440.0f64, h in 1.0..875.0f64,
            ) {
                const AREA: Rect = Rect::new(0.0, 25.0, 1440.0, 875.0);
                let shown = e.docked(w, h, AREA);
                prop_assert!(AREA.contains(shown));
                prop_assert_eq!((shown.w, shown.h), (w, h));
            }

            /// R4.2: out of sight, the window is wholly beyond its edge, and touches it.
            #[test]
            fn beyond_is_out_of_the_area_and_against_it(
                e in edge(), w in 1.0..1440.0f64, h in 1.0..875.0f64,
            ) {
                const AREA: Rect = Rect::new(0.0, 25.0, 1440.0, 875.0);
                let out = e.beyond(e.docked(w, h, AREA), AREA);
                prop_assert!(!out.intersects(AREA));
                prop_assert!(out.outset(0.5).intersects(AREA));
            }
        }
    }
}
