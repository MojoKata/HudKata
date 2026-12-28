//! The rolodex (R10.7, `docs/mockups/rolodex`): every HUD as a card, in id order, its window's
//! picture or its app's icon, each turned in true 3D perspective and stacked in depth, as Windows' 3D
//! Alt+Tab has them, six at a time, the selected one in front. Its deck (which cards, which one is
//! selected) is the manager's; its geometry, here, is what both drivers draw by: where each card is
//! as the deck rolls ([`placed`], [`Stage::pose`]), where a point of a card lands on the display
//! ([`Stage::project`]), the transform Core Animation takes for it ([`Stage::transform`]), the thin
//! upright strips, each an affine map, that draw it where only affine maps are had ([`Stage::strips`]),
//! which card a click is on ([`Stage::hit`]), and where the selected card's id goes ([`Stage::label`]).
//!
//! Points are the display's, y down. A card's own points are from the middle of its box, y down
//! ([`Stage::fitted`]); the world's are from the stage's center, x right, y down, z away from the
//! viewer, whose eye is [`EYE`] box widths in front of the display.

use std::f64::consts::PI;
use std::time::Duration;

use crate::geometry::Rect;
use crate::id::HudId;

/// How many cards show at a time.
pub const SHOWN: usize = 6;
/// How long a roll from one card to the next takes, easing out.
pub const ROLL: Duration = Duration::from_millis(250);
/// How far each card is turned about its upright middle, its right side away from the viewer, so the
/// part of each card behind that shows, its left, is its nearer.
pub const TURN: f64 = 28.0 * PI / 180.0;
/// The backdrop: black, this opaque.
pub const BACKDROP: f64 = 0.55;
/// A card's box: its height, for its width.
pub const ASPECT: f64 = 0.625;
/// The box's width: this much of the display's width, or less, to keep its height to [`TALL`] of the
/// display's.
const WIDE: f64 = 0.40;
const TALL: f64 = 0.45;
/// The viewer's eye, in front of the display, in box widths.
const EYE: f64 = 2.2;
/// The front card's middle, and each card's further back, in box widths (x, y, z).
const FRONT: (f64, f64, f64) = (0.30, 0.20, 0.0);
const STEP: (f64, f64, f64) = (-0.28, -0.13, 0.55);
/// The id's tab (R10.7), round as a HUD's own (R4.9): how far across, in box widths, and its gap to
/// the card.
const TAB: f64 = 0.12;
const TAB_GAP: f64 = 0.025;

/// The cards a deck shows: the HUDs, in id order, one of them selected (R10.7). The manager's own:
/// opening, rolling and choosing.
#[derive(Clone, Debug, PartialEq)]
pub struct Deck {
    ids: Vec<HudId>,
    selected: usize,
}

impl Deck {
    /// A deck of `ids`, sorted into id order, `front`'s card selected (the HUD whose window has the
    /// focus), or, with no such card, its first, or, `from_last`, its last; none for no ids.
    pub fn new(mut ids: Vec<HudId>, front: Option<HudId>, from_last: bool) -> Option<Self> {
        ids.sort();
        ids.dedup();
        let last = ids.len().checked_sub(1)?;
        let selected = match front.and_then(|f| ids.binary_search(&f).ok()) {
            Some(i) => i,
            None if from_last => last,
            None => 0,
        };
        Some(Self { ids, selected })
    }

    /// The cards' ids, in order.
    pub fn ids(&self) -> &[HudId] {
        &self.ids
    }

    /// Which card is selected.
    pub fn selected(&self) -> usize {
        self.selected
    }

    /// The selected card's id.
    pub fn selected_id(&self) -> HudId {
        self.ids[self.selected]
    }

    /// Rolls `by` cards, forward (positive) or back, round the end to the start as a rolodex goes:
    /// whether the selection moved (one card can't).
    pub fn roll(&mut self, by: i32) -> bool {
        let n = self.ids.len() as i64;
        if n < 2 || by == 0 {
            return false;
        }
        self.selected = (self.selected as i64 + i64::from(by)).rem_euclid(n) as usize;
        true
    }
}

/// A card drawn, and where: its place in the deck, and its slot, 0 in front, each card behind one
/// more, fractions as it rolls; below 0, leaving the front.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    /// Its place in the deck.
    pub card: usize,
    /// Its slot.
    pub slot: f64,
}

