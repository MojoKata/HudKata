//! HudKata's other windows on X11, drawn as the Mac's (A4.1): a shown HUD's frame and its tab
//! (R4.9), the id picker (R10.6), and a sector's label (R10.3). Each is a pure drawing, a
//! [`Canvas`] from what to show, tested apart from X.

use hudkata_core::frame::{self, RADIUS, STRIP, TAB_BORDER, TAB_INSET, TAB_RADIUS};
use hudkata_core::geometry::Rect;
use hudkata_core::id::HudId;
use hudkata_core::picker::{self, Shape};
use hudkata_core::slide::Edge;

use crate::draw::{self, Canvas, Fonts, NAVY, Rgba};
use crate::hudwindow::hud_color;
use crate::scale::Scale;

/// The tab's id (R4.9), bold, on its 38 points. The rolodex's id tab is the same, larger (R10.7).
pub const TAB_TEXT: f64 = 16.0;

/// A shown HUD's frame (R4.9): the line round the window's three free sides, in its HUD's color, and
/// the round tab with its id at the corner, muted (or, pinned, bright), cut where the window lies
/// over it, drawn at `scale`. Where the canvas goes (points, the screen's top left), and the canvas.
pub fn frame(
    fonts: &mut Fonts,
    window: Rect,
    edge: Edge,
    id: HudId,
    pinned: bool,
    scale: Scale,
) -> Option<(Rect, Canvas)> {
    let f = frame::frame(window, edge);
    let h = STRIP / 2.0;
    let mut area = Rect::new(
        f.line.x - h,
        f.line.y - h,
        f.line.w + STRIP,
        f.line.h + STRIP,
    );
    let (x0, y0) = (area.x.min(f.tab.x), area.y.min(f.tab.y));
    let (x1, y1) = (
        (area.x + area.w).max(f.tab.x + f.tab.w),
        (area.y + area.h).max(f.tab.y + f.tab.h),
    );
    area = Rect::new(
        x0.floor(),
        y0.floor(),
        (x1 - x0).ceil() + 1.0,
        (y1 - y0).ceil() + 1.0,
    );
    let mut c = Canvas::scaled(area.w as u32, area.h as u32, scale)?;
    let at = |p: (f64, f64)| (p.0 - area.x, p.1 - area.y);
    let bright = hud_color(id);
    let run: Vec<(f64, f64)> = f.run.iter().map(|p| at(*p)).collect();
    if let Some(line) = draw::rounded_run(&run, RADIUS) {
        c.stroke(&line, bright, 3.0);
    }
    let t = f.tab;
    let (tx, ty) = at((t.x + t.w / 2.0, t.y + t.h / 2.0));
    let disc = draw::circle(tx, ty, TAB_RADIUS - TAB_INSET)?;
    let muted = draw::muted(bright);
    c.fill(&disc, if pinned { bright } else { muted });
    c.stroke(&disc, bright, TAB_BORDER);
    c.text(
        fonts,
        &id.to_string(),
        TAB_TEXT,
        true,
        if pinned { muted } else { bright },
        (tx, ty),
    );
    // Cut where the window lies over it: the window shows there, not the tab.
    let (wx, wy) = at((window.x, window.y));
    if let Some(cut) = draw::rounded(wx, wy, window.w, window.h, 0.0, [false; 4]) {
        c.clear(&cut);
    }
    Some((area, c))
}

