//! The frame round a shown HUD (R4.9, A2.11): a line on its three sides away from the edge, the strips
//! over those sides that keep the window's own edges from being dragged, and the round tab at a far
//! corner, whose drag alone resizes the window (R2.6). Frames are in points, y down.

use crate::geometry::Rect;
use crate::slide::Edge;

/// How far out from the window the line runs.
pub const PAD: f64 = 3.0;
/// The line's corners' radius.
pub const RADIUS: f64 = 14.0;
/// A strip's width, centered on the line.
pub const STRIP: f64 = 12.0;
/// The tab's radius: 38 points across.
pub const TAB_RADIUS: f64 = 19.0;
/// The tab's circle: inset this far in its square (R4.9). The rolodex's id tab is the same, larger
/// (R10.7): see [`tab_scaled`].
pub const TAB_INSET: f64 = 2.0;
/// The tab's border: this wide, centered on its circle (R4.9).
pub const TAB_BORDER: f64 = 4.0;

/// A length on the tab, `of` points on its 38, on a tab `across` points across instead: the
/// rolodex's id tab (R10.7).
pub fn tab_scaled(of: f64, across: f64) -> f64 {
    of * across / (TAB_RADIUS * 2.0)
}
/// The least a window is made by its tab.
pub const LEAST: (f64, f64) = (160.0, 120.0);
/// How far a press may move and still be the tab's click (R4.9).
pub const CLICK_SLOP: f64 = 3.0;

/// Which corner the tab is at (R4.9): for the top, the bottom right; the left, the bottom right; the
/// right, the bottom left; the bottom, the top right.
pub fn tab_corner(edge: Edge) -> (bool, bool) {
    match edge {
        Edge::Top | Edge::Left => (true, true),
        Edge::Right => (false, true),
        Edge::Bottom => (true, false),
    }
}

/// The frame's pieces, for a window at `window` docked on `edge`.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// The rectangle the line runs round, open on the docked side.
    pub line: Rect,
    /// The line's corners, in drawing order: from the edge, round the three sides, back to the edge.
    pub run: [(f64, f64); 4],
    /// The strips over the three free sides.
    pub strips: Vec<Rect>,
    /// The tab's square, the circle inside it.
    pub tab: Rect,
}

/// The frame round `window`, docked on `edge`.
pub fn frame(window: Rect, edge: Edge) -> Frame {
    let f = window;
    let min_x = if edge == Edge::Left { f.x } else { f.x - PAD };
    let max_x = if edge == Edge::Right {
        f.x + f.w
    } else {
        f.x + f.w + PAD
    };
    let min_y = if edge == Edge::Top { f.y } else { f.y - PAD };
    let max_y = if edge == Edge::Bottom {
        f.y + f.h
    } else {
        f.y + f.h + PAD
    };
    let line = Rect::new(min_x, min_y, max_x - min_x, max_y - min_y);
    let (tl, tr) = ((min_x, min_y), (max_x, min_y));
    let (br, bl) = ((max_x, max_y), (min_x, max_y));
    let run = match edge {
        Edge::Top => [tl, bl, br, tr],
        Edge::Right => [tr, tl, bl, br],
        Edge::Bottom => [bl, tl, tr, br],
        Edge::Left => [tl, tr, br, bl],
    };
    let h = STRIP / 2.0;
    let mut strips = Vec::with_capacity(3);
    if edge != Edge::Left {
        strips.push(Rect::new(min_x - h, min_y - h, STRIP, line.h + STRIP));
    }
    if edge != Edge::Right {
        strips.push(Rect::new(max_x - h, min_y - h, STRIP, line.h + STRIP));
    }
    if edge != Edge::Top {
        strips.push(Rect::new(min_x - h, min_y - h, line.w + STRIP, STRIP));
    }
    if edge != Edge::Bottom {
        strips.push(Rect::new(min_x - h, max_y - h, line.w + STRIP, STRIP));
    }
    // The tab: 45 degrees out from the line's corner, its center half its radius past the corner
    // curve's midpoint, so the curve runs into its border.
    let (right, below) = tab_corner(edge);
    let out = (
        if right { 1.0 } else { -1.0 },
        if below { 1.0 } else { -1.0 },
    );
    let square = (
        if right { max_x } else { min_x },
        if below { max_y } else { min_y },
    );
    let k = 0.5f64.sqrt();
    let mid = (
        square.0 - out.0 * RADIUS + out.0 * RADIUS * k,
        square.1 - out.1 * RADIUS + out.1 * RADIUS * k,
    );
    let c = (
        mid.0 + out.0 * TAB_RADIUS * 0.5 * k,
        mid.1 + out.1 * TAB_RADIUS * 0.5 * k,
    );
    let tab = Rect::new(
        c.0 - TAB_RADIUS,
        c.1 - TAB_RADIUS,
        TAB_RADIUS * 2.0,
        TAB_RADIUS * 2.0,
    );
    Frame {
        line,
        run,
        strips,
        tab,
    }
}

