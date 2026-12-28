//! HudKata on macOS: an accessory app (no Dock icon, as `LSUIElement` makes the bundle), its item in
//! the menu bar, its HUDs through the core's manager on the macOS driver, and the guard against
//! HudKata-POC ([`crate::guard`]).

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use hudkata_core::driver::Event;
use hudkata_core::manager::Manager;
use hudkata_macos::{MacDriver, ax, dispatch, monitors, timers};
use objc2::rc::Retained;
use objc2::{AllocAnyThread, MainThreadMarker};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertSecondButtonReturn, NSApplication,
    NSApplicationActivationPolicy, NSImage, NSRunningApplication, NSWorkspace,
    NSWorkspaceIconCreationOptions,
};
use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
use objc2_foundation::{NSBundle, NSString, NSURL};

use crate::guard::{self, NAME, Notice, PROOF_OF_CONCEPT};

/// How often HudKata looks for HudKata-POC, in seconds.
const WATCH: f64 = 0.5;

static STEPPING_ASIDE: AtomicBool = AtomicBool::new(false);

fn headless() -> bool {
    std::env::var_os("HUDKATA_HEADLESS").is_some()
}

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
    if another_runs() {
        // One HudKata at a time (R1.3); its Settings come with them (step 4).
        eprintln!("{NAME} is running already");
        return 0;
    }
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    if !permitted(mtm) {
        return 3;
    }
    if std::env::var_os("HUDKATA_STORE").is_none() {
        match crate::carry::carry_over(&support()) {
            Ok(Some(said)) => println!("{said}"),
            Ok(None) => {}
            Err(e) => eprintln!("HudKata Next's HUDs couldn't be carried over: {e}"),
        }
    }
    let manager = Rc::new(RefCell::new(Manager::new(MacDriver::new(
        mtm,
        store(),
        crate::paths::out_of_sight(),
        crate::paths::log(),
        crate::paths::read_settings().diagnostic_logging,
    ))));
    // A fade's length for the end-to-end tests, to watch one part way (R9.1).
    if let Some(ms) = std::env::var("HUDKATA_TEST_FADE_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
    {
        manager
            .borrow_mut()
            .set_fade(std::time::Duration::from_millis(ms));
    }
    let report = std::env::var_os("HUDKATA_REPORT").map(PathBuf::from);
    {
        let manager = manager.clone();
        dispatch::set_handler(move |e| {
            // Quitting: no longer the running HudKata (macOS ends it inside the event).
            if matches!(
                e,
                Event::Quit | Event::Chose(hudkata_core::driver::Choice::Quit)
            ) {
                crate::paths::forget_pid();
            }
            let mut m = manager.borrow_mut();
            // The diagnostic log, as the settings read say (R1.4).
            if let Event::Configure(s, _) = &e {
                m.driver_mut().set_logging(s.diagnostic_logging);
            }
            m.handle(e);
            if let Some(path) = &report {
                crate::paths::write_report(path, &m.report());
            }
        });
    }
    // Listening before it starts, as on Linux: the keys and the signals (Ctrl+C, and SIGHUP from the
    // Settings window) are HudKata's before anything of it shows, its HUDs taken back, its report
    // or its process id written. Set up after, a prefix pressed as its state first showed went
    // unseen, and a SIGHUP ended it. What they post waits for the run loop.
    let _monitors = monitors::start(mtm);
    // SAFETY: the handler only sets an atomic flag.
    unsafe { libc::signal(libc::SIGHUP, reload as *const () as libc::sighandler_t) };
    timers::every(0.2, || {
        if RELOAD.swap(false, Ordering::SeqCst) {
            configure();
        }
    });
    let start = manager.clone();
    dispatch::run(move || start.borrow_mut().start());
    // The Settings window's settings: now, and whenever it tells HudKata to read them (SIGHUP).
    crate::paths::note_pid();
    configure();
    timers::every(WATCH, move || {
        if proof_of_concept_runs() && !STEPPING_ASIDE.swap(true, Ordering::SeqCst) {
            if let Some(mtm) = MainThreadMarker::new() {
                tell(mtm, Notice::StepAside);
            }
            // Every window back, the HUDs kept, then gone.
            dispatch::post(Event::Quit);
        }
    });
    app.run();
    0
}

