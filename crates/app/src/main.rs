//! HudKata as an app. For now HudKata Next (DEVELOP.md, "HudKata Next"): the Rust app, installed
//! beside the proof of concept as an app of its own. It has a menu bar item to quit it, and runs only
//! while the proof of concept doesn't ([`guard`]).
//!
//!     hudkata                       the app (HudKata Next.app opens it)
//!     hudkata --set-icon IMAGE FILE gives FILE the icon IMAGE, for packaging (the .dmg's text files)
//!
//! With `HUDKATA_HEADLESS` set, what it would say in an alert goes to standard error instead (the
//! end-to-end tests). It exits with 2 when it won't start beside the proof of concept.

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