/// The window's size as its tab is dragged by `drag` (x right, y down) from `start` (R2.6): away
/// from the tab's corner, and along the edge both ways, as the window stays centered on it; at least
/// 160 × 120, and within `room`, the display's usable area.
pub fn resized(edge: Edge, start: (f64, f64), drag: (f64, f64), room: (f64, f64)) -> (f64, f64) {
    let (w, h) = start;
    let (dx, dy) = drag;
    let (nw, nh) = match edge {
        Edge::Top => (w + dx * 2.0, h + dy),
        Edge::Bottom => (w + dx * 2.0, h - dy),
        Edge::Left => (w + dx, h + dy * 2.0),
        Edge::Right => (w - dx, h + dy * 2.0),
    };
    (nw.max(LEAST.0).min(room.0), nh.max(LEAST.1).min(room.1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::props;
    use proptest::prelude::*;

    const W: Rect = Rect::new(420.0, 25.0, 600.0, 400.0);

    fn edges() -> [Edge; 4] {
        [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right]
    }

    /// R4.9: the frame is open on the docked side, and 3 points out on the others.
    #[test]
    fn the_line_is_open_on_the_docked_side() {
        let f = frame(W, Edge::Top);
        assert_eq!(f.line, Rect::new(417.0, 25.0, 606.0, 403.0));
        assert_eq!(f.run[0], (417.0, 25.0));
        assert_eq!(f.run[3], (1023.0, 25.0));
        let f = frame(W, Edge::Left);
        assert_eq!(f.line, Rect::new(420.0, 22.0, 603.0, 406.0));
        let f = frame(W, Edge::Right);
        assert_eq!(f.line.x + f.line.w, W.x + W.w);
        let f = frame(W, Edge::Bottom);
        assert_eq!(f.line.y + f.line.h, W.y + W.h);
    }

    /// A2.11: strips over the three free sides, none on the docked one.
    #[test]
    fn three_strips_none_on_the_edge() {
        for e in edges() {
            let f = frame(W, e);
            assert_eq!(f.strips.len(), 3, "{e:?}");
            for s in &f.strips {
                assert!(s.w == STRIP || s.h == STRIP);
            }
        }
        let top = frame(W, Edge::Top);
        assert!(
            top.strips.iter().all(|s| s.y > W.y || s.h > STRIP),
            "none along the top"
        );
    }

    /// R4.9: the tab at the far corner, 38 across, over the line's curve.
    #[test]
    fn the_tab_is_at_its_corner() {
        for e in edges() {
            let f = frame(W, e);
            assert_eq!((f.tab.w, f.tab.h), (38.0, 38.0));
            let (right, below) = tab_corner(e);
            let c = (f.tab.x + 19.0, f.tab.y + 19.0);
            assert_eq!(c.0 > W.x + W.w / 2.0, right, "{e:?}");
            assert_eq!(c.1 > W.y + W.h / 2.0, below, "{e:?}");
            // Near the line's corner, half out of it.
            let corner = (
                if right { f.line.x + f.line.w } else { f.line.x },
                if below { f.line.y + f.line.h } else { f.line.y },
            );
            assert!((c.0 - corner.0).hypot(c.1 - corner.1) < 19.0, "{e:?}");
        }
    }

    /// R2.6: the tab resizes away from its corner, and both ways along the edge.
    #[test]
    fn the_tab_resizes_centered_along_the_edge() {
        let room = (1440.0, 875.0);
        assert_eq!(
            resized(Edge::Top, (600.0, 400.0), (10.0, 20.0), room),
            (620.0, 420.0)
        );
        assert_eq!(
            resized(Edge::Bottom, (600.0, 400.0), (10.0, -20.0), room),
            (620.0, 420.0)
        );
        assert_eq!(
            resized(Edge::Left, (600.0, 400.0), (10.0, 20.0), room),
            (610.0, 440.0)
        );
        assert_eq!(
            resized(Edge::Right, (600.0, 400.0), (-10.0, 20.0), room),
            (610.0, 440.0)
        );
    }

    /// R2.6: at least 160 × 120, within the usable area.
    #[test]
    fn the_tab_keeps_the_window_in_bounds() {
        let room = (1440.0, 875.0);
        assert_eq!(
            resized(Edge::Top, (600.0, 400.0), (-1000.0, -1000.0), room),
            (160.0, 120.0)
        );
        assert_eq!(
            resized(Edge::Top, (600.0, 400.0), (1000.0, 1000.0), room),
            (1440.0, 875.0)
        );
    }

    proptest! {
        #![proptest_config(props::config())]

        #[test]
        fn a_resize_stays_in_bounds(dx in -2000.0..2000.0f64, dy in -2000.0..2000.0f64, e in 0usize..4) {
            let room = (1440.0, 875.0);
            let (w, h) = resized(edges()[e], (600.0, 400.0), (dx, dy), room);
            prop_assert!((160.0..=1440.0).contains(&w) && (120.0..=875.0).contains(&h));
        }
    }
}
