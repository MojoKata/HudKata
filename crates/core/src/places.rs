//! Where things go on the displays: the display a window is on, the parking corner (R5.2), the HUD
//! window's spot by the Dock (R10.1), a notice by a HUD's edge (R2.4), a window capped to a display
//! (R4.1). Frames are in points from the main display's top left, y down.

use crate::geometry::Rect;
use crate::slide::Edge;

/// A display, as HudKata needs it.
#[derive(Clone, Debug, PartialEq)]
pub struct Display {
    /// What knows it again: across a restart, and unplugged and back (R6.1).
    pub key: String,
    /// Its name, as the system gives it, for the menus.
    pub name: String,
    /// Its frame.
    pub frame: Rect,
    /// Its usable area: less the menu bar and the Dock (R4.4).
    pub usable: Rect,
    /// Its pixels a point.
    pub scale: f64,
}

/// The HUD window's size, fixed (R10.1): over what macOS keeps on screen of a window parked in the
/// corner (87 points tall at the bottom, 40 wide at the side) and its shadow.
pub const HUD_WINDOW: (f64, f64) = (64.0, 108.0);

/// A display's frame and usable area as the platform's screen list gives them, put at `server`, its
/// frame as the window server has it, in whose coordinates other apps' windows are placed and read
/// (R6.1, R10.1): the list can lag it. In the Intel VM (Dec 31, run 53047422200) the window server
/// had a display at y = -1 while AppKit's list still had it at 0 some 30 s later, and the HUD window
/// went a point below its corner. The usable area keeps its insets from the frame.
pub fn at_server_frame(frame: Rect, usable: Rect, server: Rect) -> (Rect, Rect) {
    let (left, top) = (usable.x - frame.x, usable.y - frame.y);
    let right = (frame.x + frame.w) - (usable.x + usable.w);
    let bottom = (frame.y + frame.h) - (usable.y + usable.h);
    let usable = Rect::new(
        server.x + left,
        server.y + top,
        (server.w - left - right).max(0.0),
        (server.h - top - bottom).max(0.0),
    );
    (server, usable)
}

fn overlap(a: Rect, b: Rect) -> f64 {
    let w = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
    let h = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
    if w > 0.0 && h > 0.0 { w * h } else { 0.0 }
}

/// The display that holds most of `frame` (R4.1), or, none holding any of it, the main display (the
/// first). None when there are no displays.
pub fn display_holding(displays: &[Display], frame: Rect) -> Option<&Display> {
    let best = displays
        .iter()
        .map(|d| (overlap(d.frame, frame), d))
        .filter(|(a, _)| *a > 0.0)
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, d)| d);
    best.or(displays.first())
}

/// The display with `key`, or, it being gone, the main display (R6.5).
pub fn display_or_main<'a>(displays: &'a [Display], key: &str) -> Option<&'a Display> {
    displays.iter().find(|d| d.key == key).or(displays.first())
}

/// The bottom-right corner of the right-most display, of those as far right the lowest: no display
/// joins it there. Where windows are parked (R5.2), and the HUD window sits (R10.1).
pub fn parking_corner(displays: &[Display]) -> (f64, f64) {
    displays
        .iter()
        .map(|d| (d.frame.x + d.frame.w, d.frame.y + d.frame.h))
        .max_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)))
        .unwrap_or((0.0, 0.0))
}

/// The least room a Dock that shows keeps along its display's edge, in points: a reserve under it is
/// none. A shown Dock keeps its bar's depth, about 25 points at the smallest tiles macOS offers
/// (16 points) with the bar's margins; an auto-hidden one may keep a few points (macOS keeps 4, as
/// it is known, so the mouse there brings the Dock out). 12 is well between the two. Both, and so
/// this number, are reasoned, not measured: they need a real Mac's check (#48's checklist).
pub const DOCK_LEAST: f64 = 12.0;

/// Whether the display with the parking corner keeps room for a Dock along an edge the Dock can be
/// on (the bottom, the left or the right; the top is the menu bar's): its usable area short of its
/// frame there by [`DOCK_LEAST`] or more. None keeping any, no Dock is there, whatever
/// Accessibility can't say (R10.1).
pub fn corner_keeps_dock_room(displays: &[Display]) -> bool {
    let corner = parking_corner(displays);
    let Some(d) = displays
        .iter()
        .find(|d| (d.frame.x + d.frame.w, d.frame.y + d.frame.h) == corner)
    else {
        return false;
    };
    let (f, u) = (d.frame, d.usable);
    let bottom = (f.y + f.h) - (u.y + u.h);
    let left = u.x - f.x;
    let right = (f.x + f.w) - (u.x + u.w);
    [bottom, left, right].into_iter().any(|r| r >= DOCK_LEAST)
}

