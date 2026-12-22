//! HudKata as an app. It has a menu bar item, and runs only while HudKata-POC, the proof of concept
//! kept but not built, doesn't ([`guard`]).
//!
//!     hudkata                       the app (HudKata.app opens it)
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
#[cfg(target_os = "macos")]
mod mac;

#[cfg(target_os = "macos")]
fn main() {
    std::process::exit(mac::main(&std::env::args().collect::<Vec<_>>()));
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("{} runs on macOS only, for now", guard::NAME);
    std::process::exit(1);
}
