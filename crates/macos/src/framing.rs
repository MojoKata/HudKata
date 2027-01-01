//! The frame round a shown HUD (R4.9, A2.11): a line on its three sides away from the edge, in
//! strips over the window's own edges so they can't be dragged, and the round tab, whose drag alone
//! resizes the window (R2.6), whose click pins it, whose right click is the HUD's menu. Its views
//! post those as events.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ptr;

use hudkata_core::driver::{Event, FrameView};
use hudkata_core::frame::{self, CLICK_SLOP, RADIUS, TAB_BORDER, TAB_INSET, TAB_RADIUS};
use hudkata_core::geometry::Rect;
use hudkata_core::id::HudId;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{
    AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
};
use objc2_app_kit::{
    NSColor, NSCursor, NSEvent, NSPanel, NSTrackingArea, NSTrackingAreaOptions, NSView,
    NSWindowOrderingMode,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSPoint, NSProcessInfo, NSRect, NSSize};
use objc2_quartz_core::{CALayer, CAShapeLayer, CATextLayer, CATransaction, kCAFillRuleEvenOdd};

use crate::dispatch::post;
use crate::draw::{self, Path};
use crate::{cursor, displays, menus, panels};

/// The tab's id (R4.9), on its 38 points: its size, bold. The rolodex's id tab is the same, larger
/// (R10.7).
pub const TAB_TEXT: f64 = 18.0;
/// The tab's id's line's box: from the tab's bottom, and how tall (R4.9).
pub const TAB_TEXT_BOX: (f64, f64) = (TAB_RADIUS - 12.0, 22.0);

/// A strip's or the tab's state.
#[derive(Default)]
pub struct StripIvars {
    /// The tab's HUD; none, a strip.
    tab: Cell<Option<HudId>>,
    /// The HUD whose frame it is, a strip's or the tab's.
    hud: Cell<Option<HudId>>,
    grabbed: Cell<Option<NSPoint>>,
    dragging: Cell<bool>,
    /// The tab's circle, less where the window lies over it (the view's coordinates).
    cut: Cell<Option<(CGRect, f64)>>,
    tracking: RefCell<Option<Retained<NSTrackingArea>>>,
}

define_class!(
    // SAFETY: NSView has no subclassing requirements.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "HudKataStripView"]
    #[ivars = StripIvars]
    /// A strip over a HUD's window's edge, or its tab.
    pub struct StripView;

    impl StripView {
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _e: Option<&NSEvent>) -> bool {
            true
        }
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> *mut NSView {
            // SAFETY: its superview, if any, as AppKit has it.
            let sup = unsafe { self.superview() };
            let p = self.convertPoint_fromView(point, sup.as_deref());
            let b = self.bounds();
            let inside = p.x >= 0.0 && p.y >= 0.0 && p.x <= b.size.width && p.y <= b.size.height;
            let me = self as *const Self as *mut NSView;
            let Some((cut, r)) = self.ivars().cut.get() else {
                return if inside { me } else { ptr::null_mut() };
            };
            let c = (b.size.width / 2.0, b.size.height / 2.0);
            if (p.x - c.0).hypot(p.y - c.1) > b.size.width / 2.0 {
                return ptr::null_mut();
            }
            let window = Path::new().rounded(cut.origin.x, cut.origin.y, cut.size.width, cut.size.height, r);
            if window.contains(p.x, p.y, false) { ptr::null_mut() } else { me }
        }
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _e: &NSEvent) {
            self.ivars().grabbed.set(Some(NSEvent::mouseLocation()));
            self.ivars().dragging.set(false);
            match (self.ivars().tab.get(), self.ivars().hud.get()) {
                (Some(id), _) => post(Event::TabGrab(id, true)),
                (None, Some(id)) => post(Event::FramePressed(id)),
                (None, None) => {}
            }
            self.cursor();
        }
        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, _e: &NSEvent) {
            let (Some(id), Some(g)) = (self.ivars().tab.get(), self.ivars().grabbed.get()) else { return };
            let p = NSEvent::mouseLocation();
            if !self.ivars().dragging.get() && (p.x - g.x).hypot(p.y - g.y) < CLICK_SLOP {
                return;
            }
            self.ivars().dragging.set(true);
            // y down, as Accessibility's.
            post(Event::TabDrag(id, p.x - g.x, g.y - p.y));
        }
        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _e: &NSEvent) {
            let clicked = self.ivars().grabbed.get().is_some() && !self.ivars().dragging.get();
            self.ivars().grabbed.set(None);
            self.ivars().dragging.set(false);
            if let Some(id) = self.ivars().tab.get() {
                post(Event::TabGrab(id, false));
                if clicked {
                    post(Event::TabClick(id));
                }
            }
            self.cursor();
        }
        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, e: &NSEvent) {
            if let Some(id) = self.ivars().tab.get() {
                menus::remember(e, self);
                post(Event::TabMenu(id));
            }
        }
        #[unsafe(method(updateTrackingAreas))]
        fn update_tracking_areas(&self) {
            // SAFETY: the superclass's own.
            let _: () = unsafe { msg_send![super(self), updateTrackingAreas] };
            if let Some(t) = self.ivars().tracking.borrow_mut().take() {
                self.removeTrackingArea(&t);
            }
            let options = NSTrackingAreaOptions::MouseEnteredAndExited
                | NSTrackingAreaOptions::MouseMoved
                | NSTrackingAreaOptions::ActiveAlways
                | NSTrackingAreaOptions::InVisibleRect;
            // SAFETY: the view owns its tracking area.
            let t = unsafe {
                NSTrackingArea::initWithRect_options_owner_userInfo(
                    NSTrackingArea::alloc(),
                    self.bounds(),
                    options,
                    Some(&*(self as *const Self as *const AnyObject)),
                    None,
                )
            };
            self.addTrackingArea(&t);
            *self.ivars().tracking.borrow_mut() = Some(t);
        }
        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, e: &NSEvent) {
            self.cursor();
            self.pointer(e);
        }
        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, e: &NSEvent) {
            self.cursor();
            self.pointer(e);
        }
        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _e: &NSEvent) {
            if self.ivars().grabbed.get().is_none() {
                NSCursor::arrowCursor().set();
            }
        }
    }
);

