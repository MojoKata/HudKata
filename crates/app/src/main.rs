//! HudKata as an app. On macOS it has a menu bar item, and runs only while HudKata-POC, the proof of
//! concept kept but not built, doesn't ([`guard`]); on Linux, X11 (#54), it runs in the session's
//! `$DISPLAY`.
//!
//!     hudkata                       the app (HudKata.app opens it)
//!     hudkata settings              its Settings window (R7.2), a program of its own
//!     hudkata --set-icon IMAGE FILE gives FILE the icon IMAGE, for packaging (the .dmg's text files)
//!
//! With `HUDKATA_HEADLESS` set, what it would say in an alert goes to standard error instead (the
//! end-to-end tests). It exits with 2 when it won't start beside HudKata-POC.

#[cfg_attr(
    not(target_os = "macos"),
    allow(dead_code, reason = "used by the macOS app; elsewhere only its tests")
)]
mod carry;
#[cfg_attr(
    not(target_os = "macos"),
    allow(
        dead_code,
        reason = "used by the macOS app; elsewhere only its tests and NAME"
    )
)]
mod guard;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod paths;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod settings_ui;

#[cfg(target_os = "macos")]
fn main() {
    if std::env::args().nth(1).as_deref() == Some("settings") {
        std::process::exit(settings_ui::run());
    }
    std::process::exit(mac::main(&std::env::args().collect::<Vec<_>>()));
}

#[cfg(target_os = "linux")]
fn main() {
    if std::env::args().nth(1).as_deref() == Some("settings") {
        std::process::exit(settings_ui::run());
    }
    std::process::exit(linux::main());
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn main() {
    eprintln!("{} runs on macOS and Linux only, for now", guard::NAME);
    std::process::exit(1);
}
