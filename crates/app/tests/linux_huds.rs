//! HudKata's HUDs on Linux, end to end (#54), in an X11 session with KWin
//! (`scripts/linux-session.sh`): HudKata started as the app, with KWrite, the keys typed through XTEST
//! as a keyboard would, and what came of each read from the windows and from the state HudKata writes
//! for the tests (`HUDKATA_REPORT`). Each check prints `ok` or `FAIL`; what was seen goes to the results
//! folder given (a full path: `cargo test` runs it from `crates/app`) as `linux-huds.json`. Exits with 1
//! if a check failed.

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
fn main() {
    std::process::exit(linux::run());
}

#[cfg(target_os = "linux")]
mod linux {
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    use hudkata_linux::keys;
    use hudkata_linux::x::X;
    use serde_json::{Value, json};
    use x11rb::protocol::xproto::Window;

    const APP: &str = env!("CARGO_BIN_EXE_hudkata");
    const CEILING: Duration = Duration::from_secs(15);
    const CONTROL_L: u32 = 0xffe3;
    const UP: u32 = 0xff52;
    const RETURN: u32 = 0xff0d;
    const ONE: u32 = 0x31;
    const ALT_L: u32 = 0xffe9;

    struct Run {
        passed: bool,
        seen: serde_json::Map<String, Value>,
        report: PathBuf,
    }

    impl Run {
        fn check(&mut self, name: &str, ok: bool, seen: Value) {
            println!("{} {name}", if ok { "ok  " } else { "FAIL" });
            if !ok {
                println!("     saw {seen}");
                self.passed = false;
            }
            self.seen.insert(name.into(), seen);
        }

        fn state(&self) -> Value {
            std::fs::read_to_string(&self.report)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or(Value::Null)
        }

        fn hud(&self, id: &str) -> Value {
            self.state()["huds"]
                .as_array()
                .and_then(|a| a.iter().find(|h| h["id"] == id).cloned())
                .unwrap_or(Value::Null)
        }

        fn until(&self, mut f: impl FnMut(&Self) -> bool) -> bool {
            let end = Instant::now() + CEILING;
            while Instant::now() < end {
                if f(self) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            false
        }
    }

    fn sleep(ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }

    fn tap(x: &X, keysym: u32) {
        if let Some(code) = keys::code_of(x, keysym) {
            let _ = keys::tap(x, code);
        }
    }

    /// The prefix: Ctrl, Ctrl.
    fn prefix(x: &X) {
        double(x, CONTROL_L);
    }

    /// A double tap of `keysym`.
    fn double(x: &X, keysym: u32) {
        tap(x, keysym);
        sleep(120);
        tap(x, keysym);
        sleep(300);
    }

    /// Writes `settings` as the Settings window would, and tells HudKata (`pid`) to read them.
    fn save_settings(dir: &Path, settings: Value, pid: u32) {
        let _ = std::fs::write(dir.join("settings.json"), settings.to_string());
        let _ = Command::new("kill")
            .args(["-HUP", &pid.to_string()])
            .status();
    }

    fn click(x: &X, at: (f64, f64)) {
        click_with(x, at, 1);
    }

    /// A click of `button` at `at`.
    fn click_with(x: &X, at: (f64, f64), button: u8) {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::ConnectionExt as _;
        use x11rb::protocol::xtest::ConnectionExt as _;
        let _ = x
            .conn
            .warp_pointer(x11rb::NONE, x.root, 0, 0, 0, 0, at.0 as i16, at.1 as i16);
        let _ = x.conn.flush();
        sleep(60);
        for kind in [4u8, 5u8] {
            let _ = x.conn.xtest_fake_input(kind, button, 0, x.root, 0, 0, 0);
            let _ = x.conn.flush();
            sleep(60);
        }
    }

    /// Waits for `app` to end: whether it did.
    fn ends(app: &mut Child) -> bool {
        let end = Instant::now() + CEILING;
        while Instant::now() < end {
            if matches!(app.try_wait(), Ok(Some(_))) {
                return true;
            }
            sleep(50);
        }
        false
    }

