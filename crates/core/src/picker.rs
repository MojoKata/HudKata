//! The id picker (R10.6, `docs/mockups/hud-mode`, 7): a disc 360 points across, the digits in its navy
//! core in four rows (0 1, 2 3 4, 5 6 7, 8 9), the letters on two rings of 13 round it, A at 12
//! o'clock, clockwise, the inner ring first. Coordinates are from the disc's center, y up.

use std::f64::consts::{FRAC_PI_2, PI};

use crate::geometry::Rect;
use crate::id::HudId;

/// The core's radius.
pub const CORE: f64 = 84.0;
/// A ring's depth.
pub const DEPTH: f64 = 46.0;
/// The navy between pieces.
pub const GAP: f64 = 4.0;
/// A digit's pill: width and height, and from one digit's middle to the next's.
pub const PILL: f64 = 30.0;
/// A digit's height.
pub const PILL_HEIGHT: f64 = 30.0;
/// From one digit's middle to the next's.
pub const PITCH: f64 = 40.0;
/// The disc's radius: 180, so 360 across.
pub const RADIUS: f64 = CORE + 2.0 * DEPTH + GAP;
/// How long a picker opened by binding stays without the mouse near it (R10.6).
pub const AUTO_CLOSE: std::time::Duration = std::time::Duration::from_secs(5);

const ROWS: [&str; 4] = ["01", "234", "567", "89"];

/// A piece's shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// A letter's: part of a ring, from radius r0 to r1, from angle a0 to a1 (counter-clockwise).
    Arc {
        /// Inner radius.
        r0: f64,
        /// Outer radius.
        r1: f64,
        /// Start angle.
        a0: f64,
        /// End angle.
        a1: f64,
    },
    /// A digit's: a pill, rounded at its ends.
    Pill(Rect),
}

/// One id's piece: its shape, and where its id's text is centered, and how large.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    /// The id.
    pub id: HudId,
    /// Its shape.
    pub shape: Shape,
    /// Its text's center.
    pub at: (f64, f64),
    /// Its text's size, in points.
    pub size: f64,
}

impl Piece {
    /// Whether the point (x, y) is in it.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        match self.shape {
            Shape::Arc { r0, r1, a0, a1 } => {
                let r = x.hypot(y);
                if r < r0 || r > r1 {
                    return false;
                }
                // The angle, brought into the piece's turn.
                let mut a = y.atan2(x);
                while a < a0 {
                    a += 2.0 * PI;
                }
                while a >= a0 + 2.0 * PI {
                    a -= 2.0 * PI;
                }
                a <= a1
            }
            Shape::Pill(b) => {
                let rr = b.h / 2.0;
                let cx = x.clamp(b.x + rr, b.x + b.w - rr);
                let cy = b.y + rr;
                (x - cx).hypot(y - cy) <= rr
            }
        }
    }
}

/// Every id's piece.
pub fn layout() -> Vec<Piece> {
    let mut out = Vec::with_capacity(HudId::COUNT);
    for (r, row) in ROWS.iter().enumerate() {
        let y = (1.5 - r as f64) * (PILL_HEIGHT + 4.0);
        let n = row.len() as f64;
        for (i, ch) in row.chars().enumerate() {
            let x = (i as f64 - (n - 1.0) / 2.0) * PITCH;
            let id = HudId::from_char(ch).expect("a digit");
            let pill = Rect::new(x - PILL / 2.0, y - PILL_HEIGHT / 2.0, PILL, PILL_HEIGHT);
            out.push(Piece {
                id,
                shape: Shape::Pill(pill),
                at: (x, y),
                size: 19.0,
            });
        }
    }
    let span = 2.0 * PI / 13.0;
    for k in 0..2 {
        let r0 = CORE + k as f64 * DEPTH + GAP;
        let r1 = CORE + (k + 1) as f64 * DEPTH;
        let rm = (r0 + r1) / 2.0;
        let trim = GAP / 2.0 / rm;
        for j in 0..13 {
            let letter = (b'A' + (k * 13 + j) as u8) as char;
            let id = HudId::from_char(letter).expect("a letter");
            let am = FRAC_PI_2 - j as f64 * span;
            let shape = Shape::Arc {
                r0,
                r1,
                a0: am - span / 2.0 + trim,
                a1: am + span / 2.0 - trim,
            };
            out.push(Piece {
                id,
                shape,
                at: (rm * am.cos(), rm * am.sin()),
                size: 20.0,
            });
        }
    }
    out
}

