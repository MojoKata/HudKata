//! The HUD window (R10.1): a dark tab in the corner of the right-most display, with HudKata's mark;
//! in HUD mode (R10.2) a navy quarter-disc, the HUDs on LCARS rings round it (R10.3), taking the
//! keyboard. Its views post their clicks and keys as events. A sector under the mouse brightens, and
//! after a moment its label shows beside it: the HUD's line in the menu bar item's menu (R10.3).

use std::cell::{Cell, RefCell};
use std::ptr;

use block2::RcBlock;
use hudkata_core::driver::{Event, KeyHolder, SectorView};
use hudkata_core::geometry::Rect;
use hudkata_core::id::HudId;
use hudkata_core::rings::{QUARTER, Sector};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{
    NSEvent, NSImage, NSPanel, NSRunningApplication, NSTrackingArea, NSView, NSWorkspace,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSNotificationCenter, NSOperationQueue, NSPoint, NSRect, NSSize, NSString};
use objc2_quartz_core::{
    CABasicAnimation, CACurrentMediaTime, CALayer, CAMediaTiming, CAMediaTimingFunction,
    CAShapeLayer, CASpringAnimation, CATransaction, kCAFillModeBackwards, kCAGravityResizeAspect,
    kCAMediaTimingFunctionEaseIn,
};

use crate::dispatch::post;
use crate::draw::{self, NAVY, Path};
use crate::panels::{self, KeyPanel};
use crate::{displays, menus, timers};

/// The HUD window's content's own: the rings' view, told when the mouse comes onto the HUD window,
/// off the rings.
#[derive(Default)]
pub struct HudIvars {
    drops: RefCell<Option<Retained<DropsView>>>,
    tracking: RefCell<Option<Retained<NSTrackingArea>>>,
}

define_class!(
    // SAFETY: NSView has no subclassing requirements.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "HudKataHudView"]
    #[ivars = HudIvars]
    /// The HUD window's content: its clicks, the first one too, and, in HUD mode, the keys.
    pub struct HudView;

    impl HudView {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _e: Option<&NSEvent>) -> bool {
            true
        }
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _e: &NSEvent) {}
        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _e: &NSEvent) {
            post(Event::HudWindowClick);
        }
        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, e: &NSEvent) {
            menus::remember(e, self);
            post(Event::HudWindowMenu);
        }
        #[unsafe(method(keyDown:))]
        fn key_down(&self, e: &NSEvent) {
            post(Event::ModeKey(draw::key(e)));
        }
        #[unsafe(method(updateTrackingAreas))]
        fn update_tracking_areas(&self) {
            // SAFETY: the superclass's own.
            let _: () = unsafe { msg_send![super(self), updateTrackingAreas] };
            let old = self.ivars().tracking.borrow_mut().take();
            *self.ivars().tracking.borrow_mut() = Some(panels::track(self, old));
        }
        // On the quarter-disc, the mouse is off the sectors, though on HUD mode (R10.5).
        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _e: &NSEvent) {
            if let Some(d) = &*self.ivars().drops.borrow() {
                d.pointer(None, None);
            }
        }
    }
);

/// A sector's look: its HUD, its shape, its color and its label (R10.3).
struct Look {
    id: HudId,
    shape: Retained<CAShapeLayer>,
    rgb: u32,
    hint: String,
}

/// The rings' sectors as laid out, and their center in the view (y up); what the mouse is on.
#[derive(Default)]
pub struct DropsIvars {
    sectors: RefCell<Vec<(HudId, Sector)>>,
    center: Cell<(f64, f64)>,
    looks: RefCell<Vec<Look>>,
    tracking: RefCell<Option<Retained<NSTrackingArea>>>,
    /// The sector under the mouse, and whether the core has heard of the mouse since HUD mode opened.
    hovered: Cell<Option<HudId>>,
    told: Cell<bool>,
    /// Where the mouse was as HUD mode opened: the rings appearing under a resting mouse tell of it
    /// coming in, but only the mouse moving counts (R10.5).
    opened_at: Cell<(f64, f64)>,
    /// The sector's label: shown, or to show once the mouse has rested a moment (`label_gen` tells a
    /// late timer it's no longer wanted).
    label: RefCell<Option<Retained<CALayer>>>,
    label_up: Cell<bool>,
    label_gen: Cell<u64>,
}

