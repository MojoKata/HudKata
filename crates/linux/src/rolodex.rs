//! The rolodex on X11 (R10.7, A4.1): every HUD a card, turned in true 3D perspective and stacked in
//! depth, over the display under the mouse darkened. `tiny-skia` has only affine transforms, so each
//! card is drawn in thin upright strips, each its own affine map ([`Stage::strips`]), which together
//! make the perspective; the core's [`Stage`] says where everything goes. A roll is drawn a frame at a
//! time, at the overlay's rate ([`crate::slide::FRAME`]). Two of HudKata's override-redirect panels show
//! it: the backdrop, the display's size, black at [`BACKDROP`] and drawn by the X server itself, and the
//! cards' panel over it, as large as the stack can reach, which takes the keyboard.
//!
//! The drawing is pure (a [`Canvas`] from the cards and where the deck is), tested apart from X.

use std::time::Instant;

use hudkata_core::frame::{self, TAB_BORDER, TAB_INSET};
use hudkata_core::geometry::Rect;
use hudkata_core::id::HudId;
use hudkata_core::rolodex::{BACKDROP, Placed, Roll, Stage, alpha, placed};
use tiny_skia::{
    FillRule, FilterQuality, IntSize, Paint, PathBuilder, Pattern, Pixmap, PixmapPaint, SpreadMode,
    Transform,
};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, PropMode};
use x11rb::wrapper::ConnectionExt as _;

use crate::draw::{self, Canvas, Fonts, NAVY, ORANGE, Rgba};
use crate::hudwindow::{Icon, hud_color, icon_pixmap};
use crate::panel::Panel;
use crate::scale::Scale;
use crate::views;
use crate::x::{Error, X};

/// A strip's width on the display, about: thin enough that its map is within a fraction of a pixel.
pub const STRIP: f64 = 6.0;
/// The cards' panel's name, for the end-to-end tests to find it.
pub const NAME: &str = "HudKata rolodex";

/// A card: its HUD, its look (the window's picture, or its app's icon on navy) at the size it shows in
/// front, and where that is in its box ([`Stage::fitted`]).
pub struct Card {
    /// The HUD's id.
    pub id: HudId,
    /// Its look, a pixel a point in front at the desktop's scale (R6.6): its points times the
    /// scale.
    pub look: Pixmap,
    /// Where it is in its box.
    pub rect: Rect,
    /// Pinned (R4.9): its id's tab has its colors flipped, as the HUD's own.
    pub pinned: bool,
}

impl Card {
    /// HUD `id`'s card, `pinned` or not: its look and where that is in its box; none to be had, a
    /// plain navy card filling `full`, its box, so the cards are always one for each of the core's, in
    /// its order, and a click or the card in front is the HUD the core has there.
    pub fn new(id: HudId, look: Option<(Pixmap, Rect)>, full: Rect, pinned: bool) -> Self {
        let (look, rect) = look.unwrap_or_else(|| {
            let mut plain = Pixmap::new(1, 1).expect("a pixel");
            plain.fill(tiny_skia::Color::from_rgba8(NAVY.0, NAVY.1, NAVY.2, 255));
            (plain, full)
        });
        Self {
            id,
            look,
            rect,
            pinned,
        }
    }
}

/// A window's picture as a card's look: `pixels` as the X server gives them (blue, green, red, then
/// alpha, premultiplied, or unused if `opaque`), `size` pixels, made `to` in size.
pub fn picture_look(pixels: &[u8], size: (u16, u16), opaque: bool, to: Rect) -> Option<Pixmap> {
    let mut data = pixels.to_vec();
    for p in data.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
        if opaque {
            p[3] = 255;
        } else {
            // Premultiplied, as tiny-skia has it: no channel above its alpha.
            let a = p[3];
            for c in &mut p[..3] {
                *c = (*c).min(a);
            }
        }
    }
    let src = Pixmap::from_vec(data, IntSize::from_wh(size.0 as u32, size.1 as u32)?)?;
    // Made its size on the X server already, it's kept as it is.
    if (f64::from(size.0), f64::from(size.1)) == (to.w.round().max(1.0), to.h.round().max(1.0)) {
        return Some(src);
    }
    scaled(&src, to)
}