/// The cards of a deck of `count` drawn with the selection at `at` (fractions as it rolls, never
/// wrapped), back to front. A card's slot is where it is behind the selected one, round the deck; one
/// leaving the front as the deck rolls on shows there too, fading, as it comes in again at the back.
pub fn placed(count: usize, at: f64) -> Vec<Placed> {
    let mut out = Vec::new();
    if count == 0 {
        return out;
    }
    let n = count as f64;
    for card in 0..count {
        let q = (card as f64 - at).rem_euclid(n);
        for slot in [q, q - n] {
            if alpha(count, slot) > 0.0 {
                out.push(Placed { card, slot });
            }
        }
    }
    out.sort_by(|a, b| b.slot.total_cmp(&a.slot));
    out
}

/// How opaque a card in `slot` is, in a deck of `count`: whole from the front to the last slot shown,
/// fading out in front of the front and behind the last.
pub fn alpha(count: usize, slot: f64) -> f64 {
    let last = count.min(SHOWN) as f64 - 1.0;
    if slot < 0.0 {
        (1.0 + slot).clamp(0.0, 1.0)
    } else if slot > last {
        (last + 1.0 - slot).clamp(0.0, 1.0)
    } else {
        1.0
    }
}

/// Where a card is in the world, relative to the stage's center: its box's middle, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// Right.
    pub x: f64,
    /// Down.
    pub y: f64,
    /// Away from the viewer.
    pub z: f64,
}

/// A thin upright strip of a card: where it lands (its corners, clockwise from the top left), and the
/// affine map that draws the card's picture into it (`[a, b, c, d, e, f]`: a card's point (u, v)
/// lands at (a u + c v + e, b u + d v + f)). Together a card's strips make its perspective: each one's
/// map is exact across, and down within a quarter of how much its bottom's slope differs from its
/// top's over its width, a fraction of a point for a thin one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strip {
    /// Its corners: top left, top right, bottom right, bottom left.
    pub quad: [(f64, f64); 4],
    /// Its affine map.
    pub map: [f64; 6],
}

/// Where the rolodex is on a display: its center, and a card's box's width, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stage {
    /// The center the world is seen from, on the display.
    pub center: (f64, f64),
    /// A box's width.
    pub width: f64,
}

impl Stage {
    /// The stage on a display with `frame`: the box sized to it, and the stack of six centered on it.
    pub fn on(frame: Rect) -> Self {
        let width = (frame.w * WIDE).min(frame.h * TALL / ASPECT);
        let mid = (frame.x + frame.w / 2.0, frame.y + frame.h / 2.0);
        let at = Self { center: mid, width };
        let b = at.bounds(SHOWN, false);
        Self {
            center: (
                mid.0 - (b.x + b.w / 2.0 - mid.0),
                mid.1 - (b.y + b.h / 2.0 - mid.1),
            ),
            width,
        }
    }

    /// A box's height.
    pub fn height(&self) -> f64 {
        self.width * ASPECT
    }

    /// The eye's distance from the display, in points.
    pub fn eye(&self) -> f64 {
        EYE * self.width
    }

    /// Where a card in `slot` is.
    pub fn pose(&self, slot: f64) -> Pose {
        let w = self.width;
        Pose {
            x: (FRONT.0 + STEP.0 * slot) * w,
            y: (FRONT.1 + STEP.1 * slot) * w,
            z: (FRONT.2 + STEP.2 * slot) * w,
        }
    }

    /// Where a picture `size` points shows in a card's box: as large as fits, its shape kept, centered
    /// across and on the box's bottom, so every card's bottom is the box's; none, an icon's card, the
    /// whole box. In the card's own points.
    pub fn fitted(&self, size: Option<(f64, f64)>) -> Rect {
        let (bw, bh) = (self.width, self.height());
        let (w, h) = match size {
            Some((w, h)) if w > 0.0 && h > 0.0 => {
                let k = (bw / w).min(bh / h);
                (w * k, h * k)
            }
            _ => (bw, bh),
        };
        Rect::new(-w / 2.0, bh / 2.0 - h, w, h)
    }

    /// Where the point (u, v) of a card at `pose` lands on the display.
    pub fn project(&self, pose: &Pose, u: f64, v: f64) -> (f64, f64) {
        let x = pose.x + u * TURN.cos();
        let y = pose.y + v;
        let z = pose.z + u * TURN.sin();
        let k = self.eye() / (self.eye() + z);
        (self.center.0 + x * k, self.center.1 + y * k)
    }

    /// Where `r`, of a card at `pose`, lands: its corners, top left, top right, bottom right, bottom
    /// left.
    pub fn quad(&self, pose: &Pose, r: Rect) -> [(f64, f64); 4] {
        [
            self.project(pose, r.x, r.y),
            self.project(pose, r.x + r.w, r.y),
            self.project(pose, r.x + r.w, r.y + r.h),
            self.project(pose, r.x, r.y + r.h),
        ]
    }

