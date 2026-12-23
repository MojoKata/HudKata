//! The overlay (A1.4, A2.5): a panel per display, below the menu bar, that takes no clicks or focus,
//! holding a window's picture in a layer that Core Animation slides (R4, R5.3), or, under reduced
//! motion, fades where the window is (R9.1).

use std::time::{Duration, Instant};

use hudkata_core::driver::Start;
use hudkata_core::geometry::Rect;
use hudkata_core::places::Display;
use hudkata_core::slide::{Direction, Edge};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSPanel, NSView, NSWindowOrderingMode};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGImage;
use objc2_quartz_core::{
    CALayer, CAMediaTimingFunction, CATransaction, kCAGravityResize, kCAMediaTimingFunctionEaseIn,
    kCAMediaTimingFunctionEaseOut,
};

use crate::panels;

/// The overlay on one display.
pub struct Overlay {
    display: Display,
    panel: Retained<NSPanel>,
    _view: Retained<NSView>,
    picture: Retained<CALayer>,
    /// The panel's height: the display's, less the menu bar.
    height: f64,
    with_shadow: Option<CFRetained<CGImage>>,
    alone: Option<CFRetained<CGImage>>,
    /// Where the window is in the shadowed picture, and in the one shown, in points from its top left.
    full: Rect,
    window_in: Rect,
    scale: f64,
    shadow: bool,
    /// When the picture's slide will have arrived, while it runs (with a frame to spare).
    until: Option<Instant>,
}

/// The frame past a slide's end that its arriving is waited for.
const SPARE: Duration = Duration::from_millis(50);

fn point(x: f64, y: f64) -> CGPoint {
    CGPoint::new(x, y)
}

fn transaction(disable: bool, f: impl FnOnce()) {
    CATransaction::begin();
    CATransaction::setDisableActions(disable);
    f();
    CATransaction::commit();
}

impl Overlay {
    /// The overlay over `d`.
    pub fn new(mtm: MainThreadMarker, d: &Display) -> Self {
        // Below the menu bar, so a picture slides out from under it (R4.2.2), and its top edge clips.
        let menu_bar = if d.usable.y > d.frame.y {
            d.usable.y - d.frame.y
        } else {
            0.0
        };
        let frame = Rect::new(
            d.frame.x,
            d.frame.y + menu_bar,
            d.frame.w,
            d.frame.h - menu_bar,
        );
        let panel = panels::panel(mtm, frame, true);
        let view = panels::layer_view(mtm, (frame.w, frame.h));
        panel.setContentView(Some(&view));
        let root = view.layer().expect("a layer-backed view");
        root.setMasksToBounds(true);
        let picture = CALayer::new();
        picture.setAnchorPoint(point(0.0, 0.0));
        // SAFETY: a constant Core Animation defines.
        picture.setContentsGravity(unsafe { kCAGravityResize });
        root.addSublayer(&picture);
        Self {
            display: d.clone(),
            panel,
            _view: view,
            picture,
            height: frame.h,
            with_shadow: None,
            alone: None,
            full: Rect::new(0.0, 0.0, 0.0, 0.0),
            window_in: Rect::new(0.0, 0.0, 0.0, 0.0),
            scale: d.scale,
            shadow: true,
            until: None,
        }
    }

    /// Whether it is over `d` as it is now.
    pub fn is_for(&self, d: &Display) -> bool {
        self.display == *d
    }

    /// The picture's origin in the panel (y up) when the window it holds is at `at`.
    fn position(&self, at: Rect) -> CGPoint {
        let size = self.picture.bounds().size;
        let bottom = self.display.frame.y + self.display.frame.h;
        point(
            at.x - self.display.frame.x - self.window_in.x,
            bottom - (at.y + at.h) - (size.height - (self.window_in.y + self.window_in.h)),
        )
    }

    /// Where the picture rests wholly past `edge`, moving straight from the window at `at`.
    fn beyond(&self, edge: Edge, at: Rect) -> CGPoint {
        let p = self.position(at);
        let size = self.picture.bounds().size;
        match edge {
            Edge::Top => point(p.x, self.height),
            Edge::Bottom => point(p.x, -size.height),
            Edge::Left => point(-size.width, p.y),
            Edge::Right => point(self.display.frame.w, p.y),
        }
    }

    fn apply(&mut self, shadow: bool) {
        self.shadow = shadow;
        let (image, size, window_in) = if shadow {
            let Some(img) = self.with_shadow.as_ref() else {
                return;
            };
            let size = (
                CGImage::width(Some(img)) as f64 / self.scale,
                CGImage::height(Some(img)) as f64 / self.scale,
            );
            (img, size, self.full)
        } else {
            let Some(img) = self.alone.as_ref() else {
                return;
            };
            let size = (self.full.w, self.full.h);
            (img, size, Rect::new(0.0, 0.0, self.full.w, self.full.h))
        };
        // SAFETY: a CGImage is a layer's contents.
        unsafe {
            self.picture.setContents(Some(
                &*(CFRetained::as_ptr(image).as_ptr() as *const AnyObject),
            ))
        };
        self.picture
            .setBounds(CGRect::new(point(0.0, 0.0), CGSize::new(size.0, size.1)));
        self.window_in = window_in;
    }