fn scaled(src: &Pixmap, to: Rect) -> Option<Pixmap> {
    let (w, h) = (to.w.round().max(1.0), to.h.round().max(1.0));
    let mut out = Pixmap::new(w as u32, h as u32)?;
    let paint = PixmapPaint {
        quality: FilterQuality::Bicubic,
        ..PixmapPaint::default()
    };
    out.draw_pixmap(
        0,
        0,
        src.as_ref(),
        &paint,
        Transform::from_scale(
            (w / src.width() as f64) as f32,
            (h / src.height() as f64) as f32,
        ),
        None,
    );
    Some(out)
}

/// The look of a HUD whose window has gone (R10.7): a navy card the size of `to` (points), drawn at
/// `scale`, bordered in its HUD's color, its app's icon large in its middle; no icon to be had,
/// HudKata's mark.
pub fn icon_look(id: HudId, icon: Option<&Icon>, to: Rect, scale: Scale) -> Option<Pixmap> {
    let (w, h) = (to.w.round().max(1.0), to.h.round().max(1.0));
    let mut c = Canvas::scaled(w as u32, h as u32, scale)?;
    let card = draw::rounded(1.5, 1.5, w - 3.0, h - 3.0, 12.0, [true; 4])?;
    c.fill(&card, NAVY);
    c.stroke(&card, hud_color(id), 3.0);
    let side = w.min(h) * 0.5;
    match icon.and_then(icon_pixmap) {
        Some(p) => {
            let k = side / p.width().max(p.height()) as f64;
            c.picture(
                &p,
                k,
                (
                    (w - p.width() as f64 * k) / 2.0,
                    (h - p.height() as f64 * k) / 2.0,
                ),
            );
        }
        None => {
            if let Some(m) = draw::mark(w / 2.0, h / 2.0, side / 2.0) {
                c.stroke(&m, ORANGE, (side / 24.0).max(2.0));
            }
        }
    }
    Some(c.pixmap)
}

/// The selected card's id (R10.7), in `r` (the canvas's points, a square): its HUD's own tab (R4.9),
/// larger: a circle in the muted color, bordered in the bright one, the id bright; the two flipped
/// while `pinned`; `fade`, how opaque.
pub fn id_tab(c: &mut Canvas, fonts: &mut Fonts, id: HudId, pinned: bool, r: Rect, fade: f64) {
    let a = (255.0 * fade.clamp(0.0, 1.0)).round() as u8;
    let with = |mut c: Rgba| {
        c.3 = (c.3 as f64 * a as f64 / 255.0).round() as u8;
        c
    };
    let at = |of: f64| frame::tab_scaled(of, r.w);
    let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
    let bright = hud_color(id);
    let muted = draw::muted(bright);
    if let Some(disc) = draw::circle(cx, cy, r.w / 2.0 - at(TAB_INSET)) {
        c.fill(&disc, with(if pinned { bright } else { muted }));
        c.stroke(&disc, with(bright), at(TAB_BORDER));
    }
    c.text(
        fonts,
        &id.to_string(),
        at(views::TAB_TEXT),
        true,
        with(if pinned { muted } else { bright }),
        (cx, cy),
    );
}

/// The cards drawn with the deck at `at` (fractions as it rolls), on `stage`, in a canvas over `area`
/// (the display's points) at `scale`: back to front, each in strips, fading at the ends; the card nearest the
/// front with its id beside it.
pub fn draw(
    fonts: &mut Fonts,
    stage: &Stage,
    area: Rect,
    cards: &[Card],
    at: f64,
    scale: Scale,
) -> Option<Canvas> {
    let mut c = Canvas::scaled(area.w as u32, area.h as u32, scale)?;
    let mut scratch = Pixmap::new(c.pixmap.width(), c.pixmap.height())?;
    draw_into(&mut c, &mut scratch, fonts, stage, area, cards, at);
    Some(c)
}