/// How long the mouse rests on a sector before its label shows (R10.3).
const LABEL_DELAY: f64 = 0.5;

define_class!(
    // SAFETY: NSView has no subclassing requirements.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "HudKataDropsView"]
    #[ivars = DropsIvars]
    /// The rings' panel's content: a click on a sector is its HUD's; elsewhere clicks pass through.
    pub struct DropsView;

    impl DropsView {
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _e: Option<&NSEvent>) -> bool {
            true
        }
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> *mut NSView {
            // SAFETY: its superview, if any, as AppKit has it.
            let sup = unsafe { self.superview() };
            let p = self.convertPoint_fromView(point, sup.as_deref());
            if self.at(p).is_some() { self as *const Self as *mut NSView } else { ptr::null_mut() }
        }
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _e: &NSEvent) {}
        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, e: &NSEvent) {
            let p = self.convertPoint_fromView(e.locationInWindow(), None);
            if let Some(id) = self.at(p) {
                post(Event::SectorClick(id));
            }
        }
        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, e: &NSEvent) {
            let p = self.convertPoint_fromView(e.locationInWindow(), None);
            if let Some(id) = self.at(p) {
                menus::remember(e, self);
                post(Event::SectorMenu(id));
            }
        }
        #[unsafe(method(updateTrackingAreas))]
        fn update_tracking_areas(&self) {
            // SAFETY: the superclass's own.
            let _: () = unsafe { msg_send![super(self), updateTrackingAreas] };
            let old = self.ivars().tracking.borrow_mut().take();
            *self.ivars().tracking.borrow_mut() = Some(panels::track(self, old));
        }
        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, e: &NSEvent) {
            self.moved(e);
        }
        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, e: &NSEvent) {
            self.moved(e);
        }
        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _e: &NSEvent) {
            self.pointer(None, None);
        }
    }
);

impl DropsView {
    fn at(&self, p: NSPoint) -> Option<HudId> {
        let (cx, cy) = self.ivars().center.get();
        let sectors = self.ivars().sectors.borrow();
        sectors
            .iter()
            .find(|(_, s)| s.contains(p.x - cx, p.y - cy))
            .map(|(id, _)| *id)
    }

    /// Whether `p` is on the rings, its sectors or the black lines between them.
    fn on_rings(&self, p: NSPoint) -> bool {
        let (cx, cy) = self.ivars().center.get();
        let outer = self
            .ivars()
            .sectors
            .borrow()
            .iter()
            .map(|(_, s)| s.r1)
            .fold(0.0, f64::max);
        (p.x - cx).hypot(p.y - cy) <= outer
    }

    fn moved(&self, e: &NSEvent) {
        let p = self.convertPoint_fromView(e.locationInWindow(), None);
        if self.on_rings(p) {
            self.pointer(self.at(p), Some(p));
        } else if self.ivars().told.get() {
            self.pointer(None, None);
        }
    }