/// The HUD window's spot (R10.1): the parking corner, unless the Dock lies over it: then just above
/// a Dock along the bottom, or just left of one on the right. Whether it is flush with the corner,
/// rounded on its open side only, or beside the Dock, rounded all round.
pub fn hud_window_spot(displays: &[Display], dock: Option<Rect>) -> (Rect, bool) {
    let (cx, cy) = parking_corner(displays);
    let (w, h) = HUD_WINDOW;
    let mut r = Rect::new(cx - w, cy - h, w, h);
    if let Some(d) = dock {
        let near = Rect::new(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0);
        if overlap(d, near) > 0.0 {
            if d.w >= d.h {
                r.y = d.y - h;
            } else {
                r.x = d.x - w;
            }
            return (r, false);
        }
    }
    (r, true)
}

/// Whether a window parked at `frame` shows more than the HUD window covers (R5.2, R5.6): some part
/// of it on a display lies outside the HUD window's rectangle at the parking corner. A window wholly
/// past every display shows nowhere; one kept in the corner within that rectangle (xfwm4 keeps 29
/// pixels) is covered; one kept wider or taller there (Openbox, 115 by 67), or wholly on the display
/// (Muffin, Marco), shows. Where the platform can, such a window is withdrawn instead (A4.1).
pub fn shows_past_hud_window(displays: &[Display], frame: Rect) -> bool {
    // A point's slack, for frames rounded at a desktop's scale (R6.6).
    const SLACK: f64 = 1.0;
    let (hud, _) = hud_window_spot(displays, None);
    displays.iter().any(|d| {
        let (x0, y0) = (frame.x.max(d.frame.x), frame.y.max(d.frame.y));
        let x1 = (frame.x + frame.w).min(d.frame.x + d.frame.w);
        let y1 = (frame.y + frame.h).min(d.frame.y + d.frame.h);
        let on = x1 - x0 > SLACK && y1 - y0 > SLACK;
        let covered = x0 >= hud.x - SLACK
            && y0 >= hud.y - SLACK
            && x1 <= hud.x + hud.w + SLACK
            && y1 <= hud.y + hud.h + SLACK;
        on && !covered
    })
}

/// Whether a window at `frame` is parked: its top-left by the parking corner's side, the rest past
/// the display (A2.3), as a HUD taken back after a restart may find it.
pub fn looks_parked(frame: Rect, corner: (f64, f64)) -> bool {
    frame.x >= corner.0 - 60.0 && frame.x + frame.w > corner.0
}

/// A window's frame where it can be seen (R2.7): as it is while a display holds its middle; else,
/// its display gone, made to fit the main display's usable area and centered there.
pub fn in_sight(displays: &[Display], frame: Rect) -> Rect {
    let (mx, my) = (frame.x + frame.w / 2.0, frame.y + frame.h / 2.0);
    let held = displays.iter().any(|d| {
        let f = d.frame;
        mx >= f.x && mx < f.x + f.w && my >= f.y && my < f.y + f.h
    });
    match displays.first() {
        Some(d) if !held => {
            let u = d.usable;
            let (w, h) = fitted((frame.w, frame.h), u);
            Rect::new(
                (u.x + (u.w - w) / 2.0).round(),
                (u.y + (u.h - h) / 2.0).round(),
                w,
                h,
            )
        }
        _ => frame,
    }
}

/// A window's size, no more than 90% of `display` either way; never larger (R4.1).
pub fn capped(size: (f64, f64), display: &Display) -> (f64, f64) {
    (
        size.0.min((display.frame.w * 0.9).floor()),
        size.1.min((display.frame.h * 0.9).floor()),
    )
}

/// A window's size, made to fit `area` (R6.1); never larger.
pub fn fitted(size: (f64, f64), area: Rect) -> (f64, f64) {
    (size.0.min(area.w), size.1.min(area.h))
}

/// Whether a window at `frame` fills `display`, as an app in full screen does (R6.4): it covers the
/// whole display, menu bar and panels too, to the point (a window spanning displays covers each).
pub fn fills(display: &Display, frame: Rect) -> bool {
    let d = display.frame;
    frame.x <= d.x + 1.0
        && frame.y <= d.y + 1.0
        && frame.x + frame.w >= d.x + d.w - 1.0
        && frame.y + frame.h >= d.y + d.h - 1.0
}