/// The id picker (R10.6), `2 × RADIUS` square: its navy disc, each id's piece in its color, the HUD's
/// own id with a 2-pixel border 60% toward white, pulsing (`pulse`, 0 to 1: from 25% darker than its
/// color to 60% lighter, its border from 60% to 90% lighter), the other HUDs' ids dimmed, and the
/// `hovered` id, if it can be picked, 35% brighter.
pub fn picker(
    fonts: &mut Fonts,
    current: HudId,
    used: &[HudId],
    hovered: Option<HudId>,
    pulse: f64,
    scale: Scale,
) -> Option<Canvas> {
    let r = picker::RADIUS;
    let side = (r + 2.0) * 2.0;
    let mut c = Canvas::scaled(side as u32, side as u32, scale)?;
    let (cx, cy) = (side / 2.0, side / 2.0);
    let mut navy = NAVY;
    navy.3 = 250;
    c.fill(&draw::circle(cx, cy, r)?, navy);
    for p in picker::layout() {
        let path = match p.shape {
            Shape::Arc { r0, r1, a0, a1 } => draw::sector(cx, cy, r0, r1, a0, a1),
            Shape::Pill(b) => {
                draw::rounded(cx + b.x, cy - b.y - b.h, b.w, b.h, b.h / 2.0, [true; 4])
            }
        };
        let Some(path) = path else { continue };
        let color = hud_color(p.id);
        let taken = used.contains(&p.id);
        let fill = if p.id == current {
            pulsed(color, pulse)
        } else if taken {
            draw::muted(color)
        } else if hovered == Some(p.id) {
            color.lighter(crate::hudwindow::HOVER)
        } else {
            color
        };
        c.fill(&path, fill);
        if p.id == current {
            c.stroke(&path, color.lighter(0.6 + 0.3 * pulse), 2.0);
        }
        let ink = if taken {
            Rgba(150, 155, 181, 255)
        } else {
            NAVY
        };
        c.text(
            fonts,
            &p.id.to_string(),
            p.size,
            true,
            ink,
            (cx + p.at.0, cy - p.at.1),
        );
    }
    Some(c)
}

/// The HUD's own id's color at `t` of its pulse (0 to 1): from 25% darker than `color` to 60% toward
/// white.
pub fn pulsed(color: Rgba, t: f64) -> Rgba {
    let dark = |v: u8| v as f64 * 0.75;
    let light = |v: u8| v as f64 + (255.0 - v as f64) * 0.6;
    let mix = |v: u8| (dark(v) + (light(v) - dark(v)) * t.clamp(0.0, 1.0)).round() as u8;
    Rgba(mix(color.0), mix(color.1), mix(color.2), 255)
}

/// A sector's label (R10.3): a navy pill holding `text` in the HUD's color, with a 1-pixel border in
/// it.
pub fn label(fonts: &mut Fonts, text: &str, id: HudId, scale: Scale) -> Option<Canvas> {
    let (pad, h) = (12.0, 24.0);
    let w = (Canvas::measure(fonts, text, 13.0, true) + pad * 2.0).ceil();
    let mut c = Canvas::scaled(w as u32, h as u32, scale)?;
    let pill = draw::rounded(0.5, 0.5, w - 1.0, h - 1.0, (h - 1.0) / 2.0, [true; 4])?;
    let mut navy = NAVY;
    navy.3 = 245;
    let color = hud_color(id);
    c.fill(&pill, navy);
    c.stroke(&pill, color, 1.0);
    c.text(fonts, text, 13.0, true, color, (w / 2.0, h / 2.0));
    Some(c)
}

/// A notice (R2.4, R5.1): a navy pill with `text` in white.
pub fn notice(fonts: &mut Fonts, text: &str, scale: Scale) -> Option<Canvas> {
    let (pad, h) = (16.0, 32.0);
    let w = (Canvas::measure(fonts, text, 14.0, true) + pad * 2.0).ceil();
    let mut c = Canvas::scaled(w as u32, h as u32, scale)?;
    let pill = draw::rounded(0.0, 0.0, w, h, h / 2.0, [true; 4])?;
    let mut navy = NAVY;
    navy.3 = 235;
    c.fill(&pill, navy);
    c.text(
        fonts,
        text,
        14.0,
        true,
        Rgba(255, 255, 255, 255),
        (w / 2.0, h / 2.0),
    );
    Some(c)
}

/// A popup menu's look: its rows' height, a separator's, and the padding round its text.
const ROW: f64 = 26.0;
const SEPARATOR: f64 = 9.0;
const PAD: f64 = 14.0;

