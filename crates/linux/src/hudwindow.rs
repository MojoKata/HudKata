//! The HUD window on X11 (R10.1–R10.3), drawn as the Mac's: idle, a dark tab in the corner with
//! HudKata's mark; in HUD mode, a navy quarter-disc with the mark, the HUDs on LCARS rings round it,
//! each sector in its HUD's color with its app's icon and its id. The drawing is pure (a [`Canvas`]
//! from what to show), so it's tested apart from X; [`HudWindow`] shows it in a [`Panel`].

use hudkata_core::geometry::Rect;
use hudkata_core::id::HudId;
use hudkata_core::rings::{QUARTER, Sector};
use tiny_skia::{FilterQuality, IntSize, Pixmap, PixmapPaint, Transform};

use crate::draw::{self, Canvas, Fonts, NAVY, ORANGE, Rgba};
use crate::panel::Panel;
use crate::x::{Error, X};

/// HUD mode's quarter-disc and rings take this much of the display, from the corner.
pub const DROPS: f64 = 620.0;

/// An app's icon: its width, height, and pixels, each `0xAARRGGBB` as `_NET_WM_ICON` has them.
#[derive(Clone, Debug)]
pub struct Icon {
    /// Width.
    pub w: u32,
    /// Height.
    pub h: u32,
    /// The pixels, row by row.
    pub argb: Vec<u32>,
}

/// A HUD on the rings: its id, its sector, and its app's icon if there is one.
#[derive(Clone, Debug)]
pub struct SectorView {
    /// Its id.
    pub id: HudId,
    /// Its sector.
    pub sector: Sector,
    /// Its app's icon.
    pub icon: Option<Icon>,
}

/// A HUD's color (R2.2).
pub fn hud_color(id: HudId) -> Rgba {
    let c = id.color();
    Rgba(c.r, c.g, c.b, 255)
}

/// The idle tab, `w` by `h`: flush with the corner (rounded on its left), or by the Dock's
/// equivalent (rounded all round).
pub fn idle(w: f64, h: f64, flush: bool) -> Option<Canvas> {
    let mut c = Canvas::new(w as u32, h as u32)?;
    let corners = if flush {
        [true, false, false, true]
    } else {
        [true; 4]
    };
    let tab = draw::rounded(0.0, 0.0, w, h, 14.0, corners)?;
    c.fill(&tab, Rgba(26, 27, 33, 240));
    // Its edge, a pixel's line along the inside.
    let edge = draw::rounded(0.5, 0.5, w - 1.0, h - 1.0, 13.5, corners)?;
    c.stroke(&edge, Rgba(255, 255, 255, 46), 1.0);
    if let Some(m) = draw::mark(w / 2.0, h / 2.0 + 1.0, 18.0) {
        c.stroke(&m, ORANGE, 3.0);
    }
    Some(c)
}

/// An app's icon as a pixmap, premultiplied, to draw.
pub fn icon_pixmap(icon: &Icon) -> Option<Pixmap> {
    let mut data = Vec::with_capacity(icon.argb.len() * 4);
    for p in &icon.argb {
        let a = (p >> 24) & 0xff;
        let pm = |c: u32| (c * a / 255) as u8;
        data.extend_from_slice(&[
            pm((p >> 16) & 0xff),
            pm((p >> 8) & 0xff),
            pm(p & 0xff),
            a as u8,
        ]);
    }
    Pixmap::from_vec(data, IntSize::from_wh(icon.w, icon.h)?)
}

/// How much a sector under the mouse brightens, toward white (R10.3).
pub const HOVER: f64 = 0.35;

/// HUD mode: the quarter-disc and the rings, in a `DROPS`-square canvas whose bottom-right corner is
/// the display's; the `hovered` sector brightened.
pub fn mode(fonts: &mut Fonts, sectors: &[SectorView], hovered: Option<HudId>) -> Option<Canvas> {
    let side = DROPS;
    let mut c = Canvas::new(side as u32, side as u32)?;
    let (cx, cy) = (side, side);
    for v in sectors {
        let s = v.sector;
        let Some(path) = draw::sector(cx, cy, s.r0, s.r1, s.a0, s.a1) else {
            continue;
        };
        let color = hud_color(v.id);
        c.fill(
            &path,
            if hovered == Some(v.id) {
                color.lighter(HOVER)
            } else {
                color
            },
        );
        c.stroke(&path, Rgba(0, 0, 0, 255), 1.0);
        if let (Some(icon), ((ix, iy), size)) = (&v.icon, s.icon())
            && let Some(p) = icon_pixmap(icon)
        {
            let scale = (size / icon.w.max(icon.h) as f64) as f32;
            let (x, y) = (cx + ix - size / 2.0, cy - iy - size / 2.0);
            let paint = PixmapPaint {
                quality: FilterQuality::Bicubic,
                ..PixmapPaint::default()
            };
            c.pixmap.draw_pixmap(
                0,
                0,
                p.as_ref(),
                &paint,
                Transform::from_scale(scale, scale).post_translate(x as f32, y as f32),
                None,
            );
        }
        let (lx, ly) = s.label();
        c.text(
            fonts,
            &v.id.to_string(),
            14.0,
            true,
            NAVY,
            (cx + lx, cy - ly),
        );
    }
    let disc = draw::sector(
        cx,
        cy,
        0.0,
        QUARTER,
        std::f64::consts::FRAC_PI_2,
        std::f64::consts::PI,
    )?;
    c.fill(&disc, NAVY);
    let inset = QUARTER / (1.0 + 2f64.sqrt());
    if let Some(m) = draw::mark(cx - inset, cy - inset, 24.0) {
        c.stroke(&m, ORANGE, 3.0);
    }
    Some(c)
}

