//! The id picker's window (R10.6): the disc, its pieces in their colors, the HUD's id bordered and
//! pulsing, the others' dimmed, a piece that can be picked brightening under the mouse. It takes the
//! keyboard; its keys, its clicks and the mouse coming near it are posted as events.

use std::cell::{Cell, RefCell};
use std::ptr;

use hudkata_core::driver::{Event, KeyHolder, PickerView};
use hudkata_core::geometry::Rect;
use hudkata_core::id::HudId;
use hudkata_core::picker::{self, Piece, RADIUS, Shape};
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSEvent, NSTrackingArea, NSView};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quartz_core::{CACurrentMediaTime, CAShapeLayer, CATransaction};

use crate::dispatch::post;
use crate::draw::{self, NAVY, Path};
use crate::panels::{self, KeyPanel};

/// The picker's pieces and their center.
#[derive(Default)]
pub struct PickerIvars {
    pieces: RefCell<Vec<Piece>>,
    center: Cell<(f64, f64)>,
    tracking: RefCell<Option<Retained<NSTrackingArea>>>,
    /// The pieces that can be picked: their shapes and colors, to brighten under the mouse.
    pickable: RefCell<Vec<(HudId, Retained<CAShapeLayer>, u32)>>,
    hovered: Cell<Option<HudId>>,
}

define_class!(
    // SAFETY: NSView has no subclassing requirements.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "HudKataPickerView"]
    #[ivars = PickerIvars]
    /// The picker's content.
    pub struct PickerContent;

    impl PickerContent {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _e: Option<&NSEvent>) -> bool {
            true
        }
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> *mut NSView {
            // SAFETY: its superview, if any, as AppKit has it.
            let sup = unsafe { self.superview() };
            let p = self.convertPoint_fromView(point, sup.as_deref());
            let (cx, cy) = self.ivars().center.get();
            // Clicks outside the disc pass through.
            if (p.x - cx).hypot(p.y - cy) <= RADIUS { self as *const Self as *mut NSView } else { ptr::null_mut() }
        }
        #[unsafe(method(keyDown:))]
        fn key_down(&self, e: &NSEvent) {
            post(Event::PickerKey(draw::key(e)));
        }
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _e: &NSEvent) {}
        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, e: &NSEvent) {
            let p = self.convertPoint_fromView(e.locationInWindow(), None);
            let (cx, cy) = self.ivars().center.get();
            if let Some(id) = picker::hit(&self.ivars().pieces.borrow(), p.x - cx, p.y - cy) {
                post(Event::PickerClick(id));
            }
        }
        #[unsafe(method(updateTrackingAreas))]
        fn update_tracking_areas(&self) {
            // SAFETY: the superclass's own.
            let _: () = unsafe { msg_send![super(self), updateTrackingAreas] };
            let old = self.ivars().tracking.borrow_mut().take();
            *self.ivars().tracking.borrow_mut() = Some(panels::track(self, old));
        }
        // The mouse near it, its square's corners too, keeps it open (R10.6).
        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, e: &NSEvent) {
            post(Event::PickerNear);
            self.hover(e);
        }
        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, e: &NSEvent) {
            post(Event::PickerNear);
            self.hover(e);
        }
        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _e: &NSEvent) {
            self.brighten(None);
        }
    }
);

impl PickerContent {
    fn hover(&self, e: &NSEvent) {
        let p = self.convertPoint_fromView(e.locationInWindow(), None);
        let (cx, cy) = self.ivars().center.get();
        let at = picker::hit(&self.ivars().pieces.borrow(), p.x - cx, p.y - cy);
        self.brighten(at);
    }

    /// The piece under the mouse brightened, if it can be picked; the one before as it was.
    fn brighten(&self, at: Option<HudId>) {
        let iv = self.ivars();
        let before = iv.hovered.replace(at);
        if before == at {
            return;
        }
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        for (id, shape, rgb) in iv.pickable.borrow().iter() {
            if Some(*id) == before {
                shape.setFillColor(Some(&draw::color(*rgb, 1.0)));
            }
            if Some(*id) == at {
                shape.setFillColor(Some(&draw::lighter(*rgb, draw::HOVER)));
            }
        }
        CATransaction::commit();
    }
}

/// The HUD's own id: a border this wide, and how it and its fill pulse (R10.6).
const BORDER: f64 = 2.0;
const BORDER_LIGHT: f64 = 0.6;
const PULSE_DARK: f64 = 0.25;
const PULSE_LIGHT: f64 = 0.6;
const PULSE_SECONDS: f64 = 0.6;

/// The id picker.
pub struct Picker {
    mtm: MainThreadMarker,
    panel: Retained<KeyPanel>,
    view: Retained<PickerContent>,
    _keyboard: panels::KeyWatch,
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> CGRect {
    CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))
}