/// Application Support, in the user's Library.
fn support() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    home.join("Library/Application Support")
}

/// Where its HUDs are kept (R1.4): `HudKata/`, apart from HudKata-POC's (DEVELOP.md).
fn store() -> PathBuf {
    crate::paths::store()
}

static RELOAD: AtomicBool = AtomicBool::new(false);

extern "C" fn reload(_: libc::c_int) {
    RELOAD.store(true, Ordering::SeqCst);
}

/// What the Settings window saved (R7.2): the settings, for the core, then the changes it asked for,
/// taken.
fn configure() {
    dispatch::post(Event::Configure(
        crate::paths::read_settings(),
        hudkata_core::prefix::Modifier::Cmd,
    ));
    let asked = crate::paths::take_requests();
    if !asked.is_empty() {
        dispatch::post(Event::Requested(asked));
    }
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

/// Whether another copy of this app runs (R1.3): by its bundle id, when it has one.
fn another_runs() -> bool {
    let Some(ours) = NSBundle::mainBundle().bundleIdentifier() else {
        return false;
    };
    let me = std::process::id() as i32;
    NSRunningApplication::runningApplicationsWithBundleIdentifier(&ours)
        .iter()
        .any(|a| !a.isTerminated() && a.processIdentifier() != me)
}

/// Whether it has Accessibility and Screen Recording (R8.1); if not, it asks for both together, says
/// what to do, and HudKata quits, to be opened again.
fn permitted(mtm: MainThreadMarker) -> bool {
    let accessibility = ax::trusted();
    let screen = CGPreflightScreenCaptureAccess();
    if accessibility && screen {
        return true;
    }
    if headless() {
        eprintln!(
            "{NAME} needs Accessibility and Screen Recording (accessibility {accessibility}, screen {screen})"
        );
        return false;
    }
    if !accessibility {
        ask_accessibility();
    }
    if !screen {
        CGRequestScreenCaptureAccess();
    }
    NSApplication::sharedApplication(mtm).activate();
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str("HudKata needs two permissions"));
    alert.setInformativeText(&NSString::from_str(
        "In System Settings › Privacy & Security, turn on HudKata under Accessibility and under \
         Screen & System Audio Recording, then open HudKata again.\n\n\
         macOS asks again from time to time whether to keep allowing Screen Recording: allow it, or \
         HUDs show and hide at once, with no slide.\n\n\
         If HudKata is listed and turned on but still asks, an older build's permissions are in \
         the way: remove it from both lists (the − button), then open it again.",
    ));
    alert.addButtonWithTitle(&NSString::from_str("Open Accessibility"));
    alert.addButtonWithTitle(&NSString::from_str("Open Screen Recording"));
    alert.addButtonWithTitle(&NSString::from_str("Quit"));
    let pane = match alert.runModal() {
        r if r == NSAlertFirstButtonReturn => Some("Privacy_Accessibility"),
        r if r == NSAlertSecondButtonReturn => Some("Privacy_ScreenCapture"),
        _ => None,
    };
    if let Some(pane) = pane {
        open_privacy(pane);
    }
    false
}

/// Opens `pane` of Privacy & Security in System Settings (R8.1): `Privacy_Accessibility`, say.
pub fn open_privacy(pane: &str) {
    let url = format!("x-apple.systempreferences:com.apple.preference.security?{pane}");
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(&url)) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

fn ask_accessibility() {
    use objc2_core_foundation::{CFBoolean, CFDictionary, CFString};
    let key = CFString::from_static_str("AXTrustedCheckOptionPrompt");
    let options = CFDictionary::from_slices(&[&*key], &[CFBoolean::new(true)]);
    // SAFETY: the options dictionary Accessibility documents.
    unsafe { objc2_application_services::AXIsProcessTrustedWithOptions(Some(options.as_opaque())) };
}

/// Says `notice`: in an alert, or on standard error with `HUDKATA_HEADLESS` set.
fn tell(mtm: MainThreadMarker, notice: Notice) {
    if headless() {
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

/// Gives `file` the icon in `image`.
fn set_icon(image: &str, file: &str) -> bool {
    let Some(picture): Option<Retained<NSImage>> =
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