    /// What the stack of `count` covers at rest, whole boxes from the front slot to the last shown, and
    /// the id's tab; `leaving`, as the deck rolls, too: a card leaving the front, one coming in behind
    /// the last, and the id's tab as it moves with the front card: where anything can be drawn. Each
    /// corner's place on the display moves one way as its slot does (a linear fraction of it), so the
    /// ends of the slots' run hold every slot between them.
    pub fn bounds(&self, count: usize, leaving: bool) -> Rect {
        let last = count.clamp(1, SHOWN) as f64 - 1.0;
        let full = self.fitted(None);
        let mut pts = Vec::new();
        let (slots, labels): (&[f64], &[f64]) = if leaving {
            (&[-1.0, last + 1.0], &[-0.5, 0.5])
        } else {
            (&[0.0, last], &[0.0])
        };
        for slot in slots {
            pts.extend(self.quad(&self.pose(*slot), full));
        }
        for slot in labels {
            let label = self.label(&self.pose(*slot), full);
            pts.push((label.x, label.y));
            pts.push((label.x + label.w, label.y + label.h));
        }
        let (x0, y0, x1, y1) = pts.iter().fold(
            (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
            |(a, b, c, d), p| (a.min(p.0), b.min(p.1), c.max(p.0), d.max(p.1)),
        );
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }

    /// A card at `pose` as Core Animation takes it: a `CATransform3D`'s m11 to m44, row by row (a point
    /// is a row times it), y up, about the middle of the card's box, the card's layer at the stage's
    /// center; the perspective in it.
    pub fn transform(&self, pose: &Pose) -> [f64; 16] {
        let (s, c) = TURN.sin_cos();
        let d = self.eye();
        [
            c,
            0.0,
            -s,
            s / d,
            0.0,
            1.0,
            0.0,
            0.0,
            s,
            0.0,
            c,
            -c / d,
            pose.x,
            -pose.y,
            -pose.z,
            1.0 + pose.z / d,
        ]
    }

    /// `r`, of a card at `pose`, in `n` thin upright strips (A4.1's look on X11): each one's corners
    /// where they land, and the affine map that draws the card there.
    pub fn strips(&self, pose: &Pose, r: Rect, n: usize) -> Vec<Strip> {
        let n = n.max(1);
        (0..n)
            .map(|j| {
                let u0 = r.x + r.w * j as f64 / n as f64;
                let u1 = r.x + r.w * (j + 1) as f64 / n as f64;
                let tl = self.project(pose, u0, r.y);
                let tr = self.project(pose, u1, r.y);
                let br = self.project(pose, u1, r.y + r.h);
                let bl = self.project(pose, u0, r.y + r.h);
                let du = (u1 - u0).max(1e-9);
                // Upright lines stay upright, so across it's exact; down, the strip's slope is the
                // mean of its top's and bottom's, its height the mean of its sides', and its middle
                // the mean of its corners: each corner off by a quarter of the strip's twist.
                let a = (tr.0 - tl.0) / du;
                let b = ((tr.1 - tl.1) + (br.1 - bl.1)) / 2.0 / du;
                let d = ((bl.1 - tl.1) + (br.1 - tr.1)) / 2.0 / r.h.max(1e-9);
                let mid = (tl.1 + tr.1 + br.1 + bl.1) / 4.0;
                let (um, vm) = ((u0 + u1) / 2.0, r.y + r.h / 2.0);
                Strip {
                    quad: [tl, tr, br, bl],
                    map: [a, b, 0.0, d, tl.0 - a * u0, mid - b * um - d * vm],
                }
            })
            .collect()
    }

    /// The card a press at `point` is on, of a deck of `count` with the selection at `at`, each card's
    /// picture at `rects[card]` in its box: the one in front of any other there, not one leaving.
    pub fn hit(&self, count: usize, at: f64, rects: &[Rect], point: (f64, f64)) -> Option<usize> {
        placed(count, at)
            .into_iter()
            .rev()
            .filter(|p| p.slot > -0.5)
            .find(|p| {
                rects
                    .get(p.card)
                    .is_some_and(|r| inside(&self.quad(&self.pose(p.slot), *r), point))
            })
            .map(|p| p.card)
    }

    /// Where the selected card's id goes (R10.7): the square of a round tab, as a HUD's own (R4.9), at
    /// the left of its picture `r`, at `pose`, its bottom on the picture's bottom.
    pub fn label(&self, pose: &Pose, r: Rect) -> Rect {
        let (x, y) = self.project(pose, r.x, r.y + r.h);
        let side = TAB * self.width;
        Rect::new(x - TAB_GAP * self.width - side, y - side, side, side)
    }
}

/// Whether `p` is inside the convex `quad`, its corners in order either way round.
pub fn inside(quad: &[(f64, f64); 4], p: (f64, f64)) -> bool {
    let mut sign = 0.0;
    for i in 0..4 {
        let (a, b) = (quad[i], quad[(i + 1) % 4]);
        let cross = (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0);
        if cross.abs() < 1e-12 {
            continue;
        }
        if sign == 0.0 {
            sign = cross.signum();
        } else if cross.signum() != sign {
            return false;
        }
    }
    true
}

/// A roll from one selection to the next (R10.7): where it is at a time, easing out over [`ROLL`]; a
/// roll begun before the last ended starts from where that one is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Roll {
    from: f64,
    to: f64,
    start: Duration,
}

