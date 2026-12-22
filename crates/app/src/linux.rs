//! HudKata on Linux, X11 (#54): the core's manager on the Linux driver, in an event loop of its own.
//! One HudKata at a time (R1.3), by a lock on a file in the session's runtime folder; its HUDs kept in
//! `$XDG_DATA_HOME/HudKata/huds.json` (`~/.local/share`, by default); the prefix Ctrl, Ctrl (R3.6) until
//! the Settings window's settings (R7.2) say otherwise, taken as it starts and again on SIGHUP. With
//! `HUDKATA_REPORT` set, it writes its state there after each event (the end-to-end tests), and
//! `HUDKATA_STORE` keeps its HUDs elsewhere. Ctrl+C in a terminal, or SIGTERM, quits it, every window
//! back in view first (R7.3).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::paths;

use hudkata_core::driver::Event;
use hudkata_core::manager::Manager;
use hudkata_core::prefix::Modifier;
use hudkata_linux::driver::{self, LinuxDriver};
use x11rb::connection::Connection;

static STOP: AtomicBool = AtomicBool::new(false);
static RELOAD: AtomicBool = AtomicBool::new(false);

extern "C" fn stop(_: libc::c_int) {
    STOP.store(true, Ordering::SeqCst);
}

extern "C" fn reload(_: libc::c_int) {
    RELOAD.store(true, Ordering::SeqCst);
}

/// Starting at login (R7.2): an XDG autostart entry for this program, there or not.
fn start_at_login(on: bool) {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_default()
                .join(".config")
        });
    let entry = config.join("autostart/hudkata.desktop");
    if on {
        let Ok(me) = std::env::current_exe() else {
            return;
        };
        if let Some(dir) = entry.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let text = format!(
            "[Desktop Entry]\nType=Application\nName=HudKata\nComment=Any window, slid in from a display's edge\nExec={}\nX-GNOME-Autostart-enabled=true\n",
            me.display()
        );
        let _ = std::fs::write(entry, text);
    } else if std::fs::read_to_string(&entry).is_ok_and(|t| t.contains("Name=HudKata")) {
        let _ = std::fs::remove_file(entry);
    }
}

/// The settings, taken (R7.2): for the core, and starting at login.
fn configure() -> Event {
    let s = paths::take_settings();
    start_at_login(s.start_at_login);
    Event::Configure(s, Modifier::Ctrl)
}

/// One HudKata at a time (R1.3): the lock it holds while it runs, or None if another holds it.
fn only_one() -> Option<std::fs::File> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let display = std::env::var("DISPLAY")
        .unwrap_or_default()
        .replace([':', '/'], "_");
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(format!("hudkata{display}.lock")))
        .ok()?;
    file.try_lock().ok()?;
    Some(file)
}

/// Runs HudKata: its exit code.
pub fn main() -> i32 {
    let Some(_lock) = only_one() else {
        eprintln!("HudKata is running already");
        return 0;
    };
    let driver = match LinuxDriver::new(paths::store()) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("HudKata needs an X11 session ($DISPLAY): {e}");
            return 1;
        }
    };
    // SAFETY: the handler only sets an atomic flag.
    unsafe {
        libc::signal(libc::SIGINT, stop as *const () as libc::sighandler_t);
        libc::signal(libc::SIGTERM, stop as *const () as libc::sighandler_t);
        libc::signal(libc::SIGHUP, reload as *const () as libc::sighandler_t);
    }
    paths::note_pid();
    let report = std::env::var_os("HUDKATA_REPORT").map(PathBuf::from);
    let mut m = Manager::new(driver);
    m.set_prefix(Modifier::Ctrl);
    driver::set_busy(true);
    m.start();
    driver::set_busy(false);
    driver::post(configure());
    let write = |m: &Manager<LinuxDriver>| {
        if let Some(path) = &report {
            let _ = std::fs::write(path, m.report());
        }
    };
    write(&m);
    let mut stopping = false;
    loop {
        while let Ok(Some(e)) = m.driver().x().conn.poll_for_event() {
            for ev in m.driver_mut().translate(&e) {
                driver::post(ev);
            }
        }
        m.driver_mut().fire_due();
        if RELOAD.swap(false, Ordering::SeqCst) {
            driver::post(configure());
        }
        if STOP.load(Ordering::SeqCst) && !stopping {
            stopping = true;
            driver::post(Event::Quit);
        }
        while let Some(ev) = driver::next() {
            driver::set_busy(true);
            m.handle(ev);
            driver::set_busy(false);
            write(&m);
        }
        if m.driver().quitting() {
            paths::forget_pid();
            break;
        }
        let wait = driver::until_due()
            .unwrap_or(Duration::from_millis(5))
            .min(Duration::from_millis(5));
        std::thread::sleep(wait);
    }
    0
}