    /// The mouse onto the sector `at`, at `p`, or off the sectors: the sector brightened, the one
    /// before as it was, its label to show, and the core told (R10.3, R10.5). Nothing outside HUD mode.
    fn pointer(&self, at: Option<HudId>, p: Option<NSPoint>) {
        let iv = self.ivars();
        if iv.looks.borrow().is_empty() || iv.told.get() && iv.hovered.get() == at {
            return;
        }
        let m = NSEvent::mouseLocation();
        if !iv.told.get() && (m.x, m.y) == iv.opened_at.get() {
            return;
        }
        iv.told.set(true);
        let before = iv.hovered.replace(at);
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        for l in iv.looks.borrow().iter() {
            if Some(l.id) == before {
                l.shape.setFillColor(Some(&draw::color(l.rgb, 1.0)));
            }
            if Some(l.id) == at {
                l.shape
                    .setFillColor(Some(&draw::lighter(l.rgb, draw::HOVER)));
            }
        }
        CATransaction::commit();
        post(Event::ModePointer(at));
        self.drop_label();
        let (Some(id), Some(p)) = (at, p) else {
            iv.label_up.set(false);
            return;
        };
        let Some((rgb, hint)) = iv
            .looks
            .borrow()
            .iter()
            .find(|l| l.id == id)
            .map(|l| (l.rgb, l.hint.clone()))
        else {
            return;
        };
        if iv.label_up.get() {
            // A label showed already: the next one at once, as the mouse moves along.
            self.show_label(&hint, rgb, p);
        } else {
            let wanted = iv.label_gen.get();
            let me = self.retain();
            timers::after(LABEL_DELAY, move || {
                if me.ivars().label_gen.get() == wanted && me.ivars().hovered.get() == Some(id) {
                    me.show_label(&hint, rgb, p);
                }
            });
        }
    }

    fn drop_label(&self) {
        let iv = self.ivars();
        iv.label_gen.set(iv.label_gen.get() + 1);
        if let Some(l) = iv.label.borrow_mut().take() {
            l.removeFromSuperlayer();
        }
    }

    /// The label: a navy pill, `text` in the HUD's color, above and left of the mouse at `p`, toward
    /// the display's middle, inside the view.
    fn show_label(&self, text: &str, rgb: u32, p: NSPoint) {
        let Some(root) = self.layer() else { return };
        let scale = self.window().map(|w| w.backingScaleFactor()).unwrap_or(2.0);
        let color = draw::color(rgb, 1.0);
        let t = draw::text(text, rect(0.0, 0.0, 10.0, 10.0), 13.0, None, &color, scale);
        let size = t.preferredFrameSize();
        let (pad, h) = (12.0, 24.0);
        let b = self.bounds().size;
        let w = (size.width.ceil() + pad * 2.0).min(b.width - 8.0);
        let x = (p.x - w - 6.0).min(b.width - w - 4.0).max(4.0);
        let y = (p.y + 14.0).min(b.height - h - 4.0).max(4.0);
        let label = CALayer::new();
        label.setFrame(rect(x, y, w, h));
        label.setZPosition(10.0);
        let pill = draw::shape(
            &Path::new().rounded(0.0, 0.0, w, h, h / 2.0),
            Some(&draw::color(NAVY, 0.96)),
            Some(&color),
            1.0,
        );
        label.addSublayer(&pill);
        t.setFrame(rect(
            pad,
            (h - size.height) / 2.0,
            w - pad * 2.0,
            size.height,
        ));
        label.addSublayer(&t);
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        root.addSublayer(&label);
        CATransaction::commit();
        let iv = self.ivars();
        iv.label_up.set(true);
        *iv.label.borrow_mut() = Some(label);
    }

    /// Out of HUD mode: no sectors, no hover, no label.
    fn forget(&self) {
        let iv = self.ivars();
        self.drop_label();
        iv.looks.borrow_mut().clear();
        iv.sectors.borrow_mut().clear();
        iv.hovered.set(None);
        iv.told.set(false);
        iv.label_up.set(false);
    }
}

/// HUD mode's quarter-disc and rings take this much of the display, from the corner.
const DROPS: f64 = 620.0;
const IDLE_SHADOW: f32 = 0.45;

/// The HUD window.
pub struct HudWindow {
    mtm: MainThreadMarker,
    panel: Retained<KeyPanel>,
    view: Retained<HudView>,
    body: Retained<CAShapeLayer>,
    mark: Retained<CAShapeLayer>,
    drops: Retained<NSPanel>,
    drops_view: Retained<DropsView>,
    rings: Vec<Retained<CALayer>>,
    spot: Rect,
    flush: bool,
    active: bool,
    _observer: Retained<objc2::runtime::ProtocolObject<dyn objc2_foundation::NSObjectProtocol>>,
    _keyboard: panels::KeyWatch,
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> CGRect {
    CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))
}