impl Roll {
    /// Still, at `at`.
    pub fn still(at: f64) -> Self {
        Self {
            from: at,
            to: at,
            start: Duration::ZERO,
        }
    }

    /// Where it is at `now`.
    pub fn at(&self, now: Duration) -> f64 {
        let t = (now.saturating_sub(self.start).as_secs_f64() / ROLL.as_secs_f64()).clamp(0.0, 1.0);
        let eased = 1.0 - (1.0 - t).powi(3);
        self.from + (self.to - self.from) * eased
    }

    /// Where it ends.
    pub fn target(&self) -> f64 {
        self.to
    }

    /// Whether it has ended by `now`.
    pub fn done(&self, now: Duration) -> bool {
        now >= self.start + ROLL || self.from == self.to
    }

    /// On `by` cards more from where it is at `now`.
    pub fn toward(&mut self, now: Duration, by: f64) {
        *self = Self {
            from: self.at(now),
            to: self.to + by,
            start: now,
        };
    }

    /// On `by` cards more at once, under reduced motion (R9.1): no turning, the cards in their new
    /// places from now, any roll under way ended where it was going.
    pub fn jump(&mut self, by: f64) {
        *self = Self::still(self.to + by);
    }

    /// On `by` cards more from where it is at `now`: rolling, or, under reduced motion, at once
    /// (R9.1).
    pub fn on(&mut self, now: Duration, by: f64, animated: bool) {
        if animated {
            self.toward(now, by);
        } else {
            self.jump(by);
        }
    }
}

/// The scroll wheel in the rolodex (R10.7): its travel as cards to roll, the wheel toward the user
/// forward, as X11's wheel buttons have it, whichever way the system is set to scroll; a trackpad's
/// fine steps added up, what is left kept for the next.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wheel {
    carried: f64,
}

impl Wheel {
    /// A scroll of `cards` up and down (a wheel's notch one, a trackpad's travel a fraction), as the
    /// device reports it: toward the user negative; `inverted`, the system set to scroll the other
    /// way ("natural" scrolling), which flips it. How many cards to roll, forward positive; none for
    /// no travel up and down (a scroll sideways).
    pub fn scroll(&mut self, cards: f64, inverted: bool) -> i32 {
        if cards == 0.0 || !cards.is_finite() {
            return 0;
        }
        let toward_user = if inverted { cards } else { -cards };
        let sum = self.carried + toward_user;
        let steps = sum.trunc();
        self.carried = sum - steps;
        steps as i32
    }
}

/// A roll's frames, drawn one at a time while it lasts (R10.7): one chain of them, however many rolls
/// come meanwhile, so a run of keys doesn't draw each frame once a key. A driver asks
/// [`Frames::start`] as a roll begins, arming its frame timer only when told to, and [`Frames::next`]
/// as that timer fires.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Frames {
    armed: bool,
}

impl Frames {
    /// A roll begun: whether to arm the frame timer, none being armed.
    pub fn start(&mut self) -> bool {
        !std::mem::replace(&mut self.armed, true)
    }