impl StripView {
    /// The mouse moved over the tab, at `e`'s place, told to the core (points from the main
    /// display's top left), for the report: the window server routes the mouse's moves as it does
    /// its presses, so a move the tab was told of at a point says a press there reaches it.
    fn pointer(&self, e: &NSEvent) {
        let Some(id) = self.ivars().tab.get() else {
            return;
        };
        let p = self.window().map_or_else(NSEvent::mouseLocation, |w| {
            w.convertPointToScreen(e.locationInWindow())
        });
        post(Event::TabPointer(
            id,
            p.x,
            displays::main_height(self.mtm()) - p.y,
        ));
    }

    /// The cursor over it: a hand that grabs on the tab, the arrow over a strip (A2.11).
    fn cursor(&self) {
        let c = match (self.ivars().tab.get(), self.ivars().grabbed.get()) {
            (None, _) => NSCursor::arrowCursor(),
            (Some(_), None) => NSCursor::openHandCursor(),
            (Some(_), Some(_)) => NSCursor::closedHandCursor(),
        };
        c.set();
    }

    fn new(mtm: MainThreadMarker, tab: Option<HudId>) -> Retained<Self> {
        let ivars = StripIvars::default();
        ivars.tab.set(tab);
        let this = Self::alloc(mtm).set_ivars(ivars);
        let r = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(10.0, 10.0));
        // SAFETY: NSView's designated initializer.
        let v: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: r] };
        v.setWantsLayer(true);
        v
    }
}

struct Decoration {
    panels: Vec<Retained<NSPanel>>,
    views: Vec<Retained<StripView>>,
    lines: Vec<Retained<CAShapeLayer>>,
    number: Retained<CATextLayer>,
}

/// The frames shown, by HUD.
#[derive(Default)]
pub struct Frames {
    shown: HashMap<HudId, Decoration>,
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> CGRect {
    CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))
}

/// The corner radius of other apps' windows: larger from macOS 26.
fn window_radius() -> f64 {
    if NSProcessInfo::processInfo()
        .operatingSystemVersion()
        .majorVersion
        >= 26
    {
        16.0
    } else {
        10.0
    }
}

impl Frames {
    fn make(mtm: MainThreadMarker, id: HudId) -> Decoration {
        cursor::allow_in_background().ok();
        let mut panels_ = Vec::new();
        let mut views = Vec::new();
        let mut lines = Vec::new();
        for i in 0..4 {
            let p = panels::panel(mtm, Rect::new(0.0, 0.0, 10.0, 10.0), false);
            // Not quite clear: macOS passes a click on a window's fully clear pixels through to the window
            // under it, and a clear strip let the window be resized by its own edge (A2.11).
            if i < 3 {
                p.setBackgroundColor(Some(&NSColor::colorWithWhite_alpha(0.0, 0.01)));
            }
            p.setCollectionBehavior(
                objc2_app_kit::NSWindowCollectionBehavior::CanJoinAllSpaces
                    | objc2_app_kit::NSWindowCollectionBehavior::FullScreenAuxiliary,
            );
            let v = StripView::new(mtm, if i == 3 { Some(id) } else { None });
            p.setContentView(Some(&v));
            let line = CAShapeLayer::new();
            line.setFillColor(None);
            line.setLineWidth(3.0);
            v.layer().expect("layer-backed").addSublayer(&line);
            panels_.push(p);
            views.push(v);
            lines.push(line);
        }
        let number = draw::text(
            "",
            rect(0.0, 0.0, TAB_RADIUS * 2.0, TAB_TEXT_BOX.1),
            TAB_TEXT,
            None,
            &draw::rgba(1.0, 1.0, 1.0, 1.0),
            2.0,
        );
        views[3].layer().expect("layer-backed").addSublayer(&number);
        Decoration {
            panels: panels_,
            views,
            lines,
            number,
        }
    }

