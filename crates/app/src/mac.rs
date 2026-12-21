//! HudKata Next on macOS: an accessory app (no Dock icon, as `LSUIElement` makes the bundle), with
//! its item in the menu bar, and the guard against the proof of concept ([`crate::guard`]).

use std::sync::atomic::{AtomicBool, Ordering};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{AllocAnyThread, MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSAlert, NSApplication, NSApplicationActivationPolicy, NSImage, NSMenu, NSMenuItem,
    NSRunningApplication, NSStatusBar, NSStatusItem, NSVariableStatusItemLength, NSWorkspace,
    NSWorkspaceIconCreationOptions,
};
use objc2_foundation::{NSString, NSTimer};

use crate::guard::{self, NAME, Notice, PROOF_OF_CONCEPT};

/// How often HudKata Next looks for the proof of concept, in seconds.
const WATCH: f64 = 0.5;

static STEPPING_ASIDE: AtomicBool = AtomicBool::new(false);

pub fn main(args: &[String]) -> i32 {
    if let [_, flag, image, file] = args
        && flag == "--set-icon"
    {
        return if set_icon(image, file) { 0 } else { 1 };
    }
    let Some(mtm) = MainThreadMarker::new() else {
        eprintln!("{NAME} must start on the main thread");
        return 1;
    };
    if proof_of_concept_runs() {
        tell(mtm, Notice::Refuse);
        return 2;
    }
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let _item = status_item(mtm);
    let _watch = watch();
    app.run();
    0
}

fn proof_of_concept_runs() -> bool {
    let apps = NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(
        PROOF_OF_CONCEPT,
    ));
    let ids: Vec<String> = apps
        .iter()
        .filter(|a| !a.isTerminated())
        .filter_map(|a| a.bundleIdentifier().map(|id| id.to_string()))
        .collect();
    guard::in_the_way(ids.iter().map(String::as_str))
}

/// Says `notice`: in an alert, or on standard error with `HUDKATA_HEADLESS` set.
fn tell(mtm: MainThreadMarker, notice: Notice) {
    if std::env::var_os("HUDKATA_HEADLESS").is_some() {
        eprintln!("{}: {}", notice.title(), notice.text());
        return;
    }
    NSApplication::sharedApplication(mtm).activate();
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(notice.title()));
    alert.setInformativeText(&NSString::from_str(notice.text()));
    alert.addButtonWithTitle(&NSString::from_str("OK"));
    alert.runModal();
}

/// The menu bar item: a window's top half filled, and "Next", so it isn't taken for the proof of
/// concept's mark; its menu says what it is, and quits it.
fn status_item(mtm: MainThreadMarker) -> Retained<NSStatusItem> {
    let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    if let Some(button) = item.button(mtm) {
        let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
            &NSString::from_str("rectangle.tophalf.inset.filled"),
            Some(&NSString::from_str(NAME)),
        );
        if let Some(image) = image {
            image.setTemplate(true);
            button.setImage(Some(&image));
        }
        button.setTitle(&NSString::from_str(" Next"));
    }
    let menu = NSMenu::new(mtm);
    for line in [
        "HudKata Next: the Rust app, beside HudKata.",
        "No HUDs yet: they come as its driver is built.",
    ] {
        menu.addItem(&entry(mtm, line, None, ""));
    }
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    // No target: the action goes up the responder chain to NSApplication, which quits.
    menu.addItem(&entry(
        mtm,
        "Quit HudKata Next",
        Some(sel!(terminate:)),
        "q",
    ));
    item.setMenu(Some(&menu));
    item
}

fn entry(
    mtm: MainThreadMarker,
    title: &str,
    action: Option<objc2::runtime::Sel>,
    key: &str,
) -> Retained<NSMenuItem> {
    // SAFETY: `terminate:` is NSApplication's, and takes the sender.
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            action,
            &NSString::from_str(key),
        )
    };
    item.setEnabled(action.is_some());
    item
}

/// Looks for the proof of concept every WATCH seconds, on the main run loop, and steps aside when
/// it has started.
fn watch() -> Retained<NSTimer> {
    let block = RcBlock::new(|_timer| {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        if proof_of_concept_runs() && !STEPPING_ASIDE.swap(true, Ordering::SeqCst) {
            // Nothing is out of sight yet to bring back, and no HUD yet to keep.
            tell(mtm, Notice::StepAside);
            NSApplication::sharedApplication(mtm).terminate(None);
        }
    });
    // SAFETY: the timer is scheduled on this, the main, thread's run loop, so its block runs there.
    unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(WATCH, true, &block) }
}

/// Gives `file` the icon in `image`.
fn set_icon(image: &str, file: &str) -> bool {
    let Some(picture) =
        NSImage::initWithContentsOfFile(NSImage::alloc(), &NSString::from_str(image))
    else {
        eprintln!("no picture in {image}");
        return false;
    };
    NSWorkspace::sharedWorkspace().setIcon_forFile_options(
        Some(&picture),
        &NSString::from_str(file),
        NSWorkspaceIconCreationOptions(0),
    )
}