/// The same, into `c`, cleared first: the one canvas a rolodex keeps, drawn again each frame. A card
/// that fades is drawn whole in `scratch`, as large as `c`, and laid on `c` once at its fade, so its
/// strips' overlaps don't show as stripes.
pub fn draw_into(
    c: &mut Canvas,
    scratch: &mut Pixmap,
    fonts: &mut Fonts,
    stage: &Stage,
    area: Rect,
    cards: &[Card],
    at: f64,
) {
    c.pixmap.fill(tiny_skia::Color::TRANSPARENT);
    let ts = c.transform();
    let count = cards.len();
    let mut front: Option<(Placed, f64)> = None;
    for p in placed(count, at) {
        let card = &cards[p.card];
        let fade = alpha(count, p.slot);
        if fade >= 1.0 {
            card_strips(&mut c.pixmap, ts, stage, area, card, p.slot);
        } else {
            faded(&mut c.pixmap, ts, scratch, stage, area, card, p.slot, fade);
        }
        if p.slot.abs() < 0.5 {
            front = Some((p, 1.0 - 2.0 * p.slot.abs()));
        }
    }
    if let Some((p, fade)) = front {
        let card = &cards[p.card];
        let t = stage.label(&stage.pose(p.slot), card.rect);
        let t = Rect::new(t.x - area.x, t.y - area.y, t.w, t.h);
        id_tab(c, fonts, card.id, card.pinned, t, fade);
    }
}

/// A card fading: drawn opaque in `scratch`, over the part of it the card can reach, cleared first,
/// then that part laid on `onto` at `fade`, once; `ts`, from the canvas's points to its pixels.
#[allow(
    clippy::too_many_arguments,
    reason = "the card's drawing, as card_strips has it, and its fade"
)]
fn faded(
    onto: &mut Pixmap,
    ts: Transform,
    scratch: &mut Pixmap,
    stage: &Stage,
    area: Rect,
    card: &Card,
    slot: f64,
    fade: f64,
) {
    let q = stage.quad(&stage.pose(slot), card.rect);
    let (w, h) = (onto.width() as f64, onto.height() as f64);
    // Its corners' reach, a strip's overlap and the edges' smoothing past it, in whole pixels.
    let (sx, sy) = (f64::from(ts.sx), f64::from(ts.sy));
    let x0 = ((q.iter().map(|p| p.0).fold(f64::MAX, f64::min) - area.x) * sx - 2.0).floor();
    let y0 = ((q.iter().map(|p| p.1).fold(f64::MAX, f64::min) - area.y) * sy - 2.0).floor();
    let x1 = ((q.iter().map(|p| p.0).fold(f64::MIN, f64::max) - area.x) * sx + 2.0).ceil();
    let y1 = ((q.iter().map(|p| p.1).fold(f64::MIN, f64::max) - area.y) * sy + 2.0).ceil();
    let Some(reach) = tiny_skia::Rect::from_ltrb(
        x0.max(0.0) as f32,
        y0.max(0.0) as f32,
        x1.min(w) as f32,
        y1.min(h) as f32,
    ) else {
        return;
    };
    let clear = Paint {
        blend_mode: tiny_skia::BlendMode::Clear,
        ..Paint::default()
    };
    scratch.fill_rect(reach, &clear, Transform::identity(), None);
    card_strips(scratch, ts, stage, area, card, slot);
    let paint = Paint {
        shader: Pattern::new(
            scratch.as_ref(),
            SpreadMode::Pad,
            FilterQuality::Nearest,
            fade as f32,
            Transform::identity(),
        ),
        anti_alias: false,
        ..Paint::default()
    };
    onto.fill_rect(reach, &paint, Transform::identity(), None);
}