/// Where a notice for a HUD on `edge` of `display` goes (R2.4): 360 by 44 points, 24 in from that
/// edge of its usable area, centered along it.
pub fn notice(display: &Display, edge: Edge) -> Rect {
    let (w, h, inset) = (360.0, 44.0, 24.0);
    let u = display.usable;
    let (mx, my) = (u.x + u.w / 2.0, u.y + u.h / 2.0);
    let (cx, cy) = match edge {
        Edge::Top => (mx, u.y + inset + h / 2.0),
        Edge::Bottom => (mx, u.y + u.h - inset - h / 2.0),
        Edge::Left => (u.x + inset + w / 2.0, my),
        Edge::Right => (u.x + u.w - inset - w / 2.0, my),
    };
    Rect::new(cx - w / 2.0, cy - h / 2.0, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display(key: &str, frame: Rect) -> Display {
        let usable = Rect::new(frame.x, frame.y + 25.0, frame.w, frame.h - 25.0);
        Display {
            key: key.into(),
            name: key.into(),
            frame,
            usable,
            scale: 2.0,
        }
    }

    /// `d` with `bottom`, `left` and `right` points of its edges kept, as a Dock keeps them.
    fn keeping(mut d: Display, bottom: f64, left: f64, right: f64) -> Display {
        d.usable.x += left;
        d.usable.w -= left + right;
        d.usable.h -= bottom;
        d
    }

    /// R6.1, R10.1: a display is where the window server has it, though the screen list lags it by
    /// a point (run 53047422200), its usable area moved with it, its insets kept; and the HUD window
    /// then sits in the corner the window server has.
    #[test]
    fn a_display_is_where_the_window_server_has_it() {
        let listed = Rect::new(1920.0, 0.0, 1600.0, 1000.0);
        let usable = Rect::new(1920.0, 25.0, 1600.0, 975.0);
        let server = Rect::new(1920.0, -1.0, 1600.0, 1000.0);
        assert_eq!(
            at_server_frame(listed, usable, server),
            (server, Rect::new(1920.0, 24.0, 1600.0, 975.0))
        );
        assert_eq!(
            at_server_frame(listed, usable, listed),
            (listed, usable),
            "as listed, unchanged"
        );
        // Larger than listed, as a mode change not yet listed: the Dock's and the menu bar's room kept.
        let docked = Rect::new(1920.0, 25.0, 1600.0, 905.0);
        let larger = Rect::new(1920.0, 0.0, 1920.0, 1200.0);
        assert_eq!(
            at_server_frame(listed, docked, larger).1,
            Rect::new(1920.0, 25.0, 1920.0, 1105.0)
        );
        let main = display("main", Rect::new(0.0, 0.0, 1920.0, 1080.0));
        let (frame, usable) = at_server_frame(listed, usable, server);
        let second = Display {
            frame,
            usable,
            ..display("second", listed)
        };
        let (spot, _) = hud_window_spot(&[main, second], None);
        assert_eq!((spot.x + spot.w, spot.y + spot.h), (3520.0, 999.0));
    }

    /// R10.1: the corner's display keeps room for a Dock along its bottom, left or right, of at least
    /// a Dock's least depth; the menu bar's room at the top, or an auto-hidden Dock's few points,
    /// isn't it; another display's room isn't the corner's.
    #[test]
    fn the_corner_keeps_room_for_a_dock_along_its_bottom_or_sides() {
        let main = display("main", Rect::new(0.0, 0.0, 1440.0, 900.0));
        assert!(
            !corner_keeps_dock_room(std::slice::from_ref(&main)),
            "the menu bar alone"
        );
        for (b, l, r) in [(70.0, 0.0, 0.0), (0.0, 60.0, 0.0), (0.0, 0.0, 60.0)] {
            assert!(corner_keeps_dock_room(&[keeping(main.clone(), b, l, r)]));
        }
        assert!(
            !corner_keeps_dock_room(&[keeping(main.clone(), 4.0, 0.0, 0.0)]),
            "an auto-hidden Dock's 4 points"
        );
        assert!(corner_keeps_dock_room(&[keeping(
            main.clone(),
            DOCK_LEAST,
            0.0,
            0.0
        )]));
        let right = display("right", Rect::new(1440.0, 0.0, 1280.0, 800.0));
        assert!(
            !corner_keeps_dock_room(&[keeping(main.clone(), 70.0, 0.0, 0.0), right.clone()]),
            "the Dock on the main display, the corner on the right one"
        );
        assert!(corner_keeps_dock_room(&[
            main,
            keeping(right, 0.0, 0.0, 60.0)
        ]));
        assert!(!corner_keeps_dock_room(&[]), "no displays");
    }

    fn three() -> Vec<Display> {
        vec![
            display("main", Rect::new(0.0, 0.0, 1440.0, 900.0)),
            display("left", Rect::new(-1920.0, 0.0, 1920.0, 1080.0)),
            display("right", Rect::new(1440.0, 0.0, 1280.0, 800.0)),
        ]
    }

    /// R4.1: a HUD takes the display holding most of its window.
    #[test]
    fn the_display_holding_most_of_a_window() {
        let d = three();
        let frame = Rect::new(1300.0, 100.0, 400.0, 300.0); // 140 on main, 260 on right
        assert_eq!(display_holding(&d, frame).unwrap().key, "right");
        let off = Rect::new(9000.0, 9000.0, 10.0, 10.0);
        assert_eq!(display_holding(&d, off).unwrap().key, "main");
        assert!(display_holding(&[], frame).is_none());
    }

    /// R2.7: a window brought back stays where it showed while a display holds it; its display gone,
    /// it is fitted and centered on the main display.
    #[test]
    fn a_window_brought_back_is_in_sight() {
        let d = three();
        let on_right = Rect::new(1600.0, 100.0, 600.0, 400.0);
        assert_eq!(in_sight(&d, on_right), on_right);
        let gone = Rect::new(3000.0, 100.0, 600.0, 1200.0);
        assert_eq!(in_sight(&d, gone), Rect::new(420.0, 25.0, 600.0, 875.0));
        assert_eq!(in_sight(&[], gone), gone);
    }

    /// R6.5: a HUD whose display has gone goes to the main display.
    #[test]
    fn a_gone_display_falls_back_to_the_main() {
        let d = three();
        assert_eq!(display_or_main(&d, "left").unwrap().key, "left");
        assert_eq!(display_or_main(&d, "unplugged").unwrap().key, "main");
    }

    /// R5.2: the parking corner is the right-most display's bottom right.
    #[test]
    fn the_parking_corner_is_the_right_most_displays() {
        assert_eq!(parking_corner(&three()), (2720.0, 800.0));
        // Two as far right: the lower.
        let stacked = vec![
            display("a", Rect::new(0.0, 0.0, 1000.0, 800.0)),
            display("b", Rect::new(0.0, 800.0, 1000.0, 800.0)),
        ];
        assert_eq!(parking_corner(&stacked), (1000.0, 1600.0));
        assert_eq!(parking_corner(&[]), (0.0, 0.0));
    }

    /// R10.1: in the corner, or just above a Dock along the bottom, or left of one on the right.
    #[test]
    fn the_hud_window_sits_by_the_dock() {
        let d = vec![display("main", Rect::new(0.0, 0.0, 1440.0, 900.0))];
        assert_eq!(
            hud_window_spot(&d, None),
            (Rect::new(1376.0, 792.0, 64.0, 108.0), true)
        );
        let bottom = Rect::new(300.0, 830.0, 840.0, 70.0);
        assert_eq!(
            hud_window_spot(&d, Some(bottom)),
            (Rect::new(1376.0, 792.0, 64.0, 108.0), true)
        );
        let wide = Rect::new(100.0, 830.0, 1340.0, 70.0);
        assert_eq!(
            hud_window_spot(&d, Some(wide)),
            (Rect::new(1376.0, 722.0, 64.0, 108.0), false)
        );
        let right = Rect::new(1370.0, 100.0, 70.0, 800.0);
        assert_eq!(
            hud_window_spot(&d, Some(right)),
            (Rect::new(1306.0, 792.0, 64.0, 108.0), false)
        );
    }

    /// R5.2, R5.6: a parked window shows more than the HUD window covers when some part of it
    /// on a display lies outside the HUD window's rectangle at the parking corner, measured as each
    /// window manager keeps it there: KWin lets it go wholly past, xfwm4 keeps 29 pixels, Openbox
    /// 115 by 67, Muffin and Marco all of it.
    #[test]
    fn a_parked_window_shows_past_the_hud_window_by_what_is_kept_in_view() {
        let one = vec![display("main", Rect::new(0.0, 0.0, 1920.0, 1080.0))];
        let (w, h) = (648.0, 515.0);
        let kept = |x: f64, y: f64| Rect::new(x, y, w, h);
        // KWin: wholly past.
        assert!(!shows_past_hud_window(&one, kept(1920.0, 1080.0)));
        // xfwm4: 29 by 29 in the corner, within the HUD window's 64 by 108.
        assert!(!shows_past_hud_window(&one, kept(1891.0, 1051.0)));
        // Openbox: 115 wide, 67 tall, wider than the HUD window.
        assert!(shows_past_hud_window(&one, kept(1805.0, 1013.0)));
        // Taller than it, though narrow.
        assert!(shows_past_hud_window(&one, kept(1880.0, 900.0)));
        // Muffin and Marco: wholly on the display, at its bottom right.
        assert!(shows_past_hud_window(&one, kept(1920.0 - w, 1080.0 - h)));
        // Just the HUD window's size, exactly in the corner, and a point over it, rounding: covered.
        assert!(!shows_past_hud_window(&one, kept(1856.0, 972.0)));
        assert!(!shows_past_hud_window(&one, kept(1855.5, 971.5)));
        // Past the right, but along the bottom of another display: it shows there.
        let two = vec![
            display("main", Rect::new(0.0, 0.0, 1920.0, 1080.0)),
            display("below", Rect::new(1920.0, 1080.0, 1280.0, 800.0)),
        ];
        assert!(!shows_past_hud_window(
            &two,
            Rect::new(3200.0, 1880.0, w, h)
        ));
        assert!(shows_past_hud_window(&two, Rect::new(1940.0, 1100.0, w, h)));
        // Past the right of the main display, beside the corner's display, but on neither.
        assert!(!shows_past_hud_window(&two, Rect::new(1920.0, 0.0, w, h)));
        assert!(!shows_past_hud_window(&[], kept(0.0, 0.0)), "no displays");
    }

    #[test]
    fn a_parked_window_is_known_by_where_it_is() {
        let corner = (1440.0, 900.0);
        assert!(looks_parked(Rect::new(1400.0, 813.0, 600.0, 400.0), corner));
        assert!(!looks_parked(Rect::new(400.0, 300.0, 600.0, 400.0), corner));
    }

    /// R4.1: no more than 90% of the display, never larger. R6.1: fitted to its area.
    #[test]
    fn caps_and_fits() {
        let d = display("main", Rect::new(0.0, 0.0, 1440.0, 900.0));
        assert_eq!(capped((2000.0, 300.0), &d), (1296.0, 300.0));
        assert_eq!(fitted((2000.0, 300.0), d.usable), (1440.0, 300.0));
        assert_eq!(fitted((200.0, 2000.0), d.usable), (200.0, 875.0));
    }

    /// R6.4: a window in full screen fills its display, to the point, or covers it; one a little
    /// short of an edge, or on another display, doesn't.
    #[test]
    fn a_full_screen_window_fills_its_display() {
        let ds = three();
        let main = &ds[0];
        assert!(fills(main, main.frame));
        assert!(
            fills(main, Rect::new(0.5, -0.5, 1440.0, 900.0)),
            "to the point"
        );
        let spanning = Rect::new(0.0, 0.0, 1440.0 + ds[2].frame.w, 900.0);
        assert!(fills(main, spanning), "spanning two");
        assert!(!fills(main, main.usable), "short of the menu bar");
        for short in [
            Rect::new(2.0, 0.0, 1438.0, 900.0),
            Rect::new(0.0, 2.0, 1440.0, 898.0),
            Rect::new(0.0, 0.0, 1438.0, 900.0),
            Rect::new(0.0, 0.0, 1440.0, 898.0),
        ] {
            assert!(!fills(main, short), "short of an edge: {short:?}");
        }
        assert!(!fills(&ds[1], main.frame), "another display");
    }

    /// R2.4: a notice near the edge it would have come from.
    #[test]
    fn a_notice_sits_by_its_edge() {
        let d = display("main", Rect::new(0.0, 0.0, 1440.0, 900.0));
        assert_eq!(notice(&d, Edge::Top), Rect::new(540.0, 49.0, 360.0, 44.0));
        assert_eq!(
            notice(&d, Edge::Bottom),
            Rect::new(540.0, 832.0, 360.0, 44.0)
        );
        assert_eq!(notice(&d, Edge::Left), Rect::new(24.0, 440.5, 360.0, 44.0));
        assert_eq!(
            notice(&d, Edge::Right),
            Rect::new(1056.0, 440.5, 360.0, 44.0)
        );
    }
}