    /// HudKata's menu near `at`: the frame of an override-redirect window, mapped, holding `at`'s
    /// corner or just by it.
    fn menu_near(x: &X, at: (f64, f64)) -> Option<(f64, f64, f64, f64)> {
        use x11rb::protocol::xproto::{ConnectionExt as _, MapState};
        let tree = x.conn.query_tree(x.root).ok()?.reply().ok()?;
        tree.children.iter().rev().find_map(|c| {
            let a = x.conn.get_window_attributes(*c).ok()?.reply().ok()?;
            if !a.override_redirect || a.map_state != MapState::VIEWABLE {
                return None;
            }
            let g = x.conn.get_geometry(*c).ok()?.reply().ok()?;
            let (gx, gy, gw, gh) = (g.x as f64, g.y as f64, g.width as f64, g.height as f64);
            let near = (gx - at.0).abs() <= gw && (gy - at.1).abs() <= gh;
            // Not the HUD window or the overlay: a menu is narrower than the display, and a row tall.
            (near && gh < 200.0 && gw < 600.0 && gw > 100.0).then_some((gx, gy, gw, gh))
        })
    }

    /// The mouse moved to `at`.
    fn point(x: &X, at: (f64, f64)) {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::ConnectionExt as _;
        let _ = x
            .conn
            .warp_pointer(x11rb::NONE, x.root, 0, 0, 0, 0, at.0 as i16, at.1 as i16);
        let _ = x.conn.flush();
        sleep(100);
    }

    fn frame(x: &X, w: Window) -> Option<hudkata_core::geometry::Rect> {
        x.frame(w)
    }

    fn start(dir: &Path, report: &Path, n: usize) -> Child {
        let file = |name: String| {
            std::fs::File::create(dir.join(name))
                .map(Stdio::from)
                .unwrap_or(Stdio::null())
        };
        Command::new(APP)
            .env("HUDKATA_REPORT", report)
            .env("HUDKATA_STORE", dir.join("kept.json"))
            .env("XDG_CONFIG_HOME", dir.join("config"))
            .stdout(file(format!("hudkata-{n}.log")))
            .stderr(file(format!("hudkata-{n}.err")))
            .spawn()
            .expect("HudKata starts")
    }

    pub fn run() -> i32 {
        let dir = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "results".into()));
        std::fs::create_dir_all(&dir).expect("the results folder");
        let report = dir.join("report.json");
        let _ = std::fs::remove_file(&report);
        let mut run = Run {
            passed: true,
            seen: Default::default(),
            report: report.clone(),
        };
        let Ok(x) = X::connect() else {
            run.check(
                "an X11 session",
                false,
                json!(std::env::var("DISPLAY").ok()),
            );
            return 1;
        };
        let sw = x.size.0 as f64;
        let note = dir.join("note.txt");
        std::fs::write(&note, "A HudKata test window.\n").expect("the note");
        let mut kwrite = Command::new("kwrite")
            .arg(&note)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("KWrite starts");
        let w = {
            let end = Instant::now() + CEILING;
            let mut found = None;
            while Instant::now() < end && found.is_none() {
                found = x
                    .clients()
                    .into_iter()
                    .find(|c| x.pid(*c) == Some(kwrite.id()));
                sleep(50);
            }
            found
        };
        run.check("KWrite's window", w.is_some(), json!(null));
        let Some(w) = w else { return 1 };
        let _ = x.move_to(w, 200, 150);
        sleep(300);

        let mut app = start(&dir, &report, 0);
        let started = run.until(|r| r.state()["hudWindow"].is_array());
        run.check(
            "HudKata starts, its HUD window in the corner",
            started,
            run.state()["hudWindow"].clone(),
        );

        // R2.2, R10.4: Ctrl, Ctrl and ↑ bind KWrite to the top; its id picker opens; Return closes it.
        let _ = x.activate(w);
        sleep(400);
        prefix(&x);
        let opened = run.until(|r| r.state()["modeOpen"] == true);
        run.check(
            "Ctrl, Ctrl opens HUD mode",
            opened,
            run.state()["modeOpen"].clone(),
        );
        tap(&x, UP);
        let bound = run.until(|r| r.hud("1")["bound"] == true && r.hud("1")["edge"] == "top");
        let docked = run.until(|_| frame(&x, w).is_some_and(|f| f.y.abs() < 2.0));
        run.check(
            "↑ binds it to the top, docked",
            bound && docked,
            json!({ "hud": run.hud("1"), "frame": format!("{:?}", frame(&x, w)) }),
        );
        let picking = run.until(|r| r.state()["picking"] == "1");
        run.check(
            "its id picker opens",
            picking,
            run.state()["picking"].clone(),
        );
        tap(&x, RETURN);
        let closed = run.until(|r| r.state()["picking"].is_null());
        run.check(
            "Return closes the picker",
            closed,
            run.state()["picking"].clone(),
        );