/// A popup menu (R10.3, R4.9): a navy panel with `entries` in rows, a checked one ticked, the
/// `hovered` row lit in its HUD mode orange, drawn at `scale`. Its canvas, and each row's place in it
/// (points) with its entry's index, separators left out.
pub fn menu(
    fonts: &mut Fonts,
    entries: &[hudkata_core::driver::MenuEntry],
    hovered: Option<usize>,
    scale: Scale,
) -> Option<(Canvas, Vec<(Rect, usize)>)> {
    use hudkata_core::driver::MenuEntry;
    let check = 18.0;
    let widest = entries
        .iter()
        .map(|e| match e {
            MenuEntry::Item { title, .. } => Canvas::measure(fonts, title, 13.0, false),
            MenuEntry::Separator => 0.0,
        })
        .fold(120.0, f64::max);
    let w = (widest + PAD * 2.0 + check).ceil();
    let h: f64 = entries
        .iter()
        .map(|e| {
            if matches!(e, MenuEntry::Separator) {
                SEPARATOR
            } else {
                ROW
            }
        })
        .sum::<f64>()
        + 8.0;
    let mut c = Canvas::scaled(w as u32, h as u32, scale)?;
    let mut navy = NAVY;
    navy.3 = 248;
    c.fill(&draw::rounded(0.0, 0.0, w, h, 8.0, [true; 4])?, navy);
    c.stroke(
        &draw::rounded(0.5, 0.5, w - 1.0, h - 1.0, 7.5, [true; 4])?,
        Rgba(255, 255, 255, 40),
        1.0,
    );
    let mut rows = Vec::new();
    let mut y = 4.0;
    for (i, e) in entries.iter().enumerate() {
        match e {
            MenuEntry::Separator => {
                let line = draw::rounded(
                    PAD,
                    y + SEPARATOR / 2.0,
                    w - PAD * 2.0,
                    1.0,
                    0.0,
                    [false; 4],
                )?;
                c.fill(&line, Rgba(255, 255, 255, 50));
                y += SEPARATOR;
            }
            MenuEntry::Item { title, checked, .. } => {
                let row = Rect::new(4.0, y, w - 8.0, ROW);
                let lit = hovered == Some(i);
                if lit {
                    c.fill(
                        &draw::rounded(row.x, row.y, row.w, row.h, 5.0, [true; 4])?,
                        draw::ORANGE,
                    );
                }
                let ink = if lit { NAVY } else { Rgba(235, 238, 245, 255) };
                if *checked {
                    c.text(fonts, "✓", 13.0, true, ink, (PAD + 4.0, y + ROW / 2.0));
                }
                let tw = Canvas::measure(fonts, title, 13.0, false);
                c.text(
                    fonts,
                    title,
                    13.0,
                    false,
                    ink,
                    (PAD + check + tw / 2.0, y + ROW / 2.0),
                );
                rows.push((row, i));
                y += ROW;
            }
        }
    }
    Some((c, rows))
}

