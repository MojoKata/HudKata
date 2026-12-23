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

    use hudkata_core::slide::Edge;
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
    const SCROLL_LOCK: u32 = 0xff14;
    const DOWN: u32 = 0xff54;
    const TAB: u32 = 0xff09;
    const SHIFT_L: u32 = 0xffe1;
    const ESCAPE: u32 = 0xff1b;
    const BACKSPACE: u32 = 0xff08;
    const TWO: u32 = 0x32;
    const SETTINGS: &str = "HudKata Settings";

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

    /// Writes `settings`, and `requests` in a file of their own, as the Settings window would, and
    /// tells HudKata (`pid`) to read them.
    fn save_settings(dir: &Path, settings: Value, requests: Option<Value>, pid: u32) {
        let _ = std::fs::write(dir.join("settings.json"), settings.to_string());
        if let Some(r) = requests {
            let _ = std::fs::create_dir_all(dir.join("requests"));
            let _ = std::fs::write(dir.join("requests/1.json"), r.to_string());
        }
        let _ = Command::new("kill")
            .args(["-HUP", &pid.to_string()])
            .status();
    }

    /// The Settings windows open.
    fn settings_windows(x: &X) -> Vec<Window> {
        x.clients()
            .into_iter()
            .filter(|c| x.title(*c) == SETTINGS)
            .collect()
    }

    /// Waits until `n` Settings windows are open: whether they were.
    fn settings_count(x: &X, n: usize) -> bool {
        let end = Instant::now() + CEILING;
        while Instant::now() < end {
            if settings_windows(x).len() == n {
                return true;
            }
            sleep(100);
        }
        false
    }

    /// Settings… in the HUD window's menu (a right click at `at`): its first row.
    fn choose_settings(x: &X, at: (f64, f64)) -> bool {
        click_with(x, at, 3);
        // As soon as it's up: the first menu's text is laid out for the first time, which a slow
        // runner takes a while over.
        let end = Instant::now() + CEILING;
        let mut menu = menu_near(x, at);
        while menu.is_none() && Instant::now() < end {
            sleep(100);
            menu = menu_near(x, at);
        }
        let Some((mx, my, _, _)) = menu else {
            return false;
        };
        sleep(200);
        click(x, (mx + 40.0, my + 4.0 + 13.0));
        true
    }

    /// `w`'s own area, on the screen: x, y, width, height.
    fn client_rect(x: &X, w: Window) -> Option<(f64, f64, f64, f64)> {
        use x11rb::protocol::xproto::ConnectionExt as _;
        let g = x.conn.get_geometry(w).ok()?.reply().ok()?;
        let t = x
            .conn
            .translate_coordinates(w, x.root, 0, 0)
            .ok()?
            .reply()
            .ok()?;
        Some((
            t.dst_x as f64,
            t.dst_y as f64,
            g.width as f64,
            g.height as f64,
        ))
    }

    /// The Settings window's button `n` from the right (0, Save; 1, Discard): where to click it.
    fn settings_button(x: &X, w: Window, n: f64) -> Option<(f64, f64)> {
        let (wx, wy, ww, wh) = client_rect(x, w)?;
        let (bw, bh, margin, gap) = (84.0, 28.0, 12.0, 8.0);
        Some((
            wx + ww - margin - bw / 2.0 - n * (bw + gap),
            wy + wh - margin - bh / 2.0,
        ))
    }

    /// A panel along the bottom of the screen, `h` tall, its strut keeping windows off it, as a
    /// desktop's panel does: KWin leaves it out of the work area. It stops short of the bottom right
    /// corner, where the HUD window is: mapped after it, it would be stacked over it.
    fn bottom_panel(x: &X, h: u32) -> Option<Window> {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::{
            AtomEnum, ConnectionExt as _, CreateWindowAux, PropMode, WindowClass,
        };
        use x11rb::wrapper::ConnectionExt as _;
        let atom = |name: &str| {
            x.conn
                .intern_atom(false, name.as_bytes())
                .ok()?
                .reply()
                .ok()
                .map(|r| r.atom)
        };
        let (sw, sh) = (x.size.0 as u32, x.size.1 as u32);
        let w = x.conn.generate_id().ok()?;
        x.conn
            .create_window(
                0,
                w,
                x.root,
                0,
                (sh - h) as i16,
                (sw - 200) as u16,
                h as u16,
                0,
                WindowClass::INPUT_OUTPUT,
                0,
                &CreateWindowAux::new().background_pixel(x.conn.setup().roots[0].black_pixel),
            )
            .ok()?;
        let kind = atom("_NET_WM_WINDOW_TYPE")?;
        let dock = atom("_NET_WM_WINDOW_TYPE_DOCK")?;
        x.conn
            .change_property32(PropMode::REPLACE, w, kind, AtomEnum::ATOM, &[dock])
            .ok()?;
        let strut = atom("_NET_WM_STRUT")?;
        let partial = atom("_NET_WM_STRUT_PARTIAL")?;
        x.conn
            .change_property32(
                PropMode::REPLACE,
                w,
                strut,
                AtomEnum::CARDINAL,
                &[0, 0, 0, h],
            )
            .ok()?;
        x.conn
            .change_property32(
                PropMode::REPLACE,
                w,
                partial,
                AtomEnum::CARDINAL,
                &[0, 0, 0, h, 0, 0, 0, 0, 0, 0, 0, sw - 201],
            )
            .ok()?;
        x.conn.map_window(w).ok()?;
        x.conn.flush().ok()?;
        Some(w)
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
            let near = (gx - at.0).abs() <= gw && (gy - at.1).abs() <= gh + 120.0;
            // Not the HUD window or the overlay: a menu is narrower than the display, and a row tall.
            (near && gh < 200.0 && gw < 600.0 && gw > 100.0).then_some((gx, gy, gw, gh))
        })
    }

    /// A drag with the left button from `from`, by `dx` and `dy`, in small steps, as a hand would.
    fn drag(x: &X, from: (f64, f64), dx: f64, dy: f64) {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::ConnectionExt as _;
        use x11rb::protocol::xtest::ConnectionExt as _;
        let to = |p: (f64, f64)| {
            let _ = x
                .conn
                .warp_pointer(x11rb::NONE, x.root, 0, 0, 0, 0, p.0 as i16, p.1 as i16);
            let _ = x.conn.flush();
        };
        to(from);
        sleep(100);
        let _ = x.conn.xtest_fake_input(4, 1, 0, x.root, 0, 0, 0);
        let _ = x.conn.flush();
        sleep(100);
        let steps = 15;
        for n in 1..=steps {
            let t = n as f64 / steps as f64;
            to((from.0 + dx * t, from.1 + dy * t));
            sleep(30);
        }
        sleep(100);
        let _ = x.conn.xtest_fake_input(5, 1, 0, x.root, 0, 0, 0);
        let _ = x.conn.flush();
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
        // A run before this one's HUDs and settings gone: HudKata starts afresh.
        for f in ["kept.json", "settings.json"] {
            let _ = std::fs::remove_file(dir.join(f));
        }
        for d in ["requests", "config"] {
            let _ = std::fs::remove_dir_all(dir.join(d));
        }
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

        rolodex(&mut run, &x, &dir, w);

        // R7.2: Settings… in the HUD window's menu opens the Settings window, drawn; chosen again, the
        // same window comes to the front. Start at login was turned on elsewhere: its box says so.
        let entry = dir.join("config/autostart/hudkata.desktop");
        let _ = std::fs::create_dir_all(dir.join("config/autostart"));
        let _ = std::fs::write(
            &entry,
            "[Desktop Entry]\nType=Application\nName=HudKata\nExec=hudkata\n",
        );
        let center = spot.map(|(hx, hy, hw, hh)| (hx + hw / 2.0, hy + hh / 2.0));
        let chose = center.is_some_and(|at| choose_settings(&x, at));
        let one = chose && settings_count(&x, 1);
        let shown = settings_windows(&x).first().copied();
        sleep(800);
        let picture = shown.and_then(|s| hudkata_linux::picture::picture(&x, s).ok());
        if let Some(p) = &picture {
            let _ = p.save_png(&dir.join("settings.png"));
        }
        run.check(
            "Settings… in the HUD window's menu opens the Settings window, drawn",
            one && picture.as_ref().is_some_and(|p| p.colors(16) > 4),
            json!({ "chose": chose, "one": one, "windows": settings_windows(&x).len(), "size": picture.as_ref().map(|p| [p.size.0, p.size.1]), "colors": picture.as_ref().map(|p| p.colors(16)) }),
        );
        let _ = x.activate(w);
        sleep(400);
        let again = center.is_some_and(|at| choose_settings(&x, at));
        sleep(800);
        let front = settings_windows(&x);
        run.check(
            "chosen again, the same Settings window comes to the front",
            again && front.len() == 1 && x.active() == shown,
            json!({ "again": again, "windows": front.len(), "active": x.active(), "settings": shown }),
        );
        let discard = shown.and_then(|s| settings_button(&x, s, 1.0));
        if let Some(at) = discard {
            click(&x, at);
        }
        let gone = settings_count(&x, 0);
        run.check(
            "Discard closes it, nothing written",
            gone && !dir.join("settings.json").exists() && entry.exists(),
            json!({ "closed": gone, "settings": dir.join("settings.json").exists(), "entry": entry.exists() }),
        );
        let opened = center.is_some_and(|at| choose_settings(&x, at)) && settings_count(&x, 1);
        let save = settings_windows(&x)
            .first()
            .and_then(|s| settings_button(&x, *s, 0.0));
        if let Some(at) = save {
            sleep(600);
            click(&x, at);
        }
        let gone = settings_count(&x, 0);
        run.check(
            "Save writes the settings and closes it; Start at login stays on, as its box showed",
            opened && gone && dir.join("settings.json").exists() && entry.exists(),
            json!({ "opened": opened, "closed": gone, "settings": std::fs::read_to_string(dir.join("settings.json")).ok(), "entry": entry.exists() }),
        );

        // R7.2, R3.6, R4.1: saved settings, HudKata told: HUD 1 to the left, Alt, Alt the prefix.
        save_settings(
            &dir,
            json!({ "prefix": "option" }),
            Some(json!([{ "kind": "edge", "id": "1", "edge": "left" }])),
            app.id(),
        );
        let left = run.until(|r| r.hud("1")["edge"] == "left");
        run.check("saved settings move HUD 1 to the left", left, run.hud("1"));
        let taken = run.until(|_| {
            std::fs::read_dir(dir.join("requests")).is_ok_and(|mut d| d.next().is_none())
        });
        run.check(
            "its requests' file is taken, and made once",
            taken,
            json!(null),
        );
        // R2.6, R4.1: at the bottom, its tab dragged up makes the window taller, still docked.
        save_settings(
            &dir,
            json!({ "prefix": "option" }),
            Some(json!([{ "kind": "edge", "id": "1", "edge": "bottom" }])),
            app.id(),
        );
        let bottom = run.until(|r| r.hud("1")["edge"] == "bottom");
        let _ = x.activate(w);
        sleep(800);
        let before = frame(&x, w);
        if let Some(f) = before {
            let tab = hudkata_core::frame::frame(f, Edge::Bottom).tab;
            drag(&x, (tab.x + tab.w / 2.0, tab.y + tab.h / 2.0), 0.0, -150.0);
        }
        let taller_by = |a: Option<hudkata_core::geometry::Rect>| {
            before.zip(a).is_some_and(|(b, a)| {
                (a.h - b.h - 150.0).abs() <= 4.0 && (a.y + a.h - (b.y + b.h)).abs() <= 2.0
            })
        };
        let taller = run.until(|_| taller_by(frame(&x, w)));
        let after = frame(&x, w);
        run.check(
            "at the bottom, its tab dragged up makes it taller, still docked",
            bottom && taller,
            json!({ "before": format!("{before:?}"), "after": format!("{after:?}") }),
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

        // R3.6: Scroll Lock, tapped once, as the prefix.
        save_settings(&dir, json!({ "prefix": "scrolllock" }), None, app.id());
        sleep(600);
        tap(&x, SCROLL_LOCK);
        let opened = run.until(|r| r.state()["modeOpen"] == true);
        tap(&x, SCROLL_LOCK);
        let closed = run.until(|r| r.state()["modeOpen"] == false);
        prefix(&x);
        sleep(800);
        let ctrl_not = run.state()["modeOpen"] == false;
        run.check(
            "Scroll Lock, tapped once, is the prefix now, and Ctrl, Ctrl isn't",
            opened && closed && ctrl_not,
            json!({ "opened": opened, "closed": closed, "ctrlNot": ctrl_not }),
        );

        // Back to Ctrl, Ctrl.
        save_settings(&dir, json!({ "prefix": "ctrl" }), None, app.id());
        sleep(400);
        prefix(&x);
        let back = run.until(|r| r.state()["modeOpen"] == true);
        prefix(&x);
        let _ = run.until(|r| r.state()["modeOpen"] == false);
        run.check("Ctrl, Ctrl is the prefix again", back, json!(null));

        // R10.1: a menu needs the keyboard: while another client holds it, none opens.
        if let Some(at) = center {
            use x11rb::connection::Connection;
            use x11rb::protocol::xproto::{ConnectionExt as _, GrabMode};
            let _ = x.conn.grab_keyboard(
                false,
                x.root,
                x11rb::CURRENT_TIME,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            );
            let _ = x.conn.flush();
            click_with(&x, at, 3);
            sleep(800);
            let none = menu_near(&x, at).is_none();
            let _ = x.conn.ungrab_keyboard(x11rb::CURRENT_TIME);
            let _ = x.conn.flush();
            run.check(
                "with the keyboard held elsewhere, no menu opens",
                none,
                json!(null),
            );
        }

        // R7.3, R10.1: Quit HudKata in the HUD window's menu (a right click) brings its window back.
        sleep(400);
        let _ = x.activate(w);
        sleep(300);
        prefix(&x);
        tap(&x, ONE);
        let out = run.until(|_| frame(&x, w).is_some_and(|f| f.x >= sw));
        // A desktop's panel along the bottom: the work area ends above it.
        let panel = bottom_panel(&x, 60);
        let area = {
            let end = Instant::now() + CEILING;
            let mut a = x.workarea();
            while Instant::now() < end && !a.is_some_and(|a| a.h <= x.size.1 as f64 - 60.0) {
                sleep(100);
                a = x.workarea();
            }
            a
        };
        if let Some((hx, hy, hw, hh)) = spot {
            let at = (hx + hw / 2.0, hy + hh / 2.0);
            click_with(&x, at, 3);
            // The menu opens at the mouse, kept inside the work area: above the panel.
            let menu = {
                let end = Instant::now() + CEILING;
                let mut menu = menu_near(&x, at);
                while menu.is_none() && Instant::now() < end {
                    sleep(100);
                    menu = menu_near(&x, at);
                }
                menu
            };
            sleep(200);
            let inside = menu.zip(area).is_some_and(|((mx, my, mw, mh), a)| {
                my + mh <= a.y + a.h && mx + mw <= a.x + a.w && my >= a.y
            });
            run.check(
                "a right click on the HUD window shows its menu, inside the work area",
                inside && panel.is_some(),
                json!({ "menu": menu, "area": area.map(|a| [a.x, a.y, a.w, a.h]) }),
            );
            // Its last row, Quit HudKata.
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

    /// Shift+TAB, as a keyboard would: Shift held while TAB is tapped.
    fn shift_tab(x: &X) {
        use x11rb::connection::Connection;
        use x11rb::protocol::xtest::ConnectionExt as _;
        let Some(shift) = keys::code_of(x, SHIFT_L) else {
            return;
        };
        let _ = x.conn.xtest_fake_input(2, shift, 0, x.root, 0, 0, 0);
        let _ = x.conn.flush();
        sleep(60);
        tap(x, TAB);
        let _ = x.conn.xtest_fake_input(3, shift, 0, x.root, 0, 0, 0);
        let _ = x.conn.flush();
        sleep(60);
    }

    /// The window of HudKata's named `name`, mapped, if one is.
    fn named(x: &X, name: &str) -> Option<Window> {
        use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, MapState};
        let tree = x.conn.query_tree(x.root).ok()?.reply().ok()?;
        tree.children.into_iter().find(|c| {
            let mapped = x
                .conn
                .get_window_attributes(*c)
                .ok()
                .and_then(|a| a.reply().ok())
                .is_some_and(|a| a.map_state == MapState::VIEWABLE);
            let title = x
                .conn
                .get_property(false, *c, AtomEnum::WM_NAME, AtomEnum::STRING, 0, 64)
                .ok()
                .and_then(|p| p.reply().ok())
                .map(|p| p.value);
            mapped && title.as_deref() == Some(name.as_bytes())
        })
    }

    fn rolodex_state(run: &Run) -> Value {
        run.state()["rolodex"].clone()
    }

    /// R10.7: the rolodex, with a second HUD (another KWrite, at the bottom, slid out): the prefix and
    /// TAB show every HUD a card, HUD 1 selected, drawn (kept as `rolodex.png`); ↓, Shift+TAB and TAB
    /// roll it; Enter slides in the HUD selected; Esc, and a click outside the cards, close it; a click
    /// on a card chooses it. Then HUD 2 is given back, and HUD 1 is in view again, as before.
    fn rolodex(run: &mut Run, x: &X, dir: &Path, w: Window) {
        use hudkata_core::rolodex::Stage;
        let note = dir.join("second.txt");
        std::fs::write(&note, "A second HudKata test window.\n").expect("the second note");
        let before = x.clients();
        let mut second = Command::new("kwrite")
            .arg(&note)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("a second KWrite starts");
        let w2 = {
            let end = Instant::now() + CEILING;
            let mut found = None;
            while Instant::now() < end && found.is_none() {
                found = x.clients().into_iter().find(|c| !before.contains(c));
                sleep(50);
            }
            found
        };
        run.check("a second KWrite's window", w2.is_some(), json!(null));
        let Some(w2) = w2 else {
            let _ = second.kill();
            return;
        };
        let _ = x.move_to(w2, 500, 400);
        sleep(300);
        let _ = x.activate(w2);
        sleep(400);
        prefix(x);
        tap(x, DOWN);
        let bound = run.until(|r| r.hud("2")["bound"] == true && r.hud("2")["edge"] == "bottom");
        let _ = run.until(|r| r.state()["picking"] == "2");
        tap(x, RETURN);
        let _ = run.until(|r| r.state()["picking"].is_null());
        sleep(600);
        let _ = x.activate(w2);
        sleep(300);
        prefix(x);
        tap(x, TWO);
        let out = run.until(|r| r.hud("2")["shown"] == false);
        run.check(
            "↓ binds a second KWrite as HUD 2, and its id slides it out",
            bound && out,
            run.hud("2"),
        );

        sleep(600);
        prefix(x);
        tap(x, TAB);
        let open = run.until(|r| {
            let s = rolodex_state(r);
            s["cards"] == json!(["1", "2"]) && s["selected"] == "1"
        });
        let panel = {
            let end = Instant::now() + CEILING;
            let mut p = named(x, hudkata_linux::rolodex::NAME);
            while p.is_none() && Instant::now() < end {
                sleep(100);
                p = named(x, hudkata_linux::rolodex::NAME);
            }
            p
        };
        sleep(300);
        let picture = panel.and_then(|p| hudkata_linux::picture::shown(x, p).ok());
        if let Some(p) = &picture {
            let _ = p.save_png(&dir.join("rolodex.png"));
        }
        run.check(
            "the prefix and TAB show the rolodex: every HUD a card, HUD 1 selected, drawn",
            open && !run.state()["modeOpen"].as_bool().unwrap_or(true)
                && picture.as_ref().is_some_and(|p| p.colors(64) > 16),
            json!({ "rolodex": rolodex_state(run), "panel": panel, "size": picture.as_ref().map(|p| [p.size.0, p.size.1]), "colors": picture.as_ref().map(|p| p.colors(64)) }),
        );
        tap(x, DOWN);
        let down = run.until(|r| rolodex_state(r)["selected"] == "2");
        shift_tab(x);
        let back = run.until(|r| rolodex_state(r)["selected"] == "1");
        tap(x, TAB);
        let on = run.until(|r| rolodex_state(r)["selected"] == "2");
        run.check(
            "↓ rolls on, Shift+TAB back, TAB on, round the deck",
            down && back && on,
            rolodex_state(run),
        );
        sleep(400);
        tap(x, RETURN);
        let closed = run.until(|r| r.state()["rolodex"].is_null());
        let shown = run.until(|r| r.hud("2")["shown"] == true)
            && run.until(|_| frame(x, w2).is_some_and(|f| f.x < x.size.0 as f64));
        run.check(
            "Enter closes it and slides in the HUD selected",
            closed && shown && named(x, hudkata_linux::rolodex::NAME).is_none(),
            json!({ "hud": run.hud("2"), "frame": format!("{:?}", frame(x, w2)) }),
        );

        sleep(600);
        prefix(x);
        tap(x, TAB);
        let open = run.until(|r| !r.state()["rolodex"].is_null());
        tap(x, ESCAPE);
        let esc = run.until(|r| r.state()["rolodex"].is_null());
        sleep(400);
        prefix(x);
        tap(x, TAB);
        let again = run.until(|r| !r.state()["rolodex"].is_null());
        click(x, (20.0, x.size.1 as f64 / 2.0));
        let outside = run.until(|r| r.state()["rolodex"].is_null());
        run.check(
            "Esc closes it, and so does a click outside the cards, nothing slid",
            open && esc && again && outside && run.hud("2")["shown"] == true,
            json!({ "hud": run.hud("2"), "rolodex": rolodex_state(run) }),
        );

        // A click on HUD 2's card, behind HUD 1's: its top left shows past it.
        sleep(400);
        let _ = x.activate(w2);
        sleep(300);
        prefix(x);
        tap(x, TAB);
        let _ = run.until(|r| rolodex_state(r)["selected"] == "1");
        sleep(300);
        let stage = Stage::on(hudkata_core::geometry::Rect::new(
            0.0,
            0.0,
            x.size.0 as f64,
            x.size.1 as f64,
        ));
        // Its picture is its window's, frame and all, as large as fits its box, on the box's bottom.
        let size = frame(x, w2).map(|f| (f.w, f.h));
        let r = stage.fitted(size);
        let q = stage.quad(&stage.pose(1.0), r);
        let on_two = stage.project(&stage.pose(1.0), r.x + 20.0, r.y + r.h - 20.0);
        click(x, on_two);
        let chose = run.until(|r| r.state()["rolodex"].is_null());
        let toggled = run.until(|r| r.hud("2")["shown"] == false);
        run.check(
            "a click on a card chooses it: HUD 2, with the focus, slides out",
            chose && toggled,
            json!({ "at": on_two, "quad": q, "hud": run.hud("2") }),
        );

        // HUD 2 back in, given back; HUD 1 in view, as before.
        sleep(600);
        prefix(x);
        tap(x, TWO);
        let _ = run.until(|r| r.hud("2")["shown"] == true);
        sleep(600);
        prefix(x);
        tap(x, BACKSPACE);
        let gone = run.until(|r| r.hud("2").is_null());
        let _ = second.kill();
        let _ = second.wait();
        sleep(400);
        if run.hud("1")["shown"] == false {
            prefix(x);
            tap(x, ONE);
            let _ = run.until(|r| r.hud("1")["shown"] == true);
        }
        let _ = x.activate(w);
        sleep(600);
        run.check(
            "HUD 2 given back, HUD 1 in view again",
            gone && run.hud("1")["shown"] == true,
            json!({ "huds": run.state()["huds"] }),
        );
    }

    /// Asks `pid` to quit, as logging out does (SIGTERM).
    fn terminate(pid: u32) {
        let _ = Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .status();
    }
}