        // R3.2: Ctrl, Ctrl and 1 slide it out, parked past the display and unlisted; again, back in.
        sleep(600);
        let _ = x.activate(w);
        sleep(300);
        prefix(&x);
        tap(&x, ONE);
        let out = run.until(|r| r.hud("1")["shown"] == false)
            && run.until(|_| frame(&x, w).is_some_and(|f| f.x >= sw));
        let a = &x.atoms;
        let unlisted = x.states(w).contains(&a._NET_WM_STATE_SKIP_TASKBAR);
        run.check(
            "its id slides it out, parked past the display, out of the taskbar",
            out && unlisted,
            json!({ "hud": run.hud("1"), "frame": format!("{:?}", frame(&x, w)), "states": x.states(w) }),
        );
        sleep(600);
        prefix(&x);
        tap(&x, ONE);
        let back = run.until(|r| r.hud("1")["shown"] == true)
            && run.until(|_| frame(&x, w).is_some_and(|f| f.x < sw && f.y.abs() < 2.0));
        run.check(
            "again, it slides back in, docked at the top",
            back && !x.states(w).contains(&a._NET_WM_STATE_SKIP_TASKBAR),
            json!({ "hud": run.hud("1"), "frame": format!("{:?}", frame(&x, w)) }),
        );

        // R10.1: a click on the HUD window opens HUD mode; the prefix again closes it.
        let spot = run.state()["hudWindow"].as_array().and_then(|a| {
            Some((
                a.first()?.as_f64()?,
                a.get(1)?.as_f64()?,
                a.get(2)?.as_f64()?,
                a.get(3)?.as_f64()?,
            ))
        });
        if let Some((hx, hy, hw, hh)) = spot {
            click(&x, (hx + hw / 2.0, hy + hh / 2.0));
            let opened = run.until(|r| r.state()["modeOpen"] == true);
            run.check(
                "a click on the HUD window opens HUD mode",
                opened,
                run.state()["modeOpen"].clone(),
            );
            // R10.3: the mouse on HUD 1's sector: hovered, its label its menu line.
            let (rm, am) = hudkata_core::rings::layout(1)[0].middle();
            let corner = (hx + hw, hy + hh);
            let on = (corner.0 + rm * am.cos(), corner.1 - rm * am.sin());
            point(&x, (on.0 - 3.0, on.1 + 3.0));
            point(&x, on);
            let labeled = run.until(|r| {
                r.state()["hovered"] == "1"
                    && r.state()["hint"]
                        .as_str()
                        .is_some_and(|h| h.starts_with("1  ") && h.contains("KWrite"))
            });
            run.check(
                "the mouse on HUD 1's sector: its label is its menu line",
                labeled,
                json!({ "hovered": run.state()["hovered"], "hint": run.state()["hint"] }),
            );
            point(&x, (hx - 600.0, hy - 400.0));
            prefix(&x);
            let closed = run.until(|r| r.state()["modeOpen"] == false);
            run.check(
                "the prefix again closes it",
                closed,
                run.state()["modeOpen"].clone(),
            );
        }

        // R7.2: the Settings window opens, drawn.
        let mut ui = Command::new(APP)
            .arg("settings")
            .env("HUDKATA_STORE", dir.join("kept.json"))
            .stdout(Stdio::null())
            .stderr(
                std::fs::File::create(dir.join("settings.err"))
                    .map(Stdio::from)
                    .unwrap_or(Stdio::null()),
            )
            .spawn()
            .expect("the Settings window starts");
        let shown = {
            let end = Instant::now() + CEILING;
            let mut found = None;
            while Instant::now() < end && found.is_none() {
                found = x
                    .clients()
                    .into_iter()
                    .find(|c| x.title(*c) == "HudKata Settings");
                sleep(100);
            }
            found
        };
        sleep(800);
        let picture = shown.and_then(|s| hudkata_linux::picture::picture(&x, s).ok());
        if let Some(p) = &picture {
            let _ = p.save_png(&dir.join("settings.png"));
        }
        run.check(
            "the Settings window opens, drawn",
            picture.as_ref().is_some_and(|p| p.colors(16) > 4),
            json!(picture.as_ref().map(|p| [p.size.0, p.size.1])),
        );
        let _ = ui.kill();
        let _ = ui.wait();

