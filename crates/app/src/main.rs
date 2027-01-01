//! HudKata as an app. On macOS it has a menu bar item, and runs only while HudKata-POC, the proof of
//! concept kept but not built, doesn't ([`guard`]); on Linux, X11 (#54), it runs in the session's
//! `$DISPLAY`.
//!
//!     hudkata                       the app (HudKata.app opens it)
//!     hudkata settings [--hud ID]   its Settings window (R7.2), a program of its own, on HUD ID
//!     hudkata --login on|off|state  starts at login or not, as the system keeps it, and says which
//!                                   (the Settings window's box; CI's check of the login item)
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
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod login;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod paths;
#[cfg_attr(
    not(target_os = "macos"),
    allow(
        dead_code,
        reason = "used by the macOS app; elsewhere only its tests and the Settings window's names"
    )
)]
mod permissions;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod settings_ui;

#[cfg(target_os = "macos")]
fn main() {
    if std::env::args().nth(1).as_deref() == Some("settings") {
        std::process::exit(settings_ui::run(settings_hud().as_deref()));
    }
    if std::env::args().nth(1).as_deref() == Some("--login") {
        std::process::exit(login_command(std::env::args().nth(2).as_deref()));
    }
    std::process::exit(mac::main(&std::env::args().collect::<Vec<_>>()));
}

#[cfg(target_os = "linux")]
fn main() {
    if std::env::args().nth(1).as_deref() == Some("settings") {
        std::process::exit(settings_ui::run(settings_hud().as_deref()));
    }
    if std::env::args().nth(1).as_deref() == Some("--login") {
        std::process::exit(login_command(std::env::args().nth(2).as_deref()));
    }
    std::process::exit(linux::main());
}

/// `settings --hud ID`'s ID: the HUD the Settings window opens on.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn settings_hud() -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    match args.as_slice() {
        [_, _, flag, id, ..] if flag == "--hud" => Some(id.clone()),
        _ => None,
    }
}

/// `--login on|off|state`: starts at login or not, then says which; 1, with why, if it couldn't.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn login_command(what: Option<&str>) -> i32 {
    let done = match what {
        Some("on") => login::set(true),
        Some("off") => login::set(false),
        Some("state") => Ok(login::state()),
        _ => Err("say on, off or state".into()),
    };
    match done {
        Ok(login::Login::On) => println!("on"),
        Ok(login::Login::Off) => println!("off"),
        Ok(login::Login::NeedsApproval) => println!("needs approval"),
        Err(e) => {
            eprintln!("start at login: {e}");
            return 1;
        }
    }
    0
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn main() {
    eprintln!("{} runs on macOS and Linux only, for now", guard::NAME);
    std::process::exit(1);
}