/// A card drawn opaque in `c`, strip by strip, `ts` taking its points to `c`'s pixels.
fn card_strips(c: &mut Pixmap, ts: Transform, stage: &Stage, area: Rect, card: &Card, slot: f64) {
    let pose = stage.pose(slot);
    let r = card.rect;
    let q = stage.quad(&pose, r);
    // As wide in pixels as a strip is, at any scale.
    let wide = ((q[1].0 - q[0].0) * f64::from(ts.sx)).abs().max(1.0);
    let n = ((wide / STRIP).ceil() as usize).clamp(4, 400);
    let (lw, lh) = (card.look.width() as f64, card.look.height() as f64);
    // The look's pixels to the card's own points.
    let to_card = Transform::from_row(
        (r.w / lw) as f32,
        0.0,
        0.0,
        (r.h / lh) as f32,
        r.x as f32,
        r.y as f32,
    );
    let strips = stage.strips(&pose, r, n);
    let last = strips.len() - 1;
    for (j, s) in strips.iter().enumerate() {
        let [a, b, cc, d, e, f] = s.map;
        let map = Transform::from_row(
            a as f32,
            b as f32,
            cc as f32,
            d as f32,
            (e - area.x) as f32,
            (f - area.y) as f32,
        )
        .pre_concat(to_card);
        // A strip reaches a little over the next, so no seam shows between them.
        let over = if j < last { 0.75 } else { 0.0 };
        let [tl, tr, br, bl] = s.quad;
        let mut pb = PathBuilder::new();
        pb.move_to((tl.0 - area.x) as f32, (tl.1 - area.y) as f32);
        pb.line_to((tr.0 + over - area.x) as f32, (tr.1 - area.y) as f32);
        pb.line_to((br.0 + over - area.x) as f32, (br.1 - area.y) as f32);
        pb.line_to((bl.0 - area.x) as f32, (bl.1 - area.y) as f32);
        pb.close();
        let Some(path) = pb.finish() else { continue };
        let paint = Paint {
            shader: Pattern::new(
                card.look.as_ref(),
                SpreadMode::Pad,
                FilterQuality::Bilinear,
                1.0,
                map,
            ),
            anti_alias: true,
            ..Paint::default()
        };
        c.fill_path(&path, &paint, FillRule::Winding, ts, None);
    }
}

/// The rolodex showing: its two panels, where it is, its cards, and its roll; and the one canvas and
/// the one buffer of the X server's pixels that each frame is drawn in, kept from frame to frame.
pub struct RolodexUi {
    backdrop: Panel,
    panel: Panel,
    /// Where the cards' panel is, in points.
    area: Rect,
    stage: Stage,
    cards: Vec<Card>,
    roll: Roll,
    start: Instant,
    canvas: Canvas,
    scratch: Pixmap,
    bgra: Vec<u8>,
}

impl RolodexUi {
    /// Opens it on the display at `display` (points) with `cards`, `selected` in front, drawn at
    /// `scale`: the backdrop, then the cards over it, which take the keyboard.
    pub fn open(
        x: &X,
        fonts: &mut Fonts,
        display: Rect,
        cards: Vec<Card>,
        selected: usize,
        scale: Scale,
    ) -> Result<Self, Error> {
        let stage = Stage::on(display);
        let b = stage.bounds(cards.len(), true);
        let (x0, y0) = (b.x.max(display.x).floor(), b.y.max(display.y).floor());
        let (x1, y1) = (
            (b.x + b.w).min(display.x + display.w).ceil(),
            (b.y + b.h).min(display.y + display.h).ceil(),
        );
        let area = Rect::new(x0, y0, (x1 - x0).max(1.0), (y1 - y0).max(1.0));
        let canvas = Canvas::scaled(area.w as u32, area.h as u32, scale).ok_or("no canvas")?;
        let scratch =
            Pixmap::new(canvas.pixmap.width(), canvas.pixmap.height()).ok_or("no canvas")?;
        let backdrop = Panel::new(x, scale.rect_pixels(display), true)?;
        let panel = match Panel::new(x, canvas.frame_at((area.x, area.y)), true) {
            Ok(p) => p,
            Err(e) => {
                backdrop.destroy(x);
                return Err(e);
            }
        };
        let mut ui = Self {
            backdrop,
            panel,
            area,
            stage,
            cards,
            roll: Roll::still(selected as f64),
            start: Instant::now(),
            canvas,
            scratch,
            bgra: Vec::new(),
        };
        // Failing part way, nothing is left on the screen, nor held.
        match ui.start(x, fonts) {
            Ok(()) => Ok(ui),
            Err(e) => {
                ui.close(x);
                Err(e)
            }
        }
    }

