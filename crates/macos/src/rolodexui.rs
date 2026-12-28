//! The rolodex (R10.7) on macOS: every HUD a card, turned in true 3D perspective and stacked in depth,
//! in a HudKata panel over the display under the mouse, which it darkens. Each card is a Core
//! Animation layer with a `CATransform3D`, its perspective in it, from the core's [`Stage`]; a roll is
//! laid out a frame at a time, at the overlay's 60 a second, as the core's [`Roll`] has it. The panel
//! takes the keyboard; its keys, clicks and the scroll wheel are posted as events, and so is it letting
//! the keyboard go.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Instant;

use block2::RcBlock;
use hudkata_core::driver::{Event, KeyHolder};
use hudkata_core::frame::{self, TAB_BORDER, TAB_INSET};
use hudkata_core::geometry::Rect;
use hudkata_core::id::HudId;
use hudkata_core::rolodex::{BACKDROP, Frames, Roll, Stage, Wheel, alpha, placed};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSEvent, NSImage, NSView};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGImage;
use objc2_foundation::{NSNotificationCenter, NSOperationQueue, NSPoint, NSRect, NSSize};
use objc2_quartz_core::{
    CALayer, CAShapeLayer, CATextLayer, CATransaction, CATransform3D, kCAGravityResize,
    kCAGravityResizeAspect,
};

use crate::dispatch::post;
use crate::draw::{self, NAVY, Path};
use crate::framing::{TAB_TEXT, TAB_TEXT_BOX};
use crate::panels::{self, KeyPanel};
use crate::timers;

/// A frame of a roll: the overlay's 60 a second.
const FRAME: f64 = 1.0 / 60.0;
/// The scroll wheel's travel, in points, that rolls one card, for a trackpad's fine steps.
const SCROLL_STEP: f64 = 40.0;
/// HudKata's LCARS orange (R10.2).
const ORANGE: u32 = 0xFF8C1A;

/// A card as it shows: its HUD, its window's picture (the window alone) and its size in points, or,
/// none, its app's icon on navy.
pub struct CardLook {
    /// The HUD's id.
    pub id: HudId,
    /// The window's picture, and its size in points.
    pub picture: Option<(CFRetained<CGImage>, (f64, f64))>,
    /// Its app's icon, for a card with no picture.
    pub icon: Option<Retained<NSImage>>,
    /// Pinned (R4.9): its id's tab has its colors flipped, as the HUD's own.
    pub pinned: bool,
}

/// The selected card's id (R10.7): its HUD's own tab (R4.9), larger: a circle in the muted color,
/// bordered in the bright one, the id bright; the two flipped while pinned.
struct Tab {
    layer: Retained<CALayer>,
    disc: Retained<CAShapeLayer>,
    text: RefCell<Retained<CATextLayer>>,
    /// The HUD it shows, and whether pinned.
    shows: Cell<Option<(HudId, bool)>>,
    /// How far across.
    side: f64,
    scale: f64,
}

impl Tab {
    /// Shows HUD `id`'s, `pinned` or not.
    fn show(&self, id: HudId, pinned: bool) {
        if self.shows.replace(Some((id, pinned))) == Some((id, pinned)) {
            return;
        }
        let rgb = draw::hud_color(id);
        let (bright, muted) = (draw::color(rgb, 1.0), draw::muted(rgb));
        self.disc
            .setFillColor(Some(if pinned { &bright } else { &muted }));
        self.disc.setStrokeColor(Some(&bright));
        let at = |of: f64| frame::tab_scaled(of, self.side);
        let label = draw::text(
            &id.to_string(),
            rect(0.0, at(TAB_TEXT_BOX.0), self.side, at(TAB_TEXT_BOX.1)),
            at(TAB_TEXT),
            None,
            if pinned { &muted } else { &bright },
            self.scale,
        );
        self.text.borrow().removeFromSuperlayer();
        self.layer.addSublayer(&label);
        *self.text.borrow_mut() = label;
    }
}

/// The rolodex as it shows: where it is, its cards' layers (two each: one can be leaving the front as
/// it comes in at the back), the id's tab, and its roll.
struct Shown {
    stage: Stage,
    display: Rect,
    ids: Vec<HudId>,
    /// Whether each card's HUD is pinned, for its id's tab.
    pinned: Vec<bool>,
    rects: Vec<Rect>,
    layers: Vec<[Retained<CALayer>; 2]>,
    tab: Tab,
    roll: Roll,
    start: Instant,
    /// Its frame timer: one chain of frames, however many rolls.
    frames: Frames,
}

