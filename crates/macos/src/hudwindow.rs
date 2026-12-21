//! The HUD window (R10.1): a dark tab in the corner of the right-most display, with HudKata's mark;
//! in HUD mode (R10.2) a navy quarter-disc, the HUDs on LCARS rings round it (R10.3), taking the
//! keyboard. Its views post their clicks and keys as events.

use std::cell::{Cell, RefCell};
use std::ptr;

use block2::RcBlock;
use hudkata_core::driver::{Event, SectorView};
use hudkata_core::geometry::Rect;
use hudkata_core::id::HudId;
use hudkata_core::rings::{QUARTER, Sector};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSEvent, NSImage, NSPanel, NSRunningApplication, NSView, NSWorkspace};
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
use crate::{displays, menus};

define_class!(
    // SAFETY: NSView has no subclassing requirements.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "HudKataHudView"]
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
    }
);

/// The rings' sectors as laid out, and their center in the view (y up).
#[derive(Default)]
pub struct DropsIvars {
    sectors: RefCell<Vec<(HudId, Sector)>>,
    center: Cell<(f64, f64)>,
}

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
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> CGRect {
    CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))
}

impl HudWindow {
    /// The HUD window, not yet placed.
    pub fn new(mtm: MainThreadMarker) -> Self {
        let panel = panels::key_panel(mtm, Rect::new(0.0, 0.0, 64.0, 108.0));
        let view: Retained<HudView> = {
            let this = HudView::alloc(mtm).set_ivars(());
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
        if self.panel.isKeyWindow() {
            self.panel.resignKeyWindow();
        }
        self.panel.orderFrontRegardless();
        self.fit(false);
    }

    /// Whether it has the keyboard: HUD mode, or the HUD window pressed.
    pub fn has_keyboard(&self) -> bool {
        self.active || self.panel.isKeyWindow()
    }

    fn icon(v: &SectorView) -> Option<Retained<NSImage>> {
        if let Some(app) = v.app
            && let Some(running) =
                NSRunningApplication::runningApplicationWithProcessIdentifier(app)
        {
            return running.icon();
        }
        let bundle = v.bundle.as_deref()?;
        let ws = NSWorkspace::sharedWorkspace();
        let url = ws.URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle))?;
        Some(ws.iconForFile(&*url.path()?))
    }

    fn show_rings(&mut self, sectors: &[SectorView]) {
        self.clear_rings();
        let root = self.drops_view.layer().expect("layer-backed");
        let c = (DROPS, 0.0);
        self.drops_view.ivars().center.set(c);
        *self.drops_view.ivars().sectors.borrow_mut() =
            sectors.iter().map(|s| (s.id, s.sector)).collect();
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
            let color = draw::color(draw::hud_color(v.id), 1.0);
            container.addSublayer(&draw::shape(
                &path,
                Some(&color),
                Some(&draw::rgba(0.0, 0.0, 0.0, 1.0)),
                1.0,
            ));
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
        self.drops.setIgnoresMouseEvents(false);
        self.drops.orderFrontRegardless();
        self.panel.orderFrontRegardless();
    }

    fn clear_rings(&mut self) {
        for l in self.rings.drain(..) {
            l.removeFromSuperlayer();
        }
        self.drops_view.ivars().sectors.borrow_mut().clear();
    }

    fn hide_rings(&mut self) {
        let leaving: Vec<Retained<CALayer>> = std::mem::take(&mut self.rings);
        self.drops_view.ivars().sectors.borrow_mut().clear();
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