    /// Shows HUD `v.id`'s frame round its window, or moves it; just above window number `above`, at
    /// the windows' level, or above every window.
    pub fn show(&mut self, mtm: MainThreadMarker, v: &FrameView, above: Option<u32>) {
        let d = self
            .shown
            .entry(v.id)
            .or_insert_with(|| Self::make(mtm, v.id));
        d.views[3].ivars().tab.set(Some(v.id));
        for view in &d.views {
            view.ivars().hud.set(Some(v.id));
        }
        let f = frame::frame(v.window, v.edge);
        let color = draw::hud_color(v.id);
        let bright = draw::color(color, 1.0);
        let scale = displays::scale_at(mtm, v.window);
        let mut rects: Vec<Rect> = f.strips.clone();
        rects.push(f.tab);
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        for (i, r) in rects.iter().enumerate() {
            panels::place(mtm, &d.panels[i], *r);
            d.views[i].setFrame(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(r.w, r.h)));
            d.lines[i].setFrame(rect(0.0, 0.0, r.w, r.h));
            d.lines[i].setStrokeColor(Some(&bright));
            if i < 3 {
                // The whole line, in this strip's own coordinates (y up): the strip shows its part.
                let at = |p: (f64, f64)| (p.0 - r.x, r.y + r.h - p.1);
                let (a, b, c, e) = (at(f.run[0]), at(f.run[1]), at(f.run[2]), at(f.run[3]));
                let path = Path::new()
                    .move_to(a.0, a.1)
                    .arc_to(b.0, b.1, c.0, c.1, RADIUS)
                    .arc_to(c.0, c.1, e.0, e.1, RADIUS)
                    .line_to(e.0, e.1);
                d.lines[i].setPath(Some(path.path()));
                d.lines[i].setFillColor(None);
                d.lines[i].setLineWidth(3.0);
            }
        }
        // The tab: the muted fill, a 4-point border in the bright color, the id; the two flipped while
        // pinned; cut where the window lies over it.
        let t = f.tab;
        let circle = Path::new().ellipse(
            TAB_INSET,
            TAB_INSET,
            t.w - 2.0 * TAB_INSET,
            t.h - 2.0 * TAB_INSET,
        );
        d.lines[3].setPath(Some(circle.path()));
        let muted = draw::muted(color);
        d.lines[3].setFillColor(Some(if v.pinned { &bright } else { &muted }));
        d.lines[3].setLineWidth(TAB_BORDER);
        let w = v.window;
        let cut = rect(w.x - t.x, t.y + t.h - (w.y + w.h), w.w, w.h);
        let radius = window_radius();
        let mask = CAShapeLayer::new();
        let m = Path::new().rect(0.0, 0.0, t.w, t.h).rounded(
            cut.origin.x,
            cut.origin.y,
            cut.size.width,
            cut.size.height,
            radius,
        );
        mask.setPath(Some(m.path()));
        // SAFETY: a constant Core Animation defines.
        mask.setFillRule(unsafe { kCAFillRuleEvenOdd });
        let tab_layer: Retained<CALayer> = d.views[3].layer().expect("layer-backed");
        // SAFETY: the mask is a layer of its own.
        unsafe { tab_layer.setMask(Some(&mask)) };
        d.views[3].ivars().cut.set(Some((cut, radius)));
        let s = objc2_foundation::NSString::from_str(&v.id.to_string());
        // SAFETY: a string is a text layer's string.
        unsafe {
            d.number
                .setString(Some(&*(Retained::as_ptr(&s) as *const AnyObject)))
        };
        d.number
            .setForegroundColor(Some(if v.pinned { &muted } else { &bright }));
        d.number.setContentsScale(scale);
        d.number
            .setFrame(rect(0.0, TAB_TEXT_BOX.0, TAB_RADIUS * 2.0, TAB_TEXT_BOX.1));
        CATransaction::commit();
        for v in &d.views {
            if let Some(w) = v.window() {
                w.invalidateCursorRectsForView(v);
            }
        }
        Self::order(d, above);
    }

    /// The panels in their place: above every window, or just above window `above`, the tab in front
    /// of the strips (A2.11).
    fn order(d: &Decoration, above: Option<u32>) {
        match above {
            None => {
                for (i, p) in d.panels.iter().enumerate() {
                    p.setLevel(panels::top_level() - if i == 3 { 0 } else { 1 });
                    p.orderFrontRegardless();
                }
            }
            Some(n) => {
                for p in &d.panels {
                    p.setLevel(0);
                }
                for p in &d.panels[..3] {
                    p.orderWindow_relativeTo(NSWindowOrderingMode::Above, n as isize);
                }
                d.panels[3].orderWindow_relativeTo(
                    NSWindowOrderingMode::Above,
                    d.panels[0].windowNumber(),
                );
            }
        }
    }

    /// Hides HUD `id`'s frame.
    pub fn hide(&mut self, id: HudId) {
        if let Some(d) = self.shown.get(&id) {
            for p in &d.panels {
                p.orderOut(None);
            }
        }
    }
}