/// The sector at `(x, y)`, in pixels from the canvas's top left, if one is there.
pub fn sector_at(sectors: &[SectorView], x: f64, y: f64) -> Option<HudId> {
    sectors
        .iter()
        .find(|v| v.sector.contains(x - DROPS, DROPS - y))
        .map(|v| v.id)
}

/// The HUD window, at its spot in the corner (R10.1).
pub struct HudWindow {
    panel: Panel,
    fonts: Fonts,
    spot: Rect,
    flush: bool,
}

impl HudWindow {
    /// The HUD window at `spot` (pixels): flush with the corner, or not.
    pub fn new(x: &X, spot: Rect, flush: bool) -> Result<Self, Error> {
        Ok(Self {
            panel: Panel::new(x, spot, true)?,
            fonts: Fonts::new(),
            spot,
            flush,
        })
    }

    /// Its spot in the corner, flush or not, from now on.
    pub fn place(&mut self, spot: Rect, flush: bool) {
        self.spot = spot;
        self.flush = flush;
    }

    /// Its window.
    pub fn window(&self) -> u32 {
        self.panel.window
    }

    /// Idle: the tab.
    pub fn idle(&mut self, x: &X) -> Result<(), Error> {
        let c = idle(self.spot.w, self.spot.h, self.flush).ok_or("no canvas")?;
        self.panel.place(x, self.spot)?;
        self.panel.show(x, &c)
    }

    /// HUD mode: the quarter-disc and `sectors`, from the spot's bottom-right corner, the `hovered`
    /// one brightened.
    pub fn open(
        &mut self,
        x: &X,
        sectors: &[SectorView],
        hovered: Option<HudId>,
    ) -> Result<(), Error> {
        let c = mode(&mut self.fonts, sectors, hovered).ok_or("no canvas")?;
        let s = self.spot;
        let frame = Rect::new(s.x + s.w - DROPS, s.y + s.h - DROPS, DROPS, DROPS);
        self.panel.place(x, frame)?;
        self.panel.show(x, &c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hudkata_core::rings;

    fn id(c: char) -> HudId {
        HudId::from_char(c).unwrap()
    }

    #[test]
    fn the_idle_tab_is_dark_with_a_clear_outside() {
        let c = idle(64.0, 108.0, true).unwrap();
        let inside = c.at(32, 80).unwrap();
        assert!(inside.0 < 60 && inside.3 > 200, "{inside:?}");
        // A rounded corner leaves its very corner clear.
        assert_eq!(c.at(0, 0).unwrap().3, 0);
        // Flush: its right corners are square.
        assert!(c.at(63, 0).unwrap().3 > 200);
    }

    #[test]
    fn hud_mode_draws_each_sector_in_its_color_round_a_navy_disc() {
        let mut fonts = Fonts::new();
        let laid = rings::layout(2);
        let views: Vec<SectorView> = [id('1'), id('2')]
            .iter()
            .zip(laid)
            .map(|(i, s)| SectorView {
                id: *i,
                sector: s,
                icon: None,
            })
            .collect();
        let c = mode(&mut fonts, &views, None).unwrap();
        for v in &views {
            // On the sector's middle, away from its id and the black lines.
            let (rm, am) = v.sector.middle();
            let (x, y) = (
                DROPS + (rm + 12.0) * am.cos(),
                DROPS - (rm + 12.0) * am.sin(),
            );
            assert_eq!(c.at(x as u32, y as u32), Some(hud_color(v.id)), "{}", v.id);
            assert_eq!(sector_at(&views, x, y), Some(v.id));
        }
        assert_eq!(c.at(DROPS as u32 - 20, DROPS as u32 - 70), Some(NAVY));
        // Beyond the rings, clear.
        assert_eq!(c.at(5, 5).unwrap().3, 0);
        assert_eq!(sector_at(&views, 5.0, 5.0), None);
    }

    #[test]
    fn the_hovered_sector_brightens() {
        let mut fonts = Fonts::new();
        let s = rings::layout(1)[0];
        let views = [SectorView {
            id: id('1'),
            sector: s,
            icon: None,
        }];
        let c = mode(&mut fonts, &views, Some(id('1'))).unwrap();
        let (_, am) = s.middle();
        let r = s.r0 + 5.0;
        let px = c.at((DROPS + r * am.cos()) as u32, (DROPS - r * am.sin()) as u32);
        assert_eq!(px, Some(hud_color(id('1')).lighter(HOVER)));
    }

    #[test]
    fn an_ids_label_is_drawn_in_navy() {
        let mut fonts = Fonts::new();
        let s = rings::layout(1)[0];
        let c = mode(
            &mut fonts,
            &[SectorView {
                id: id('7'),
                sector: s,
                icon: None,
            }],
            None,
        )
        .unwrap();
        let (lx, ly) = s.label();
        let (cx, cy) = (DROPS + lx, DROPS - ly);
        let navy = (-8..8)
            .flat_map(|dx| (-8..8).map(move |dy| (dx, dy)))
            .filter(|(dx, dy)| {
                c.at((cx + *dx as f64) as u32, (cy + *dy as f64) as u32)
                    .is_some_and(|p| p.0 < 80 && p.1 < 80 && p.2 < 100 && p.3 > 200)
            })
            .count();
        assert!(navy > 6, "{navy} navy pixels round the label");
    }
}
