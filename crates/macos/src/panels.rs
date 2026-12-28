//! HudKata's own windows are borderless panels that never make HudKata the active app: the overlay,
//! the HUD window, the frames, the id picker, a notice. Those that take the keyboard (the HUD window
//! in HUD mode, the picker) are [`KeyPanel`]s.

use std::cell::Cell;

use block2::RcBlock;
use hudkata_core::driver::{Event, KeyHolder};
use hudkata_core::geometry::Rect;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSPanel, NSView, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_core_graphics::{CGWindowLevelForKey, CGWindowLevelKey};
use objc2_foundation::{
    NSNotificationCenter, NSNotificationName, NSObjectProtocol, NSOperationQueue, NSRect,
};

use crate::dispatch::post;
use crate::displays;

define_class!(
    // SAFETY: NSPanel has no subclassing requirements beyond its designated initializer, used below.
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[name = "HudKataKeyPanel"]
    #[ivars = KeyPanelIvars]
    /// A panel that takes the keyboard without making HudKata the active app, while it may
    /// ([`KeyPanel::may_take_keyboard`]).
    pub struct KeyPanel;

    impl KeyPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            self.ivars().may.get()
        }
    }
);

/// Whether a [`KeyPanel`] may take the keyboard now.
pub struct KeyPanelIvars {
    may: Cell<bool>,
}

impl KeyPanel {
    /// Whether it may take the keyboard: a panel always on screen (the HUD window) may only while
    /// it is meant to have it. Allowed always, AppKit gives it the keyboard on its own, as HudKata
    /// starts and as another of its panels lets the keyboard go, with no one to type into it.
    pub fn may_take_keyboard(&self, may: bool) {
        self.ivars().may.set(may);
    }
}

/// The level just below the Dock's: above every app's windows, parked ones too, below the Dock and
/// the menu bar, as a real window is (A2.5).
pub fn top_level() -> isize {
    CGWindowLevelForKey(CGWindowLevelKey::DockWindowLevelKey) as isize - 1
}

fn setup(p: &NSPanel, ignores_mouse: bool) {
    // SAFETY: the panel is kept by HudKata and never closed, so it isn't released when closed.
    unsafe { p.setReleasedWhenClosed(false) };
    p.setLevel(top_level());
    p.setOpaque(false);
    p.setBackgroundColor(Some(&NSColor::clearColor()));
    p.setHasShadow(false);
    // Set only to ignore the mouse: set to take it, a window takes clicks on its clear pixels too,
    // where by default they pass through to the window under it (the HUD window's corner round its
    // quarter-disc, over the rings).
    if ignores_mouse {
        p.setIgnoresMouseEvents(true);
    }
    p.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary,
    );
}

fn style() -> NSWindowStyleMask {
    NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel
}

/// A panel at `frame` (points, y down), taking no clicks if `ignores_mouse`, with `view` as its
/// content.
pub fn panel(mtm: MainThreadMarker, frame: Rect, ignores_mouse: bool) -> Retained<NSPanel> {
    let r = displays::to_appkit(frame, displays::main_height(mtm));
    let p = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(mtm),
        r,
        style(),
        NSBackingStoreType::Buffered,
        false,
    );
    setup(&p, ignores_mouse);
    p
}

/// A panel that can take the keyboard (R10.2, R10.6).
pub fn key_panel(mtm: MainThreadMarker, frame: Rect) -> Retained<KeyPanel> {
    let r = displays::to_appkit(frame, displays::main_height(mtm));
    let this = KeyPanel::alloc(mtm).set_ivars(KeyPanelIvars {
        may: Cell::new(true),
    });
    // SAFETY: NSPanel's designated initializer, on our subclass.
    let p: Retained<KeyPanel> = unsafe {
        msg_send![super(this), initWithContentRect: r, styleMask: style(), backing: NSBackingStoreType::Buffered, defer: false]
    };
    setup(&p, false);
    p.setBecomesKeyOnlyIfNeeded(false);
    p
}

/// What AppKit's notices of `panel` becoming key and letting it go are watched by: kept as long as
/// the panel.
pub type KeyWatch = [Retained<ProtocolObject<dyn NSObjectProtocol>>; 2];

/// `panel` taking the keyboard and letting it go told to the core as `holder`'s, for the report: a
/// key meant for it reaches it only once it is key.
pub fn watch_keyboard(panel: &KeyPanel, holder: KeyHolder) -> KeyWatch {
    let watch = |name: &NSNotificationName, key: bool| {
        let block = RcBlock::new(move |_n| post(Event::Keyboard(holder, key)));
        // SAFETY: the notification and object are AppKit's; the block outlives nothing it holds.
        unsafe {
            NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                Some(name),
                Some(&*(panel as *const KeyPanel as *const AnyObject)),
                Some(&NSOperationQueue::mainQueue()),
                &block,
            )
        }
    };
    // SAFETY: AppKit's notification names, constants.
    unsafe {
        [
            watch(objc2_app_kit::NSWindowDidBecomeKeyNotification, true),
            watch(objc2_app_kit::NSWindowDidResignKeyNotification, false),
        ]
    }
}

/// A plain view with a layer, `size` points, to hold layers.
pub fn layer_view(mtm: MainThreadMarker, size: (f64, f64)) -> Retained<NSView> {
    let r = NSRect::new(
        objc2_foundation::NSPoint::new(0.0, 0.0),
        objc2_foundation::NSSize::new(size.0, size.1),
    );
    let v = NSView::initWithFrame(NSView::alloc(mtm), r);
    v.setWantsLayer(true);
    v
}

/// Moves `p` to `frame` (points, y down).
pub fn place(mtm: MainThreadMarker, p: &NSPanel, frame: Rect) {
    p.setFrame_display(
        displays::to_appkit(frame, displays::main_height(mtm)),
        false,
    );
}

/// Follows the mouse over `view`, whether or not HudKata is the active app: its `mouseEntered:`,
/// `mouseMoved:` and `mouseExited:` are called. Replaces `old`, the area it had, in
/// `updateTrackingAreas`.
pub fn track(
    view: &NSView,
    old: Option<Retained<objc2_app_kit::NSTrackingArea>>,
) -> Retained<objc2_app_kit::NSTrackingArea> {
    use objc2::AllocAnyThread;
    use objc2_app_kit::{NSTrackingArea, NSTrackingAreaOptions};
    if let Some(t) = old {
        view.removeTrackingArea(&t);
    }
    let options = NSTrackingAreaOptions::MouseEnteredAndExited
        | NSTrackingAreaOptions::MouseMoved
        | NSTrackingAreaOptions::ActiveAlways
        | NSTrackingAreaOptions::InVisibleRect;
    // SAFETY: the view owns its tracking area.
    let t = unsafe {
        NSTrackingArea::initWithRect_options_owner_userInfo(
            NSTrackingArea::alloc(),
            view.bounds(),
            options,
            Some(&*(view as *const NSView as *const objc2::runtime::AnyObject)),
            None,
        )
    };
    view.addTrackingArea(&t);
    t
}
