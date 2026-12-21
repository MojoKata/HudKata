//! HudKata's menus: a HUD's, the HUD window's, popped up where the mouse was pressed (R10.1, R10.3,
//! R4.9); and the menu bar item's (R7.1). A choice is posted as an event.

use std::cell::RefCell;

use hudkata_core::driver::{Choice, Event, MenuEntry};
use objc2::Message;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSControlStateValueOff, NSControlStateValueOn, NSEvent, NSImage, NSMenu, NSMenuItem,
    NSStatusBar, NSStatusItem, NSVariableStatusItemLength, NSView,
};
use objc2_foundation::{NSObject, NSString};

use crate::dispatch::post;

/// What the menus' items choose.
#[derive(Default)]
pub struct TargetIvars {
    choices: RefCell<Vec<Choice>>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "HudKataMenuTarget"]
    #[ivars = TargetIvars]
    struct MenuTarget;

    impl MenuTarget {
        #[unsafe(method(chose:))]
        fn chose(&self, item: &NSMenuItem) {
            let choice = self.ivars().choices.borrow().get(item.tag() as usize).cloned();
            if let Some(c) = choice {
                post(Event::Chose(c));
            }
        }
    }
);

impl MenuTarget {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(TargetIvars::default());
        // SAFETY: NSObject's initializer.
        unsafe { msg_send![super(this), init] }
    }
}

struct Menus {
    target: Retained<MenuTarget>,
    status_target: Retained<MenuTarget>,
    pressed: Option<(Retained<NSEvent>, Retained<NSView>)>,
    status: Option<Retained<NSStatusItem>>,
}

thread_local! {
    static MENUS: RefCell<Option<Menus>> = const { RefCell::new(None) };
}

fn with<R>(mtm: MainThreadMarker, f: impl FnOnce(&mut Menus) -> R) -> R {
    MENUS.with(|m| {
        let mut m = m.borrow_mut();
        let menus = m.get_or_insert_with(|| Menus {
            target: MenuTarget::new(mtm),
            status_target: MenuTarget::new(mtm),
            pressed: None,
            status: None,
        });
        f(menus)
    })
}

/// The press a menu is for: it pops up there.
pub fn remember(e: &NSEvent, view: &NSView) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    with(mtm, |m| m.pressed = Some((e.retain(), view.retain())));
}

fn build(mtm: MainThreadMarker, target: &MenuTarget, entries: Vec<MenuEntry>) -> Retained<NSMenu> {
    let menu = NSMenu::new(mtm);
    menu.setAutoenablesItems(false);
    let mut choices = Vec::new();
    for e in entries {
        match e {
            MenuEntry::Separator => menu.addItem(&NSMenuItem::separatorItem(mtm)),
            MenuEntry::Item {
                title,
                checked,
                choice,
            } => {
                let key = if choice == Choice::Quit { "q" } else { "" };
                // SAFETY: `chose:` is the target's, and takes the item.
                let item = unsafe {
                    NSMenuItem::initWithTitle_action_keyEquivalent(
                        NSMenuItem::alloc(mtm),
                        &NSString::from_str(&title),
                        Some(sel!(chose:)),
                        &NSString::from_str(key),
                    )
                };
                // SAFETY: the target lives as long as HudKata does.
                unsafe {
                    item.setTarget(Some(&*(target as *const MenuTarget as *const AnyObject)))
                };
                item.setTag(choices.len() as isize);
                item.setState(if checked {
                    NSControlStateValueOn
                } else {
                    NSControlStateValueOff
                });
                item.setEnabled(true);
                menu.addItem(&item);
                choices.push(choice);
            }
        }
    }
    *target.ivars().choices.borrow_mut() = choices;
    menu
}

/// Pops up a menu where the mouse was last pressed on one of HudKata's views, or else where it is.
pub fn pop_up(mtm: MainThreadMarker, entries: Vec<MenuEntry>) {
    let (target, pressed) = with(mtm, |m| (m.target.clone(), m.pressed.take()));
    let menu = build(mtm, &target, entries);
    match pressed {
        Some((event, view)) => NSMenu::popUpContextMenu_withEvent_forView(&menu, &event, &view),
        None => {
            let _ = menu.popUpMenuPositioningItem_atLocation_inView(
                None,
                NSEvent::mouseLocation(),
                None,
            );
        }
    }
}

/// The menu bar item (R7.1): a window's top half filled, and "Next", so it isn't taken for the proof
/// of concept's mark; with `entries`.
pub fn status(mtm: MainThreadMarker, entries: Vec<MenuEntry>) {
    let target = with(mtm, |m| m.status_target.clone());
    let menu = build(mtm, &target, entries);
    with(mtm, |m| {
        let item = m.status.get_or_insert_with(|| {
            let item =
                NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
            if let Some(button) = item.button(mtm) {
                let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                    &NSString::from_str("rectangle.tophalf.inset.filled"),
                    Some(&NSString::from_str("HudKata Next")),
                );
                if let Some(image) = image {
                    image.setTemplate(true);
                    button.setImage(Some(&image));
                }
                button.setTitle(&NSString::from_str(" Next"));
                // A name for screen readers (R9.2).
                // SAFETY: an accessibility label is a string.
                let _: () = unsafe {
                    msg_send![&*button, setAccessibilityLabel: &*NSString::from_str("HudKata Next")]
                };
            }
            item
        });
        item.setMenu(Some(&menu));
    });
}