impl Shown {
    /// The display's point (y down) in the view (y up).
    fn to_view(&self, p: (f64, f64)) -> (f64, f64) {
        (p.0 - self.display.x, self.display.y + self.display.h - p.1)
    }

    fn at(&self) -> f64 {
        self.roll.at(self.start.elapsed())
    }

    /// Every layer where the deck is now.
    fn lay(&self) {
        let at = self.at();
        let n = self.ids.len();
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        for pair in &self.layers {
            for l in pair {
                l.setHidden(true);
            }
        }
        let mut used = vec![0usize; n];
        let mut front = None;
        for p in placed(n, at) {
            let k = used[p.card];
            used[p.card] += 1;
            let Some(l) = self.layers[p.card].get(k) else {
                continue;
            };
            let pose = self.stage.pose(p.slot);
            l.setTransform(transform3d(self.stage.transform(&pose)));
            l.setOpacity(alpha(n, p.slot) as f32);
            l.setZPosition(-p.slot);
            l.setHidden(false);
            if p.slot.abs() < 0.5 {
                front = Some((p.card, p.slot));
            }
        }
        match front {
            Some((card, slot)) => {
                let r = self.stage.label(&self.stage.pose(slot), self.rects[card]);
                let (x, y) = self.to_view((r.x, r.y + r.h));
                let t = &self.tab;
                t.layer.setFrame(rect(x, y, t.side, t.side));
                t.layer.setOpacity((1.0 - 2.0 * slot.abs()) as f32);
                t.layer.setZPosition(10.0);
                t.layer.setHidden(false);
                t.show(self.ids[card], self.pinned[card]);
            }
            None => self.tab.layer.setHidden(true),
        }
        CATransaction::commit();
        CATransaction::flush();
    }
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> CGRect {
    CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))
}

fn transform3d(m: [f64; 16]) -> CATransform3D {
    CATransform3D {
        m11: m[0],
        m12: m[1],
        m13: m[2],
        m14: m[3],
        m21: m[4],
        m22: m[5],
        m23: m[6],
        m24: m[7],
        m31: m[8],
        m32: m[9],
        m33: m[10],
        m34: m[11],
        m41: m[12],
        m42: m[13],
        m43: m[14],
        m44: m[15],
    }
}

/// The next frame of a roll, while it lasts and the rolodex shows: the one chain of them, armed by
/// [`Frames`].
fn tick(shown: Weak<RefCell<Shown>>) {
    timers::after(FRAME, move || {
        let Some(s) = shown.upgrade() else { return };
        let mut s = s.borrow_mut();
        s.lay();
        let rolling = !s.roll.done(s.start.elapsed());
        if s.frames.next(rolling) {
            tick(shown.clone());
        }
    });
}

/// The view's own: the rolodex it shows, and the scroll wheel's travel not yet a card.
#[derive(Default)]
pub struct RolodexIvars {
    shown: RefCell<Weak<RefCell<Shown>>>,
    wheel: Cell<Wheel>,
}

define_class!(
    // SAFETY: NSView has no subclassing requirements.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "HudKataRolodexView"]
    #[ivars = RolodexIvars]
    /// The rolodex's content: the backdrop and the cards; its keys, clicks and the scroll wheel.
    pub struct RolodexContent;

    impl RolodexContent {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _e: Option<&NSEvent>) -> bool {
            true
        }
        #[unsafe(method(keyDown:))]
        fn key_down(&self, e: &NSEvent) {
            post(Event::RolodexKey(draw::key(e)));
        }
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _e: &NSEvent) {}
        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, e: &NSEvent) {
            let p = self.convertPoint_fromView(e.locationInWindow(), None);
            let card = self.ivars().shown.borrow().upgrade().and_then(|s| {
                let s = s.borrow();
                let at = (s.display.x + p.x, s.display.y + s.display.h - p.y);
                s.stage
                    .hit(s.ids.len(), s.at(), &s.rects, at)
                    .map(|i| s.ids[i])
            });
            post(Event::RolodexClick(card));
        }
        // The wheel away from the viewer rolls back, toward forward, whichever way the system
        // scrolls (as on X11); a scroll sideways, nothing; a trackpad's fine steps add up.
        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, e: &NSEvent) {
            let cards = if e.hasPreciseScrollingDeltas() {
                e.scrollingDeltaY() / SCROLL_STEP
            } else if e.deltaY() == 0.0 {
                return;
            } else {
                e.deltaY().signum()
            };
            let mut wheel = self.ivars().wheel.get();
            let steps = wheel.scroll(cards, e.isDirectionInvertedFromDevice());
            self.ivars().wheel.set(wheel);
            if steps != 0 {
                post(Event::RolodexScroll(steps));
            }
        }
    }
);