impl Picker {
    /// The picker, closed.
    pub fn new(mtm: MainThreadMarker) -> Self {
        let side = (RADIUS + 2.0) * 2.0;
        let panel = panels::key_panel(mtm, Rect::new(0.0, 0.0, side, side));
        panel.setHasShadow(true);
        let this = PickerContent::alloc(mtm).set_ivars(PickerIvars::default());
        let r = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(side, side));
        // SAFETY: NSView's designated initializer.
        let view: Retained<PickerContent> = unsafe { msg_send![super(this), initWithFrame: r] };
        view.setWantsLayer(true);
        panel.setContentView(Some(&view));
        let keyboard = panels::watch_keyboard(&panel, KeyHolder::Picker);
        Self {
            mtm,
            panel,
            view,
            _keyboard: keyboard,
        }
    }

    /// Opens it on `v`.
    pub fn open(&mut self, v: &PickerView) {
        let side = (RADIUS + 2.0) * 2.0;
        let r = side / 2.0;
        panels::place(
            self.mtm,
            &self.panel,
            Rect::new(v.center.0 - r, v.center.1 - r, side, side),
        );
        self.view
            .setFrame(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(side, side)));
        self.view.ivars().center.set((r, r));
        let pieces = picker::layout();
        self.draw(&pieces, v, (r, r));
        *self.view.ivars().pieces.borrow_mut() = pieces;
        self.panel.makeKeyAndOrderFront(None);
        self.panel.makeFirstResponder(Some(&self.view));
    }

    /// Closes it.
    pub fn close(&mut self) {
        self.panel.orderOut(None);
    }

    /// Whether it is open.
    pub fn is_open(&self) -> bool {
        self.panel.isVisible()
    }

    fn draw(&self, pieces: &[Piece], v: &PickerView, c: (f64, f64)) {
        let root = self.view.layer().expect("layer-backed");
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        // SAFETY: its sublayers, as Core Animation has them.
        // Collected first: removing them changes the array being read.
        let old: Vec<_> = unsafe { root.sublayers() }
            .map(|s| s.to_vec())
            .unwrap_or_default();
        for l in old {
            l.removeFromSuperlayer();
        }
        let iv = self.view.ivars();
        iv.pickable.borrow_mut().clear();
        iv.hovered.set(None);
        let now = CACurrentMediaTime();
        let disc = Path::new().ellipse(c.0 - RADIUS, c.1 - RADIUS, RADIUS * 2.0, RADIUS * 2.0);
        root.addSublayer(&draw::shape(
            &disc,
            Some(&draw::color(NAVY, 0.98)),
            None,
            0.0,
        ));
        let scale =
            crate::displays::scale_at(self.mtm, Rect::new(v.center.0, v.center.1, 1.0, 1.0));
        for p in pieces {
            let path = match p.shape {
                Shape::Arc { r0, r1, a0, a1 } => Path::new()
                    .arc(c.0, c.1, r1, a0, a1, false)
                    .arc(c.0, c.1, r0, a1, a0, true)
                    .close(),
                Shape::Pill(b) => Path::new().rounded(c.0 + b.x, c.1 + b.y, b.w, b.h, b.h / 2.0),
            };
            let rgb = draw::hud_color(p.id);
            let taken = v.used.contains(&p.id);
            let fill = if taken {
                draw::muted(rgb)
            } else {
                draw::color(rgb, 1.0)
            };
            let current = p.id == v.current;
            let shape = if current {
                // The HUD's own id: bordered, it and its border pulsing, above its neighbors.
                let border = draw::lighter(rgb, BORDER_LIGHT);
                let shape = draw::shape(&path, Some(&fill), Some(&border), BORDER);
                shape.setZPosition(1.0);
                draw::pulse(
                    &shape,
                    "fillColor",
                    &draw::darker(rgb, PULSE_DARK),
                    &draw::lighter(rgb, PULSE_LIGHT),
                    PULSE_SECONDS,
                    now,
                );
                draw::pulse(
                    &shape,
                    "strokeColor",
                    &border,
                    &draw::lighter(rgb, 0.9),
                    PULSE_SECONDS,
                    now,
                );
                shape
            } else {
                let shape = draw::shape(&path, Some(&fill), None, 0.0);
                if !taken {
                    iv.pickable.borrow_mut().push((p.id, shape.clone(), rgb));
                }
                shape
            };
            root.addSublayer(&shape);
            let fg = if taken {
                draw::rgba(0.59, 0.61, 0.71, 1.0)
            } else {
                draw::color(NAVY, 1.0)
            };
            let weight = 0.56; // heavy
            let frame = rect(
                c.0 + p.at.0 - 16.0,
                c.1 + p.at.1 - p.size * 0.68,
                32.0,
                p.size * 1.3,
            );
            let text = draw::text(&p.id.to_string(), frame, p.size, Some(weight), &fg, scale);
            if current {
                text.setZPosition(2.0);
            }
            root.addSublayer(&text);
        }
        CATransaction::commit();
    }
}