    /// Shows `image` with the window in it at `window_in`, the window at `at`: over it, past one of
    /// its edges, or over it but clear (`start`); with its shadow or not; just above window `above`
    /// (its number), or above every window.
    pub fn show(
        &mut self,
        image: &CFRetained<CGImage>,
        window_in: Rect,
        at: Rect,
        start: Start,
        shadow: bool,
        above: Option<u32>,
    ) {
        self.full = window_in;
        self.with_shadow = Some(image.clone());
        let s = self.scale;
        let cut = CGRect::new(
            point(window_in.x * s, window_in.y * s),
            CGSize::new(window_in.w * s, window_in.h * s),
        );
        self.alone = CGImage::with_image_in_rect(Some(image), cut).or_else(|| Some(image.clone()));
        transaction(true, || {
            self.picture.setContentsScale(s);
            self.apply(shadow);
            let p = match start {
                Start::Beyond(e) => self.beyond(e, at),
                Start::Over | Start::Clear => self.position(at),
            };
            self.picture.setPosition(p);
            self.picture
                .setOpacity(if start == Start::Clear { 0.0 } else { 1.0 });
            self.picture.setHidden(false);
        });
        match above {
            Some(n) => {
                self.panel.setLevel(0);
                self.panel
                    .orderWindow_relativeTo(NSWindowOrderingMode::Above, n as isize);
            }
            None => {
                self.panel.setLevel(panels::top_level());
                self.panel.orderFrontRegardless();
            }
        }
        CATransaction::flush();
    }

    /// The picture with its shadow, or without, the window staying where it is.
    pub fn set_shadow(&mut self, on: bool) {
        if on == self.shadow {
            return;
        }
        transaction(true, || {
            let pos = self.picture.position();
            let h = self.picture.bounds().size.height;
            let wi = self.window_in;
            let origin = (pos.x + wi.x, pos.y + h - (wi.y + wi.h));
            self.apply(on);
            let h = self.picture.bounds().size.height;
            let wi = self.window_in;
            self.picture
                .setPosition(point(origin.0 - wi.x, origin.1 - (h - (wi.y + wi.h))));
        });
        CATransaction::flush();
    }

    /// Starts the picture sliding to the window at `to`, or past `beyond`, over `duration`, easing as
    /// `direction` does (R4.3): the compositor runs it (A1.4), and [`Self::left`] says how long until
    /// it has arrived. Started while one runs, it goes on from where the picture shows now, the
    /// running one stopped there: a slide reversed (R4.6).
    pub fn slide(
        &mut self,
        to: Rect,
        beyond: Option<Edge>,
        direction: Direction,
        duration: Duration,
    ) {
        let target = match beyond {
            Some(e) => self.beyond(e, to),
            None => self.position(to),
        };
        // SAFETY: constants Core Animation defines.
        let name = unsafe {
            match direction {
                Direction::In => kCAMediaTimingFunctionEaseOut,
                Direction::Out => kCAMediaTimingFunctionEaseIn,
            }
        };
        if self.left().is_some() {
            // SAFETY: the layer's presentation copy, read on the main thread.
            let here = unsafe { self.picture.presentationLayer() }.map(|p| p.position());
            transaction(true, || {
                self.picture.removeAllAnimations();
                if let Some(here) = here {
                    self.picture.setPosition(here);
                }
            });
            CATransaction::flush();
        }
        CATransaction::begin();
        CATransaction::setAnimationDuration(duration.as_secs_f64());
        CATransaction::setAnimationTimingFunction(Some(&CAMediaTimingFunction::functionWithName(
            name,
        )));
        self.picture.setPosition(target);
        CATransaction::commit();
        CATransaction::flush();
        self.until = Some(Instant::now() + duration + SPARE);
    }

    /// How long until the picture's slide has arrived, while one runs.
    pub fn left(&self) -> Option<Duration> {
        self.until
            .map(|u| u.saturating_duration_since(Instant::now()))
            .filter(|d| !d.is_zero())
    }

    /// Starts the picture fading where it is, in to whole or out to clear, over `duration`, easing
    /// as `direction` does (R9.1): the compositor runs it, as it does a slide (A1.4), and
    /// [`Self::left`] says how long until it has arrived. Started while one runs, it goes on from the
    /// alpha the picture shows now, the running one stopped there: a fade reversed (R4.6).
    pub fn fade(&mut self, direction: Direction, duration: Duration) {
        // SAFETY: constants Core Animation defines.
        let name = unsafe {
            match direction {
                Direction::In => kCAMediaTimingFunctionEaseOut,
                Direction::Out => kCAMediaTimingFunctionEaseIn,
            }
        };
        if self.left().is_some() {
            // SAFETY: the layer's presentation copy, read on the main thread.
            let here = unsafe { self.picture.presentationLayer() }.map(|p| p.opacity());
            transaction(true, || {
                self.picture.removeAllAnimations();
                if let Some(here) = here {
                    self.picture.setOpacity(here);
                }
            });
            CATransaction::flush();
        }
        CATransaction::begin();
        CATransaction::setAnimationDuration(duration.as_secs_f64());
        CATransaction::setAnimationTimingFunction(Some(&CAMediaTimingFunction::functionWithName(
            name,
        )));
        self.picture.setOpacity(match direction {
            Direction::In => 1.0,
            Direction::Out => 0.0,
        });
        CATransaction::commit();
        CATransaction::flush();
        self.until = Some(Instant::now() + duration + SPARE);
    }

    /// Hides it.
    pub fn hide(&mut self) {
        self.until = None;
        transaction(true, || {
            self.picture.setHidden(true);
            self.picture.setOpacity(1.0);
            // SAFETY: no contents.
            unsafe { self.picture.setContents(None) };
        });
        self.panel.orderOut(None);
        CATransaction::flush();
        self.with_shadow = None;
        self.alone = None;
    }
}