/// The rolodex.
pub struct Rolodex {
    mtm: MainThreadMarker,
    panel: Retained<KeyPanel>,
    view: Retained<RolodexContent>,
    shown: Option<Rc<RefCell<Shown>>>,
    _observer: Retained<objc2::runtime::ProtocolObject<dyn objc2_foundation::NSObjectProtocol>>,
    _keyboard: panels::KeyWatch,
}

impl Rolodex {
    /// The rolodex, closed.
    pub fn new(mtm: MainThreadMarker) -> Self {
        let panel = panels::key_panel(mtm, Rect::new(0.0, 0.0, 100.0, 100.0));
        let this = RolodexContent::alloc(mtm).set_ivars(RolodexIvars::default());
        let r = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(100.0, 100.0));
        // SAFETY: NSView's designated initializer.
        let view: Retained<RolodexContent> = unsafe { msg_send![super(this), initWithFrame: r] };
        view.setWantsLayer(true);
        panel.setContentView(Some(&view));
        // The panel letting the keyboard go: another window took it (R10.7).
        let block = RcBlock::new(|_n| post(Event::RolodexResigned));
        // SAFETY: the notification and object are AppKit's; the block outlives nothing it holds.
        let observer = unsafe {
            NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                Some(objc2_app_kit::NSWindowDidResignKeyNotification),
                Some(&*(Retained::as_ptr(&panel) as *const AnyObject)),
                Some(&NSOperationQueue::mainQueue()),
                &block,
            )
        };
        let keyboard = panels::watch_keyboard(&panel, KeyHolder::Rolodex);
        Self {
            mtm,
            panel,
            view,
            shown: None,
            _observer: observer,
            _keyboard: keyboard,
        }
    }

    /// Opens it over `display` (points, y down), at `scale` pixels a point, with `cards`, `selected`
    /// in front; it takes the keyboard.
    pub fn open(&mut self, display: Rect, scale: f64, cards: Vec<CardLook>, selected: usize) {
        self.close();
        panels::place(self.mtm, &self.panel, display);
        self.view.setFrame(NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(display.w, display.h),
        ));
        let root = self.view.layer().expect("layer-backed");
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        root.setBackgroundColor(Some(&draw::rgba(0.0, 0.0, 0.0, BACKDROP)));
        let stage = Stage::on(display);
        let center = (
            stage.center.0 - display.x,
            display.y + display.h - stage.center.1,
        );
        let mut layers = Vec::with_capacity(cards.len());
        let mut rects = Vec::with_capacity(cards.len());
        for c in &cards {
            let r = stage.fitted(c.picture.as_ref().map(|(_, size)| *size));
            let pair = [card_layer(c, r, scale), card_layer(c, r, scale)];
            for l in &pair {
                l.setPosition(CGPoint::new(center.0, center.1));
                l.setHidden(true);
                root.addSublayer(l);
            }
            layers.push(pair);
            rects.push(r);
        }
        let full = stage.fitted(None);
        let t = stage.label(&stage.pose(0.0), full);
        let tab = tab_layer(t.w, scale);
        root.addSublayer(&tab.layer);
        CATransaction::commit();
        let shown = Rc::new(RefCell::new(Shown {
            stage,
            display,
            ids: cards.iter().map(|c| c.id).collect(),
            pinned: cards.iter().map(|c| c.pinned).collect(),
            rects,
            layers,
            tab,
            roll: Roll::still(selected as f64),
            start: Instant::now(),
            frames: Frames::default(),
        }));
        shown.borrow().lay();
        *self.view.ivars().shown.borrow_mut() = Rc::downgrade(&shown);
        self.view.ivars().wheel.set(Wheel::default());
        self.shown = Some(shown);
        self.panel.makeKeyAndOrderFront(None);
        self.panel.makeFirstResponder(Some(&self.view));
    }

    /// Rolls on `by` cards from where it is: `animated`, a frame at a time; else, under reduced
    /// motion, the cards in their new places at once (R9.1).
    pub fn roll(&mut self, by: i32, animated: bool) {
        let Some(s) = &self.shown else { return };
        let arm = {
            let mut s = s.borrow_mut();
            let now = s.start.elapsed();
            s.roll.on(now, f64::from(by), animated);
            animated && s.frames.start()
        };
        s.borrow().lay();
        if arm {
            tick(Rc::downgrade(s));
        }
    }

    /// Whether it is open.
    pub fn is_open(&self) -> bool {
        self.shown.is_some()
    }

    /// Closes it.
    pub fn close(&mut self) {
        let Some(s) = self.shown.take() else { return };
        self.panel.orderOut(None);
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        let s = s.borrow();
        for pair in &s.layers {
            for l in pair {
                l.removeFromSuperlayer();
            }
        }
        s.tab.layer.removeFromSuperlayer();
        CATransaction::commit();
    }
}