impl HudWindow {
    /// The HUD window, not yet placed.
    pub fn new(mtm: MainThreadMarker) -> Self {
        let panel = panels::key_panel(mtm, Rect::new(0.0, 0.0, 64.0, 108.0));
        // Always on screen, it takes the keyboard only in HUD mode (`open`): AppKit would otherwise
        // give it the keyboard as HudKata starts, and as the picker or the rolodex lets it go.
        panel.may_take_keyboard(false);
        let view: Retained<HudView> = {
            let this = HudView::alloc(mtm).set_ivars(HudIvars::default());
            // SAFETY: NSView's designated initializer.
            unsafe {
                msg_send![super(this), initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(108.0, 108.0))]
            }
        };
        view.setWantsLayer(true);
        let holder = panels::layer_view(mtm, (64.0, 108.0));
        holder.addSubview(&view);
        panel.setContentView(Some(&holder));
        let body = CAShapeLayer::new();
        body.setShadowColor(Some(&draw::rgba(0.0, 0.0, 0.0, 1.0)));
        body.setShadowOpacity(IDLE_SHADOW);
        body.setShadowRadius(10.0);
        body.setShadowOffset(CGSize::new(-2.0, 0.0));
        let mark = CAShapeLayer::new();
        mark.setFillColor(None);
        mark.setLineWidth(3.0);
        let root = view.layer().expect("layer-backed");
        root.addSublayer(&body);
        root.addSublayer(&mark);
        let drops = panels::panel(mtm, Rect::new(0.0, 0.0, DROPS, DROPS), true);
        let drops_view: Retained<DropsView> = {
            let this = DropsView::alloc(mtm).set_ivars(DropsIvars::default());
            // SAFETY: NSView's designated initializer.
            unsafe {
                msg_send![super(this), initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(DROPS, DROPS))]
            }
        };
        drops_view.setWantsLayer(true);
        drops.setContentView(Some(&drops_view));
        *view.ivars().drops.borrow_mut() = Some(drops_view.clone());
        // The HUD window losing the keyboard: a click elsewhere, in HUD mode (R10.5).
        let block = RcBlock::new(|_n| post(Event::HudWindowResigned));
        // SAFETY: the notification and object are AppKit's; the block outlives nothing it holds.
        let observer = unsafe {
            NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                Some(objc2_app_kit::NSWindowDidResignKeyNotification),
                Some(&*(Retained::as_ptr(&panel) as *const AnyObject)),
                Some(&NSOperationQueue::mainQueue()),
                &block,
            )
        };
        let keyboard = panels::watch_keyboard(&panel, KeyHolder::HudWindow);
        Self {
            mtm,
            panel,
            view,
            body,
            mark,
            drops,
            drops_view,
            rings: Vec::new(),
            spot: Rect::new(0.0, 0.0, 64.0, 108.0),
            flush: true,
            active: false,
            _observer: observer,
            _keyboard: keyboard,
        }
    }

    /// Places it at `spot` (R10.1): flush with the corner, rounded on its open side, or by the Dock,
    /// rounded all round.
    pub fn place(&mut self, spot: Rect, flush: bool) {
        self.spot = spot;
        self.flush = flush;
        self.fit(self.active);
        self.look(self.active, false);
        let s = spot;
        panels::place(
            self.mtm,
            &self.drops,
            Rect::new(s.x + s.w - DROPS, s.y + s.h - DROPS, DROPS, DROPS),
        );
        self.panel.orderFrontRegardless();
    }

    /// The panel: the pop's size in HUD mode; idle, the tab alone, so its clear room doesn't take the
    /// mouse from the apps under it.
    fn fit(&self, popped: bool) {
        let s = self.spot;
        let side = s.w.max(QUARTER).max(s.h);
        let frame = if popped {
            Rect::new(s.x + s.w - side, s.y + s.h - side, side, side)
        } else {
            s
        };
        panels::place(self.mtm, &self.panel, frame);
        self.view.setFrame(NSRect::new(
            NSPoint::new(if popped { 0.0 } else { -(side - s.w) }, 0.0),
            NSSize::new(side, side),
        ));
    }

    fn look(&self, active: bool, animated: bool) {
        let s = self.spot;
        let side = s.w.max(QUARTER).max(s.h);
        let tab = (side - s.w, 0.0, s.w, s.h);
        let idle = if self.flush {
            // Rounded on its left corners: its right and bottom are the display's edges.
            let r = 14.0;
            Path::new()
                .move_to(tab.0 + tab.2, tab.1)
                .line_to(tab.0 + r, tab.1)
                .arc_to(tab.0, tab.1, tab.0, tab.1 + r, r)
                .line_to(tab.0, tab.1 + tab.3 - r)
                .arc_to(tab.0, tab.1 + tab.3, tab.0 + r, tab.1 + tab.3, r)
                .line_to(tab.0 + tab.2, tab.1 + tab.3)
                .close()
        } else {
            Path::new().rounded(tab.0, tab.1, tab.2, tab.3, 14.0)
        };
        let q = QUARTER;
        let disc = Path::new()
            .move_to(side, 0.0)
            .line_to(side - q, 0.0)
            .arc(
                side,
                0.0,
                q,
                std::f64::consts::PI,
                std::f64::consts::FRAC_PI_2,
                true,
            )
            .close();
        let inset = q / (1.0 + 2f64.sqrt());
        let idle_mark = draw::mark(tab.0 + tab.2 / 2.0, s.h / 2.0 - 18.0 * 0.06, 18.0);
        let active_mark = draw::mark(side - inset, inset - 24.0 * 0.06, 24.0);
        CATransaction::begin();
        CATransaction::setDisableActions(!animated);
        CATransaction::setAnimationDuration(0.18);
        let bounds = rect(0.0, 0.0, side, side);
        for l in [&*self.body as &CALayer, &*self.mark] {
            l.setAnchorPoint(CGPoint::new(1.0, 0.0));
            l.setBounds(bounds);
            l.setPosition(CGPoint::new(side, 0.0));
        }
        self.body
            .setPath(Some(if active { disc.path() } else { idle.path() }));
        let fill = if active {
            draw::color(NAVY, 1.0)
        } else {
            draw::rgba(0.10, 0.106, 0.13, 0.94)
        };
        self.body.setFillColor(Some(&fill));
        self.body
            .setShadowOpacity(if active { 0.0 } else { IDLE_SHADOW });
        let edge = draw::rgba(1.0, 1.0, 1.0, 0.18);
        self.body
            .setStrokeColor(if active { None } else { Some(&edge) });
        self.body.setLineWidth(1.0);
        self.mark
            .setStrokeColor(Some(&draw::rgba(1.0, 0.55, 0.10, 1.0)));
        self.mark.setPath(Some(if active {
            active_mark.path()
        } else {
            idle_mark.path()
        }));
        CATransaction::commit();
        if animated && active {
            let pop = CASpringAnimation::animationWithKeyPath(Some(&NSString::from_str(
                "transform.scale",
            )));
            pop.setDamping(13.0);
            pop.setStiffness(240.0);
            // SAFETY: numbers, as a scale's values are.
            unsafe {
                pop.setFromValue(Some(
                    &*(Retained::as_ptr(&objc2_foundation::NSNumber::new_f64(0.8))
                        as *const AnyObject),
                ));
                pop.setToValue(Some(
                    &*(Retained::as_ptr(&objc2_foundation::NSNumber::new_f64(1.0))
                        as *const AnyObject),
                ));
            }
            pop.setDuration(pop.settlingDuration());
            self.body
                .addAnimation_forKey(&pop, Some(&NSString::from_str("pop")));
        }
    }

    /// HUD mode: the quarter-disc, the rings, the keyboard (R10.2, R10.3).
    pub fn open(&mut self, sectors: Vec<SectorView>) {
        self.active = true;
        self.fit(true);
        self.look(true, true);
        self.show_rings(&sectors);
        self.panel.may_take_keyboard(true);
        self.panel.makeKeyAndOrderFront(None);
        self.panel.makeFirstResponder(Some(&self.view));
    }

    /// Idle again (R10.5): the rings fade back, the HUD window goes back to its tab.
    pub fn close(&mut self) {
        if !self.active {
            return;
        }
        self.active = false;
        self.look(false, true);
        self.hide_rings();
        self.panel.may_take_keyboard(false);
        if self.panel.isKeyWindow() {
            self.panel.resignKeyWindow();
        }
        self.panel.orderFrontRegardless();
        self.fit(false);
    }

    /// Whether HUD mode is open.
    pub fn is_open(&self) -> bool {
        self.active
    }

    /// Whether it has the keyboard: HUD mode, or the HUD window pressed.
    pub fn has_keyboard(&self) -> bool {
        self.active || self.panel.isKeyWindow()
    }

    fn icon(v: &SectorView) -> Option<Retained<NSImage>> {
        app_icon(v.app, v.bundle.as_deref())
    }

    fn show_rings(&mut self, sectors: &[SectorView]) {
        self.clear_rings();
        let root = self.drops_view.layer().expect("layer-backed");
        let c = (DROPS, 0.0);
        self.drops_view.ivars().center.set(c);
        *self.drops_view.ivars().sectors.borrow_mut() =
            sectors.iter().map(|s| (s.id, s.sector)).collect();
        let mut looks = Vec::new();
        let m = NSEvent::mouseLocation();
        self.drops_view.ivars().opened_at.set((m.x, m.y));
        let now = CACurrentMediaTime();
        let scale = displays::scale_at(self.mtm, self.spot);
        for v in sectors {
            let s = v.sector;
            let container = CALayer::new();
            container.setFrame(rect(0.0, 0.0, DROPS, DROPS));
            container.setAnchorPoint(CGPoint::new(c.0 / DROPS, 0.0));
            container.setPosition(CGPoint::new(c.0, c.1));
            let path = Path::new()
                .arc(c.0, c.1, s.r1, s.a0, s.a1, false)
                .arc(c.0, c.1, s.r0, s.a1, s.a0, true)
                .close();
            let rgb = draw::hud_color(v.id);
            let shape = draw::shape(
                &path,
                Some(&draw::color(rgb, 1.0)),
                Some(&draw::rgba(0.0, 0.0, 0.0, 1.0)),
                1.0,
            );
            container.addSublayer(&shape);
            looks.push(Look {
                id: v.id,
                shape,
                rgb,
                hint: v.hint.clone(),
            });
            if let Some(img) = Self::icon(v) {
                let ((ix, iy), side) = s.icon();
                let icon = CALayer::new();
                // SAFETY: an NSImage is a layer's contents.
                unsafe { icon.setContents(Some(&*(Retained::as_ptr(&img) as *const AnyObject))) };
                // SAFETY: a constant Core Animation defines.
                icon.setContentsGravity(unsafe { kCAGravityResizeAspect });
                icon.setFrame(rect(
                    c.0 + ix - side / 2.0,
                    c.1 + iy - side / 2.0,
                    side,
                    side,
                ));
                container.addSublayer(&icon);
            }
            let (lx, ly) = s.label();
            let label = draw::text(
                &v.id.to_string(),
                rect(c.0 + lx - 10.0, c.1 + ly - 9.0, 20.0, 18.0),
                14.0,
                None,
                &draw::color(NAVY, 1.0),
                scale,
            );
            container.addSublayer(&label);
            root.addSublayer(&container);
            // Out from the HUD window: each ring a moment after the one inside it (R10.3).
            let begin = now + s.ring as f64 * 0.05;
            let grow = CASpringAnimation::animationWithKeyPath(Some(&NSString::from_str(
                "transform.scale",
            )));
            grow.setDamping(16.0);
            grow.setStiffness(260.0);
            // SAFETY: numbers, as a scale's and an opacity's values are; a constant fill mode.
            unsafe {
                grow.setFromValue(Some(
                    &*(Retained::as_ptr(&objc2_foundation::NSNumber::new_f64(0.6))
                        as *const AnyObject),
                ));
                grow.setToValue(Some(
                    &*(Retained::as_ptr(&objc2_foundation::NSNumber::new_f64(1.0))
                        as *const AnyObject),
                ));
                grow.setFillMode(kCAFillModeBackwards);
            }
            grow.setDuration(grow.settlingDuration());
            grow.setBeginTime(begin);
            container.addAnimation_forKey(&grow, Some(&NSString::from_str("grow")));
            let fade = CABasicAnimation::animationWithKeyPath(Some(&NSString::from_str("opacity")));
            // SAFETY: as above.
            unsafe {
                fade.setFromValue(Some(
                    &*(Retained::as_ptr(&objc2_foundation::NSNumber::new_f64(0.0))
                        as *const AnyObject),
                ));
                fade.setToValue(Some(
                    &*(Retained::as_ptr(&objc2_foundation::NSNumber::new_f64(1.0))
                        as *const AnyObject),
                ));
                fade.setFillMode(kCAFillModeBackwards);
            }
            fade.setDuration(0.16);
            fade.setBeginTime(begin);
            container.addAnimation_forKey(&fade, Some(&NSString::from_str("fade")));
            self.rings.push(container);
        }
        *self.drops_view.ivars().looks.borrow_mut() = looks;
        self.drops.setIgnoresMouseEvents(false);
        self.drops.orderFrontRegardless();
        self.panel.orderFrontRegardless();
    }

    fn clear_rings(&mut self) {
        for l in self.rings.drain(..) {
            l.removeFromSuperlayer();
        }
        self.drops_view.forget();
    }

    fn hide_rings(&mut self) {
        let leaving: Vec<Retained<CALayer>> = std::mem::take(&mut self.rings);
        self.drops_view.forget();
        self.drops.setIgnoresMouseEvents(true);
        let drops = self.drops.clone();
        let gone = leaving.clone();
        let done = RcBlock::new(move || {
            for l in &gone {
                l.removeFromSuperlayer();
            }
            // Off the screen once gone, unless HUD mode opened again meanwhile.
            if drops.ignoresMouseEvents() {
                drops.orderOut(None);
            }
        });
        CATransaction::begin();
        CATransaction::setAnimationDuration(0.15);
        // SAFETY: a constant Core Animation defines.
        CATransaction::setAnimationTimingFunction(Some(&CAMediaTimingFunction::functionWithName(
            unsafe { kCAMediaTimingFunctionEaseIn },
        )));
        // SAFETY: the block lives until Core Animation calls it.
        unsafe { CATransaction::setCompletionBlock(Some(&done)) };
        for l in &leaving {
            l.setOpacity(0.0);
            draw::set_value(l, "transform.scale", 0.6);
        }
        CATransaction::commit();
    }
}

/// An app's icon: the running one's, or, it not running, the one its bundle id names (R10.3, R10.7).
pub fn app_icon(
    app: Option<hudkata_core::driver::Pid>,
    bundle: Option<&str>,
) -> Option<Retained<NSImage>> {
    if let Some(app) = app
        && let Some(running) = NSRunningApplication::runningApplicationWithProcessIdentifier(app)
    {
        return running.icon();
    }
    let bundle = bundle?;
    let ws = NSWorkspace::sharedWorkspace();
    let url = ws.URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle))?;
    Some(ws.iconForFile(&*url.path()?))
}
