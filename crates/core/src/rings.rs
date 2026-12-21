//! HUD mode's rings (R10.3, `docs/mockups/hud-mode`, 2 and 3): the HUDs on quarter-circles from 12
//! o'clock to 9 o'clock round the HUD window's corner, the first starting at its quarter-disc's edge,
//! each 64 points deep, touching. A ring holds as many HUDs as keep their sectors 52 points across at
//! its middle (4, then 6, 8, 10, 11), the rest going to the next ring out, and is split evenly among
//! them, in id order from 12 o'clock.
//!
//! Angles are in radians, counter-clockwise from 3 o'clock, y up, round the rings' center: 12 o'clock
//! is π/2 and 9 o'clock π.

use std::f64::consts::{FRAC_PI_2, PI};

/// The quarter-disc's radius, the HUD window in HUD mode (R10.2).
pub const QUARTER: f64 = 108.0;
/// A ring's depth.
pub const BAND: f64 = 64.0;
/// The least a sector is across, at its ring's middle.
pub const LEAST_ARC: f64 = 52.0;
/// A sector's icon: its side as a share of the sector's depth or of its arc at the middle, whichever
/// is less; and how far out from the sector's middle it sits, away from the id.
pub const ICON_SHARE: f64 = 0.7;
/// How far out from the sector's middle the icon sits.
pub const ICON_OUT: f64 = 4.0;

/// One HUD's sector.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sector {
    /// Its ring, from 0, the innermost.
    pub ring: usize,
    /// Its inner and outer radii.
    pub r0: f64,
    /// Its outer radius.
    pub r1: f64,
    /// Its angles, a0 nearer 12 o'clock.
    pub a0: f64,
    /// Its angle nearer 9 o'clock.
    pub a1: f64,
}

impl Sector {
    /// Its middle: radius and angle.
    pub fn middle(&self) -> (f64, f64) {
        ((self.r0 + self.r1) / 2.0, (self.a0 + self.a1) / 2.0)
    }

    /// Its icon's center and side.
    pub fn icon(&self) -> ((f64, f64), f64) {
        let (rm, am) = self.middle();
        let side = (BAND * ICON_SHARE)
            .min((self.a1 - self.a0) * rm * ICON_SHARE)
            .round();
        let ri = rm + ICON_OUT;
        ((ri * am.cos(), ri * am.sin()), side)
    }

    /// Where its id is centered: on its inner edge, in the corner nearest 9 o'clock.
    pub fn label(&self) -> (f64, f64) {
        let rn = self.r0 + 10.0;
        let an = self.a1 - 9.0 / rn;
        (rn * an.cos(), rn * an.sin())
    }

    /// Whether the point (x, y), from the rings' center, y up, is in it.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        let r = x.hypot(y);
        let mut a = y.atan2(x);
        if a < 0.0 {
            a += 2.0 * PI;
        }
        r >= self.r0 && r < self.r1 && a >= self.a0 && a < self.a1
    }
}

/// The sectors of `count` HUDs, in id order.
pub fn layout(count: usize) -> Vec<Sector> {
    let mut out = Vec::with_capacity(count);
    let (mut left, mut ring) = (count, 0);
    while left > 0 {
        let r0 = QUARTER + ring as f64 * BAND;
        let r1 = r0 + BAND;
        let fit = ((FRAC_PI_2 * (r0 + r1) / 2.0 / LEAST_ARC) as usize).max(1);
        let here = fit.min(left);
        let part = FRAC_PI_2 / here as f64;
        for j in 0..here {
            let a0 = FRAC_PI_2 + part * j as f64;
            out.push(Sector {
                ring,
                r0,
                r1,
                a0,
                a1: a0 + part,
            });
        }
        left -= here;
        ring += 1;
    }
    out
}

/// How many sectors each ring holds, for `count` HUDs.
pub fn ring_counts(count: usize) -> Vec<usize> {
    let mut counts: Vec<usize> = Vec::new();
    for s in layout(count) {
        if counts.len() <= s.ring {
            counts.push(0);
        }
        counts[s.ring] += 1;
    }
    counts
}

/// Which of `sectors` holds the point (x, y), from the rings' center, y up.
pub fn hit(sectors: &[Sector], x: f64, y: f64) -> Option<usize> {
    sectors.iter().position(|s| s.contains(x, y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::props;
    use proptest::prelude::*;

    /// R10.3: 4, then 6, 8, 10, 11 to a ring.
    #[test]
    fn rings_hold_4_6_8_10_11() {
        assert_eq!(ring_counts(0), Vec::<usize>::new());
        assert_eq!(ring_counts(1), vec![1]);
        assert_eq!(ring_counts(4), vec![4]);
        assert_eq!(ring_counts(5), vec![4, 1]);
        assert_eq!(ring_counts(12), vec![4, 6, 2]);
        assert_eq!(ring_counts(20), vec![4, 6, 8, 2]);
        assert_eq!(ring_counts(36), vec![4, 6, 8, 10, 8]);
        assert_eq!(ring_counts(39), vec![4, 6, 8, 10, 11]);
    }

    /// R10.3: the first ring starts at the quarter-disc's edge, each 64 deep, touching.
    #[test]
    fn rings_start_at_the_quarter_disc_and_touch() {
        let s = layout(5);
        assert_eq!((s[0].r0, s[0].r1), (108.0, 172.0));
        assert_eq!((s[4].r0, s[4].r1), (172.0, 236.0));
    }

    /// R10.3: a ring split evenly among its HUDs, in id order from 12 o'clock to 9.
    #[test]
    fn a_ring_is_split_evenly_from_twelve_oclock() {
        let s = layout(2);
        assert!((s[0].a0 - FRAC_PI_2).abs() < 1e-12);
        assert!((s[0].a1 - s[1].a0).abs() < 1e-12);
        assert!((s[1].a1 - PI).abs() < 1e-12);
    }

    #[test]
    fn a_click_finds_its_sector() {
        let s = layout(2);
        // Up and to the left, at 45 degrees past 12 o'clock towards 9: the first ends at 135 degrees.
        let (r, a) = (140.0, 100f64.to_radians());
        assert_eq!(hit(&s, r * a.cos(), r * a.sin()), Some(0));
        let a = 170f64.to_radians();
        assert_eq!(hit(&s, r * a.cos(), r * a.sin()), Some(1));
        assert_eq!(hit(&s, 10.0, 10.0), None, "inside the quarter-disc");
        assert_eq!(hit(&s, 100.0, -50.0), None, "below the corner");
    }

    /// R10.3: the icon in the sector, the id on its inner edge nearest 9 o'clock.
    #[test]
    fn icon_and_id_sit_inside_their_sector() {
        for s in layout(36) {
            let ((x, y), side) = s.icon();
            assert!(s.contains(x, y), "{s:?}");
            assert!(side > 0.0 && side <= (BAND * ICON_SHARE).round());
            let (lx, ly) = s.label();
            assert!(s.contains(lx, ly), "{s:?}");
        }
    }

    proptest! {
        #![proptest_config(props::config())]

        /// R10.3: sectors keep at least 52 points across at their ring's middle.
        #[test]
        fn every_sector_is_wide_enough(count in 1usize..60) {
            let s = layout(count);
            prop_assert_eq!(s.len(), count);
            for sec in s {
                let (rm, _) = sec.middle();
                prop_assert!((sec.a1 - sec.a0) * rm >= LEAST_ARC - 1e-9);
            }
        }
    }
}