/// HudKata's tray icon (R7.1), `size` pixels square: the HUD window's tab, navy with its orange mark,
/// as StatusNotifierItem takes it: ARGB32, unpremultiplied, in network byte order.
pub fn tray_icon(size: u32) -> Option<crate::tray::Pixmap> {
    let s = size as f64;
    let mut c = Canvas::new(size, size)?;
    let tab = draw::rounded(0.0, 0.0, s, s, s * 0.22, [true; 4])?;
    c.fill(&tab, NAVY);
    if let Some(m) = draw::mark(s / 2.0, s / 2.0 + s * 0.02, s * 0.3) {
        c.stroke(&m, crate::draw::ORANGE, (s * 0.09).max(1.5));
    }
    let mut argb = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let p = c.at(x, y)?;
            argb.extend_from_slice(&[p.3, p.0, p.1, p.2]);
        }
    }
    Some((size as i32, size as i32, argb))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(c: char) -> HudId {
        HudId::from_char(c).unwrap()
    }

    #[test]
    fn a_frame_runs_round_the_free_sides_and_its_tab_is_muted_until_pinned() {
        let mut fonts = Fonts::new();
        let window = Rect::new(300.0, 0.0, 600.0, 400.0);
        let (area, c) = frame(&mut fonts, window, Edge::Top, id('1'), false, Scale::ONE).unwrap();
        let color = hud_color(id('1'));
        let at = |x: f64, y: f64| c.at((x - area.x) as u32, (y - area.y) as u32);
        // The line, just outside the window's left side, halfway down.
        let left = at(window.x - frame::PAD, 200.0).unwrap();
        assert_eq!((left.0, left.1, left.2), (color.0, color.1, color.2));
        // Inside the window: clear, the window shows.
        assert_eq!(at(600.0, 200.0).unwrap().3, 0);
        // The tab, bottom right, muted; pinned, bright.
        let t = frame::frame(window, Edge::Top).tab;
        let probe = (t.x + t.w / 2.0 + 8.0, t.y + t.h / 2.0 + 8.0);
        let muted = at(probe.0, probe.1).unwrap();
        assert!(muted.0 < color.0, "{muted:?}");
        let (_, pinned) = frame(&mut fonts, window, Edge::Top, id('1'), true, Scale::ONE).unwrap();
        let bright = pinned
            .at((probe.0 - area.x) as u32, (probe.1 - area.y) as u32)
            .unwrap();
        assert_eq!((bright.0, bright.1, bright.2), (color.0, color.1, color.2));
    }

    #[test]
    fn the_picker_dims_taken_ids_and_borders_its_own() {
        let mut fonts = Fonts::new();
        let c = picker(&mut fonts, id('1'), &[id('2')], None, 0.5, Scale::ONE).unwrap();
        let side = (picker::RADIUS + 2.0) * 2.0;
        let (cx, cy) = (side / 2.0, side / 2.0);
        let piece = |i: char| {
            picker::layout()
                .into_iter()
                .find(|p| p.id == id(i))
                .unwrap()
        };
        // A letter, free: its own color, away from its text.
        let a = piece('A');
        let Shape::Arc { r0, r1, a0, a1 } = a.shape else {
            panic!()
        };
        let (r, ang) = ((r0 + r1) / 2.0, a0 + (a1 - a0) * 0.15);
        let px = c
            .at((cx + r * ang.cos()) as u32, (cy - r * ang.sin()) as u32)
            .unwrap();
        let want = hud_color(id('A'));
        assert_eq!((px.0, px.1, px.2), (want.0, want.1, want.2));
        // 2, taken: dimmed.
        let two = piece('2');
        let Shape::Pill(b) = two.shape else { panic!() };
        let px = c
            .at((cx + b.x + 3.0) as u32, (cy - b.y - b.h / 2.0) as u32)
            .unwrap();
        assert!(px.0 < hud_color(id('2')).0, "{px:?}");
        // Outside the disc: clear.
        assert_eq!(c.at(1, 1).unwrap().3, 0);
    }

    #[test]
    fn a_menu_has_a_row_per_item_and_lights_the_hovered_one() {
        use hudkata_core::driver::{Choice, MenuEntry};
        let mut fonts = Fonts::new();
        let item = |t: &str, checked| MenuEntry::Item {
            title: t.into(),
            checked,
            choice: Choice::Quit,
        };
        let entries = vec![
            item("Left", false),
            item("Top", true),
            MenuEntry::Separator,
            item("Quit HudKata", false),
        ];
        let (c, rows) = menu(&mut fonts, &entries, Some(1), Scale::ONE).unwrap();
        assert_eq!(rows.iter().map(|r| r.1).collect::<Vec<_>>(), vec![0, 1, 3]);
        let lit = rows[1].0;
        let px = c
            .at((lit.x + lit.w - 6.0) as u32, (lit.y + lit.h / 2.0) as u32)
            .unwrap();
        assert_eq!(px, draw::ORANGE);
        let plain = rows[0].0;
        let px = c
            .at(
                (plain.x + plain.w - 6.0) as u32,
                (plain.y + plain.h / 2.0) as u32,
            )
            .unwrap();
        assert!(px.0 < 60, "{px:?}");
    }

    #[test]
    fn a_label_is_a_navy_pill_as_wide_as_its_text() {
        let mut fonts = Fonts::new();
        let short = label(&mut fonts, "1  KWrite", id('1'), Scale::ONE).unwrap();
        let long = label(
            &mut fonts,
            "1  KWrite — a much longer title.txt",
            id('1'),
            Scale::ONE,
        )
        .unwrap();
        assert!(long.pixmap.width() > short.pixmap.width() + 80);
        let mid = short.at(4, 12).unwrap();
        assert!(mid.0 < 60 && mid.3 > 200, "{mid:?}");
    }

    /// R6.6: at 2, a menu, a label, a notice, the id picker and a frame are the same points as at 1,
    /// in twice the pixels each way, their rows where they are at 1 in points.
    #[test]
    fn at_two_hudkatas_windows_are_their_points_in_twice_the_pixels() {
        use hudkata_core::driver::{Choice, MenuEntry};
        let mut fonts = Fonts::new();
        let two = Scale::new(2.0);
        let px = |c: &Canvas| (c.pixmap.width(), c.pixmap.height());
        let twice = |a: (u32, u32), b: (u32, u32)| b == (a.0 * 2, a.1 * 2);
        let entries = vec![
            MenuEntry::Item {
                title: "Settings…".into(),
                checked: false,
                choice: Choice::Quit,
            },
            MenuEntry::Separator,
            MenuEntry::Item {
                title: "Quit HudKata".into(),
                checked: false,
                choice: Choice::Quit,
            },
        ];
        let (m1, rows1) = menu(&mut fonts, &entries, Some(2), Scale::ONE).unwrap();
        let (m2, rows2) = menu(&mut fonts, &entries, Some(2), two).unwrap();
        assert!(twice(px(&m1), px(&m2)), "{:?} {:?}", px(&m1), px(&m2));
        assert_eq!(m1.size(), m2.size());
        assert_eq!(rows1, rows2, "rows in points");
        // The lit row, orange, where its points are.
        let lit = rows2[1].0;
        let at = m2.at(
            ((lit.x + lit.w - 6.0) * 2.0) as u32,
            ((lit.y + lit.h / 2.0) * 2.0) as u32,
        );
        assert_eq!(at, Some(draw::ORANGE));
        let l1 = label(&mut fonts, "1  KWrite", id('1'), Scale::ONE).unwrap();
        let l2 = label(&mut fonts, "1  KWrite", id('1'), two).unwrap();
        assert!(twice(px(&l1), px(&l2)));
        let n1 = notice(&mut fonts, "No window", Scale::ONE).unwrap();
        let n2 = notice(&mut fonts, "No window", two).unwrap();
        assert!(twice(px(&n1), px(&n2)));
        let p1 = picker(&mut fonts, id('1'), &[], None, 0.0, Scale::ONE).unwrap();
        let p2 = picker(&mut fonts, id('1'), &[], None, 0.0, two).unwrap();
        assert!(twice(px(&p1), px(&p2)));
        let window = Rect::new(300.0, 0.0, 600.0, 400.0);
        let (a1, f1) = frame(&mut fonts, window, Edge::Top, id('1'), false, Scale::ONE).unwrap();
        let (a2, f2) = frame(&mut fonts, window, Edge::Top, id('1'), false, two).unwrap();
        assert_eq!(a1, a2, "where it goes, in points");
        assert!(twice(px(&f1), px(&f2)));
        let left = f2
            .at(
                ((window.x - frame::PAD - a2.x) * 2.0) as u32,
                ((200.0 - a2.y) * 2.0) as u32,
            )
            .unwrap();
        let color = hud_color(id('1'));
        assert_eq!((left.0, left.1, left.2), (color.0, color.1, color.2));
    }
}
