//! A short notice by a HUD's edge (R2.4): what it says, for 2.5 seconds, then it fades.

use std::cell::Cell;
use std::rc::Rc;

use hudkata_core::geometry::Rect;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::NSPanel;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::NSString;
use objc2_quartz_core::{CATextLayer, CATransaction};

use crate::draw::{self, NAVY};
use crate::{displays, panels, timers};

/// The notice.
pub struct Notice {
    mtm: MainThreadMarker,
    panel: Retained<NSPanel>,
    text: Retained<CATextLayer>,
    shown: Rc<Cell<u64>>,
}

impl Notice {
    /// The notice, hidden.
    pub fn new(mtm: MainThreadMarker) -> Self {
        let panel = panels::panel(mtm, Rect::new(0.0, 0.0, 360.0, 44.0), true);
        panel.setHasShadow(true);
        let view = panels::layer_view(mtm, (360.0, 44.0));
        let layer = view.layer().expect("layer-backed");
        layer.setBackgroundColor(Some(&draw::color(NAVY, 0.94)));
        layer.setCornerRadius(22.0);
        let rect = CGRect::new(CGPoint::new(12.0, 12.0), CGSize::new(336.0, 20.0));
        let text = draw::text(
            "",
            rect,
            15.0,
            Some(0.3),
            &draw::rgba(1.0, 0.55, 0.10, 1.0),
            2.0,
        );
        layer.addSublayer(&text);
        panel.setContentView(Some(&view));
        Self {
            mtm,
            panel,
            text,
            shown: Rc::new(Cell::new(0)),
        }
    }

    /// Shows `s` at `at` for 2.5 seconds.
    pub fn show(&mut self, s: &str, at: Rect) {
        panels::place(self.mtm, &self.panel, at);
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        let ns = NSString::from_str(s);
        // SAFETY: a string is a text layer's string.
        unsafe {
            self.text
                .setString(Some(&*(Retained::as_ptr(&ns) as *const AnyObject)))
        };
        self.text.setContentsScale(displays::scale_at(self.mtm, at));
        CATransaction::commit();
        self.panel.setAlphaValue(1.0);
        self.panel.orderFrontRegardless();
        let n = self.shown.get() + 1;
        self.shown.set(n);
        let (shown, panel) = (self.shown.clone(), self.panel.clone());
        timers::after(2.5, move || {
            if shown.get() == n {
                panel.setAlphaValue(0.0);
                panel.orderOut(None);
            }
        });
    }
}