/// A card's layer: its picture, or its app's icon on navy bordered in its HUD's color; about the
/// middle of its box, where the transform turns it.
fn card_layer(c: &CardLook, r: Rect, scale: f64) -> Retained<CALayer> {
    let l = CALayer::new();
    l.setBounds(rect(0.0, 0.0, r.w, r.h));
    l.setAnchorPoint(CGPoint::new(-r.x / r.w, (r.h + r.y) / r.h));
    l.setContentsScale(scale);
    match &c.picture {
        Some((image, _)) => {
            // SAFETY: a CGImage is a layer's contents.
            unsafe {
                l.setContents(Some(
                    &*(CFRetained::as_ptr(image).as_ptr() as *const AnyObject),
                ))
            };
            // SAFETY: a constant Core Animation defines.
            l.setContentsGravity(unsafe { kCAGravityResize });
        }
        None => {
            l.setBackgroundColor(Some(&draw::color(NAVY, 1.0)));
            l.setCornerRadius(12.0);
            l.setBorderWidth(3.0);
            l.setBorderColor(Some(&draw::color(draw::hud_color(c.id), 1.0)));
            let side = r.w.min(r.h) * 0.5;
            let at = rect((r.w - side) / 2.0, (r.h - side) / 2.0, side, side);
            match &c.icon {
                Some(img) => {
                    let icon = CALayer::new();
                    // SAFETY: an NSImage is a layer's contents.
                    unsafe {
                        icon.setContents(Some(&*(Retained::as_ptr(img) as *const AnyObject)))
                    };
                    // SAFETY: a constant Core Animation defines.
                    icon.setContentsGravity(unsafe { kCAGravityResizeAspect });
                    icon.setFrame(at);
                    l.addSublayer(&icon);
                }
                None => {
                    let mark = draw::mark(r.w / 2.0, r.h / 2.0, side / 2.0);
                    let shape = draw::shape(
                        &mark,
                        None,
                        Some(&draw::color(ORANGE, 1.0)),
                        (side / 24.0).max(2.0),
                    );
                    l.addSublayer(&shape);
                }
            }
        }
    }
    l
}

/// The id's tab, `side` points across: the HUD tab's circle and border (R4.9), scaled; its colors and
/// text set as it shows.
fn tab_layer(side: f64, scale: f64) -> Tab {
    let layer = CALayer::new();
    layer.setBounds(rect(0.0, 0.0, side, side));
    layer.setAnchorPoint(CGPoint::new(0.0, 0.0));
    let inset = frame::tab_scaled(TAB_INSET, side);
    let disc = draw::shape(
        &Path::new().ellipse(inset, inset, side - 2.0 * inset, side - 2.0 * inset),
        None,
        None,
        frame::tab_scaled(TAB_BORDER, side),
    );
    layer.addSublayer(&disc);
    let text = CATextLayer::new();
    layer.addSublayer(&text);
    layer.setHidden(true);
    Tab {
        layer,
        disc,
        text: RefCell::new(text),
        shows: Cell::new(None),
        side,
        scale,
    }
}
