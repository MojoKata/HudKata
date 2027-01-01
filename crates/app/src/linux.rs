//! HudKata on Linux, X11 (#54): the core's manager on the Linux driver, in an event loop of its own.
//! One HudKata at a time (R1.3), by a lock on a file in the session's runtime folder; its HUDs kept in
//! `$XDG_DATA_HOME/HudKata/huds.json` (`~/.local/share`, by default), the windows it has out of sight
//! beside them, in a list for its display (`out-of-sight_0.json` for `:0`, R2.7); the prefix Ctrl, Ctrl (R3.6) until
//! the Settings window's settings (R7.2) say otherwise, read as it starts and again on SIGHUP, with the
//! changes to HUDs it asked for. With
//! `HUDKATA_REPORT` set, it writes its state there after each event (the end-to-end tests),
//! `HUDKATA_STORE` keeps its HUDs elsewhere, and `HUDKATA_TEST_FADE_MS` makes a fade take that long, to
//! be watched part way (R9.1). Ctrl+C in a terminal, or SIGTERM, quits it, every window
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

/// What the Settings window saved (R7.2): the settings, for the core, then the changes it asked for,
/// taken.
fn configure() {
    driver::post(Event::Configure(paths::read_settings(), Modifier::Ctrl));
    let asked = paths::take_requests();
    if !asked.is_empty() {
        driver::post(Event::Requested(asked));
    }
}

/// `events`, a run of the pointer's moves in one window cut to its last: a tab's drag asks for the
/// whole drag since it began, so only the last counts, and a window manager slow to resize then
/// doesn't leave a queue of them behind.
fn latest_motion(events: Vec<x11rb::protocol::Event>) -> Vec<x11rb::protocol::Event> {
    use x11rb::protocol::Event as X;
    let mut out: Vec<X> = Vec::with_capacity(events.len());
    for e in events {
        if let (X::MotionNotify(new), Some(X::MotionNotify(old))) = (&e, out.last())
            && new.event == old.event
        {
            out.pop();
        }
        out.push(e);
    }
    out
}

/// One HudKata at a time (R1.3): the lock it holds while it runs, or None if another holds it.
fn only_one() -> Option<std::fs::File> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let display = paths::display_part(std::env::var("DISPLAY").ok().as_deref());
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
    let driver = match LinuxDriver::new(paths::store(), paths::out_of_sight()) {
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
    if let Some(ms) = std::env::var("HUDKATA_TEST_FADE_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
    {
        m.set_fade(Duration::from_millis(ms));
    }
    driver::set_busy(true);
    m.start();
    driver::set_busy(false);
    m.driver_mut().after_busy();
    configure();
    let write = |m: &Manager<LinuxDriver>| {
        if let Some(path) = &report {
            paths::write_report(path, &m.report());
        }
    };
    write(&m);
    let mut stopping = false;
    loop {
        let mut batch = Vec::new();
        while let Ok(Some(e)) = m.driver().x().conn.poll_for_event() {
            batch.push(e);
        }
        for e in latest_motion(batch) {
            for ev in m.driver_mut().translate(&e) {
                driver::post(ev);
            }
        }
        for ev in m.driver_mut().tray_events() {
            driver::post(ev);
        }
        // The system's reduce-motion setting: as it is first, then as it changes (R9.1).
        if let Some(ev) = m.driver_mut().motion_event() {
            driver::post(ev);
        }
        m.driver_mut().fire_due();
        if RELOAD.swap(false, Ordering::SeqCst) {
            configure();
        }
        if STOP.load(Ordering::SeqCst) && !stopping {
            stopping = true;
            driver::post(Event::Quit);
        }
        while let Some(ev) = driver::next() {
            driver::set_busy(true);
            m.handle(ev);
            driver::set_busy(false);
            // What moved meanwhile that HudKata didn't move, reported now, never lost.
            m.driver_mut().after_busy();
            write(&m);
        }
        if m.driver().quitting() {
            paths::forget_pid();
            break;
        }
        // Woken for a timer, or a moving picture's next frame (R4.5).
        let wait = driver::until_due()
            .into_iter()
            .chain(m.driver().until_frame())
            .min()
            .unwrap_or(Duration::from_millis(5))
            .min(Duration::from_millis(5));
        std::thread::sleep(wait);
    }
    0
}

#[cfg(test)]
mod tests {
    use x11rb::protocol::Event as X;
    use x11rb::protocol::xproto::{ButtonPressEvent, MotionNotifyEvent};

    fn motion(window: u32, y: i16) -> X {
        X::MotionNotify(MotionNotifyEvent {
            event: window,
            root_y: y,
            ..Default::default()
        })
    }

    /// A run of moves in one window keeps its last; a move in another window, or a press between,
    /// ends the run.
    #[test]
    fn a_run_of_moves_keeps_its_last() {
        let events = vec![
            motion(1, 10),
            motion(1, 20),
            motion(1, 30),
            X::ButtonPress(ButtonPressEvent::default()),
            motion(1, 40),
            motion(2, 50),
            motion(2, 60),
        ];
        let ys: Vec<Option<i16>> = super::latest_motion(events)
            .iter()
            .map(|e| match e {
                X::MotionNotify(m) => Some(m.root_y),
                _ => None,
            })
            .collect();
        assert_eq!(ys, vec![Some(30), None, Some(40), Some(60)]);
    }
}
