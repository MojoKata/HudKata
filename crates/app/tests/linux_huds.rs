//! HudKata's HUDs on Linux, end to end (#54), in an X11 session with KWin
//! (`scripts/linux-session.sh`): HudKata started as the app, with KWrite, the keys typed through XTEST
//! as a keyboard would, and what came of each read from the windows and from the state HudKata writes
//! for the tests (`HUDKATA_REPORT`). Each check prints `ok` or `FAIL`; what was seen goes to the results
//! folder given (a full path: `cargo test` runs it from `crates/app`) as `linux-huds.json`. Exits with 1
//! if a check failed. In a session at a display scale other than 1 (`HUDKATA_SCALE`, R6.6), it checks
//! only HudKata's own windows at that scale, HudKata alone, and writes `linux-scale.json`. On Xvnc
//! (`HUDKATA_XSERVER=xvnc`), it lays out two displays side by side and checks HudKata on them alone
//! (R6.1, R6.2, R6.5), and writes `linux-two-displays.json`.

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
    use hudkata_linux::known_gaps::{KnownGaps, Verdict};
    use hudkata_linux::x::X;
    use serde_json::{Value, json};
    use x11rb::protocol::xproto::Window;

    const APP: &str = env!("CARGO_BIN_EXE_hudkata");
    const CEILING: Duration = Duration::from_secs(15);
    const CONTROL_L: u32 = 0xffe3;
    const CONTROL_R: u32 = 0xffe4;
    const UP: u32 = 0xff52;
    const RETURN: u32 = 0xff0d;
    const ONE: u32 = 0x31;
    const TWO: u32 = 0x32;
    const ALT_L: u32 = 0xffe9;
    const SCROLL_LOCK: u32 = 0xff14;
    const DOWN: u32 = 0xff54;
    const LEFT: u32 = 0xff51;
    const TAB: u32 = 0xff09;
    const SHIFT_L: u32 = 0xffe1;
    const ESCAPE: u32 = 0xff1b;
    const BACKSPACE: u32 = 0xff08;
    const SETTINGS: &str = "HudKata Settings";

    struct Run {
        passed: bool,
        seen: serde_json::Map<String, Value>,
        report: PathBuf,
        gaps: KnownGaps,
    }

    impl Run {
        fn check(&mut self, name: &str, ok: bool, seen: Value) {
            let verdict = self.gaps.verdict(name, ok);
            match &verdict {
                Verdict::Passed => println!("ok   {name}"),
                Verdict::Known(why) => println!("KNOWN {name}: {why}"),
                Verdict::Failed => println!("FAIL {name}"),
                Verdict::NowPasses => {
                    println!("FAIL {name}: it passes now, so it comes off the known gaps")
                }
            }
            if !ok {
                println!("     saw {seen}");
            }
            if !verdict.ok() {
                self.passed = false;
            }
            self.seen.insert(name.into(), seen);
        }

        /// Whether the run passed: every check as it should be, and every known gap reached.
        fn finish(&mut self) -> i32 {
            for name in self.gaps.unseen() {
                println!("FAIL {name}: a known gap the run never reached");
                self.passed = false;
            }
            if self.passed { 0 } else { 1 }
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

        /// Waits until HUD mode is `open`, or not: whether it was.
        fn mode(&self, open: bool) -> bool {
            self.until(|r| r.state()["modeOpen"] == open)
        }

        /// Waits until HudKata has taken `prefix` as the prefix, from the settings (its note says
        /// so last): whether it did.
        fn prefix_is(&self, prefix: &str) -> bool {
            let want = format!("settings: prefix {prefix}");
            self.until(|r| {
                r.state()["events"].as_array().is_some_and(|e| {
                    e.iter()
                        .rev()
                        .find_map(|n| n.as_str().filter(|n| n.starts_with("settings: ")))
                        == Some(want.as_str())
                })
            })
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

    /// A double tap of `keysym`, timed by the X server (each tap 40 ms, 120 ms apart), whatever
    /// keeps this test from running: done once the server has typed it.
    fn double(x: &X, keysym: u32) {
        if let Some(code) = keys::code_of(x, keysym) {
            let _ = keys::taps(x, code, 2);
        }
    }

    /// Activates `w`, and waits until it is the active window: whether it was.
    fn activate(x: &X, w: Window) -> bool {
        let _ = x.activate(w);
        let end = Instant::now() + CEILING;
        while Instant::now() < end {
            if x.active() == Some(w) {
                return true;
            }
            sleep(50);
        }
        false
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

    /// What the Settings window says it shows (`HUDKATA_SETTINGS_REPORT`): its tab, the HUD chosen,
    /// the HUDs changed, and where its controls are.
    fn shows(dir: &Path) -> Value {
        std::fs::read_to_string(dir.join("settings-report.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(Value::Null)
    }

    /// Waits until the Settings window shows what `f` asks: whether it did.
    fn shows_until(dir: &Path, mut f: impl FnMut(&Value) -> bool) -> bool {
        let end = Instant::now() + CEILING;
        while Instant::now() < end {
            if f(&shows(dir)) {
                return true;
            }
            sleep(100);
        }
        false
    }

    /// Where to click the Settings window `w`'s control `name` ([`control_at`]), once a click there
    /// lands on `w` ([`landing`]).
    fn control(
        x: &X,
        w: Window,
        dir: &Path,
        name: &str,
        from_left: Option<f64>,
    ) -> Option<(f64, f64)> {
        landing(x, w, || control_at(x, w, dir, name, from_left))
    }

    /// Waits until a click at the spot `at` gives, worked out from where the Settings window `w` is
    /// then, lands on `w`: `w` shown, and its frame the top-level window under the spot. The spot, or
    /// none at the ceiling. A window listed in `_NET_CLIENT_LIST` isn't yet where it will be: Muffin
    /// lists it as it manages it, and places and maps it only as it first shows it, later; and the
    /// window's report, which lists its controls' places, comes before either, as eframe draws its
    /// first frame before it maps the window. A spot worked out in between lands where the window
    /// isn't, and the click is lost.
    fn landing(x: &X, w: Window, mut at: impl FnMut() -> Option<(f64, f64)>) -> Option<(f64, f64)> {
        use x11rb::protocol::xproto::ConnectionExt as _;
        let end = Instant::now() + CEILING;
        while Instant::now() < end {
            if x.viewable(w)
                && let (Some(spot), Some(top)) = (at(), x.top_level(w))
            {
                let under = x
                    .conn
                    .translate_coordinates(x.root, x.root, spot.0 as i16, spot.1 as i16)
                    .ok()
                    .and_then(|c| c.reply().ok())
                    .map(|r| r.child);
                if under == Some(top) {
                    return Some(spot);
                }
            }
            sleep(100);
        }
        None
    }

    /// Where the Settings window `w`'s control `name` is on the screen, as it reports it: its middle,
    /// moved by `dx` pixels from its left edge's middle if given.
    fn control_at(
        x: &X,
        w: Window,
        dir: &Path,
        name: &str,
        from_left: Option<f64>,
    ) -> Option<(f64, f64)> {
        let (wx, wy, _, _) = client_rect(x, w)?;
        let r = shows(dir)["places"][name].as_array()?.clone();
        let n = |i: usize| r.get(i).and_then(Value::as_f64);
        let (rx, ry, rw, rh) = (n(0)?, n(1)?, n(2)?, n(3)?);
        Some(match from_left {
            Some(dx) => (wx + rx + dx, wy + ry + rh / 2.0),
            None => (wx + rx + rw / 2.0, wy + ry + rh / 2.0),
        })
    }

    /// The color at (`px`, `py`) of the Settings window `w`'s own area, in `p`, its top-level
    /// window's picture.
    fn pixel(
        x: &X,
        w: Window,
        p: &hudkata_linux::picture::Picture,
        px: f64,
        py: f64,
    ) -> Option<[u8; 3]> {
        use x11rb::protocol::xproto::ConnectionExt as _;
        let top = x.top_level(w)?;
        let t = x
            .conn
            .translate_coordinates(w, top, 0, 0)
            .ok()?
            .reply()
            .ok()?;
        let (ix, iy) = (
            (px + t.dst_x as f64) as usize,
            (py + t.dst_y as f64) as usize,
        );
        if ix >= p.size.0 as usize || iy >= p.size.1 as usize {
            return None;
        }
        let k = (iy * p.size.0 as usize + ix) * 4;
        Some([p.pixels[k + 2], p.pixels[k + 1], p.pixels[k]])
    }

    /// The Settings window's button `n` from the right (0, Save; 1, Discard): where to click it, once
    /// a click there lands on `w` ([`landing`]).
    fn settings_button(x: &X, w: Window, n: f64) -> Option<(f64, f64)> {
        landing(x, w, || button_at(x, w, n))
    }

    /// Where the Settings window's button `n` from the right is on the screen.
    fn button_at(x: &X, w: Window, n: f64) -> Option<(f64, f64)> {
        let (wx, wy, ww, wh) = client_rect(x, w)?;
        let (bw, bh, margin, gap) = (84.0, 28.0, 12.0, 8.0);
        Some((
            wx + ww - margin - bw / 2.0 - n * (bw + gap),
            wy + wh - margin - bh / 2.0,
        ))
    }

    /// A panel along the bottom of the screen, `h` tall, its strut keeping windows off it, as a
    /// desktop's panel does: KWin leaves it out of the work area. Mapped after HudKata, it would lie
    /// over the HUD window in the corner, but for HudKata keeping that on top.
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
                sw as u16,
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
                &[0, 0, 0, h, 0, 0, 0, 0, 0, 0, 0, sw - 1],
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

    /// Where `w` is in the root's stacking, bottom first: the top-level window holding it.
    fn stacked(x: &X, w: Window) -> Option<usize> {
        use x11rb::protocol::xproto::ConnectionExt as _;
        let top = x.top_level(w).unwrap_or(w);
        let tree = x.conn.query_tree(x.root).ok()?.reply().ok()?;
        tree.children.iter().position(|c| *c == top)
    }

    /// HudKata's HUD window: the override-redirect window at `spot`.
    fn hud_window_at(x: &X, spot: (f64, f64, f64, f64)) -> Option<Window> {
        use x11rb::protocol::xproto::{ConnectionExt as _, MapState};
        let tree = x.conn.query_tree(x.root).ok()?.reply().ok()?;
        tree.children.into_iter().find(|c| {
            let a = x
                .conn
                .get_window_attributes(*c)
                .ok()
                .and_then(|r| r.reply().ok());
            let g = x.conn.get_geometry(*c).ok().and_then(|r| r.reply().ok());
            a.zip(g).is_some_and(|(a, g)| {
                a.override_redirect
                    && a.map_state == MapState::VIEWABLE
                    && (g.x as f64, g.y as f64, g.width as f64, g.height as f64) == spot
            })
        })
    }

    /// The whole root stacking, bottom to top, for a check's figures: each root child's id, whether
    /// it's override-redirect, its map state, and the WM_CLASS and title of it or, a frame, of the
    /// client in it; which are HudKata's (by the X resource base of the HUD window `hud`, which every
    /// window of one connection shares), and which is the HUD window.
    fn root_stacking(x: &X, hud: Option<Window>) -> Value {
        use x11rb::connection::Connection as _;
        use x11rb::protocol::xproto::{ConnectionExt as _, MapState};
        let Some(tree) = x.conn.query_tree(x.root).ok().and_then(|c| c.reply().ok()) else {
            return Value::Null;
        };
        let mask = x.conn.setup().resource_id_mask;
        let ours = |w: Window| hud.is_some_and(|h| w & !mask == h & !mask);
        // It, or the first window under it, two levels down, that names its class.
        let named = |w: Window| -> Option<Window> {
            let has = |c: Window| x.wm_class(c).is_some();
            if has(w) {
                return Some(w);
            }
            let kids = x.conn.query_tree(w).ok()?.reply().ok()?.children;
            kids.iter().copied().find(|c| has(*c)).or_else(|| {
                kids.iter().find_map(|k| {
                    x.conn
                        .query_tree(*k)
                        .ok()?
                        .reply()
                        .ok()?
                        .children
                        .into_iter()
                        .find(|c| has(*c))
                })
            })
        };
        let rows: Vec<Value> = tree
            .children
            .iter()
            .enumerate()
            .map(|(i, w)| {
                let a = x
                    .conn
                    .get_window_attributes(*w)
                    .ok()
                    .and_then(|c| c.reply().ok());
                let client = named(*w);
                json!({
                    "at": i,
                    "id": w,
                    "override": a.as_ref().map(|a| a.override_redirect),
                    "map": a.as_ref().map(|a| match a.map_state {
                        MapState::UNMAPPED => "unmapped",
                        MapState::UNVIEWABLE => "unviewable",
                        _ => "viewable",
                    }),
                    "client": client.filter(|c| c != w),
                    "class": client.and_then(|c| x.wm_class(c)).map(|(i, c)| format!("{i}/{c}")),
                    "title": client.map(|c| x.title(c)),
                    "hudkata": ours(*w),
                    "hud window": Some(*w) == hud,
                })
            })
            .collect();
        Value::Array(rows)
    }

    /// Waits until HudKata's HUD window `hw` is in HUD mode (`open`), or idle: whether it was. Seen
    /// in X, as the user sees it, while a slide runs: open, the quarter-disc, larger than
    /// its idle `spot`, taking clicks only on its circle, an input shape HudKata sets in the same
    /// request as it takes the keyboard (the window is placed, then drawn, before either); idle, its
    /// spot again.
    fn mode_drawn(x: &X, hw: Window, spot: (f64, f64, f64, f64), open: bool) -> bool {
        use x11rb::protocol::shape::{ConnectionExt as _, SK};
        use x11rb::protocol::xproto::ConnectionExt as _;
        let end = Instant::now() + CEILING;
        while Instant::now() < end {
            let g = x.conn.get_geometry(hw).ok().and_then(|r| r.reply().ok());
            let idle = g.is_some_and(|g| (g.width as f64, g.height as f64) == (spot.2, spot.3));
            let rows = x
                .conn
                .shape_get_rectangles(hw, SK::INPUT)
                .ok()
                .and_then(|r| r.reply().ok())
                .map_or(0, |r| r.rectangles.len());
            if if open {
                g.is_some() && !idle && rows > 1
            } else {
                idle
            } {
                return true;
            }
            sleep(2);
        }
        false
    }

    /// A tray's watcher, as KDE Plasma has: it hears each item that registers.
    struct Watcher {
        heard: std::sync::mpsc::Sender<String>,
    }

    #[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
    impl Watcher {
        fn register_status_notifier_item(&self, service: &str) {
            let _ = self.heard.send(service.to_string());
        }
        fn register_status_notifier_host(&self, _service: &str) {}
        #[zbus(property)]
        fn is_status_notifier_host_registered(&self) -> bool {
            true
        }
        #[zbus(property)]
        fn protocol_version(&self) -> i32 {
            0
        }
        #[zbus(property)]
        fn registered_status_notifier_items(&self) -> Vec<String> {
            Vec::new()
        }
    }

    /// A row of the tray's menu: its id and label.
    type Rows = Vec<(i32, String)>;

    /// The tray's menu at `service`: its rows, separators left out.
    fn tray_rows(conn: &zbus::blocking::Connection, service: &str) -> Option<Rows> {
        use std::collections::HashMap;
        use zbus::zvariant::OwnedValue;
        type Layout = (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>);
        let reply = conn
            .call_method(
                Some(service),
                "/MenuBar",
                Some("com.canonical.dbusmenu"),
                "GetLayout",
                &(0i32, -1i32, Vec::<String>::new()),
            )
            .ok()?;
        let (_, (_, _, children)): (u32, Layout) = reply.body().deserialize().ok()?;
        Some(
            children
                .into_iter()
                .filter_map(|c| {
                    let (id, props, _): Layout = c.try_into().ok()?;
                    let label = String::try_from(props.get("label")?.try_clone().ok()?).ok()?;
                    Some((id, label))
                })
                .collect(),
        )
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

    /// A KWrite the test started, killed and waited for as it is dropped: on every path out, an early
    /// return among them, it is never left running or unreaped.
    struct KWrite(Child);

    impl KWrite {
        fn start(command: &mut Command, what: &str) -> Self {
            Self(command.spawn().expect(what))
        }

        fn id(&self) -> u32 {
            self.0.id()
        }

        /// Killed and waited for now.
        fn end(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    impl Drop for KWrite {
        fn drop(&mut self) {
            self.end();
        }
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
            .env("HUDKATA_SETTINGS_REPORT", dir.join("settings-report.json"))
            .env("XDG_CONFIG_HOME", dir.join("config"))
            // A fade a second long, so one can be turned back part way (R4.6, R9.1).
            .env("HUDKATA_TEST_FADE_MS", "1000")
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
        // The windows out of sight are listed for the display (R2.7): `out-of-sight_99.json` for `:99`.
        let list = dir.join(format!(
            "out-of-sight{}.json",
            std::env::var("DISPLAY")
                .unwrap_or_default()
                .replace([':', '/'], "_")
        ));
        for f in ["kept.json", "settings.json", "settings-report.json"] {
            let _ = std::fs::remove_file(dir.join(f));
        }
        let _ = std::fs::remove_file(&list);
        for d in ["requests", "config"] {
            let _ = std::fs::remove_dir_all(dir.join(d));
        }
        let mut run = Run {
            passed: true,
            seen: Default::default(),
            report: report.clone(),
            gaps: KnownGaps::for_test(
                std::path::Path::new(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../tests/linux/known-gaps"
                )),
                "linux_huds",
            ),
        };
        let Ok(x) = X::connect() else {
            run.check(
                "an X11 session",
                false,
                json!(std::env::var("DISPLAY").ok()),
            );
            return 1;
        };
        // R6.6: at a desktop's scale other than 1 (HUDKATA_SCALE, which scripts/linux-session.sh set
        // Xft.dpi by), HudKata's own windows at it, and only those: the run at 1 is the rest.
        if let Some(scale) = desktop_scale() {
            return at_scale(&mut run, &x, &dir, &report, scale);
        }
        // R6.1, R6.2, R6.5: on Xvnc (HUDKATA_XSERVER=xvnc), two displays side by side, and only
        // those checks, with known gaps of their own (`<window manager>-linux_huds_two_displays.txt`).
        if std::env::var("HUDKATA_XSERVER").is_ok_and(|s| s == "xvnc") {
            run.gaps = KnownGaps::for_test(
                std::path::Path::new(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../tests/linux/known-gaps"
                )),
                "linux_huds_two_displays",
            );
            return two_displays(&mut run, &x, &dir, &report);
        }
        let sw = x.size.0 as f64;
        // Parked (R5.2): at the bottom-right corner, wholly past the display under KWin; what
        // another window manager keeps on the display, within the HUD window's corner (R5.6).
        let (hw, hh) = hudkata_core::places::HUD_WINDOW;
        let sh = x.size.1 as f64;
        let past = move |f: hudkata_core::geometry::Rect| f.x >= sw - hw && f.y >= sh - hh;
        // R5.2, A4.1: out of sight as HudKata says it put HUD 1's window there, the report's `away`:
        // parked, past the display but for what the HUD window covers; or withdrawn, where the window
        // manager keeps a parked window in view (Openbox, Muffin, Marco): unmapped, let go, marked.
        let out_of_sight = |r: &Run, x: &X, w: Window| match r.hud("1")["away"].as_str() {
            Some("Withdrawn") => hudkata_linux::withdraw::is_withdrawn(x, w),
            _ => frame(x, w).is_some_and(past),
        };
        // In view: managed and showing, on the display.
        let in_view = |x: &X, w: Window| {
            frame(x, w).is_some_and(|f| !past(f)) && hudkata_linux::withdraw::managed(x, w)
        };
        // Out of the taskbar, the pager and Alt+Tab: parked, by its states; withdrawn, no window
        // manager holds it to list it.
        let unlisted = |x: &X, w: Window| {
            !x.clients().contains(&w) || x.states(w).contains(&x.atoms._NET_WM_STATE_SKIP_TASKBAR)
        };
        let note = dir.join("note.txt");
        std::fs::write(&note, "A HudKata test window.\n").expect("the note");
        let mut kwrite = KWrite::start(
            Command::new("kwrite")
                .arg(&note)
                .stdout(Stdio::null())
                .stderr(Stdio::null()),
            "KWrite starts",
        );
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
        activate(&x, w);
        prefix(&x);
        let opened = run.mode(true);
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
        // R2.3: its title pattern, learned from its window's title: seen once, the title itself.
        let learned = run.until(|r| {
            r.hud("1")["pattern"]
                .as_str()
                .is_some_and(|p| p.contains("note.txt"))
                && r.hud("1")["patternSet"] == false
        });
        run.check(
            "its title pattern starts as its window's title",
            learned,
            json!({ "pattern": run.hud("1")["pattern"], "title": x.title(w) }),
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

        // R3.2, R5.2: Ctrl, Ctrl and 1 slide it out, parked past the display and unlisted, or
        // withdrawn; again, back in.
        sleep(600);
        activate(&x, w);
        // Its frame watched from a connection of the test's own as it goes: HudKata's first park.
        let watcher = X::connect().ok();
        let top = x.top_level(w);
        let docked_at = top
            .and_then(|t| x.frame(t))
            .map(|f| (f.x as i16, f.y as i16));
        if let (Some(v), Some(t)) = (&watcher, top) {
            use x11rb::protocol::xproto::{
                ChangeWindowAttributesAux, ConnectionExt as _, EventMask,
            };
            let _ = v.conn.change_window_attributes(
                t,
                &ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY),
            );
            let _ = v.conn.get_input_focus().map(|c| c.reply());
        }
        prefix(&x);
        let opened = run.mode(true);
        tap(&x, ONE);
        let out =
            run.until(|r| r.hud("1")["shown"] == false) && run.until(|r| out_of_sight(r, &x, w));
        // R5.2: where HudKata found as it started, with a window of its own, that the window
        // manager keeps a parked window in view, this first park withdraws it at once: its frame
        // never moved toward the corner first, and no first window looked at.
        if run.state()["parkedInView"] == true {
            use x11rb::connection::Connection as _;
            use x11rb::protocol::Event as XEvent;
            let mut moves = Vec::new();
            if let (Some(v), Some(t)) = (&watcher, top) {
                while let Ok(Some(e)) = v.conn.poll_for_event() {
                    if let XEvent::ConfigureNotify(c) = e
                        && c.window == t
                        && docked_at.is_some_and(|d| (c.x, c.y) != d)
                    {
                        moves.push((c.x, c.y));
                    }
                }
            }
            let looked = run.state()["events"].as_array().is_some_and(|e| {
                e.iter()
                    .filter_map(Value::as_str)
                    .any(|n| n.contains("it shows past the HUD window"))
            });
            run.check(
                "its first park, where a parked window is withdrawn, withdraws it at once, never moved to the corner",
                out && run.hud("1")["away"] == "Withdrawn"
                    && watcher.is_some()
                    && docked_at.is_some()
                    && moves.is_empty()
                    && !looked,
                json!({ "moved to": moves, "docked at": docked_at, "looked at first": looked, "hud": run.hud("1") }),
            );
        }
        drop(watcher);
        let a = &x.atoms;
        run.check(
            "its id slides it out, parked past the display, out of the taskbar",
            opened && out && unlisted(&x, w),
            json!({ "opened": opened, "hud": run.hud("1"), "frame": format!("{:?}", frame(&x, w)), "states": x.states(w), "managed": x.clients().contains(&w) }),
        );
        // R5.2: withdrawn, its window mapped again by its app (the test maps it, as an app would):
        // HudKata withdraws it again once it's still: unmapped, let go, still marked; not shown.
        if run.hud("1")["away"] == "Withdrawn" {
            use x11rb::connection::Connection as _;
            use x11rb::protocol::xproto::ConnectionExt as _;
            let _ = x.conn.map_window(w);
            let _ = x.conn.flush();
            let mapped = run.until(|_| hudkata_linux::withdraw::managed(&x, w));
            let again = run.until(|_| hudkata_linux::withdraw::is_withdrawn(&x, w));
            run.check(
                "withdrawn, mapped again by its app, HudKata withdraws it again once it's still",
                mapped && again && run.hud("1")["shown"] == false,
                json!({ "mapped": mapped, "again": again, "hud": run.hud("1"), "managed": x.clients().contains(&w), "marked": hudkata_linux::withdraw::mark_of(&x, w).is_some() }),
            );
        }
        sleep(600);
        prefix(&x);
        let opened = run.mode(true);
        tap(&x, ONE);
        let back = run.until(|r| r.hud("1")["shown"] == true)
            && run.until(|_| frame(&x, w).is_some_and(|f| f.x < sw && f.y.abs() < 2.0));
        run.check(
            "again, it slides back in, docked at the top",
            opened && back && !x.states(w).contains(&a._NET_WM_STATE_SKIP_TASKBAR),
            json!({ "hud": run.hud("1"), "frame": format!("{:?}", frame(&x, w)) }),
        );

        // R7.1: a tray started after HudKata hears it register; its icon is HudKata's, its menu
        // lists HUD 1, Settings… and Quit, and HUD 1's row slides it out and in.
        let (heard, hears) = std::sync::mpsc::channel();
        let tray = zbus::blocking::connection::Builder::session()
            .and_then(|b| b.name("org.kde.StatusNotifierWatcher"))
            .and_then(|b| b.serve_at("/StatusNotifierWatcher", Watcher { heard }))
            .and_then(|b| b.build());
        let service = hears.recv_timeout(CEILING).ok();
        let item = |name: &str| -> Option<zbus::zvariant::OwnedValue> {
            let t = tray.as_ref().ok()?;
            let reply = t
                .call_method(
                    service.as_deref(),
                    "/StatusNotifierItem",
                    Some("org.freedesktop.DBus.Properties"),
                    "Get",
                    &("org.kde.StatusNotifierItem", name),
                )
                .ok()?;
            let v: zbus::zvariant::OwnedValue = reply.body().deserialize().ok()?;
            Some(v)
        };
        let title = item("Title").and_then(|v| String::try_from(v).ok());
        let icons = item("IconPixmap")
            .and_then(|v| Vec::<(i32, i32, Vec<u8>)>::try_from(v).ok())
            .unwrap_or_default();
        let is_menu = item("ItemIsMenu").and_then(|v| bool::try_from(v).ok());
        run.check(
            "a tray started after HudKata hears it, its icon HudKata's, its title HudKata",
            service.is_some()
                && title.as_deref() == Some("HudKata")
                && is_menu == Some(true)
                && icons.iter().any(|(w, h, p)| *w == 22 && *h == 22 && p.len() == 22 * 22 * 4),
            json!({ "service": service, "title": title, "icons": icons.iter().map(|i| [i.0, i.1]).collect::<Vec<_>>() }),
        );
        let rows = tray
            .as_ref()
            .ok()
            .zip(service.as_deref())
            .and_then(|(t, s)| tray_rows(t, s))
            .unwrap_or_default();
        let has = |p: &str| {
            rows.iter()
                .find(|(_, l)| l.starts_with(p))
                .map(|(id, _)| *id)
        };
        run.check(
            "its menu lists HUD 1, Settings… and Quit HudKata",
            has("1  ").is_some() && has("Settings").is_some() && has("Quit HudKata").is_some(),
            json!(rows),
        );
        let choose_row = |id: i32| {
            if let (Ok(t), Some(s)) = (tray.as_ref(), service.as_deref()) {
                let _ = t.call_method(
                    Some(s),
                    "/MenuBar",
                    Some("com.canonical.dbusmenu"),
                    "Event",
                    &(id, "clicked", zbus::zvariant::Value::from(0i32), 0u32),
                );
            }
        };
        if let Some(one) = has("1  ") {
            choose_row(one);
            let out = run.until(|r| r.hud("1")["shown"] == false);
            sleep(600);
            choose_row(one);
            let back = run.until(|r| r.hud("1")["shown"] == true);
            run.check(
                "HUD 1's row in it slides it out, and in again",
                out && back,
                run.hud("1"),
            );
        }
        drop(tray);
        sleep(400);

        // R10.1: a click on the HUD window opens HUD mode; the prefix again closes it.
        let _ = run.until(|r| r.state()["hudWindow"].is_array());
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
            let opened = run.mode(true);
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
            let closed = run.mode(false);
            run.check(
                "the prefix again closes it",
                closed,
                run.state()["modeOpen"].clone(),
            );
        }

        rolodex(&mut run, &x, &dir, w);
        full_screen(&mut run, &x, &dir, w);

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
        // R7.2: on its Settings tab, told the HUD whose window had the focus, and on it.
        let args = shown
            .and_then(|s| x.pid(s))
            .and_then(|pid| std::fs::read(format!("/proc/{pid}/cmdline")).ok())
            .map(|a| {
                a.split(|b| *b == 0)
                    .filter(|p| !p.is_empty())
                    .map(|p| String::from_utf8_lossy(p).into_owned())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let on = shows_until(&dir, |v| v["tab"] == "settings" && v["chosen"] == "1");
        run.check(
            "it opens on its Settings tab, on the HUD whose window had the focus",
            on && args.ends_with(&["settings".into(), "--hud".into(), "1".into()]),
            json!({ "args": args, "shows": shows(&dir) }),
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
        // R7.2: nothing changed, Discard is off: clicked, it does nothing; Save is Close, which closes
        // it with nothing written.
        let unchanged = shows_until(&dir, |v| v["unsaved"] == false && v["discardOn"] == false);
        let discard = shown.and_then(|s| settings_button(&x, s, 1.0));
        if let Some(at) = discard {
            click(&x, at);
        }
        // A fixed wait: the check is that the click does nothing.
        sleep(1000);
        let stayed = settings_windows(&x).len() == 1;
        let close = shown.and_then(|s| settings_button(&x, s, 0.0));
        if let Some(at) = close {
            click(&x, at);
        }
        let gone = settings_count(&x, 0);
        run.check(
            "nothing changed, Discard is off and Close closes it, nothing written",
            unchanged && stayed && gone && !dir.join("settings.json").exists() && entry.exists(),
            json!({ "unchanged": unchanged, "stayed": stayed, "closed": gone, "settings": dir.join("settings.json").exists(), "entry": entry.exists(), "shows": shows(&dir) }),
        );
        // R7.2: a change, then Discard, closes it with nothing written. The report the closed window
        // left goes first, so what's waited for is the new window's own, drawn.
        let _ = std::fs::remove_file(dir.join("settings-report.json"));
        let opened = center.is_some_and(|at| choose_settings(&x, at)) && settings_count(&x, 1);
        let window = settings_windows(&x).first().copied();
        let mut changed = false;
        // Where the click on Reduce motion went, and the window's own area then: none, if no spot
        // landed on the window by the ceiling.
        let mut clicked = None;
        if let Some(s) = window {
            let _ = shows_until(&dir, |v| v["places"]["reduceMotion"].is_array());
            if let Some(at) = control(&x, s, &dir, "reduceMotion", Some(8.0)) {
                clicked = Some((at, client_rect(&x, s)));
                click(&x, at);
            }
            // Changed, and Discard drawn on: egui judges a press by the pass before it, so one
            // that drew Discard off would lose the click.
            changed = shows_until(&dir, |v| v["unsaved"] == true && v["discardOn"] == true);
        }
        let discard = window.and_then(|s| settings_button(&x, s, 1.0));
        if let Some(at) = discard {
            click(&x, at);
        }
        let gone = settings_count(&x, 0);
        run.check(
            "a change made, Discard closes it, nothing written",
            opened && changed && gone && !dir.join("settings.json").exists(),
            json!({ "opened": opened, "clicked": clicked, "changed": changed, "closed": gone, "settings": dir.join("settings.json").exists(), "shows": shows(&dir) }),
        );
        let _ = std::fs::remove_file(dir.join("settings-report.json"));
        let opened = center.is_some_and(|at| choose_settings(&x, at)) && settings_count(&x, 1);
        let window = settings_windows(&x).first().copied();
        // R7.2: the HUDs tab: the id picker, HUD 1's piece in its color and chosen, the ids no HUD
        // has dim; its fields. Its slide set to 0 ms and to stay when the focus leaves: HUD 1 lit
        // as changed.
        let mut changed = false;
        if let Some(s) = window {
            let _ = shows_until(&dir, |v| v["places"]["tab.huds"].is_array());
            // R9.1: Reduce motion, on its Settings tab, turned on.
            let _ = shows_until(&dir, |v| v["places"]["reduceMotion"].is_array());
            if let Some(at) = control(&x, s, &dir, "reduceMotion", Some(8.0)) {
                click(&x, at);
            }
            sleep(300);
            if let Some(at) = control(&x, s, &dir, "tab.huds", None) {
                click(&x, at);
            }
            let huds_tab = shows_until(&dir, |v| {
                v["tab"] == "huds" && v["places"]["picker"].is_array()
            });
            sleep(800);
            let picture = hudkata_linux::picture::picture(&x, s).ok();
            if let Some(p) = &picture {
                let _ = p.save_png(&dir.join("settings-huds.png"));
            }
            // Beside each id's text, in its piece: 1's, HUD 1's, and 2's, no HUD's.
            let at = |c: char| {
                let r = shows(&dir)["places"]["picker"].as_array()?.clone();
                let n = |i: usize| r.get(i).and_then(Value::as_f64);
                let scale = n(2)? / ((hudkata_core::picker::RADIUS + 2.0) * 2.0);
                let (cx, cy) = (n(0)? + n(2)? / 2.0, n(1)? + n(3)? / 2.0);
                let id = hudkata_core::id::HudId::from_char(c)?;
                let p = hudkata_core::picker::layout()
                    .into_iter()
                    .find(|p| p.id == id)?;
                pixel(
                    &x,
                    s,
                    picture.as_ref()?,
                    cx + (p.at.0 - 11.0) * scale,
                    cy - p.at.1 * scale,
                )
            };
            let (one, two) = (at('1'), at('2'));
            let sum = |c: [u8; 3]| c.iter().map(|v| *v as u32).sum::<u32>();
            run.check(
                "its HUDs tab shows the id picker: HUD 1's id in its color, an id no HUD has dim",
                huds_tab
                    && one
                        .zip(two)
                        .is_some_and(|(a, b)| a[2] > a[0] && sum(a) > sum(b) + 60),
                json!({ "shows": shows(&dir), "one": one, "two": two }),
            );
            if let Some(at) = control(&x, s, &dir, "slideOut", None) {
                click(&x, at);
            }
            sleep(300);
            if let Some(at) = control(&x, s, &dir, "duration", Some(1.0)) {
                click(&x, at);
            }
            changed = shows_until(&dir, |v| v["changed"] == json!(["1"]));
        }
        // Changes made: the button is Save.
        let unsaved = shows_until(&dir, |v| v["unsaved"] == true);
        let save = window.and_then(|s| settings_button(&x, s, 0.0));
        if let Some(at) = save {
            sleep(600);
            click(&x, at);
        }
        let gone = settings_count(&x, 0);
        run.check(
            "Save writes the settings and closes it; Start at login stays on, as its box showed",
            opened && unsaved && gone && dir.join("settings.json").exists() && entry.exists(),
            json!({ "opened": opened, "unsaved": unsaved, "closed": gone, "settings": std::fs::read_to_string(dir.join("settings.json")).ok(), "entry": entry.exists() }),
        );
        // R9.1: Reduce motion turned on there, saved, and taken.
        let written = std::fs::read_to_string(dir.join("settings.json")).unwrap_or_default();
        let own = run.until(|r| r.state()["reduceMotion"]["own"] == true);
        run.check(
            "Reduce motion turned on on its Settings tab, saved, and taken",
            written.contains("\"reduceMotion\": true") && own,
            json!({ "settings": written, "reduceMotion": run.state()["reduceMotion"] }),
        );
        // R4.3, R4.7: what was changed on its HUDs tab, taken by HudKata.
        let taken = run.until(|r| r.hud("1")["durationMs"] == 0 && r.hud("1")["slideOut"] == false);
        run.check(
            "HUD 1's slide set to 0 ms and to stay when the focus leaves, saved, and taken",
            changed && taken,
            json!({ "changed": changed, "hud": run.hud("1"), "shows": shows(&dir) }),
        );
        // R4.3: at 0 ms, its id shows and hides it at once: in first, if the focus going to the
        // Settings window took it out.
        activate(&x, w);
        if run.hud("1")["shown"] == false {
            prefix(&x);
            let _ = run.mode(true);
            tap(&x, ONE);
            let _ = run.until(|r| r.hud("1")["shown"] == true);
            sleep(600);
        }
        prefix(&x);
        let _ = run.mode(true);
        tap(&x, ONE);
        let out = run.until(|r| r.hud("1")["shown"] == false);
        sleep(400);
        prefix(&x);
        let _ = run.mode(true);
        tap(&x, ONE);
        let back = run.until(|r| r.hud("1")["shown"] == true);
        let events = run.state()["events"].clone();
        let at_once = events.as_array().is_some_and(|e| {
            e.iter()
                .any(|v| v.as_str().is_some_and(|s| s.contains("at once: 0 ms")))
                && e.iter().any(|v| {
                    v.as_str().is_some_and(|s| {
                        s.contains("in from the top") && s.ends_with(", at once: 0 ms)")
                    })
                })
        });
        run.check(
            "at 0 ms, its id hides it and shows it at once",
            out && back && at_once,
            json!({ "out": out, "back": back, "events": events }),
        );
        // R2.3, R7.2: a title pattern set in Settings is taken, and kept as set by hand.
        save_settings(
            &dir,
            json!({}),
            Some(json!([{ "kind": "pattern", "id": "1", "pattern": "*.txt — KWrite" }])),
            app.id(),
        );
        let set = run.until(|r| {
            r.hud("1")["pattern"] == "*.txt — KWrite" && r.hud("1")["patternSet"] == true
        });
        run.check(
            "a title pattern saved is taken, set by hand",
            set,
            run.hud("1"),
        );
        // R4.6: at 1000 ms, its id pressed while it slides out turns it back, in from where it is
        // before reaching its end: docked, listed again, crossed off the list (R2.7). HUD mode
        // closing and opening again meanwhile is seen in X, as the user sees it.
        save_settings(
            &dir,
            json!({}),
            Some(json!([{ "kind": "duration", "id": "1", "ms": 1000 }])),
            app.id(),
        );
        let slow = run.until(|r| r.hud("1")["durationMs"] == 1000);
        let hw = spot.and_then(|s| hud_window_at(&x, s));
        let focused = activate(&x, w) && run.until(|r| r.hud("1")["shown"] == true);
        prefix(&x);
        let opened = run.mode(true);
        tap(&x, ONE);
        let closed = hw
            .zip(spot)
            .is_some_and(|(h, s)| mode_drawn(&x, h, s, false));
        prefix(&x);
        let reopened = hw
            .zip(spot)
            .is_some_and(|(h, s)| mode_drawn(&x, h, s, true));
        tap(&x, ONE);
        let reversed_at = |r: &Run| {
            r.state()["events"].as_array().and_then(|e| {
                e.iter().find_map(|v| {
                    v.as_str()?
                        .strip_prefix("HUD 1: reversed ")?
                        .split_once("% in")?
                        .0
                        .parse::<f64>()
                        .ok()
                })
            })
        };
        let reversed = run.until(|r| reversed_at(r).is_some());
        let back = run.until(|r| r.hud("1")["shown"] == true)
            && run.until(|_| frame(&x, w).is_some_and(|f| f.x < sw && f.y.abs() < 2.0));
        let at = reversed_at(&run);
        let listed = !x.states(w).contains(&x.atoms._NET_WM_STATE_SKIP_TASKBAR);
        let written = std::fs::read_to_string(&list).ok();
        let crossed = written
            .as_deref()
            .and_then(|t| serde_json::from_str::<Value>(t).ok())
            .is_some_and(|v| v.as_array().is_some_and(|a| a.is_empty()));
        run.check(
            "its id pressed while it slides out brings it back in from where it is, before its end",
            slow && focused
                && opened
                && closed
                && reopened
                && reversed
                && back
                && at.is_some_and(|p| p > 0.0)
                && listed
                && crossed,
            json!({ "slow": slow, "focused": focused, "opened": opened, "closed": closed, "reopened": reopened, "at": at, "hud": run.hud("1"), "frame": format!("{:?}", frame(&x, w)), "listed": listed, "list": written, "events": run.state()["events"] }),
        );
        // Back to a slide of 200 ms, and sliding out when the focus leaves, for what follows.
        save_settings(
            &dir,
            json!({}),
            Some(json!([
                { "kind": "duration", "id": "1", "ms": 200 },
                { "kind": "slideOut", "id": "1", "on": true }
            ])),
            app.id(),
        );
        let _ = run.until(|r| r.hud("1")["durationMs"] == 200 && r.hud("1")["slideOut"] == true);

        reduced_motion(&mut run, &x, &dir, w, app.id());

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
        let alt = run.mode(true);
        double(&x, ALT_L);
        let _ = run.mode(false);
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
        let _ = run.prefix_is("Some(Once(ScrollLock))");
        tap(&x, SCROLL_LOCK);
        let opened = run.mode(true);
        tap(&x, SCROLL_LOCK);
        let closed = run.mode(false);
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
        let _ = run.prefix_is("Some(Twice(Ctrl, Either))");
        prefix(&x);
        let back = run.mode(true);
        prefix(&x);
        let _ = run.mode(false);
        run.check("Ctrl, Ctrl is the prefix again", back, json!(null));

        // R3.6: the right side set, the right Ctrl's taps are the prefix, and the left's aren't.
        save_settings(
            &dir,
            json!({ "prefix": "ctrl", "prefixSide": "right" }),
            None,
            app.id(),
        );
        let right_set = run.prefix_is("Some(Twice(Ctrl, Right))");
        double(&x, CONTROL_L);
        sleep(800);
        let left_not = run.state()["modeOpen"] == false;
        double(&x, CONTROL_R);
        let right = run.mode(true);
        double(&x, CONTROL_R);
        let _ = run.mode(false);
        run.check(
            "the right side set, the right Ctrl's taps are the prefix and the left's aren't",
            right_set && left_not && right,
            json!({ "set": right_set, "leftNot": left_not, "right": right }),
        );
        save_settings(&dir, json!({ "prefix": "ctrl" }), None, app.id());
        let _ = run.prefix_is("Some(Twice(Ctrl, Either))");

        // R5.5: HUD 1 set to slide by a still picture, as the Settings window asks: taken, its id
        // slides it out and back in, its picture in the overlay, never at once; then the best
        // again, a live picture, or a still where its window is withdrawn (R5.2).
        let way = |r: &Run, set: Value, slides: &str| {
            save_settings(
                &dir,
                json!({ "prefix": "ctrl" }),
                Some(json!([{ "kind": "way", "id": "1", "way": set }])),
                app.id(),
            );
            r.until(|r| r.hud("1")["way"] == slides)
        };
        let still_set = way(&run, json!("still"), "still");
        activate(&x, w);
        if run.hud("1")["shown"] == false {
            prefix(&x);
            let _ = run.mode(true);
            tap(&x, ONE);
            let _ = run.until(|r| r.hud("1")["state"] == "shown");
            sleep(600);
        }
        prefix(&x);
        let _ = run.mode(true);
        tap(&x, ONE);
        let went = run.until(|r| r.hud("1")["state"] == "hidden");
        sleep(400);
        prefix(&x);
        let _ = run.mode(true);
        tap(&x, ONE);
        let came = run.until(|r| r.hud("1")["state"] == "shown");
        let events = run.state()["events"].clone();
        // HUD 1's notes since it was set to slide by a still.
        let all: Vec<&str> = events
            .as_array()
            .map(|e| e.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let since = all
            .iter()
            .rposition(|n| *n == "HUD 1: slides by a still picture")
            .map_or(all.len(), |i| i + 1);
        let notes: Vec<&str> = all[since..]
            .iter()
            .copied()
            .filter(|n| n.starts_with("HUD 1: "))
            .collect();
        let slid = notes.iter().any(|n| n.contains("sliding out of the"))
            && !notes.iter().any(|n| n.contains("at once"));
        // The best: a live picture; or a still, where the session withdraws a parked window, which
        // has no live picture (R5.2, A4.1), as HUD 1's was as it went just now.
        let withdraws = run.hud("1")["away"] == "Withdrawn";
        let best = if withdraws { "still" } else { "live" };
        let live_set = way(&run, Value::Null, best);
        run.check(
            "set to slide by a still picture, its id slides it out and in by one, never at once",
            still_set && went && came && slid && live_set,
            json!({ "set": still_set, "went": went, "came": came, "notes": notes, "best": best, "set back": live_set }),
        );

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
        activate(&x, w);
        prefix(&x);
        let _ = run.mode(true);
        tap(&x, ONE);
        let out = run.until(|r| out_of_sight(r, &x, w));
        // A desktop's panel along the bottom, mapped after HudKata: the work area ends above it, and
        // the HUD window stays over it.
        let panel = bottom_panel(&x, 60);
        sleep(600);
        let hud_window = spot.and_then(|s| hud_window_at(&x, s));
        let over = hud_window.zip(panel).is_some_and(|(h, p)| {
            stacked(&x, h)
                .zip(stacked(&x, p))
                .is_some_and(|(h, p)| h > p)
        });
        run.check(
            "a panel mapped after HudKata leaves the HUD window over it",
            over,
            json!({ "hud": hud_window.and_then(|h| stacked(&x, h)), "panel": panel.and_then(|p| stacked(&x, p)) }),
        );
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
        // R7.3, A4.1: parked, moved back; withdrawn, mapped back.
        let visible = run.until(|_| in_view(&x, w));
        run.check(
            "Quit HudKata in its menu brings its window back into view",
            out && ended && visible,
            json!({ "ended": ended, "frame": format!("{:?}", frame(&x, w)), "managed": hudkata_linux::withdraw::managed(&x, w) }),
        );
        if !ended {
            let _ = app.kill();
        }

        // R7.3: so does SIGTERM, as logging out sends.
        let mut again = start(&dir, &report, 1);
        let _ = std::fs::remove_file(&report);
        let up = run.until(|r| r.state()["hudWindow"].is_array());
        sleep(600);
        // Taken back out of sight as it starts (R2.8); if shown, its id slides it out.
        if run.hud("1")["shown"] == true {
            activate(&x, w);
            prefix(&x);
            let _ = run.mode(true);
            tap(&x, ONE);
        }
        let out = run.until(|r| out_of_sight(r, &x, w));
        terminate(again.id());
        let ended = ends(&mut again);
        let visible = run.until(|_| in_view(&x, w));
        run.check(
            "SIGTERM, as at logout, brings its window back into view",
            up && out && ended && visible,
            json!({ "ended": ended, "frame": format!("{:?}", frame(&x, w)), "managed": hudkata_linux::withdraw::managed(&x, w) }),
        );
        if !ended {
            let _ = again.kill();
        }

        // R2.7, R2.8, A4.1: started again, HUD 1 takes KWrite's window out of sight, written down
        // first; killed with SIGKILL, a parked window stays out of sight, and a withdrawn one the X
        // server maps back at once (HudKata's save-set), where it showed; the list holds it either
        // way, for the next start to cross off.
        let listed = |number: Window| {
            std::fs::read_to_string(&list)
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                .and_then(|v| v.as_array().cloned())
                .is_some_and(|a| a.iter().any(|e| e["windowNumber"] == number))
        };
        let _ = std::fs::remove_file(&report);
        let mut third = start(&dir, &report, 2);
        let out = run.until(|r| r.hud("1")["bound"] == true && r.hud("1")["shown"] == false)
            && run.until(|r| out_of_sight(r, &x, w));
        let withdrawn = run.hud("1")["away"] == "Withdrawn";
        let written = listed(w);
        kill_hard(third.id());
        let ended = ends(&mut third);
        let after = if withdrawn {
            run.until(|_| in_view(&x, w))
        } else {
            // A fixed wait, as nothing is to happen: it stays out of sight.
            sleep(600);
            frame(&x, w).is_some_and(past)
        };
        let still = after && listed(w);
        run.check(
            "HUD 1 out of sight, written down; HudKata killed (SIGKILL), it stays out of sight, or, withdrawn, the X server maps it back; written down still",
            out && written && ended && still,
            json!({ "out": out, "withdrawn": withdrawn, "written": written, "ended": ended, "frame": format!("{:?}", frame(&x, w)), "managed": hudkata_linux::withdraw::managed(&x, w), "list": std::fs::read_to_string(&list).ok() }),
        );
        if !ended {
            let _ = third.kill();
        }

        // R2.7: started again, KWrite's window is brought back into view first; then HUD 1 takes it
        // back out of sight, as after any restart (R2.8), written down again.
        let _ = std::fs::remove_file(&report);
        let mut fourth = start(&dir, &report, 3);
        let taken = run.until(|r| r.hud("1")["bound"] == true && r.hud("1")["shown"] == false);
        let events: Vec<String> = run.state()["events"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|e| e.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        let back = events.iter().position(|e| e.contains("back into view"));
        let hud = events
            .iter()
            .position(|e| e.starts_with("HUD 1 as HudKata starts"));
        run.check(
            "started again, it brings KWrite's window back first, then HUD 1 takes it out of sight",
            taken && back.is_some() && back < hud && listed(w),
            json!({ "taken": taken, "events": events, "list": std::fs::read_to_string(&list).ok() }),
        );

        // R2.7: killed again, its HUDs' file gone too: the list alone brings KWrite's window back into
        // view, in the taskbar again, and is left empty.
        kill_hard(fourth.id());
        let ended = ends(&mut fourth);
        if !ended {
            let _ = fourth.kill();
        }
        let _ = std::fs::remove_file(dir.join("kept.json"));
        let _ = std::fs::remove_file(&report);
        let mut fifth = start(&dir, &report, 4);
        let up = run.until(|r| r.state()["hudWindow"].is_array());
        let visible =
            run.until(|_| in_view(&x, w) && !x.states(w).contains(&a._NET_WM_STATE_SKIP_TASKBAR));
        let emptied = run.until(|_| {
            std::fs::read_to_string(&list)
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                .is_some_and(|v| v.as_array().is_some_and(|a| a.is_empty()))
        });
        run.check(
            "killed again, its HUDs gone too: started again, KWrite's window is back in view, in the taskbar, the list empty",
            ended && up && visible && emptied,
            json!({ "ended": ended, "frame": format!("{:?}", frame(&x, w)), "states": x.states(w), "list": std::fs::read_to_string(&list).ok() }),
        );
        terminate(fifth.id());
        if !ends(&mut fifth) {
            let _ = fifth.kill();
        }

        // R2.4: a launcher for KWrite, set up by a saved request (as Settings saves one); KWrite
        // closed; the launcher's id starts KWrite, from its desktop entry, and slides its window in,
        // docked at the top. HUD 1 went with the HUDs' file above, so KWrite's window is only closed.
        let _ = std::fs::remove_file(&report);
        let mut sixth = start(&dir, &report, 5);
        let up = run.until(|r| r.state()["hudWindow"].is_array());
        let first_kwrite = kwrite.id();
        kwrite.end();
        let lost = run.until(|_| frame(&x, w).is_none());
        save_settings(
            &dir,
            json!({}),
            Some(json!([{
                "kind": "launcher",
                "id": "2",
                "app": "org.kde.kwrite.desktop",
                "name": "KWrite"
            }])),
            sixth.id(),
        );
        let made = run.until(|r| {
            r.hud("2")["bound"] == false
                && r.hud("2")["startApp"] == true
                && r.hud("2")["app"] == "org.kde.kwrite.desktop"
        });
        run.check(
            "a launcher for KWrite, saved, is a HUD with no window that starts its app",
            up && lost && made,
            json!({ "up": up, "lost": lost, "hud2": run.hud("2") }),
        );
        let running_before = x
            .clients()
            .into_iter()
            .any(|c| x.title(c).contains("KWrite"));
        prefix(&x);
        let _ = run.mode(true);
        tap(&x, TWO);
        let bound = run.until(|r| r.hud("2")["bound"] == true && r.hud("2")["shown"] == true);
        let started = x.clients().into_iter().find(|c| {
            x.title(*c).contains("KWrite") && x.pid(*c).is_some_and(|p| p != first_kwrite)
        });
        let docked = run.until(|_| {
            started
                .and_then(|w| frame(&x, w))
                .is_some_and(|f| f.y.abs() < 2.0 && f.x >= 0.0 && f.x < sw)
        });
        let events = run.state()["events"].clone();
        let said_started = events.as_array().is_some_and(|e| {
            e.iter().any(|v| {
                v.as_str()
                    .is_some_and(|s| s == "HUD 2: its app, org.kde.kwrite.desktop, started")
            })
        });
        run.check(
            "its id starts KWrite and slides its window in, docked at the top",
            !running_before && bound && started.is_some() && docked && said_started,
            json!({
                "hud": run.hud("2"),
                "frame": format!("{:?}", started.and_then(|w| frame(&x, w))),
                "events": events,
            }),
        );
        let second_kwrite = started.and_then(|w| x.pid(w));
        terminate(sixth.id());
        if !ends(&mut sixth) {
            let _ = sixth.kill();
        }
        // The KWrite HudKata started, by its process id.
        if let Some(pid) = second_kwrite {
            terminate(pid);
        }

        let mut errors = String::new();
        for n in 0..6 {
            errors +=
                &std::fs::read_to_string(dir.join(format!("hudkata-{n}.err"))).unwrap_or_default();
        }
        run.check(
            "HudKata never panicked",
            !errors.contains("panicked"),
            json!(errors.lines().last()),
        );
        drop(kwrite);
        let code = run.finish();
        let out = serde_json::to_string_pretty(&Value::Object(run.seen)).unwrap_or_default();
        let _ = std::fs::write(dir.join("linux-huds.json"), out);
        code
    }

    /// Shift+TAB, as a keyboard would: Shift held while TAB is tapped.
    /// A picture in HudKata's overlay: where it is (the screen's pixels), and its alpha at its middle
    /// (a painted picture's, 32-bit; none for one in the window's own depth).
    type Seen = (hudkata_core::geometry::Rect, Option<u8>);

    /// The picture HudKata's overlay shows now, if it shows one: the overlay is an override-redirect,
    /// 32-bit window over the whole screen, mapped, its picture a child window. `known`, the overlay
    /// found before, looked at first.
    fn overlay_picture(x: &X, known: &mut Option<Window>) -> Option<Seen> {
        use x11rb::protocol::xproto::{ConnectionExt as _, ImageFormat, MapState};
        let is_overlay = |w: Window| {
            let a = x.conn.get_window_attributes(w).ok()?.reply().ok()?;
            let g = x.conn.get_geometry(w).ok()?.reply().ok()?;
            (a.override_redirect
                && g.depth == 32
                && (g.width, g.height) == x.size
                && (g.x, g.y) == (0, 0))
                .then_some(a.map_state == MapState::VIEWABLE)
        };
        if known.is_none() {
            let tree = x.conn.query_tree(x.root).ok()?.reply().ok()?;
            for w in tree.children {
                if is_overlay(w).is_some()
                    && x.conn
                        .query_tree(w)
                        .ok()
                        .and_then(|t| t.reply().ok())
                        .is_some_and(|t| !t.children.is_empty())
                {
                    *known = Some(w);
                    break;
                }
            }
        }
        let overlay = (*known)?;
        if is_overlay(overlay) != Some(true) {
            return None;
        }
        let kids = x.conn.query_tree(overlay).ok()?.reply().ok()?;
        for c in kids.children {
            let a = x.conn.get_window_attributes(c).ok()?.reply().ok()?;
            if a.map_state != MapState::VIEWABLE {
                continue;
            }
            let g = x.conn.get_geometry(c).ok()?.reply().ok()?;
            let alpha = (g.depth == 32)
                .then(|| {
                    x.conn
                        .get_image(
                            ImageFormat::Z_PIXMAP,
                            c,
                            (g.width / 2) as i16,
                            (g.height / 2) as i16,
                            1,
                            1,
                            !0,
                        )
                        .ok()?
                        .reply()
                        .ok()?
                        .data
                        .get(3)
                        .copied()
                })
                .flatten();
            let r = hudkata_core::geometry::Rect::new(
                g.x as f64,
                g.y as f64,
                g.width as f64,
                g.height as f64,
            );
            return Some((r, alpha));
        }
        None
    }

    /// Watches the overlay from a connection of its own, as fast as it can ask, until `stop`: each
    /// picture seen in it.
    fn watch_overlay(
        stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) -> std::thread::JoinHandle<Vec<Seen>> {
        std::thread::spawn(move || {
            let Ok(x) = X::connect() else {
                return Vec::new();
            };
            let mut known = None;
            let mut seen = Vec::new();
            let end = Instant::now() + Duration::from_secs(30);
            while !stop.load(std::sync::atomic::Ordering::SeqCst) && Instant::now() < end {
                if let Some(s) = overlay_picture(&x, &mut known) {
                    seen.push(s);
                }
            }
            seen
        })
    }

    /// HUD 1 out by its id and back, the overlay watched meanwhile: whether it went and came back
    /// docked at the top, its shown frame, each picture seen, and the events it said.
    fn out_and_in(
        run: &Run,
        x: &X,
        w: Window,
    ) -> (bool, Option<hudkata_core::geometry::Rect>, Vec<Seen>, Value) {
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let watching = watch_overlay(stop.clone());
        sleep(100);
        activate(x, w);
        // In first, if the focus leaving took it out.
        if run.hud("1")["shown"] == false {
            prefix(x);
            let _ = run.mode(true);
            tap(x, ONE);
            let _ = run.until(|r| r.hud("1")["shown"] == true);
            sleep(600);
            activate(x, w);
        }
        let shown = frame(x, w);
        prefix(x);
        let opened = run.mode(true);
        tap(x, ONE);
        let out = run.until(|r| r.hud("1")["shown"] == false);
        sleep(600);
        prefix(x);
        let reopened = run.mode(true);
        tap(x, ONE);
        let back = run.until(|r| r.hud("1")["shown"] == true)
            && run.until(|_| frame(x, w).is_some_and(|f| f.y.abs() < 2.0));
        sleep(300);
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        let seen = watching.join().unwrap_or_default();
        (
            opened && out && reopened && back,
            shown,
            seen,
            run.state()["events"].clone(),
        )
    }

    /// HUD 1 out by its id, a fade, then its id again while it fades: whether it turned back and came
    /// in where it was, its shown frame, the alpha it turned back at (in percent), and the events.
    fn flip_mid_fade(
        run: &Run,
        x: &X,
        w: Window,
    ) -> (
        bool,
        Option<hudkata_core::geometry::Rect>,
        Option<f64>,
        Value,
    ) {
        activate(x, w);
        // In first, if the focus leaving took it out.
        if run.hud("1")["shown"] == false {
            prefix(x);
            let _ = run.mode(true);
            tap(x, ONE);
            let _ = run.until(|r| r.hud("1")["state"] == "shown");
            sleep(600);
            activate(x, w);
        }
        let shown = frame(x, w);
        prefix(x);
        let opened = run.mode(true);
        tap(x, ONE);
        let going = run.until(|r| {
            r.hud("1")["state"]
                .as_str()
                .is_some_and(|s| s.starts_with("out "))
        });
        prefix(x);
        let reopened = run.mode(true);
        tap(x, ONE);
        let flipped_at = |r: &Run| {
            r.state()["events"].as_array().and_then(|e| {
                e.iter().find_map(|v| {
                    let s = v.as_str()?.strip_suffix(", fading")?;
                    s.strip_prefix("HUD 1: reversed ")?
                        .split_once("% in: in again")?
                        .0
                        .parse::<f64>()
                        .ok()
                })
            })
        };
        let flipped = run.until(|r| flipped_at(r).is_some());
        let back = run.until(|r| r.hud("1")["state"] == "shown")
            && run.until(|_| {
                frame(x, w)
                    .zip(shown)
                    .is_some_and(|(f, s)| (f.x - s.x).abs() < 2.0 && (f.y - s.y).abs() < 2.0)
            });
        (
            opened && going && reopened && flipped && back,
            shown,
            flipped_at(run),
            run.state()["events"].clone(),
        )
    }

    /// Whether `events` say HUD 1 last went out and last came in faded where it is.
    fn faded_both_ways(events: &Value) -> bool {
        let last = |how: &str| {
            events.as_array().and_then(|e| {
                e.iter().rev().find_map(|n| {
                    n.as_str()
                        .filter(|n| n.starts_with("HUD 1: ") && n.contains(how))
                        .map(|n| n.contains("faded where it is: reduced motion"))
                })
            })
        };
        last("out of the") == Some(true) && last("in from the") == Some(true)
    }

    /// R9.1: reduced motion, by HudKata's own switch and then by KDE's animation speed at Instant
    /// (`kdeglobals` in its config folder, as KDE's System Settings writes it): HUD 1 fades out and
    /// in where it is, its picture only ever over its shown frame, and fading (an alpha between
    /// clear and whole seen); each turned off, HudKata takes it.
    fn reduced_motion(run: &mut Run, x: &X, dir: &Path, w: Window, pid: u32) {
        let still = |seen: &[Seen], shown: Option<hudkata_core::geometry::Rect>| {
            shown.is_some_and(|f| {
                !seen.is_empty()
                    && seen.iter().all(|(r, _)| {
                        (r.x - f.x).abs() < 2.0
                            && (r.y - f.y).abs() < 2.0
                            && (r.w - f.w).abs() < 2.0
                            && (r.h - f.h).abs() < 2.0
                    })
            })
        };
        let fading = |seen: &[Seen]| {
            seen.iter()
                .any(|(_, a)| a.is_some_and(|a| a > 8 && a < 247))
        };
        let brief = |seen: &[Seen]| {
            let mut v: Vec<Value> = seen
                .iter()
                .map(|(r, a)| json!([r.x, r.y, r.w, r.h, a]))
                .collect();
            v.dedup();
            v
        };
        save_settings(dir, json!({ "reduceMotion": true }), None, pid);
        let own = run.until(|r| r.state()["reduceMotion"]["own"] == true);
        let (went, shown, seen, events) = out_and_in(run, x, w);
        run.check(
            "with Reduce motion on, its id fades it out and in where it is, never moving across the screen",
            own && went && still(&seen, shown) && fading(&seen) && faded_both_ways(&events),
            json!({ "own": own, "went": went, "shown": format!("{shown:?}"), "seen": brief(&seen), "events": events }),
        );
        // R4.6, R9.1: its id pressed again while it fades out (a second long here,
        // HUDKATA_TEST_FADE_MS) turns it back in from the alpha it has, in the share of the fade's
        // time the alpha left is, where it was.
        let (flipped, shown, at, events) = flip_mid_fade(run, x, w);
        run.check(
            "its id pressed while it fades out turns it back in from the alpha it has, where it was",
            flipped && at.is_some_and(|p| p > 0.0 && p < 100.0),
            json!({ "flipped": flipped, "at": at, "shown": format!("{shown:?}"), "frame": format!("{:?}", frame(x, w)), "hud": run.hud("1"), "events": events }),
        );
        save_settings(dir, json!({}), None, pid);
        let off = run.until(|r| r.state()["reduceMotion"]["reduced"] == false);
        // KDE's animation speed at Instant, as its System Settings saves it.
        let kdeglobals = dir.join("config/kdeglobals");
        let _ = std::fs::create_dir_all(dir.join("config"));
        let _ = std::fs::write(
            &kdeglobals,
            "[General]\nColorScheme=BreezeLight\n\n[KDE]\nAnimationDurationFactor=0\n",
        );
        let system = run.until(|r| {
            r.state()["reduceMotion"]["system"] == true && r.state()["reduceMotion"]["own"] == false
        });
        let (went, shown, seen, events) = out_and_in(run, x, w);
        run.check(
            "with KDE's animations at Instant, its id fades it too, where it is",
            off && system && went && still(&seen, shown) && fading(&seen) && faded_both_ways(&events),
            json!({ "off": off, "system": system, "went": went, "shown": format!("{shown:?}"), "seen": brief(&seen), "events": events }),
        );
        let _ = std::fs::write(&kdeglobals, "[KDE]\nAnimationDurationFactor=1\n");
        let normal = run.until(|r| r.state()["reduceMotion"]["reduced"] == false);
        run.check(
            "KDE's animations back at their speed: HudKata takes it",
            normal,
            run.state()["reduceMotion"].clone(),
        );
        let _ = std::fs::remove_file(&kdeglobals);
    }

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
    /// roll it; Enter slides in the HUD selected; Esc, and a click outside the cards, close it; with
    /// HUD 2's window focused, TAB opens on HUD 2's card; a click on a card chooses it. Then HUD 2 is
    /// given back, and HUD 1 is in view again, as before.
    fn rolodex(run: &mut Run, x: &X, dir: &Path, w: Window) {
        use hudkata_core::rolodex::Stage;
        let note = dir.join("second.txt");
        std::fs::write(&note, "A second HudKata test window.\n").expect("the second note");
        let before = x.clients();
        let mut second = KWrite::start(
            Command::new("kwrite")
                .arg(&note)
                .stdout(Stdio::null())
                .stderr(Stdio::null()),
            "a second KWrite starts",
        );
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
        let Some(w2) = w2 else { return };
        let _ = x.move_to(w2, 500, 400);
        sleep(300);
        activate(x, w2);
        prefix(x);
        let _ = run.mode(true);
        tap(x, DOWN);
        let bound = run.until(|r| r.hud("2")["bound"] == true && r.hud("2")["edge"] == "bottom");
        let _ = run.until(|r| r.state()["picking"] == "2");
        tap(x, RETURN);
        let _ = run.until(|r| r.state()["picking"].is_null());
        sleep(600);
        activate(x, w2);
        prefix(x);
        let _ = run.mode(true);
        tap(x, TWO);
        let out = run.until(|r| r.hud("2")["shown"] == false);
        run.check(
            "↓ binds a second KWrite as HUD 2, and its id slides it out",
            bound && out,
            run.hud("2"),
        );

        sleep(600);
        prefix(x);
        let _ = run.mode(true);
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
        let _ = run.mode(true);
        tap(x, TAB);
        let open = run.until(|r| !r.state()["rolodex"].is_null());
        tap(x, ESCAPE);
        let esc = run.until(|r| r.state()["rolodex"].is_null());
        sleep(400);
        prefix(x);
        let _ = run.mode(true);
        tap(x, TAB);
        let again = run.until(|r| !r.state()["rolodex"].is_null());
        click(x, (20.0, x.size.1 as f64 / 2.0));
        let outside = run.until(|r| r.state()["rolodex"].is_null());
        run.check(
            "Esc closes it, and so does a click outside the cards, nothing slid",
            open && esc && again && outside && run.hud("2")["shown"] == true,
            json!({ "hud": run.hud("2"), "rolodex": rolodex_state(run) }),
        );

        // With HUD 2's window focused, TAB opens on HUD 2's card (R10.7); ↓ brings HUD 1's to the
        // front, and a click on HUD 2's card, behind it, where its top left shows past it.
        sleep(400);
        activate(x, w2);
        prefix(x);
        let _ = run.mode(true);
        tap(x, TAB);
        let focused = run.until(|r| rolodex_state(r)["selected"] == "2");
        run.check(
            "with HUD 2's window focused, TAB opens the rolodex on HUD 2's card",
            focused,
            rolodex_state(run),
        );
        tap(x, DOWN);
        let _ = run.until(|r| rolodex_state(r)["selected"] == "1");
        sleep(400);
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
        let _ = run.mode(true);
        tap(x, TWO);
        let _ = run.until(|r| r.hud("2")["shown"] == true);
        sleep(600);
        prefix(x);
        let _ = run.mode(true);
        tap(x, BACKSPACE);
        let gone = run.until(|r| r.hud("2").is_null());
        second.end();
        sleep(400);
        if run.hud("1")["shown"] == false {
            prefix(x);
            let _ = run.mode(true);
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

    /// Where `w` is in KWin's stacking (`_NET_CLIENT_LIST_STACKING`), bottom first.
    fn managed(x: &X, w: Window) -> Option<usize> {
        x.stacking().iter().position(|c| *c == w)
    }

    /// The color the screen shows at `at`, as the compositor drew it: red, green, blue.
    fn on_screen(x: &X, at: (f64, f64)) -> Option<[u8; 3]> {
        use x11rb::protocol::xproto::{ConnectionExt as _, ImageFormat};
        let r = x
            .conn
            .get_image(
                ImageFormat::Z_PIXMAP,
                x.root,
                at.0 as i16,
                at.1 as i16,
                1,
                1,
                !0,
            )
            .ok()?
            .reply()
            .ok()?;
        let b = r.data.get(..3)?;
        Some([b[2], b[1], b[0]])
    }

    /// R6.4: with HUD 1 out of sight, a second KWrite in full screen, filling the display with the
    /// focus: the prefix shows the HUD window and HUD mode over it; HUD 1's id slides HUD 1 in over
    /// it, with the focus, stacked over it, which stays in full screen; again, HUD 1 slides out and
    /// the focus goes back to it, over everything again, still in full screen. Then it's closed, and
    /// HUD 1 is in view again, as before.
    fn full_screen(run: &mut Run, x: &X, dir: &Path, w: Window) {
        sleep(600);
        activate(x, w);
        prefix(x);
        let _ = run.mode(true);
        tap(x, ONE);
        let out = run.until(|r| r.hud("1")["shown"] == false);
        let note = dir.join("full-screen.txt");
        std::fs::write(&note, "A HudKata test window, in full screen.\n").expect("its note");
        let before = x.clients();
        // Its settings its own: KWrite writes down its size as it changes, and the KWrites after it
        // would open filling the display.
        let config = dir.join("full-screen-config");
        let _ = std::fs::remove_dir_all(&config);
        let mut app = KWrite::start(
            Command::new("kwrite")
                .arg(&note)
                .env("XDG_CONFIG_HOME", &config)
                .stdout(Stdio::null())
                .stderr(Stdio::null()),
            "a KWrite to put in full screen starts",
        );
        let fs = {
            let end = Instant::now() + CEILING;
            let mut found = None;
            while Instant::now() < end && found.is_none() {
                found = x.clients().into_iter().find(|c| !before.contains(c));
                sleep(50);
            }
            found
        };
        let Some(fs) = fs else {
            run.check("a KWrite to put in full screen", false, json!(null));
            return;
        };
        let display = hudkata_core::geometry::Rect::new(0.0, 0.0, x.size.0 as f64, x.size.1 as f64);
        activate(x, fs);
        let _ = x.set_full_screen(fs, true);
        let filled = run.until(|_| {
            x.full_screen(fs) && frame(x, fs) == Some(display) && x.active() == Some(fs)
        });
        run.check(
            "HUD 1 out, a KWrite in full screen fills the display, with the focus",
            out && filled,
            json!({ "hud": run.hud("1"), "frame": format!("{:?}", frame(x, fs)), "fullScreen": x.full_screen(fs), "active": x.active() }),
        );

        // The HUD window and HUD mode, over it.
        let spot = run.state()["hudWindow"].as_array().and_then(|a| {
            Some((
                a.first()?.as_f64()?,
                a.get(1)?.as_f64()?,
                a.get(2)?.as_f64()?,
                a.get(3)?.as_f64()?,
            ))
        });
        let hud_window = spot.and_then(|s| hud_window_at(x, s));
        let over = |x: &X| {
            hud_window
                .and_then(|h| stacked(x, h))
                .zip(stacked(x, fs))
                .is_some_and(|(h, f)| h > f)
        };
        // Its tab, dark, where the app in full screen shows light.
        let tab = spot.map(|(hx, hy, _, _)| (hx + 32.0, hy + 90.0));
        let dark = |x: &X| tab.and_then(|t| on_screen(x, t)).is_some_and(|c| c[0] < 60);
        // Waited for: HudKata raises its windows as it hears the window manager restack the app in
        // full screen over them, a moment after (Marco, #136's run 53129095415).
        let shows = run.until(|_| over(x) && dark(x));
        run.check(
            "the HUD window shows over it",
            shows,
            json!({ "hudWindow": hud_window.and_then(|h| stacked(x, h)), "it": stacked(x, fs), "screen": tab.and_then(|t| on_screen(x, t)), "stacking": root_stacking(x, hud_window) }),
        );
        prefix(x);
        let opened = run.mode(true);
        run.check(
            "the prefix opens HUD mode over it",
            opened && run.until(|_| over(x)),
            json!({ "modeOpen": run.state()["modeOpen"], "hudWindow": hud_window.and_then(|h| stacked(x, h)), "it": stacked(x, fs) }),
        );

        // HUD 1 in over it, and out.
        tap(x, ONE);
        let shown = run.until(|r| r.hud("1")["shown"] == true)
            && run.until(|_| {
                x.active() == Some(w)
                    && managed(x, w)
                        .zip(managed(x, fs))
                        .is_some_and(|(h, f)| h > f)
            });
        let docked = frame(x, w).is_some_and(|f| f.y.abs() < 2.0 && f.x < x.size.0 as f64);
        run.check(
            "HUD 1's id slides it in over the app in full screen, with the focus, stacked over it",
            shown
                && docked
                && run.hud("1")["overFullScreen"] == true
                && x.full_screen(fs)
                && frame(x, fs) == Some(display),
            json!({ "hud": run.hud("1"), "active": x.active(), "it": managed(x, w), "fullScreen": managed(x, fs), "inFullScreen": x.full_screen(fs), "frame": format!("{:?}", frame(x, w)) }),
        );
        sleep(600);
        prefix(x);
        let _ = run.mode(true);
        tap(x, ONE);
        let gone = run.until(|r| r.hud("1")["shown"] == false)
            && run.until(|_| {
                x.active() == Some(fs)
                    && managed(x, fs) == Some(x.stacking().len().saturating_sub(1))
            });
        run.check(
            "again, HUD 1 slides out, the app in full screen given the focus back, over everything, as it was",
            gone
                && run.hud("1")["overFullScreen"] == false
                && x.full_screen(fs)
                && frame(x, fs) == Some(display),
            json!({ "hud": run.hud("1"), "active": x.active(), "it": managed(x, fs), "of": x.stacking().len(), "inFullScreen": x.full_screen(fs), "frame": format!("{:?}", frame(x, fs)) }),
        );

        app.end();
        let _ = run.until(|_| !x.clients().contains(&fs));
        sleep(400);
        prefix(x);
        let _ = run.mode(true);
        tap(x, ONE);
        let _ = run.until(|r| r.hud("1")["shown"] == true);
        let _ = x.activate(w);
        sleep(600);
        run.check(
            "the app in full screen closed, HUD 1 in view again",
            run.hud("1")["shown"] == true,
            run.hud("1"),
        );
    }

    /// Ends `pid` at once, as a crash would (SIGKILL): it brings nothing back.
    /// A VNC viewer's connection to Xvnc (RFB 3.8, no security, on the loopback), which lays out
    /// Xvnc's screens as TigerVNC's viewer does when its window spans two monitors (SetDesktopSize,
    /// RFB's ExtendedDesktopSize): Xvnc makes each screen an output of its own, with a CRTC, as a
    /// desktop's displays are, and RandR tells every client (#128). Kept open while the test runs.
    struct Viewer(std::net::TcpStream);

    impl Viewer {
        /// Connects to the Xvnc of `$DISPLAY`, on port 5900 and the display's number.
        fn connect() -> Result<Self, String> {
            use std::io::{Read as _, Write as _};
            fn e(what: &'static str) -> impl Fn(std::io::Error) -> String {
                move |err| format!("{what}: {err}")
            }
            let display = std::env::var("DISPLAY").unwrap_or_default();
            let n: u16 = display
                .trim_start_matches(':')
                .split('.')
                .next()
                .and_then(|d| d.parse().ok())
                .ok_or_else(|| format!("no display number in {display:?}"))?;
            let mut s =
                std::net::TcpStream::connect(("127.0.0.1", 5900 + n)).map_err(e("connecting"))?;
            s.set_read_timeout(Some(CEILING)).map_err(e("a timeout"))?;
            let mut version = [0u8; 12];
            s.read_exact(&mut version).map_err(e("its version"))?;
            s.write_all(b"RFB 003.008\n").map_err(e("our version"))?;
            let mut count = [0u8; 1];
            s.read_exact(&mut count).map_err(e("its security types"))?;
            let mut types = vec![0u8; usize::from(count[0])];
            s.read_exact(&mut types).map_err(e("its security types"))?;
            if !types.contains(&1) {
                return Err(format!("no security type None among {types:?}"));
            }
            s.write_all(&[1]).map_err(e("None"))?;
            let mut result = [0u8; 4];
            s.read_exact(&mut result)
                .map_err(e("the security result"))?;
            if result != [0; 4] {
                return Err(format!("the security result: {result:?}"));
            }
            // Shared, as other viewers may be.
            s.write_all(&[1]).map_err(e("ClientInit"))?;
            let mut init = [0u8; 24];
            s.read_exact(&mut init).map_err(e("ServerInit"))?;
            let len = u32::from_be_bytes([init[20], init[21], init[22], init[23]]);
            let mut name = vec![0u8; len as usize];
            s.read_exact(&mut name).map_err(e("its name"))?;
            // Raw, ExtendedDesktopSize (-308) and DesktopSize (-223): a viewer that lays out screens.
            let mut m = vec![2, 0];
            m.extend(3u16.to_be_bytes());
            for enc in [0i32, -308, -223] {
                m.extend(enc.to_be_bytes());
            }
            s.write_all(&m).map_err(e("SetEncodings"))?;
            Ok(Self(s))
        }

        /// Asks for a screen of `size` with `screens` on it (SetDesktopSize), each its place in the
        /// list as its id, so the left one stays the same output. The X side says what Xvnc did.
        fn lay_out(&mut self, size: (f64, f64), screens: &[Rect]) -> bool {
            use std::io::Write as _;
            let mut m = vec![251, 0];
            m.extend((size.0 as u16).to_be_bytes());
            m.extend((size.1 as u16).to_be_bytes());
            m.push(screens.len() as u8);
            m.push(0);
            for (i, r) in screens.iter().enumerate() {
                m.extend((i as u32 + 1).to_be_bytes());
                for v in [r.x, r.y, r.w, r.h] {
                    m.extend((v as u16).to_be_bytes());
                }
                m.extend(0u32.to_be_bytes());
            }
            self.0.write_all(&m).is_ok()
        }
    }

    type Rect = hudkata_core::geometry::Rect;

    /// The displays as HudKata's driver reads them (RandR's monitors, the main one first), their
    /// frames in pixels.
    fn display_frames(x: &X) -> Vec<Rect> {
        hudkata_linux::driver::displays(x, hudkata_linux::scale::Scale::ONE)
            .iter()
            .map(|d| d.frame)
            .collect()
    }

    /// Whether the driver's displays are `want`, frame for frame.
    fn displays_are(x: &X, want: &[Rect]) -> bool {
        display_frames(x) == want
    }

    fn rects(r: &[Rect]) -> Value {
        json!(r.iter().map(|r| [r.x, r.y, r.w, r.h]).collect::<Vec<_>>())
    }

    fn kept(r: Option<Rect>) -> Value {
        r.map_or(Value::Null, |r| json!([r.x, r.y, r.w, r.h]))
    }

    /// Whether HudKata's HUD window is in the corner at `corner`, the bottom right of the right-most
    /// display: its report says so, and the X server has the window there.
    fn hud_window_in(run: &Run, x: &X, corner: (f64, f64)) -> bool {
        let (w, h) = hudkata_core::places::HUD_WINDOW;
        let spot = (corner.0 - w, corner.1 - h, w, h);
        run.until(|r| {
            let said = r.state()["hudWindow"].as_array().is_some_and(|a| {
                a.iter().filter_map(Value::as_f64).collect::<Vec<_>>() == [spot.0, spot.1, w, h]
            });
            said && hud_window_at(x, spot).is_some()
        })
    }

    /// Whether `f` is docked at the top of display `d`: on it, side to side, and at its top.
    fn at_top_of(f: Option<Rect>, d: Rect) -> bool {
        f.is_some_and(|f| {
            f.x >= d.x - 1.0 && f.x + f.w <= d.x + d.w + 1.0 && (f.y - d.y).abs() < 2.0
        })
    }

    /// Whether `f` is docked on the left edge of display `d`: against it, on it top to bottom.
    fn at_left_of(f: Option<Rect>, d: Rect) -> bool {
        f.is_some_and(|f| {
            (f.x - d.x).abs() < 2.0 && f.y >= d.y - 1.0 && f.y + f.h <= d.y + d.h + 1.0
        })
    }

    /// Whether HUD 1's window is out of sight, as HudKata says it put it there (its report's
    /// `away`): withdrawn; or parked in the corner at `corner`, past every display but for what the
    /// HUD window covers there.
    fn out_of_sight_at(r: &Run, x: &X, w: Window, corner: (f64, f64)) -> bool {
        let (hw, hh) = hudkata_core::places::HUD_WINDOW;
        r.hud("1")["shown"] == false
            && match r.hud("1")["away"].as_str() {
                Some("Withdrawn") => hudkata_linux::withdraw::is_withdrawn(x, w),
                _ => frame(x, w).is_some_and(|f| f.x >= corner.0 - hw && f.y >= corner.1 - hh),
            }
    }

    /// HUD 1's id, in HUD mode, with `w` focused first if HUD 1 is shown (out of sight, parked or
    /// withdrawn, it's not a window to focus): whether HUD mode opened.
    fn press_one(run: &Run, x: &X, w: Window) -> bool {
        if run.hud("1")["shown"] == true {
            activate(x, w);
        }
        prefix(x);
        let opened = run.mode(true);
        tap(x, ONE);
        opened
    }

    /// An arrow in HUD mode, with `w` focused: HUD 1 moved to that edge (R10.4).
    fn arrow(run: &Run, x: &X, w: Window, keysym: u32) -> bool {
        activate(x, w);
        prefix(x);
        let opened = run.mode(true);
        tap(x, keysym);
        opened
    }

    /// The pictures HudKata's overlays show, watched from a connection of its own until `stop`: each
    /// overlay (an override-redirect, 32-bit window, mapped, a picture a child window in it) seen
    /// with a picture in it, its frame and its picture's, on the screen. X shows no part of a child
    /// outside its parent, so the overlay's frame is as far as a picture can show.
    fn watch_overlays(
        stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) -> std::thread::JoinHandle<Vec<(Rect, Rect)>> {
        use x11rb::protocol::xproto::{ConnectionExt as _, MapState};
        std::thread::spawn(move || {
            let Ok(x) = X::connect() else {
                return Vec::new();
            };
            let mut seen = Vec::new();
            let end = Instant::now() + Duration::from_secs(30);
            while !stop.load(std::sync::atomic::Ordering::SeqCst) && Instant::now() < end {
                let Some(tree) = x.conn.query_tree(x.root).ok().and_then(|c| c.reply().ok()) else {
                    continue;
                };
                for w in tree.children {
                    let a = x
                        .conn
                        .get_window_attributes(w)
                        .ok()
                        .and_then(|c| c.reply().ok());
                    let g = x.conn.get_geometry(w).ok().and_then(|c| c.reply().ok());
                    let (Some(a), Some(g)) = (a, g) else { continue };
                    if !a.override_redirect || g.depth != 32 || a.map_state != MapState::VIEWABLE {
                        continue;
                    }
                    let kids = x.conn.query_tree(w).ok().and_then(|c| c.reply().ok());
                    for c in kids.map(|k| k.children).unwrap_or_default() {
                        let ca = x
                            .conn
                            .get_window_attributes(c)
                            .ok()
                            .and_then(|r| r.reply().ok());
                        let cg = x.conn.get_geometry(c).ok().and_then(|r| r.reply().ok());
                        if let (Some(ca), Some(cg)) = (ca, cg)
                            && ca.map_state == MapState::VIEWABLE
                        {
                            let o =
                                Rect::new(g.x.into(), g.y.into(), g.width.into(), g.height.into());
                            let p = Rect::new(
                                f64::from(g.x) + f64::from(cg.x),
                                f64::from(g.y) + f64::from(cg.y),
                                cg.width.into(),
                                cg.height.into(),
                            );
                            seen.push((o, p));
                        }
                    }
                }
            }
            seen
        })
    }

    /// R6.1, R6.2, R6.5: HudKata on two displays side by side, 1920 by 1080 each, Xvnc's screens as
    /// a VNC viewer lays them out (`scripts/linux-session.sh`'s HUDKATA_XSERVER=xvnc), the left the
    /// main one; with KWrite, as the Mac's `huds` does with a display made in software. HudKata's
    /// HUD window in the right one's corner; KWrite bound on the right one docks there, and goes out
    /// and in there; on its left edge, the one it shares with the main display, its slide shows only
    /// on its own display; that display unplugged (the screen shrunk to the main one, as a desktop
    /// shrinks it), the HUD window goes to the main one's corner and the shown HUD docks at the top
    /// of the main one, HudKata moving it itself; plugged back, both go back. Out of sight as its
    /// display goes, its window stays out of sight, and its id slides it in on the main one; out of
    /// sight as the display comes back, its id slides it in on it again. What was seen goes to
    /// `linux-two-displays.json`.
    fn two_displays(run: &mut Run, x: &X, dir: &Path, report: &Path) -> i32 {
        let one = Rect::new(0.0, 0.0, 1920.0, 1080.0);
        let two = [one, Rect::new(1920.0, 0.0, 1920.0, 1080.0)];
        let (main, second) = (two[0], two[1]);
        let both = (3840.0, 1080.0);
        let viewer = Viewer::connect();
        let mut viewer = match viewer {
            Ok(v) => v,
            Err(e) => {
                run.check("a VNC viewer lays out Xvnc's screens", false, json!(e));
                return finish_two(run, dir);
            }
        };
        let laid = viewer.lay_out(both, &two) && run.until(|_| displays_are(x, &two));
        run.check(
            "two displays side by side, the left the main one",
            laid,
            json!({ "displays": rects(&display_frames(x)) }),
        );
        if !laid {
            return finish_two(run, dir);
        }
        let note = dir.join("two-displays.txt");
        let _ = std::fs::write(&note, "A HudKata test window, on two displays.\n");
        let config = dir.join("two-displays-config");
        let _ = std::fs::remove_dir_all(&config);
        // Its settings its own, so it opens at its own size, whatever another run of KWrite wrote.
        let kwrite = KWrite::start(
            Command::new("kwrite")
                .arg(&note)
                .env("XDG_CONFIG_HOME", &config)
                .stdout(Stdio::null())
                .stderr(Stdio::null()),
            "KWrite starts",
        );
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
        let Some(w) = w else {
            return finish_two(run, dir);
        };
        let _ = x.move_to(w, second.x as i32 + 200, 150);
        let on_second = run.until(|_| frame(x, w).is_some_and(|f| second.intersects(f)));
        run.check(
            "KWrite's window on the second display",
            on_second,
            json!({ "frame": kept(frame(x, w)) }),
        );

        let mut app = start(dir, report, 0);
        let corner = (second.x + second.w, second.y + second.h);
        let started = hud_window_in(run, x, corner);
        run.check(
            "HudKata starts with two displays, its HUD window in the second one's corner",
            started,
            json!({ "hudWindow": run.state()["hudWindow"], "corner": [corner.0, corner.1] }),
        );

        // R6.1: bound on the second display, it docks at its top; out and in, there.
        activate(x, w);
        prefix(x);
        let _ = run.mode(true);
        tap(x, UP);
        let bound = run.until(|r| r.hud("1")["bound"] == true && r.hud("1")["edge"] == "top");
        let docked = run.until(|_| at_top_of(frame(x, w), second));
        // Its display the second one, by the key HudKata knows it by (its RandR output's name).
        let key = hudkata_linux::driver::displays(x, hudkata_linux::scale::Scale::ONE)
            .get(1)
            .map(|d| d.key.clone());
        let its = key.as_deref().is_some_and(|k| run.hud("1")["display"] == k);
        run.check(
            "bound on the second display, it docks at its top",
            bound && docked && its,
            json!({ "hud": run.hud("1"), "second display": key, "frame": kept(frame(x, w)) }),
        );
        let _ = run.until(|r| r.state()["picking"] == "1");
        tap(x, RETURN);
        let _ = run.until(|r| r.state()["picking"].is_null());
        sleep(600);
        let pressed = press_one(run, x, w);
        let out = pressed && run.until(|r| out_of_sight_at(r, x, w, corner));
        sleep(600);
        let pressed = press_one(run, x, w);
        let back = pressed
            && run.until(|r| r.hud("1")["shown"] == true)
            && run.until(|_| at_top_of(frame(x, w), second));
        run.check(
            "out and in, on the second display",
            out && back,
            json!({ "out": out, "hud": run.hud("1"), "frame": kept(frame(x, w)) }),
        );

        // R6.2, R4.2.1: on the second display's left edge, the one it shares with the main
        // display: its slide out and back in shows nothing on the main display.
        sleep(600);
        let moved = arrow(run, x, w, LEFT);
        let left = moved
            && run.until(|r| r.hud("1")["edge"] == "left" && r.hud("1")["shown"] == true)
            && run.until(|_| at_left_of(frame(x, w), second));
        run.check(
            "moved to the second display's left edge, shared with the main one, it docks there",
            left,
            json!({ "hud": run.hud("1"), "frame": kept(frame(x, w)) }),
        );
        if left {
            sleep(600);
            let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let watching = watch_overlays(stop.clone());
            sleep(100);
            let went = press_one(run, x, w) && run.until(|r| out_of_sight_at(r, x, w, corner));
            sleep(600);
            let came = press_one(run, x, w)
                && run.until(|r| r.hud("1")["shown"] == true)
                && run.until(|_| at_left_of(frame(x, w), second));
            sleep(300);
            stop.store(true, std::sync::atomic::Ordering::SeqCst);
            let seen = watching.join().unwrap_or_default();
            let beside: Vec<_> = seen
                .iter()
                .filter(|(o, _)| !(o.x >= second.x - 0.5 && o.x + o.w <= second.x + second.w + 0.5))
                .collect();
            // The picture crossing the shared edge, as it must sliding out of it: shown only on
            // the second display, past which no part of it shows.
            let crossed = seen.iter().any(|(_, p)| p.x < second.x);
            run.check(
                "its slide out of the shared edge and back in shows only on its own display",
                went && came && !seen.is_empty() && beside.is_empty() && crossed,
                json!({ "out": went, "in": came, "pictures": seen.len(), "crossed the edge": crossed,
                        "overlays beside it": beside.iter().map(|(o, p)| json!({ "overlay": kept(Some(*o)), "picture": kept(Some(*p)) })).collect::<Vec<_>>(),
                        "overlays": seen.iter().map(|(o, _)| [o.x as i64, o.y as i64, o.w as i64, o.h as i64]).collect::<std::collections::BTreeSet<_>>() }),
            );
        }
        sleep(600);
        let up = arrow(run, x, w, UP)
            && run.until(|r| r.hud("1")["edge"] == "top" && r.hud("1")["shown"] == true)
            && run.until(|_| at_top_of(frame(x, w), second));
        run.check(
            "back at the second display's top, for what follows",
            up,
            json!({ "hud": run.hud("1"), "frame": kept(frame(x, w)) }),
        );

        // R6.5: the second display unplugged, HUD 1 shown on it: the screen shrunk to the main
        // display. HudKata moves the HUD window and the HUD itself: xfwm4 and Openbox leave a
        // window from a display gone barely in view (#128).
        let main_corner = (main.x + main.w, main.y + main.h);
        let unplugged =
            viewer.lay_out((main.w, main.h), &[main]) && run.until(|_| displays_are(x, &[main]));
        let corner_moved = unplugged && hud_window_in(run, x, main_corner);
        run.check(
            "the second display unplugged, the HUD window goes to the main one's corner",
            unplugged && corner_moved,
            json!({ "displays": rects(&display_frames(x)), "hudWindow": run.state()["hudWindow"] }),
        );
        let moved = unplugged
            && run.until(|r| {
                r.hud("1")["shown"] == true
                    && r.hud("1")["edge"] == "top"
                    && at_top_of(frame(x, w), main)
            });
        run.check(
            "the second display unplugged, its shown HUD docks at the top of the main one",
            moved,
            json!({ "hud": run.hud("1"), "frame": kept(frame(x, w)) }),
        );
        let plugged = viewer.lay_out(both, &two) && run.until(|_| displays_are(x, &two));
        let corner_back = plugged && hud_window_in(run, x, corner);
        let hud_back =
            plugged && run.until(|r| r.hud("1")["shown"] == true && at_top_of(frame(x, w), second));
        run.check(
            "plugged back, the HUD window and the shown HUD go back to it",
            corner_back && hud_back,
            json!({ "displays": rects(&display_frames(x)), "hudWindow": run.state()["hudWindow"],
                    "hud": run.hud("1"), "frame": kept(frame(x, w)) }),
        );

        // R6.5: out of sight as its display goes: it stays out of sight, and its id slides it in
        // on the main display; out of sight as the display comes back, its id slides it in there.
        sleep(600);
        let out = press_one(run, x, w) && run.until(|r| out_of_sight_at(r, x, w, corner));
        let unplugged = out
            && viewer.lay_out((main.w, main.h), &[main])
            && run.until(|_| displays_are(x, &[main]));
        // Out of sight in the corner it has now, once what the window manager did to it is undone;
        // then a fixed second, as it checks that the window doesn't come back into view after.
        let hidden = unplugged && run.until(|r| out_of_sight_at(r, x, w, main_corner)) && {
            sleep(1000);
            out_of_sight_at(run, x, w, main_corner)
        };
        run.check(
            "out of sight as its display is unplugged, its window stays out of sight",
            hidden,
            json!({ "out": out, "unplugged": unplugged, "hud": run.hud("1"), "frame": kept(frame(x, w)) }),
        );
        let in_main = hidden
            && press_one(run, x, w)
            && run.until(|r| r.hud("1")["shown"] == true && at_top_of(frame(x, w), main));
        run.check(
            "its display gone, its id slides it in at the top of the main one",
            in_main,
            json!({ "hud": run.hud("1"), "frame": kept(frame(x, w)) }),
        );
        sleep(600);
        let out =
            in_main && press_one(run, x, w) && run.until(|r| out_of_sight_at(r, x, w, main_corner));
        let plugged = viewer.lay_out(both, &two) && run.until(|_| displays_are(x, &two));
        // A fixed second again, as it checks that the window stays out of sight.
        let hidden = out && plugged && run.until(|r| out_of_sight_at(r, x, w, corner)) && {
            sleep(1000);
            out_of_sight_at(run, x, w, corner)
        };
        let in_second = hidden
            && press_one(run, x, w)
            && run.until(|r| r.hud("1")["shown"] == true && at_top_of(frame(x, w), second));
        run.check(
            "out of sight as its display is plugged back, its id slides it in on it again",
            in_second,
            json!({ "out": out, "plugged": plugged, "hidden": hidden, "hud": run.hud("1"), "frame": kept(frame(x, w)) }),
        );

        terminate(app.id());
        let quit = ends(&mut app);
        run.check("HudKata quits on SIGTERM", quit, json!(null));
        let errors = std::fs::read_to_string(dir.join("hudkata-0.err")).unwrap_or_default();
        run.check(
            "HudKata never panicked",
            !errors.contains("panicked"),
            json!(errors.lines().last()),
        );
        drop(kwrite);
        finish_two(run, dir)
    }

    /// What [`two_displays`] saw written to `linux-two-displays.json`, whichever way it ends: whether
    /// the run passed.
    fn finish_two(run: &mut Run, dir: &Path) -> i32 {
        let out = serde_json::to_string_pretty(&Value::Object(std::mem::take(&mut run.seen)))
            .unwrap_or_default();
        let _ = std::fs::write(dir.join("linux-two-displays.json"), out);
        run.finish()
    }

    fn kill_hard(pid: u32) {
        let _ = Command::new("kill")
            .args(["-KILL", &pid.to_string()])
            .status();
    }

    /// Asks `pid` to quit, as logging out does (SIGTERM).
    fn terminate(pid: u32) {
        let _ = Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .status();
    }

    /// The desktop's scale the session was started at (HUDKATA_SCALE), if it isn't 1.
    fn desktop_scale() -> Option<f64> {
        std::env::var("HUDKATA_SCALE")
            .ok()
            .and_then(|s| s.trim().parse::<f64>().ok())
            .filter(|s| *s != 1.0)
    }

    /// How much of `p`, a picture of one of HudKata's windows, is `c`, its drawing: the share of
    /// its pixels within 2 of the drawing's in each of their bytes (blue, green, red and alpha,
    /// premultiplied, as HudKata puts them); none if their sizes differ.
    fn alike(p: &hudkata_linux::picture::Picture, c: &hudkata_linux::draw::Canvas) -> f64 {
        let want = c.bgra();
        if (u32::from(p.size.0), u32::from(p.size.1)) != (c.pixmap.width(), c.pixmap.height())
            || p.pixels.len() != want.len()
            || want.is_empty()
        {
            return 0.0;
        }
        let same = p
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .zip(want.as_chunks::<4>().0)
            .filter(|(a, b)| a.iter().zip(b.iter()).all(|(a, b)| a.abs_diff(*b) <= 2))
            .count();
        same as f64 / (want.len() / 4) as f64
    }

    /// Waits until HudKata's window `w` shows one of `drawings`, as near as `alike` has it (99% of
    /// its pixels), its picture read through Composite: how alike it was, at best, and the picture
    /// last read, kept as `name`.png.
    fn drawn_as(
        x: &X,
        w: Window,
        drawings: &[hudkata_linux::draw::Canvas],
        dir: &Path,
        name: &str,
    ) -> f64 {
        let end = Instant::now() + CEILING;
        let mut best = 0.0f64;
        let mut last = None;
        while Instant::now() < end {
            if let Ok(p) = hudkata_linux::picture::picture(x, w) {
                best = drawings.iter().map(|c| alike(&p, c)).fold(best, f64::max);
                last = Some(p);
            }
            if best >= 0.99 {
                break;
            }
            sleep(100);
        }
        if let Some(p) = last {
            let _ = p.save_png(&dir.join(format!("{name}.png")));
        }
        best
    }

    /// The override-redirect window of HudKata's mapped `size` pixels large, if one is.
    fn sized(x: &X, size: (f64, f64)) -> Option<(Window, (f64, f64, f64, f64))> {
        use x11rb::protocol::xproto::{ConnectionExt as _, MapState};
        let tree = x.conn.query_tree(x.root).ok()?.reply().ok()?;
        tree.children.iter().rev().find_map(|c| {
            let a = x.conn.get_window_attributes(*c).ok()?.reply().ok()?;
            if !a.override_redirect || a.map_state != MapState::VIEWABLE {
                return None;
            }
            let g = x.conn.get_geometry(*c).ok()?.reply().ok()?;
            let r = (g.x as f64, g.y as f64, g.width as f64, g.height as f64);
            ((r.2, r.3) == size).then_some((*c, r))
        })
    }

    /// R6.6: HudKata's own windows at the desktop's scale `s`: the HUD window `s` times its 64 x 108
    /// points in pixels, in the corner, by X11's own geometry, while HudKata's report says its points;
    /// HUD mode and the HUD window's menu `s` times their points too; each drawn at the scale, its
    /// pixels those of its drawing at `s`, not a drawing at 1 made larger. HudKata alone, with no
    /// HUDs: its windows' points don't hang on any app's. What was seen goes to `linux-scale.json`.
    fn at_scale(run: &mut Run, x: &X, dir: &Path, report: &Path, s: f64) -> i32 {
        use hudkata_core::driver::{Choice, MenuEntry};
        use hudkata_core::places::HUD_WINDOW;
        use hudkata_linux::draw::Fonts;
        use hudkata_linux::hudwindow::{self, DROPS};
        use hudkata_linux::scale::Scale;
        use hudkata_linux::views;
        let scale = Scale::new(s);
        let read = Scale::read(x);
        run.check(
            &format!("the desktop's scale is {s}, as its Xft.dpi says"),
            scale.factor() == s && read == scale,
            json!({ "asked": s, "read": read.factor() }),
        );
        let (sw, sh) = (x.size.0 as f64, x.size.1 as f64);
        let mut app = start(dir, report, 0);
        let up = run.until(|r| r.state()["hudWindow"].is_array());
        let spot = run.state()["hudWindow"].as_array().and_then(|a| {
            Some((
                a.first()?.as_f64()?,
                a.get(1)?.as_f64()?,
                a.get(2)?.as_f64()?,
                a.get(3)?.as_f64()?,
            ))
        });
        // In points, the display's corner less its size; in pixels, `s` times each.
        let (w, h) = HUD_WINDOW;
        let points = (scale.points(sw) - w, scale.points(sh) - h, w, h);
        let pixels = (sw - w * s, sh - h * s, w * s, h * s);
        let hw = {
            let end = Instant::now() + CEILING;
            let mut found = None;
            while up && found.is_none() && Instant::now() < end {
                found = hud_window_at(x, pixels);
                sleep(50);
            }
            found
        };
        run.check(
            &format!(
                "at {s}x the HUD window is {} x {} pixels in the corner, its report {w} x {h} points",
                pixels.2, pixels.3
            ),
            spot == Some(points) && hw.is_some(),
            json!({ "report": run.state()["hudWindow"], "points": [points.0, points.1, points.2, points.3], "pixels": [pixels.0, pixels.1, pixels.2, pixels.3], "found": hw }),
        );
        let Some(hw) = hw else {
            terminate(app.id());
            let _ = ends(&mut app);
            return 1;
        };
        let tab = hudwindow::idle(w, h, true, scale)
            .into_iter()
            .collect::<Vec<_>>();
        let seen = drawn_as(x, hw, &tab, dir, "hud-window-scaled");
        run.check(
            &format!("at {s}x the HUD window's tab is drawn at {s}x"),
            seen >= 0.99,
            json!({ "alike": seen }),
        );

        // HUD mode: `DROPS` points square, from the corner, drawn at the scale.
        let center = (pixels.0 + pixels.2 / 2.0, pixels.1 + pixels.3 / 2.0);
        click(x, center);
        let opened = run.mode(true) && mode_drawn(x, hw, pixels, true);
        let side = DROPS * s;
        let mode_at = (sw - side, sh - side, side, side);
        let placed = {
            use x11rb::protocol::xproto::ConnectionExt as _;
            let g = x.conn.get_geometry(hw).ok().and_then(|r| r.reply().ok());
            g.map(|g| (g.x as f64, g.y as f64, g.width as f64, g.height as f64))
        };
        run.check(
            &format!("at {s}x a click on the HUD window opens HUD mode, {side} pixels square in the corner"),
            opened && placed == Some(mode_at),
            json!({ "modeOpen": run.state()["modeOpen"], "geometry": placed, "want": [mode_at.0, mode_at.1, mode_at.2, mode_at.3] }),
        );
        let mut fonts = Fonts::new();
        let disc = hudwindow::mode(&mut fonts, &[], None, scale)
            .into_iter()
            .collect::<Vec<_>>();
        let seen = drawn_as(x, hw, &disc, dir, "hud-mode-scaled");
        run.check(
            &format!("at {s}x HUD mode is drawn at {s}x"),
            seen >= 0.99,
            json!({ "alike": seen }),
        );
        click(x, center);
        let closed = run.mode(false) && mode_drawn(x, hw, pixels, false);
        run.check(
            &format!(
                "at {s}x a click on it again closes HUD mode, the HUD window back in the corner"
            ),
            closed && hud_window_at(x, pixels) == Some(hw),
            json!({ "modeOpen": run.state()["modeOpen"] }),
        );

        // The HUD window's menu: its points, as HudKata draws it, `s` times over in pixels.
        let entries = vec![
            MenuEntry::Item {
                title: "Settings…".into(),
                checked: false,
                choice: Choice::Settings,
            },
            MenuEntry::Item {
                title: "Quit HudKata".into(),
                checked: false,
                choice: Choice::Quit,
            },
        ];
        let size = views::menu(&mut fonts, &entries, None, Scale::ONE)
            .map(|(c, _)| c.size())
            .unwrap_or_default();
        let want = (scale.pixels(size.0).ceil(), scale.pixels(size.1).ceil());
        click_with(x, center, 3);
        let menu = {
            let end = Instant::now() + CEILING;
            let mut found = None;
            while found.is_none() && Instant::now() < end {
                found = sized(x, want);
                sleep(50);
            }
            found
        };
        let inside = menu.is_some_and(|(_, (mx, my, mw, mh))| {
            mx >= 0.0 && my >= 0.0 && mx + mw <= sw && my + mh <= sh
        });
        run.check(
            &format!(
                "at {s}x the HUD window's menu is {} x {} pixels for its {} x {} points, on the display",
                want.0, want.1, size.0, size.1
            ),
            menu.is_some() && inside,
            json!({ "menu": menu.map(|(_, r)| [r.0, r.1, r.2, r.3]), "want": [want.0, want.1] }),
        );
        if let Some((m, _)) = menu {
            // Drawn with no row lit, or one, should the pointer, over it, light that one.
            let looks: Vec<_> = [None, Some(0), Some(1)]
                .into_iter()
                .filter_map(|lit| views::menu(&mut fonts, &entries, lit, scale).map(|(c, _)| c))
                .collect();
            let seen = drawn_as(x, m, &looks, dir, "menu-scaled");
            run.check(
                &format!("at {s}x the menu is drawn at {s}x, its text too"),
                seen >= 0.99,
                json!({ "alike": seen }),
            );
            tap(x, ESCAPE);
            let gone = {
                let end = Instant::now() + CEILING;
                while sized(x, want).is_some() && Instant::now() < end {
                    sleep(50);
                }
                sized(x, want).is_none()
            };
            run.check("Esc closes the menu", gone, json!(null));
        }

        terminate(app.id());
        let quit = ends(&mut app);
        run.check("HudKata quits on SIGTERM", quit, json!(null));
        let errors = std::fs::read_to_string(dir.join("hudkata-0.err")).unwrap_or_default();
        run.check(
            "HudKata never panicked",
            !errors.contains("panicked"),
            json!(errors.lines().last()),
        );
        let out = serde_json::to_string_pretty(&Value::Object(std::mem::take(&mut run.seen)))
            .unwrap_or_default();
        let _ = std::fs::write(dir.join("linux-scale.json"), out);
        run.finish()
    }
}