/// The id whose piece holds the point (x, y).
pub fn hit(pieces: &[Piece], x: f64, y: f64) -> Option<HudId> {
    pieces.iter().find(|p| p.contains(x, y)).map(|p| p.id)
}

/// Where the picker's center goes: on `want`, moved to keep the disc (and 2 points round it) on
/// `room`, the display's usable area.
pub fn place(want: (f64, f64), room: Rect) -> (f64, f64) {
    let r = RADIUS + 2.0;
    let clamp = |v: f64, lo: f64, hi: f64| {
        if lo > hi {
            (lo + hi) / 2.0
        } else {
            v.clamp(lo, hi)
        }
    };
    (
        clamp(want.0, room.x + r, room.x + room.w - r),
        clamp(want.1, room.y + r, room.y + room.h - r),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(c: char) -> HudId {
        HudId::from_char(c).unwrap()
    }

    /// R10.6: 360 points across.
    #[test]
    fn the_disc_is_360_across() {
        assert_eq!(RADIUS * 2.0, 360.0);
    }

    /// R10.6: every id has one piece, the digits in four rows, the letters on two rings.
    #[test]
    fn every_id_has_one_piece() {
        let pieces = layout();
        assert_eq!(pieces.len(), HudId::COUNT);
        for i in HudId::all() {
            assert_eq!(pieces.iter().filter(|p| p.id == i).count(), 1);
        }
    }

    /// R10.6: digits in rows 0 1, 2 3 4, 5 6 7, 8 9, the top row first.
    #[test]
    fn the_digits_run_in_rows_from_the_top() {
        let p = layout();
        let at = |c| p.iter().find(|q| q.id == id(c)).unwrap().at;
        assert!(at('0').1 > at('2').1 && at('2').1 > at('5').1 && at('5').1 > at('8').1);
        assert!(at('0').0 < at('1').0);
        assert_eq!(at('3').0, 0.0, "the middle of three");
    }

    /// R10.6: A at 12 o'clock, clockwise, the inner ring first.
    #[test]
    fn the_letters_start_at_twelve_and_go_clockwise() {
        let p = layout();
        let at = |c| p.iter().find(|q| q.id == id(c)).unwrap().at;
        let (ax, ay) = at('A');
        assert!(ax.abs() < 1e-9 && ay > 0.0);
        let (bx, _) = at('B');
        assert!(bx > 0.0, "B is right of A: clockwise");
        let (nx, ny) = at('N');
        assert!(nx.abs() < 1e-9 && ny > ay, "N starts the outer ring");
    }

    #[test]
    fn a_click_finds_its_id() {
        let p = layout();
        for piece in &p {
            assert_eq!(hit(&p, piece.at.0, piece.at.1), Some(piece.id), "{piece:?}");
        }
        assert_eq!(hit(&p, 0.0, 0.0), None, "between the digits");
        assert_eq!(hit(&p, 500.0, 0.0), None, "outside");
        assert_eq!(hit(&p, CORE + 1.0, 0.0), None, "the navy round the core");
    }

    #[test]
    fn the_picker_stays_on_its_display() {
        let room = Rect::new(0.0, 25.0, 1440.0, 875.0);
        assert_eq!(place((720.0, 400.0), room), (720.0, 400.0));
        assert_eq!(place((10.0, 30.0), room), (182.0, 207.0));
        assert_eq!(place((2000.0, 2000.0), room), (1258.0, 718.0));
        let tiny = Rect::new(0.0, 0.0, 100.0, 100.0);
        assert_eq!(place((0.0, 0.0), tiny), (50.0, 50.0));
    }
}