    /// Puts its panels on the screen: the backdrop darkened, then the cards over it, drawn.
    fn start(&mut self, x: &X, fonts: &mut Fonts) -> Result<(), Error> {
        let shade = (BACKDROP * 255.0).round() as u32;
        x.conn.change_window_attributes(
            self.backdrop.window,
            &ChangeWindowAttributesAux::new().background_pixel(shade << 24),
        )?;
        self.backdrop.raise(x)?;
        x.conn.change_property8(
            PropMode::REPLACE,
            self.panel.window,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            NAME.as_bytes(),
        )?;
        self.panel.raise(x)?;
        self.show(x, fonts)?;
        x.conn.flush()?;
        Ok(())
    }

    /// The cards' panel's window, which has the keyboard; and the backdrop's.
    pub fn windows(&self) -> (u32, u32) {
        (self.panel.window, self.backdrop.window)
    }

    /// Draws it as it is now, in its canvas and buffer.
    pub fn show(&mut self, x: &X, fonts: &mut Fonts) -> Result<(), Error> {
        let at = self.roll.at(self.start.elapsed());
        draw_into(
            &mut self.canvas,
            &mut self.scratch,
            fonts,
            &self.stage,
            self.area,
            &self.cards,
            at,
        );
        self.canvas.bgra_into(&mut self.bgra);
        let p = &self.canvas.pixmap;
        self.panel
            .put(x, (p.width() as u16, p.height() as u16), &self.bgra)
    }

    /// Rolls on `by` cards, from where it is: `animated`, turning, a frame at a time; else, under
    /// reduced motion, the cards in their new places at once (R9.1).
    pub fn roll(&mut self, by: i32, animated: bool) {
        self.roll.on(self.start.elapsed(), f64::from(by), animated);
    }

    /// Whether a roll is under way.
    pub fn rolling(&self) -> bool {
        !self.roll.done(self.start.elapsed())
    }

    /// The card at `at` (the screen's points), if one is there.
    pub fn hit(&self, at: (f64, f64)) -> Option<HudId> {
        let rects: Vec<Rect> = self.cards.iter().map(|c| c.rect).collect();
        let now = self.roll.at(self.start.elapsed());
        self.stage
            .hit(self.cards.len(), now, &rects, at)
            .map(|i| self.cards[i].id)
    }