        // R7.2, R3.6, R4.1: saved settings, HudKata told: HUD 1 to the left, Alt, Alt the prefix.
        save_settings(
            &dir,
            json!({ "prefix": "option", "requests": [{ "kind": "edge", "id": "1", "edge": "left" }] }),
            app.id(),
        );
        let left = run.until(|r| r.hud("1")["edge"] == "left");
        run.check("saved settings move HUD 1 to the left", left, run.hud("1"));
        let kept = std::fs::read_to_string(dir.join("settings.json")).unwrap_or_default();
        run.check(
            "its requests are made once, then gone from the file",
            !kept.contains("requests"),
            json!(kept),
        );
        sleep(400);
        double(&x, ALT_L);
        let alt = run.until(|r| r.state()["modeOpen"] == true);
        double(&x, ALT_L);
        let _ = run.until(|r| r.state()["modeOpen"] == false);
        prefix(&x);
        sleep(800);
        let ctrl_not = run.state()["modeOpen"] == false;
        run.check(
            "Alt, Alt is the prefix now, and Ctrl, Ctrl isn't",
            alt && ctrl_not,
            run.state()["modeOpen"].clone(),
        );

        // Back to Ctrl, Ctrl, starting at login.
        save_settings(
            &dir,
            json!({ "prefix": "ctrl", "startAtLogin": true }),
            app.id(),
        );
        let entry = dir.join("config/autostart/hudkata.desktop");
        let login = run.until(|_| entry.exists());
        run.check(
            "Start at login makes HudKata's autostart entry",
            login,
            json!(std::fs::read_to_string(&entry).ok()),
        );
        sleep(400);
        prefix(&x);
        let back = run.until(|r| r.state()["modeOpen"] == true);
        prefix(&x);
        let _ = run.until(|r| r.state()["modeOpen"] == false);
        run.check("Ctrl, Ctrl is the prefix again", back, json!(null));

        // R7.3, R10.1: Quit HudKata in the HUD window's menu (a right click) brings its window back.
        sleep(400);
        let _ = x.activate(w);
        sleep(300);
        prefix(&x);
        tap(&x, ONE);
        let out = run.until(|_| frame(&x, w).is_some_and(|f| f.x >= sw));
        if let Some((hx, hy, hw, hh)) = spot {
            let at = (hx + hw / 2.0, hy + hh / 2.0);
            click_with(&x, at, 3);
            sleep(400);
            // Its last row, Quit HudKata: the menu opens at the mouse, kept on the screen.
            let menu = menu_near(&x, at);
            run.check(
                "a right click on the HUD window shows its menu",
                menu.is_some(),
                json!(null),
            );
            if let Some((mx, my, _, mh)) = menu {
                click(&x, (mx + 40.0, my + mh - 4.0 - 13.0));
            }
        }
        let ended = ends(&mut app);
        let visible = run.until(|_| frame(&x, w).is_some_and(|f| f.x < sw));
        run.check(
            "Quit HudKata in its menu brings its window back into view",
            out && ended && visible,
            json!({ "ended": ended, "frame": format!("{:?}", frame(&x, w)) }),
        );
        if !ended {
            let _ = app.kill();
        }

        // R7.3: so does SIGTERM, as logging out sends.
        let mut again = start(&dir, &report, 1);
        let _ = std::fs::remove_file(&report);
        let up = run.until(|r| r.state()["hudWindow"].is_array());
        sleep(600);
        let _ = x.activate(w);
        sleep(300);
        prefix(&x);
        tap(&x, ONE);
        let out = run.until(|_| frame(&x, w).is_some_and(|f| f.x >= sw));
        terminate(again.id());
        let ended = ends(&mut again);
        let visible = run.until(|_| frame(&x, w).is_some_and(|f| f.x < sw));
        run.check(
            "SIGTERM, as at logout, brings its window back into view",
            up && out && ended && visible,
            json!({ "ended": ended, "frame": format!("{:?}", frame(&x, w)) }),
        );
        if !ended {
            let _ = again.kill();
        }
        let mut errors = String::new();
        for n in 0..2 {
            errors +=
                &std::fs::read_to_string(dir.join(format!("hudkata-{n}.err"))).unwrap_or_default();
        }
        run.check(
            "HudKata never panicked",
            !errors.contains("panicked"),
            json!(errors.lines().last()),
        );
        let _ = kwrite.kill();
        let _ = kwrite.wait();
        let out = serde_json::to_string_pretty(&Value::Object(run.seen)).unwrap_or_default();
        let _ = std::fs::write(dir.join("linux-huds.json"), out);
        if run.passed { 0 } else { 1 }
    }

    /// Asks `pid` to quit, as logging out does (SIGTERM).
    fn terminate(pid: u32) {
        let _ = Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .status();
    }
}