    /// The frame timer fired and a frame drawn: whether to arm it again, the roll `rolling` still.
    pub fn next(&mut self, rolling: bool) -> bool {
        self.armed = rolling;
        rolling
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::props;
    use proptest::prelude::*;

    fn id(c: char) -> HudId {
        HudId::from_char(c).unwrap()
    }

    fn stage() -> Stage {
        Stage::on(Rect::new(0.0, 0.0, 1920.0, 1080.0))
    }

    fn near(a: (f64, f64), b: (f64, f64), by: f64) -> bool {
        (a.0 - b.0).abs() <= by && (a.1 - b.1).abs() <= by
    }

    /// R10.7: the cards in id order; with no HUD focused, the first selected, or the last.
    #[test]
    fn a_deck_is_in_id_order_from_its_first_or_last() {
        let d = Deck::new(vec![id('A'), id('1'), id('0'), id('1')], None, false).unwrap();
        assert_eq!(d.ids(), &[id('1'), id('0'), id('A')]);
        assert_eq!(d.selected_id(), id('1'));
        let d = Deck::new(vec![id('2'), id('1')], None, true).unwrap();
        assert_eq!(d.selected_id(), id('2'));
        assert_eq!(Deck::new(vec![], None, false), None);
        assert_eq!(Deck::new(vec![], Some(id('1')), true), None);
    }

    /// R10.7: the focused HUD's card is selected, forward or back; an id with no card is no HUD
    /// focused.
    #[test]
    fn a_deck_opens_on_the_focused_huds_card() {
        let ids = vec![id('3'), id('1'), id('2')];
        for from_last in [false, true] {
            let d = Deck::new(ids.clone(), Some(id('2')), from_last).unwrap();
            assert_eq!((d.selected(), d.selected_id()), (1, id('2')));
        }
        let d = Deck::new(ids.clone(), Some(id('9')), false).unwrap();
        assert_eq!(d.selected_id(), id('1'));
        let d = Deck::new(ids, Some(id('9')), true).unwrap();
        assert_eq!(d.selected_id(), id('3'));
    }

    /// R10.7: rolling goes round, forward and back; one card doesn't roll.
    #[test]
    fn a_deck_rolls_round_its_ends() {
        let mut d = Deck::new(vec![id('1'), id('2'), id('3')], None, false).unwrap();
        assert!(d.roll(1));
        assert_eq!(d.selected_id(), id('2'));
        assert!(d.roll(-2));
        assert_eq!(d.selected_id(), id('3'));
        assert!(d.roll(1));
        assert_eq!(d.selected(), 0);
        assert!(!d.roll(0));
        let mut one = Deck::new(vec![id('1')], None, false).unwrap();
        assert!(!one.roll(1));
        assert_eq!(one.selected(), 0);
    }

    /// R10.7: six at a time, back to front, the selected in front.
    #[test]
    fn six_show_at_a_time_the_selected_in_front() {
        let p = placed(9, 2.0);
        assert_eq!(p.len(), SHOWN);
        assert_eq!(p.last().unwrap(), &Placed { card: 2, slot: 0.0 });
        assert_eq!(p[0], Placed { card: 7, slot: 5.0 });
        let slots: Vec<f64> = p.iter().map(|x| x.slot).collect();
        assert!(slots.windows(2).all(|w| w[0] > w[1]), "{slots:?}");
    }

    /// R10.7: fewer than six, each once; behind the last comes the first again.
    #[test]
    fn fewer_than_six_show_each_once_round_the_deck() {
        let p = placed(3, 2.0);
        let mut cards: Vec<(usize, f64)> = p.iter().map(|x| (x.card, x.slot)).collect();
        cards.sort_by_key(|a| a.0);
        assert_eq!(cards, vec![(0, 1.0), (1, 2.0), (2, 0.0)]);
        assert!(placed(0, 0.0).is_empty());
        assert_eq!(placed(1, 0.0), vec![Placed { card: 0, slot: 0.0 }]);
    }

    /// R10.7: halfway through a roll, the front card leaves fading, and comes in again at the back.
    #[test]
    fn rolling_on_the_front_card_leaves_and_comes_in_at_the_back() {
        let p = placed(3, 0.5);
        let front: Vec<f64> = p.iter().filter(|x| x.card == 0).map(|x| x.slot).collect();
        assert_eq!(front, vec![2.5, -0.5]);
        assert_eq!(alpha(3, 2.5), 0.5);
        assert_eq!(alpha(3, -0.5), 0.5);
        // With more than six, the one coming in at the back is another.
        let p = placed(8, 0.5);
        assert!(p.iter().any(|x| x.card == 6 && (x.slot - 5.5).abs() < 1e-9));
        assert!(p.iter().any(|x| x.card == 0 && (x.slot + 0.5).abs() < 1e-9));
        assert!(!p.iter().any(|x| x.card == 0 && x.slot > 0.0));
    }

    #[test]
    fn a_card_fades_only_past_the_ends() {
        assert_eq!(alpha(9, 0.0), 1.0);
        assert_eq!(alpha(9, 5.0), 1.0);
        assert_eq!(alpha(9, 5.75), 0.25);
        assert_eq!(alpha(9, 6.0), 0.0);
        assert_eq!(alpha(9, -1.0), 0.0);
        assert_eq!(alpha(2, 1.5), 0.5);
    }

    /// R10.7: centered on the display, its box sized to it.
    #[test]
    fn the_stage_is_centered_on_its_display() {
        let frame = Rect::new(1920.0, 0.0, 1920.0, 1080.0);
        let s = Stage::on(frame);
        assert_eq!(s.width, 768.0);
        assert_eq!(s.height(), 480.0);
        let b = s.bounds(SHOWN, false);
        assert!(near(
            (b.x + b.w / 2.0, b.y + b.h / 2.0),
            (2880.0, 540.0),
            0.01
        ));
        assert!(frame.contains(b), "{b:?}");
        let all = s.bounds(SHOWN, true);
        assert!(all.contains(b) && all.w > b.w, "{all:?}");
        assert!(s.bounds(2, false).w < b.w);
        // A tall display keeps the box's height to its own.
        let tall = Stage::on(Rect::new(0.0, 0.0, 1080.0, 600.0));
        assert_eq!(tall.width, 600.0 * TALL / ASPECT);
    }

    /// R10.7: each card further back is up, left, and smaller.
    #[test]
    fn each_card_back_is_further_up_left_and_smaller() {
        let s = stage();
        let full = s.fitted(None);
        let mut last: Option<[(f64, f64); 4]> = None;
        for slot in 0..SHOWN {
            let q = s.quad(&s.pose(slot as f64), full);
            if let Some(l) = last {
                assert!(q[0].0 < l[0].0 && q[0].1 < l[0].1, "{q:?} {l:?}");
                assert!(q[2].1 - q[1].1 < l[2].1 - l[1].1);
            }
            last = Some(q);
        }
    }

    /// R10.7: turned in perspective, the card's right side away: shorter than its left; upright lines
    /// stay upright.
    #[test]
    fn a_card_is_turned_its_right_side_away() {
        let s = stage();
        let q = s.quad(&s.pose(0.0), s.fitted(None));
        let left = q[3].1 - q[0].1;
        let right = q[2].1 - q[1].1;
        assert!(right < left * 0.95, "{left} {right}");
        assert!((q[0].0 - q[3].0).abs() < 1e-9 && (q[1].0 - q[2].0).abs() < 1e-9);
    }

    /// R10.7: a picture keeps its shape, as large as fits, on the box's bottom; an icon's card is the
    /// box.
    #[test]
    fn a_picture_fits_its_box_on_the_bottom() {
        let s = stage();
        let (bw, bh) = (s.width, s.height());
        assert_eq!(s.fitted(None), Rect::new(-bw / 2.0, -bh / 2.0, bw, bh));
        let wide = s.fitted(Some((1600.0, 400.0)));
        assert_eq!((wide.w, wide.h), (bw, bw / 4.0));
        assert_eq!(wide.y + wide.h, bh / 2.0);
        let tall = s.fitted(Some((300.0, 600.0)));
        assert_eq!((tall.w, tall.h), (bh / 2.0, bh));
        assert_eq!(tall.x, -bh / 4.0);
        assert_eq!(s.fitted(Some((0.0, 10.0))), s.fitted(None));
    }

    /// R10.7: Core Animation's transform, with its perspective, lands each point where the projection
    /// does (y up, from the stage's center).
    #[test]
    fn the_transform_lands_points_as_the_projection() {
        let s = stage();
        for slot in [-0.5, 0.0, 2.0, 5.0] {
            let pose = s.pose(slot);
            let m = s.transform(&pose);
            for (u, v) in [(-300.0, -200.0), (300.0, 200.0), (0.0, 0.0), (120.0, -40.0)] {
                // A row (u, v up, 0, 1) times m.
                let row = [u, -v, 0.0, 1.0];
                let col = |k: usize| (0..4).map(|i| row[i] * m[i * 4 + k]).sum::<f64>();
                let (x, y, w) = (col(0), col(1), col(3));
                let got = (s.center.0 + x / w, s.center.1 - y / w);
                assert!(near(got, s.project(&pose, u, v), 1e-6), "{slot} {u} {v}");
            }
        }
    }

    /// R10.7, A4.1: the strips tile the card, and, 11 points wide, each one's map lands its corners
    /// within half a point of where the perspective has them.
    #[test]
    fn the_strips_tile_the_card_and_map_it_closely() {
        let s = stage();
        let pose = s.pose(0.0);
        let r = s.fitted(Some((1200.0, 800.0)));
        let strips = s.strips(&pose, r, 64);
        assert_eq!(strips.len(), 64);
        let q = s.quad(&pose, r);
        assert!(near(strips[0].quad[0], q[0], 1e-9));
        assert!(near(strips[63].quad[2], q[2], 1e-9));
        for pair in strips.windows(2) {
            assert!(near(pair[0].quad[1], pair[1].quad[0], 1e-9));
        }
        for (j, st) in strips.iter().enumerate() {
            let [a, b, c, d, e, f] = st.map;
            let at = |u: f64, v: f64| (a * u + c * v + e, b * u + d * v + f);
            let u0 = r.x + r.w * j as f64 / 64.0;
            let u1 = r.x + r.w * (j + 1) as f64 / 64.0;
            for (k, (u, v)) in [(u0, r.y), (u1, r.y), (u1, r.y + r.h), (u0, r.y + r.h)]
                .into_iter()
                .enumerate()
            {
                assert!((at(u, v).0 - st.quad[k].0).abs() < 1e-6, "across, exact");
                assert!(near(at(u, v), st.quad[k], 0.5), "{j} {k}");
            }
        }
        assert_eq!(s.strips(&pose, r, 0).len(), 1);
    }

    /// R10.7: a click finds the card in front of any other there; none outside the cards.
    #[test]
    fn a_click_finds_the_card_in_front() {
        let s = stage();
        let rects = vec![s.fitted(None); 4];
        let front = s.quad(&s.pose(0.0), rects[0]);
        let mid = |q: &[(f64, f64); 4]| {
            (
                (q[0].0 + q[1].0 + q[2].0 + q[3].0) / 4.0,
                (q[0].1 + q[1].1 + q[2].1 + q[3].1) / 4.0,
            )
        };
        assert_eq!(s.hit(4, 1.0, &rects, mid(&front)), Some(1));
        // The top left of the card behind, which the front one doesn't cover.
        let behind = s.quad(&s.pose(1.0), rects[0]);
        let peek = (behind[0].0 + 4.0, behind[0].1 + 4.0);
        assert_eq!(s.hit(4, 1.0, &rects, peek), Some(2));
        assert_eq!(s.hit(4, 1.0, &rects, (0.0, 1079.0)), None);
        assert_eq!(s.hit(4, 1.0, &[], mid(&front)), None);
    }

    /// R10.7: the id's tab is left of the picture, its bottom on the picture's, round as a HUD's own:
    /// a square.
    #[test]
    fn the_id_sits_left_of_the_picture_on_its_bottom() {
        let s = stage();
        let pose = s.pose(0.0);
        let r = s.fitted(Some((800.0, 600.0)));
        let t = s.label(&pose, r);
        let bl = s.project(&pose, r.x, r.y + r.h);
        assert!((t.y + t.h - bl.1).abs() < 1e-9);
        assert!(t.x + t.w < bl.0);
        assert!(t.h > 0.0 && t.w == t.h);
    }

    #[test]
    fn inside_takes_either_winding() {
        let q = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
        let rev = [q[3], q[2], q[1], q[0]];
        assert!(inside(&q, (5.0, 5.0)) && inside(&rev, (5.0, 5.0)));
        assert!(!inside(&q, (11.0, 5.0)) && !inside(&rev, (-1.0, 5.0)));
        assert!(inside(&q, (0.0, 5.0)), "on an edge");
    }

    /// R10.7: a roll eases out to its end; one begun midway starts where the last one is.
    #[test]
    fn a_roll_eases_out_and_restarts_from_where_it_is() {
        let mut r = Roll::still(2.0);
        assert!(r.done(Duration::ZERO));
        assert_eq!(r.at(Duration::from_secs(1)), 2.0);
        let t0 = Duration::from_secs(10);
        r.toward(t0, 1.0);
        assert_eq!(r.target(), 3.0);
        assert!(!r.done(t0));
        let half = r.at(t0 + ROLL / 2);
        assert!(half > 2.5 && half < 3.0, "{half}");
        r.toward(t0 + ROLL / 2, 1.0);
        assert_eq!(r.at(t0 + ROLL / 2), half);
        assert_eq!(r.target(), 4.0);
        assert_eq!(r.at(t0 + ROLL * 3), 4.0);
        assert!(r.done(t0 + ROLL * 3));
    }

    /// R9.1: under reduced motion a roll doesn't turn: the cards are in their new places at once,
    /// and one under way ends where it was going, then on.
    #[test]
    fn under_reduced_motion_a_roll_is_at_once() {
        let mut r = Roll::still(2.0);
        let t0 = Duration::from_secs(10);
        r.on(t0, 1.0, false);
        assert_eq!((r.at(t0), r.target()), (3.0, 3.0));
        assert!(r.done(t0), "nothing to draw a frame at a time");
        r.on(t0, 1.0, true);
        assert!(!r.done(t0) && r.at(t0) == 3.0, "rolling");
        r.on(t0 + ROLL / 2, -1.0, false);
        assert_eq!((r.at(t0 + ROLL / 2), r.target()), (3.0, 3.0));
        assert!(r.done(t0 + ROLL / 2));
    }

    /// R10.7: the wheel toward the user rolls forward whichever way the system scrolls; a scroll
    /// sideways rolls nothing; a trackpad's fine steps add up to a card.
    #[test]
    fn the_wheel_toward_the_user_rolls_forward() {
        let mut w = Wheel::default();
        assert_eq!(w.scroll(-1.0, false), 1, "toward the user, as reported");
        assert_eq!(w.scroll(1.0, false), -1);
        assert_eq!(w.scroll(1.0, true), 1, "natural scrolling: flipped");
        assert_eq!(w.scroll(-1.0, true), -1);
        assert_eq!(w.scroll(0.0, false), 0, "sideways");
        assert_eq!(w.scroll(-0.0, true), 0);
        assert_eq!(w.scroll(f64::NAN, false), 0);
        assert_eq!(w.scroll(-0.4, false), 0);
        assert_eq!(w.scroll(-0.4, false), 0);
        assert_eq!(w.scroll(-0.4, false), 1, "fine steps add up");
        assert_eq!(w.scroll(-2.0, false), 2);
    }

    /// R10.7: rolls begun while a roll's frames run join that chain; once it ends, the next roll
    /// starts one.
    #[test]
    fn rolls_share_one_chain_of_frames() {
        let mut f = Frames::default();
        assert!(f.start(), "the first roll arms the timer");
        assert!(!f.start(), "a second, mid-roll, doesn't");
        assert!(f.next(true));
        assert!(!f.start());
        assert!(!f.next(false), "the roll over: no more frames");
        assert!(f.start(), "the next roll arms it again");
    }

    proptest! {
        #![proptest_config(props::config())]

        /// R10.7: every card shows once, in a whole slot, while the deck is still; no more than six.
        #[test]
        fn still_each_card_shows_once(count in 1usize..40, at in -80i32..80) {
            let p = placed(count, at as f64);
            prop_assert_eq!(p.len(), count.min(SHOWN));
            for x in &p {
                prop_assert!(x.slot >= 0.0 && x.slot < SHOWN as f64 && x.slot.fract() == 0.0);
            }
            let sel = (at as i64).rem_euclid(count as i64) as usize;
            prop_assert_eq!(p.last().map(|x| x.card), Some(sel));
        }

        /// R10.7: mid-roll, every card drawn, its picture any shape, and the id's tab beside the one
        /// nearest the front, are inside what the stack can reach, so the panel showing it cuts
        /// nothing off: the card leaving the front, and the one coming in behind the last.
        #[test]
        fn mid_roll_every_card_is_inside_the_bounds(
            count in 1usize..40,
            at in -80.0f64..80.0,
            w in 50.0f64..4000.0,
            h in 50.0f64..4000.0,
        ) {
            let s = stage();
            let b = s.bounds(count, true);
            let holds = |p: (f64, f64)| {
                p.0 >= b.x - 1e-6 && p.0 <= b.x + b.w + 1e-6
                    && p.1 >= b.y - 1e-6 && p.1 <= b.y + b.h + 1e-6
            };
            let r = s.fitted(Some((w, h)));
            for p in placed(count, at) {
                let pose = s.pose(p.slot);
                for c in s.quad(&pose, r) {
                    prop_assert!(holds(c), "slot {}: {:?} outside {:?}", p.slot, c, b);
                }
                if p.slot.abs() < 0.5 {
                    let t = s.label(&pose, r);
                    prop_assert!(holds((t.x, t.y)) && holds((t.x + t.w, t.y + t.h)), "tab {:?}", t);
                }
            }
        }

        /// R10.7: mid-roll, the cards' opacities add up to the cards shown still.
        #[test]
        fn mid_roll_the_cards_fade_into_each_other(count in 1usize..40, at in -80.0f64..80.0) {
            let total: f64 = placed(count, at).iter().map(|x| alpha(count, x.slot)).sum();
            prop_assert!((total - count.min(SHOWN) as f64).abs() < 1e-6, "{}", total);
        }
    }
}