    /// Takes it off the screen.
    pub fn close(self, x: &X) {
        self.panel.destroy(x);
        self.backdrop.destroy(x);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(c: char) -> HudId {
        HudId::from_char(c).unwrap()
    }

    fn stage() -> (Stage, Rect) {
        let display = Rect::new(0.0, 0.0, 1920.0, 1080.0);
        let s = Stage::on(display);
        let b = s.bounds(6, true);
        let area = Rect::new(b.x.floor(), b.y.floor(), b.w.ceil(), b.h.ceil());
        (s, area)
    }

    fn solid(stage: &Stage, size: (f64, f64), color: Rgba) -> (Pixmap, Rect) {
        let rect = stage.fitted(Some(size));
        let mut p = Pixmap::new(rect.w as u32, rect.h as u32).unwrap();
        p.fill(tiny_skia::Color::from_rgba8(color.0, color.1, color.2, 255));
        (p, rect)
    }

    fn at(c: &Canvas, area: Rect, p: (f64, f64)) -> Rgba {
        c.at((p.0 - area.x) as u32, (p.1 - area.y) as u32).unwrap()
    }

    fn mid(q: &[(f64, f64); 4]) -> (f64, f64) {
        (
            (q[0].0 + q[1].0 + q[2].0 + q[3].0) / 4.0,
            (q[0].1 + q[1].1 + q[2].1 + q[3].1) / 4.0,
        )
    }

    /// R10.7: the cards drawn where the core's perspective has them, the front one over those behind;
    /// clear outside them; the selected card's id beside it.
    #[test]
    fn the_cards_are_drawn_where_the_perspective_has_them() {
        let (s, area) = stage();
        let red = Rgba(200, 30, 30, 255);
        let green = Rgba(30, 200, 30, 255);
        let (l0, r0) = solid(&s, (800.0, 500.0), red);
        let (l1, r1) = solid(&s, (800.0, 500.0), green);
        let cards = vec![
            Card {
                id: id('1'),
                look: l0,
                rect: r0,
                pinned: true,
            },
            Card {
                id: id('2'),
                look: l1,
                rect: r1,
                pinned: false,
            },
        ];
        let mut fonts = Fonts::new();
        let c = draw(&mut fonts, &s, area, &cards, 0.0, Scale::ONE).unwrap();
        let front = s.quad(&s.pose(0.0), r0);
        assert_eq!(at(&c, area, mid(&front)), red);
        // Inside the front card, near its corners: still the card, perspective and all.
        for (k, corner) in front.iter().enumerate() {
            let m = mid(&front);
            let p = (
                corner.0 + (m.0 - corner.0) * 0.04,
                corner.1 + (m.1 - corner.1) * 0.04,
            );
            assert_eq!(at(&c, area, p), red, "corner {k}");
        }
        // The card behind shows past the front one's top left.
        let behind = s.quad(&s.pose(1.0), r1);
        assert_eq!(at(&c, area, (behind[0].0 + 6.0, behind[0].1 + 6.0)), green);
        // Outside, clear.
        assert_eq!(c.at(1, area.h as u32 - 2).unwrap().3, 0);
        // The id's tab, as HUD 1's own (R4.9), larger: round, bordered in its color; pinned, filled
        // in it too. Outside its circle, clear.
        let t = s.label(&s.pose(0.0), r0);
        let rgb = |p: Rgba| (p.0, p.1, p.2);
        let near = |a: (u8, u8, u8), b: (u8, u8, u8)| {
            a.0.abs_diff(b.0) <= 2 && a.1.abs_diff(b.1) <= 2 && a.2.abs_diff(b.2) <= 2
        };
        let (one, two) = (hud_color(id('1')), hud_color(id('2')));
        let cy = t.y + t.h / 2.0;
        let edge = t.x + frame::tab_scaled(TAB_INSET, t.w);
        let fill = t.x + t.w * 0.25;
        assert_eq!(rgb(at(&c, area, (edge, cy))), rgb(one), "its border");
        assert_eq!(
            rgb(at(&c, area, (fill, cy))),
            rgb(one),
            "pinned: filled bright"
        );
        assert_eq!(at(&c, area, (t.x + 1.0, t.y + 1.0)).3, 0, "round");
        // Rolled on, the second card is in front, its tab unpinned: muted, bordered bright.
        let c = draw(&mut fonts, &s, area, &cards, 1.0, Scale::ONE).unwrap();
        assert_eq!(at(&c, area, mid(&front)), green);
        let t = s.label(&s.pose(0.0), r1);
        let (cy, edge, fill) = (
            t.y + t.h / 2.0,
            t.x + frame::tab_scaled(TAB_INSET, t.w),
            t.x + t.w * 0.25,
        );
        assert_eq!(rgb(at(&c, area, (edge, cy))), rgb(two), "its border");
        let muted = at(&c, area, (fill, cy));
        assert!(
            near(rgb(muted), rgb(draw::muted(two))),
            "unpinned: muted, {muted:?}"
        );
    }

    /// R10.7: a rolodex's one canvas, drawn again for the next frame, shows only that frame.
    #[test]
    fn a_canvas_drawn_again_shows_only_the_new_frame() {
        let (s, area) = stage();
        let cards: Vec<Card> = [('1', Rgba(200, 30, 30, 255)), ('2', Rgba(30, 200, 30, 255))]
            .iter()
            .map(|(ch, color)| {
                let (look, rect) = solid(&s, (800.0, 500.0), *color);
                Card {
                    id: id(*ch),
                    look,
                    rect,
                    pinned: false,
                }
            })
            .collect();
        let mut fonts = Fonts::new();
        let mut c = draw(&mut fonts, &s, area, &cards, 0.0, Scale::ONE).unwrap();
        let mut bgra = Vec::new();
        c.bgra_into(&mut bgra);
        let room = bgra.as_ptr();
        let mut scratch = Pixmap::new(c.pixmap.width(), c.pixmap.height()).unwrap();
        draw_into(&mut c, &mut scratch, &mut fonts, &s, area, &cards, 0.6);
        let fresh = draw(&mut fonts, &s, area, &cards, 0.6, Scale::ONE).unwrap();
        assert!(
            c.pixmap.data() == fresh.pixmap.data(),
            "nothing of the last frame"
        );
        c.bgra_into(&mut bgra);
        assert!(bgra == fresh.bgra());
        assert_eq!(bgra.as_ptr(), room, "the buffer's room kept");
    }

    /// R10.7: mid-roll, the card leaving the front fades.
    #[test]
    fn a_card_leaving_the_front_fades() {
        let (s, area) = stage();
        let cards: Vec<Card> = ['1', '2', '3']
            .iter()
            .map(|ch| {
                let (look, rect) = solid(&s, (800.0, 500.0), Rgba(200, 30, 30, 255));
                Card {
                    id: id(*ch),
                    look,
                    rect,
                    pinned: false,
                }
            })
            .collect();
        let mut fonts = Fonts::new();
        let c = draw(&mut fonts, &s, area, &cards, 0.75, Scale::ONE).unwrap();
        // Where the leaving card is, past the others' reach: a quarter opaque.
        let leaving = s.quad(&s.pose(-0.75), cards[0].rect);
        let p = (leaving[2].0 - 10.0, leaving[2].1 - 10.0);
        let px = at(&c, area, p);
        assert!(px.3 > 40 && px.3 < 90, "{px:?}");
        // Across the whole card, its strips' seams and all, it fades evenly: no stripes. Along a line
        // just above its bottom, every pixel that only it covers.
        let others: Vec<[(f64, f64); 4]> = placed(3, 0.75)
            .iter()
            .filter(|q| q.slot > -0.5)
            .map(|q| s.quad(&s.pose(q.slot), cards[q.card].rect))
            .collect();
        let alone = |p: (f64, f64)| {
            [(0.0, 0.0), (3.0, 0.0), (-3.0, 0.0), (0.0, 3.0), (0.0, -3.0)]
                .iter()
                .map(|d| (p.0 + d.0, p.1 + d.1))
                .all(|p| {
                    hudkata_core::rolodex::inside(&leaving, p)
                        && !others.iter().any(|q| hudkata_core::rolodex::inside(q, p))
                })
        };
        let (bl, br) = (leaving[3], leaving[2]);
        let mut seen = Vec::new();
        for i in 0..=(br.0 - bl.0) as usize {
            let t = i as f64 / (br.0 - bl.0);
            let p = (bl.0 + i as f64 + 0.5, bl.1 + (br.1 - bl.1) * t - 8.0);
            if alone(p) {
                seen.push((p.0, at(&c, area, p).3));
            }
        }
        assert!(seen.len() > 200, "{} pixels", seen.len());
        let (lo, hi) = seen
            .iter()
            .fold((255, 0), |(lo, hi), (_, a)| (lo.min(*a), hi.max(*a)));
        assert!(hi - lo <= 2, "alpha {lo} to {hi}: {seen:?}");
    }

    /// R10.7: a card with no look to be had is still a card, a plain navy one filling its box, so a
    /// click on it is its HUD's.
    #[test]
    fn a_card_with_no_look_is_plain_navy() {
        let (s, area) = stage();
        let full = s.fitted(None);
        let card = Card::new(id('7'), None, full, false);
        assert_eq!((card.id, card.rect), (id('7'), full));
        let c = draw(&mut Fonts::new(), &s, area, &[card], 0.0, Scale::ONE).unwrap();
        let px = at(&c, area, mid(&s.quad(&s.pose(0.0), full)));
        assert_eq!(px, NAVY);
        let (look, rect) = solid(&s, (800.0, 500.0), Rgba(200, 30, 30, 255));
        let card = Card::new(id('7'), Some((look, rect)), full, false);
        assert_eq!((card.rect, card.look.width()), (rect, rect.w as u32));
    }

    /// R10.7: a picture's look, the X server's blue-green-red made red-green-blue, sized to its card.
    #[test]
    fn a_pictures_look_is_its_pixels_sized_to_the_card() {
        // 2 × 1: a blue pixel, a red one, opaque (their fourth bytes unused).
        let pixels = [255, 0, 0, 0, 0, 0, 255, 7];
        let look = picture_look(&pixels, (2, 1), true, Rect::new(0.0, 0.0, 20.0, 10.0)).unwrap();
        assert_eq!((look.width(), look.height()), (20, 10));
        let left = look.pixel(1, 5).unwrap();
        let right = look.pixel(18, 5).unwrap();
        assert!(left.blue() > 200 && left.red() < 50 && left.alpha() == 255);
        assert!(right.red() > 200 && right.blue() < 50);
        assert!(picture_look(&pixels, (0, 1), true, Rect::new(0.0, 0.0, 2.0, 2.0)).is_none());
        // Its size already, as the X server made it: its pixels as they are, not filtered again.
        let same = picture_look(&pixels, (2, 1), true, Rect::new(0.0, 0.0, 2.0, 1.0)).unwrap();
        assert_eq!(same.pixel(0, 0).unwrap().blue(), 255);
        assert_eq!(same.pixel(1, 0).unwrap().red(), 255);
        // Not opaque: premultiplied, no channel above its alpha.
        let clear = picture_look(
            &[90, 90, 90, 40],
            (1, 1),
            false,
            Rect::new(0.0, 0.0, 1.0, 1.0),
        );
        assert_eq!(clear.unwrap().pixel(0, 0).unwrap().alpha(), 40);
    }

    /// R10.7: a HUD whose window has gone: its app's icon large on a navy card, bordered in its HUD's
    /// color; no icon, HudKata's mark.
    #[test]
    fn an_icons_look_is_navy_bordered_in_its_huds_color() {
        let to = Rect::new(0.0, 0.0, 400.0, 250.0);
        let icon = Icon {
            w: 2,
            h: 2,
            argb: vec![0xFF_FF_00_00; 4],
        };
        let look = icon_look(id('2'), Some(&icon), to, Scale::ONE).unwrap();
        let px = |x, y| look.pixel(x, y).unwrap().demultiply();
        let navy = px(30, 30);
        assert_eq!(
            (navy.red(), navy.green(), navy.blue()),
            (NAVY.0, NAVY.1, NAVY.2)
        );
        let border = px(200, 1);
        let want = hud_color(id('2'));
        assert_eq!(
            (border.red(), border.green(), border.blue()),
            (want.0, want.1, want.2)
        );
        let middle = px(200, 125);
        assert!(middle.red() > 240 && middle.green() < 20, "the icon, red");
        let marked = icon_look(id('2'), None, to, Scale::ONE).unwrap();
        assert!(marked.pixel(200, 125).is_some());
    }

    /// R6.6, R10.7: at 2, the cards are drawn where the perspective has them in points, with twice
    /// the pixels each way, clear outside them; a gone window's look is its points in twice the
    /// pixels too.
    #[test]
    fn at_two_the_cards_are_their_points_in_twice_the_pixels() {
        // A small display, so its canvas at 2 is quick to draw.
        let s = Stage::on(Rect::new(0.0, 0.0, 640.0, 360.0));
        let b = s.bounds(1, true);
        let area = Rect::new(b.x.floor(), b.y.floor(), b.w.ceil(), b.h.ceil());
        let red = Rgba(200, 30, 30, 255);
        let (look, rect) = solid(&s, (800.0, 500.0), red);
        let cards = vec![Card {
            id: id('1'),
            look,
            rect,
            pinned: false,
        }];
        let two = Scale::new(2.0);
        let c = draw(&mut Fonts::new(), &s, area, &cards, 0.0, two).unwrap();
        assert_eq!(
            (c.pixmap.width(), c.pixmap.height()),
            (two.side(area.w as u32), two.side(area.h as u32))
        );
        let at2 = |p: (f64, f64)| {
            c.at(((p.0 - area.x) * 2.0) as u32, ((p.1 - area.y) * 2.0) as u32)
                .unwrap()
        };
        let front = s.quad(&s.pose(0.0), rect);
        assert_eq!(at2(mid(&front)), red);
        for corner in front {
            let m = mid(&front);
            let p = (
                corner.0 + (m.0 - corner.0) * 0.04,
                corner.1 + (m.1 - corner.1) * 0.04,
            );
            assert_eq!(at2(p), red);
        }
        assert_eq!(c.at(1, c.pixmap.height() - 2).unwrap().3, 0);
        let to = Rect::new(0.0, 0.0, 400.0, 250.0);
        let look = icon_look(id('2'), None, to, two).unwrap();
        assert_eq!((look.width(), look.height()), (800, 500));
    }
}
