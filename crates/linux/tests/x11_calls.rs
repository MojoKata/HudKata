//! The X11 calls of A4.1, end to end (#54's proof of concept), in an X11 session with KWin
//! (`scripts/linux-session.sh`): run by the ci workflow's linux job and `scripts/linux.sh`. It opens
//! KWrite and asks of its window what HudKata will: its frame; whether KWin lets it go where it's
//! moved, beyond the display's edges too; hidden as minimizing does and shown again; the focus given
//! to it and back; the prefix's taps (Ctrl, Ctrl) seen in the raw key events; its picture, and made
//! smaller on the X server through XRender, as the rolodex's cards are; its slide out of the top edge
//! and back in HudKata's overlay, whose colormaps go with its windows; staying docked when moved; and
//! HudKata's own HUD window, idle and in HUD mode, drawn in Rust (kept as pictures in the results),
//! with KWrite's icon; and withdrawing a window where the window manager keeps a parked one in view
//! (R5.2, A4.1): its state kept, and a HudKata killed while it's withdrawn (a child of this test);
//! and the screen made smaller through RandR and its size again, which the driver's size, the
//! parking corner and the displays follow (R6.5). Each check prints `ok` or `FAIL`; what was measured goes to the results folder
//! given (or `results`) as `x11-calls.json`. Give it a full path: `cargo test` runs it from
//! `crates/linux`. Exits with 1 if a check failed.

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
fn main() {
    // Run again as a child of its own, a HudKata killed while a window is withdrawn (`linux::child`).
    if let Ok(what) = std::env::var("HUDKATA_X11_CHILD") {
        std::process::exit(linux::child(&what));
    }
    std::process::exit(linux::run());
}

#[cfg(target_os = "linux")]
mod linux {
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    use hudkata_core::geometry::Rect;
    use hudkata_core::id::HudId;
    use hudkata_core::prefix::{Modifier, Prefix, Step};
    use hudkata_core::rings;
    use hudkata_core::slide::{Edge, SlideDuration};
    use hudkata_linux::draw::Fonts;
    use hudkata_linux::hudwindow::{self, HudWindow, SectorView};
    use hudkata_linux::keys::{self, Keys, Raw};
    use hudkata_linux::known_gaps::{KnownGaps, Verdict};
    use hudkata_linux::overlay::{self, Overlay};
    use hudkata_linux::panel::Panel;
    use hudkata_linux::scale::Scale;
    use hudkata_linux::slide::{self, Measured};
    use hudkata_linux::views;
    use hudkata_linux::withdraw;
    use hudkata_linux::x::X;
    use hudkata_linux::{docked, picture};
    use serde_json::{Value, json};
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt as _, MapState, Window};

    /// The ceiling on any wait: only a failure reaches it (docs/process/testing.md, "The rules").
    const CEILING: Duration = Duration::from_secs(20);
    const CONTROL_L: u32 = 0xffe3;

    struct Run {
        passed: bool,
        seen: serde_json::Map<String, Value>,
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

        fn measure(&mut self, name: &str, seen: Value) {
            println!("     {name}: {seen}");
            self.seen.insert(name.into(), seen);
        }
    }

    fn until<T>(mut f: impl FnMut() -> Option<T>) -> Option<T> {
        let end = Instant::now() + CEILING;
        while Instant::now() < end {
            if let Some(v) = f() {
                return Some(v);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        None
    }

    /// Whether `colormap` is gone: a request on it gets BadColor. One the X server still has answers.
    fn colormap_gone(x: &X, colormap: u32) -> bool {
        use x11rb::errors::ReplyError;
        use x11rb::protocol::ErrorKind;
        match x.conn.query_colors(colormap, &[]).map(|c| c.reply()) {
            Ok(Err(ReplyError::X11Error(e))) => e.error_kind == ErrorKind::Colormap,
            _ => false,
        }
    }

    /// Whether `a` is at `b`, to the pixel: a frame's place is computed from the clock.
    fn near(a: Option<&Rect>, b: Rect) -> bool {
        a.is_some_and(|a| {
            (a.x - b.x).abs() < 1.0 && (a.y - b.y).abs() < 1.0 && a.w == b.w && a.h == b.h
        })
    }

    /// Saves what HudKata's 32-bit window `w` shows as `name`.png in `dir`, for a person to look at.
    fn save(x: &X, w: Window, dir: &std::path::Path, name: &str) -> Option<picture::Picture> {
        let p = picture::shown(x, w).ok()?;
        let mut data = p.pixels.clone();
        for px in data.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
        }
        let saved = tiny_skia::IntSize::from_wh(p.size.0 as u32, p.size.1 as u32)
            .and_then(|size| tiny_skia::Pixmap::from_vec(data, size))
            .ok_or_else(|| format!("{} bytes for {:?}", p.pixels.len(), p.size))
            .and_then(|pm| {
                pm.save_png(dir.join(format!("{name}.png")))
                    .map_err(|e| e.to_string())
            });
        if let Err(e) = saved {
            println!("     {name}.png not saved: {e}");
        }
        Some(p)
    }

    /// The color at `(x, y)` of a 32-bit window's picture: red, green, blue, alpha.
    fn pixel(p: &picture::Picture, x: u32, y: u32) -> Option<[u8; 4]> {
        let i = ((y * p.size.0 as u32 + x) * 4) as usize;
        let b = p.pixels.get(i..i + 4)?;
        Some([b[2], b[1], b[0], b[3]])
    }

    fn rect(r: Option<Rect>) -> Value {
        r.map_or(Value::Null, |r| json!([r.x, r.y, r.w, r.h]))
    }

    /// A program the test started, killed and waited for however the test ends, a return on a
    /// failed check included, so none is left running.
    struct Started(Child);

    impl Drop for Started {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn open(program: &str, args: &[&str]) -> Option<Started> {
        Command::new(program)
            .args(args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()
            .map(Started)
    }

    /// The client window of the process `pid`.
    fn window_of(x: &X, pid: u32) -> Option<Window> {
        until(|| x.clients().into_iter().find(|w| x.pid(*w) == Some(pid)))
    }

    /// Moves `w`'s frame to `to` and waits for it to settle: where it ended up.
    /// Asks KWin to move `w` to `to`: where it ends, once it has moved and been still a while, or
    /// once it is there. (Still alone isn't enough: a slow runner's KWin may not have begun.)
    fn moved(x: &X, w: Window, to: (i32, i32)) -> Option<Rect> {
        let from = x.frame(w);
        x.move_to(w, to.0, to.1).ok()?;
        let mut last = None;
        let mut still = 0;
        until(|| {
            let now = x.frame(w);
            still = if now == last { still + 1 } else { 0 };
            last = now;
            let there = now.is_some_and(|f| {
                (f.x - to.0 as f64).abs() <= 2.0 && (f.y - to.1 as f64).abs() <= 2.0
            });
            (there || (now != from && still >= 6)).then_some(())
        });
        last
    }

    /// Where `w`'s frame is once it has been still a while (six polls alike), or the ceiling passes.
    fn settled(x: &X, w: Window) -> Option<Rect> {
        let mut last = None;
        let mut still = 0;
        until(|| {
            let now = x.frame(w);
            still = if now == last && now.is_some() {
                still + 1
            } else {
                0
            };
            last = now;
            (still >= 6).then_some(())
        });
        last
    }

    /// The color the screen shows at `(px, py)`, as the compositor drew it: red, green, blue.
    fn on_screen(x: &X, px: i16, py: i16) -> Option<[u8; 3]> {
        use x11rb::protocol::xproto::ImageFormat;
        let r = x
            .conn
            .get_image(ImageFormat::Z_PIXMAP, x.root, px, py, 1, 1, !0)
            .ok()?
            .reply()
            .ok()?;
        let b = r.data.get(..3)?;
        Some([b[2], b[1], b[0]])
    }

    /// Where `w`'s top-level window is in the X server's stacking, bottom first.
    fn stacked(x: &X, w: Window) -> Option<usize> {
        let top = x.top_level(w).unwrap_or(w);
        let tree = x.conn.query_tree(x.root).ok()?.reply().ok()?;
        tree.children.iter().position(|c| *c == top)
    }

    /// Where `w` is in the window manager's stacking (`_NET_CLIENT_LIST_STACKING`), bottom first.
    fn managed(x: &X, w: Window) -> Option<usize> {
        x.stacking().iter().position(|c| *c == w)
    }

    /// R6.4: a KWrite of its own in full screen, and what KWin does with it, as HudKata relies on
    /// (A4.1): it fills the display; HudKata's own windows (override-redirect) show over it, the
    /// window raised first or not, as KWin paints them over every window it manages; another window
    /// given the focus goes over it, KWin taking it out of its layer for the active window in full
    /// screen, and it stays in full screen; given the focus back, it's over that window again; out
    /// of full screen, it's back at its frame. Its settings are its own (`XDG_CONFIG_HOME`): KWrite
    /// writes down its size as it changes, and the KWrites after it would open filling the display.
    fn full_screen(run: &mut Run, x: &X, dir: &std::path::Path, o: Option<Window>) {
        let note = dir.join("full-screen.txt");
        let _ = std::fs::write(&note, "A HudKata test window, in full screen.\n");
        let config = dir.join("full-screen-config");
        let _ = std::fs::remove_dir_all(&config);
        let started = Command::new("kwrite")
            .arg(&note)
            .env("XDG_CONFIG_HOME", &config)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut app) = started else {
            return run.check("a KWrite to put in full screen", false, json!(null));
        };
        let w = window_of(x, app.id());
        let shown = w.and_then(|w| until(|| x.frame(w).filter(|f| f.w > 100.0)));
        run.check(
            "a KWrite to put in full screen",
            shown.is_some(),
            json!(null),
        );
        if let Some(w) = w.filter(|_| shown.is_some()) {
            in_full_screen(run, x, w, o);
        }
        let _ = app.kill();
        let _ = app.wait();
    }

    fn in_full_screen(run: &mut Run, x: &X, w: Window, o: Option<Window>) {
        use hudkata_linux::draw::{self, Canvas, Rgba};
        let (sw, sh) = (x.size.0 as f64, x.size.1 as f64);
        let display = Rect::new(0.0, 0.0, sw, sh);
        let _ = x.activate(w);
        let _ = until(|| (x.active() == Some(w)).then_some(()));
        // Its frame once the window manager has placed it: a frame read as soon as it shows can be
        // where it was mapped, before the window manager moves it (Marco centers it after).
        let before = settled(x, w);
        let _ = x.set_full_screen(w, true);
        let filled = until(|| (x.full_screen(w) && x.frame(w) == Some(display)).then_some(()));
        run.check(
            "in full screen, it fills the display",
            filled.is_some(),
            json!({ "frame": rect(x.frame(w)), "fullScreen": x.full_screen(w), "before": rect(before) }),
        );
        let _ = until(|| (x.active() == Some(w)).then_some(()));
        std::thread::sleep(Duration::from_millis(300));
        let under = on_screen(x, (sw / 2.0) as i16, (sh / 2.0) as i16);
        run.measure("in full screen, the screen's middle", json!(under));
        // HudKata's own window, in its middle, red.
        let red = Rgba(230, 20, 20, 255);
        let spot = Rect::new(sw / 2.0 - 100.0, sh / 2.0 - 60.0, 200.0, 120.0);
        let panel = Panel::new(x, spot, false).ok();
        let shown = panel.as_ref().is_some_and(|p| {
            let mut canvas = Canvas::new(200, 120).expect("a canvas");
            if let Some(path) = draw::rounded(0.0, 0.0, 200.0, 120.0, 0.0, [false; 4]) {
                canvas.fill(&path, red);
            }
            p.show(x, &canvas).is_ok()
        });
        let is_red = |c: Option<[u8; 3]>| c.is_some_and(|c| c[0] > 200 && c[1] < 60 && c[2] < 60);
        let over = |x: &X| {
            let p = panel.as_ref().map(|p| p.window)?;
            Some((stacked(x, p)?, stacked(x, w)?))
        };
        let drawn =
            until(|| is_red(on_screen(x, (sw / 2.0) as i16, (sh / 2.0) as i16)).then_some(()));
        run.check(
            "HudKata's own window shows over a window in full screen",
            shown && drawn.is_some() && over(x).is_some_and(|(p, k)| p > k),
            json!({ "stacked": over(x), "screen": on_screen(x, (sw / 2.0) as i16, (sh / 2.0) as i16) }),
        );
        // KWin restacks as the focus moves: HudKata's window stays over it, unraised.
        let mut moved_over = None;
        if let Some(o) = o {
            let _ = x.activate(o);
            let went = until(|| (x.active() == Some(o)).then_some(()));
            let above = until(|| {
                managed(x, o)
                    .zip(managed(x, w))
                    .is_some_and(|(a, b)| a > b)
                    .then_some(())
            });
            run.check(
                "another window given the focus goes over it, which stays in full screen",
                went.is_some() && above.is_some() && x.full_screen(w) && x.frame(w) == Some(display),
                json!({ "active": x.active(), "other": managed(x, o), "it": managed(x, w), "fullScreen": x.full_screen(w), "frame": rect(x.frame(w)) }),
            );
            moved_over = Some(o);
        }
        let _ = x.activate(w);
        let back = until(|| (x.active() == Some(w)).then_some(()));
        let top = until(|| {
            moved_over
                .is_none_or(|o| managed(x, w).zip(managed(x, o)).is_some_and(|(a, b)| a > b))
                .then_some(())
        });
        run.check(
            "given the focus back, it's over the other again, in full screen",
            back.is_some() && top.is_some() && x.full_screen(w) && x.frame(w) == Some(display),
            json!({ "active": x.active(), "it": managed(x, w), "fullScreen": x.full_screen(w), "frame": rect(x.frame(w)) }),
        );
        std::thread::sleep(Duration::from_millis(300));
        run.check(
            "HudKata's own window stays over it as KWin restacks",
            over(x).is_some_and(|(p, k)| p > k)
                && is_red(on_screen(x, (sw / 2.0) as i16, (sh / 2.0) as i16)),
            json!({ "stacked": over(x), "screen": on_screen(x, (sw / 2.0) as i16, (sh / 2.0) as i16) }),
        );
        if let Some(p) = panel {
            p.destroy(x);
        }
        let _ = x.set_full_screen(w, false);
        let restored = until(|| (!x.full_screen(w) && x.frame(w) == before).then_some(()));
        run.check(
            "out of full screen, it's back at its frame",
            restored.is_some(),
            json!({ "frame": rect(x.frame(w)), "before": rect(before) }),
        );
    }

    /// `w`'s map state, in words; none, it has gone.
    fn map_state(x: &X, w: Window) -> Option<&'static str> {
        withdraw::map_state(x, w).map(|s| match s {
            MapState::UNMAPPED => "unmapped",
            MapState::UNVIEWABLE => "unviewable",
            _ => "viewable",
        })
    }

    /// Whether `w` is withdrawn as HudKata withdraws it (A4.1): unmapped, let go by the window
    /// manager, out of its client list, and marked.
    fn withdrawn_now(x: &X, w: Window) -> bool {
        map_state(x, w) == Some("unmapped")
            && !x.clients().contains(&w)
            && withdraw::mark_of(x, w).is_some()
    }

    /// Asks the window manager, as a pager, to add `states` to `w`'s, or take them off
    /// (`_NET_WM_STATE`).
    fn set_states(x: &X, w: Window, on: bool, states: [u32; 2]) {
        use x11rb::protocol::xproto::{ClientMessageEvent, EventMask};
        let e = ClientMessageEvent::new(
            32,
            w,
            x.atoms._NET_WM_STATE,
            [u32::from(on), states[0], states[1], 2, 0],
        );
        let _ = x.conn.send_event(
            false,
            x.root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            e,
        );
        let _ = x.conn.flush();
    }

    fn atom(x: &X, name: &str) -> u32 {
        x.conn
            .intern_atom(false, name.as_bytes())
            .ok()
            .and_then(|c| c.reply().ok())
            .map_or(0, |r| r.atom)
    }

    /// R5.2, A4.1: withdrawing itself, as the driver withdraws a window, under every window manager
    /// whatever its rule says there (it works under all of them): KWrite's window withdrawn where it
    /// shows, then mapped back there, its app's size hints its own again; maximized, then kept on
    /// top, its state kept across it, as every window manager takes it off a window it lets go and
    /// reads it back as it maps one; and withdrawn by a HudKata that is then killed ([`killed`]).
    fn withdrawing(run: &mut Run, x: &X, w: Window) {
        let hints = withdraw::size_hints(x, w);
        let shown = moved(x, w, (300, 200)).unwrap_or(Rect::new(300.0, 200.0, 0.0, 0.0));
        let went = withdraw::withdraw(x, w, shown).map_err(|e| e.to_string());
        run.check(
            "withdrawn, it's let go, unmapped, marked and in the save-set",
            went.as_ref().is_ok_and(|(gone, saved)| *gone && *saved) && withdrawn_now(x, w),
            json!({ "let go, saved": went, "map state": map_state(x, w),
                    "managed": x.clients().contains(&w), "marked": withdraw::mark_of(x, w).is_some() }),
        );
        let stamped = withdraw::map_back_stamped(x, w, shown).map_err(|e| e.to_string());
        let back = stamped.as_ref().map(|m| m.managed).map_err(Clone::clone);
        let time = stamped
            .as_ref()
            .ok()
            .map(|m| json!({ "user time": m.time, "held": m.held, "flags as managed": m.flags_managed,
                             "asked again from": m.asked_from.iter().map(|r| rect(Some(*r))).collect::<Vec<_>>() }));
        let landed = settled(x, w);
        run.check(
            "withdrawn, mapped back where it showed, its hints its app's again, its mark gone",
            back == Ok(true)
                && landed.is_some_and(|f| withdraw::near(f, shown))
                && withdraw::size_hints(x, w) == hints
                && withdraw::mark_of(x, w).is_none(),
            json!({ "managed": back, "map back": time, "shown": rect(Some(shown)), "frame": rect(landed),
                    "hints": withdraw::size_hints(x, w), "before": hints,
                    "marked": withdraw::mark_of(x, w).is_some() }),
        );
        for (name, states) in [
            (
                "maximized",
                [
                    atom(x, "_NET_WM_STATE_MAXIMIZED_VERT"),
                    atom(x, "_NET_WM_STATE_MAXIMIZED_HORZ"),
                ],
            ),
            ("kept on top", [atom(x, "_NET_WM_STATE_ABOVE"), 0]),
        ] {
            let has = |x: &X| {
                let s = x.states(w);
                states.iter().filter(|a| **a != 0).all(|a| s.contains(a))
            };
            set_states(x, w, true, states);
            let on = until(|| has(x).then_some(())).is_some();
            let before = settled(x, w);
            let stamped = before.ok_or_else(|| "no frame".to_string()).and_then(|f| {
                withdraw::withdraw(x, w, f).map_err(|e| e.to_string())?;
                withdraw::map_back_stamped(x, w, f).map_err(|e| e.to_string())
            });
            let round = stamped.as_ref().map(|m| m.managed).map_err(Clone::clone);
            let time = stamped
                .as_ref()
                .ok()
                .map(|m| json!({ "user time": m.time, "held": m.held, "flags as managed": m.flags_managed,
                                 "asked again from": m.asked_from.iter().map(|r| rect(Some(*r))).collect::<Vec<_>>() }));
            let kept = until(|| has(x).then_some(())).is_some();
            let after = settled(x, w);
            run.check(
                &format!("its state kept: {name}, withdrawn and mapped back, it's {name} still"),
                on && round == Ok(true)
                    && kept
                    && after.zip(before).is_some_and(|(a, b)| withdraw::near(a, b)),
                json!({ "on before": on, "managed": round, "map back": time, "states": x.states(w),
                        "frame": rect(after), "before": rect(before) }),
            );
            // Back to normal, and to its size and place: a window manager that let it go forgets the
            // size it had before it was maximized.
            set_states(x, w, false, states);
            let _ = until(|| (!has(x)).then_some(()));
            let _ = settled(x, w);
            let _ = x.resize(w, shown.w as u32, shown.h as u32);
            let _ = until(|| {
                x.frame(w)
                    .filter(|f| (f.w - shown.w).abs() <= 1.0 && (f.h - shown.h).abs() <= 1.0)
            });
            let _ = moved(x, w, (shown.x as i32, shown.y as i32));
        }
        killed(run, x, w);
    }

    /// R2.7, A4.1: KWrite's window withdrawn by a HudKata (this test run again as a child,
    /// HUDKATA_X11_CHILD=withdraw, [`child`]) that is then killed with SIGKILL, so its connection
    /// closes as a crash closes it: the X server maps the window back by itself (the save-set), its
    /// window manager puts it where it showed, and its mark is still on it for the next start; which
    /// finds it by its mark and puts back what withdrawing it changed.
    fn killed(run: &mut Run, x: &X, w: Window) {
        use std::io::BufRead as _;
        let name = "withdrawn by a HudKata then killed (SIGKILL), the X server maps it back where it showed, marked";
        let hints = withdraw::size_hints(x, w);
        let shown = moved(x, w, (300, 200)).unwrap_or(Rect::new(300.0, 200.0, 0.0, 0.0));
        let args = [w as f64, shown.x, shown.y, shown.w, shown.h].map(|v| v.to_string());
        let started = std::env::current_exe().and_then(|exe| {
            Command::new(exe)
                .args(&args)
                .env("HUDKATA_X11_CHILD", "withdraw")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
        });
        let mut child = match started {
            Ok(c) => c,
            Err(e) => return run.check(name, false, json!({ "child": e.to_string() })),
        };
        // What it says once it has withdrawn the window, or nothing if it ends first.
        let out = child.stdout.take();
        let child = Started(child);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut line = String::new();
            if let Some(o) = out {
                let _ = std::io::BufReader::new(o).read_line(&mut line);
            }
            let _ = tx.send(line);
        });
        let said = rx.recv_timeout(CEILING).unwrap_or_default();
        let withdrawn = withdrawn_now(x, w);
        // SIGKILL: its connection closes as a crash closes it, nothing undone.
        drop(child);
        let mapped = until(|| (map_state(x, w) != Some("unmapped")).then_some(())).is_some();
        let managed = until(|| withdraw::managed(x, w).then_some(())).is_some();
        let landed = settled(x, w);
        let marked = withdraw::mark_of(x, w).is_some();
        run.check(
            name,
            said.trim() == "withdrawn"
                && withdrawn
                && mapped
                && managed
                && landed.is_some_and(|f| withdraw::near(f, shown))
                && marked,
            json!({ "the child said": said.trim(), "withdrawn before": withdrawn, "mapped": mapped,
                    "managed": managed, "frame": rect(landed), "shown": rect(Some(shown)),
                    "marked": marked }),
        );
        let put = withdraw::map_back(x, w, shown).map_err(|e| e.to_string());
        run.check(
            "found by its mark after, its hints are its app's again, its mark gone",
            put == Ok(true)
                && withdraw::size_hints(x, w) == hints
                && withdraw::mark_of(x, w).is_none(),
            json!({ "managed": put, "hints": withdraw::size_hints(x, w), "before": hints,
                    "marked": withdraw::mark_of(x, w).is_some() }),
        );
    }

    /// The child of [`killed`] (HUDKATA_X11_CHILD=withdraw; the window's id, then the frame it shows
    /// at, its arguments): on a connection of its own, it withdraws the window as the driver does,
    /// says `withdrawn` once the window manager has let it go and it's in the save-set, then waits to
    /// be killed, or for its parent to close its input.
    pub fn child(what: &str) -> i32 {
        use std::io::{Read as _, Write as _};
        let args: Vec<f64> = std::env::args()
            .skip(1)
            .filter_map(|a| a.parse().ok())
            .collect();
        let (Ok(x), "withdraw", [w, fx, fy, fw, fh]) = (X::connect(), what, args.as_slice()) else {
            println!("not started");
            return 1;
        };
        let shown = Rect::new(*fx, *fy, *fw, *fh);
        match withdraw::withdraw(&x, *w as Window, shown) {
            Ok((true, true)) => println!("withdrawn"),
            Ok((let_go, saved)) => println!("withdrawn, let go {let_go}, saved {saved}"),
            Err(e) => println!("not withdrawn: {e}"),
        }
        let _ = std::io::stdout().flush();
        let _ = std::io::stdin().read_to_end(&mut Vec::new());
        0
    }

    /// The screen's one active CRTC: it, its first output, and how it's set (its place, mode and
    /// rotation), with the configuration's timestamp a change of it must give.
    struct Crtc {
        crtc: u32,
        output: u32,
        x: i16,
        y: i16,
        mode: u32,
        rotation: x11rb::protocol::randr::Rotation,
        config: u32,
    }

    fn active_crtc(x: &X) -> Option<Crtc> {
        use x11rb::protocol::randr::ConnectionExt as _;
        let res = x
            .conn
            .randr_get_screen_resources_current(x.root)
            .ok()?
            .reply()
            .ok()?;
        res.crtcs.iter().find_map(|c| {
            let i = x
                .conn
                .randr_get_crtc_info(*c, res.config_timestamp)
                .ok()?
                .reply()
                .ok()?;
            (i.mode != 0).then_some(())?;
            Some(Crtc {
                crtc: *c,
                output: *i.outputs.first()?,
                x: i.x,
                y: i.y,
                mode: i.mode,
                rotation: i.rotation,
                config: res.config_timestamp,
            })
        })
    }

    /// The screen's size as the X server has it now (the root's geometry), in pixels: this
    /// connection's `X::size` follows only the events it's given.
    fn root_now(x: &X) -> (u16, u16) {
        x.conn
            .get_geometry(x.root)
            .ok()
            .and_then(|c| c.reply().ok())
            .map_or(x.size, |g| (g.width, g.height))
    }

    /// Sets `c`'s CRTC to `mode` at its place, then the screen to `size` (pixels, and millimeters
    /// in proportion to the screen's first), in the order that keeps the CRTC within the screen:
    /// the CRTC first when the screen gets smaller, last when it gets larger.
    fn set_screen(x: &X, c: &Crtc, mode: u32, size: (u16, u16), first: (u16, u16)) -> bool {
        use x11rb::protocol::randr::{ConnectionExt as _, SetConfig};
        let s = &x.conn.setup().roots[x.screen];
        let mm = |px: u16, of: u16, mm: u16| u32::from(mm) * u32::from(px) / u32::from(of.max(1));
        let (mw, mh) = (
            mm(size.0, first.0, s.width_in_millimeters),
            mm(size.1, first.1, s.height_in_millimeters),
        );
        let crtc = || {
            let config = active_crtc(x).map_or(c.config, |now| now.config);
            x.conn
                .randr_set_crtc_config(
                    c.crtc,
                    x11rb::CURRENT_TIME,
                    config,
                    c.x,
                    c.y,
                    mode,
                    c.rotation,
                    &[c.output],
                )
                .ok()
                .and_then(|r| r.reply().ok())
                .is_some_and(|r| r.status == SetConfig::SUCCESS)
        };
        let screen = || {
            x.conn
                .randr_set_screen_size(x.root, size.0, size.1, mw, mh)
                .ok()
                .is_some_and(|r| r.check().is_ok())
        };
        let now = root_now(x);
        let steps: [&dyn Fn() -> bool; 2] = if size.0 < now.0 || size.1 < now.1 {
            [&crtc, &screen]
        } else {
            [&screen, &crtc]
        };
        steps.iter().all(|step| step())
    }

    /// A client's idea of the screen's size (`X::follow`), once it has heard every event it has, at
    /// `want`; or what it is when the ceiling passes.
    fn follows(heard: &mut X, want: (u16, u16)) -> bool {
        until(|| {
            while let Ok(Some(e)) = heard.conn.poll_for_event() {
                heard.follow(&e);
            }
            (heard.size == want).then_some(())
        })
        .is_some()
    }

    /// R6.5, A4.1: the screen made smaller through RandR, as a display unplugged leaves it, then its
    /// size again, as one plugged back. A connection that hears RandR's screen change as the driver
    /// does (`SCREEN_CHANGE`) follows each size (`X::follow`, which the driver's `translate` calls),
    /// and what's measured against the whole screen with it: where a parked window goes
    /// (`slide::parked`), and the displays (`driver::displays`). On Xvfb's one output, a 1280 by
    /// 720 mode is made for it and its CRTC set to that before the screen (a CRTC must fit in the
    /// screen), then each is put back, and the mode taken away.
    fn screen_resized(run: &mut Run, x: &X) {
        use hudkata_core::places::parking_corner;
        use x11rb::protocol::randr::{ConnectionExt as _, ModeInfo, NotifyMask};
        let name = "the screen made smaller, then its size again: a client that hears RandR follows it, and the parking corner and the displays with it";
        let Ok(mut heard) = X::connect() else {
            return run.check(name, false, json!("no second connection"));
        };
        let selected = heard
            .conn
            .randr_select_input(heard.root, NotifyMask::SCREEN_CHANGE)
            .ok()
            .is_some_and(|c| c.check().is_ok());
        let first = x.size;
        let Some(c) = active_crtc(x).filter(|_| selected) else {
            return run.check(name, false, json!({ "selected": selected, "crtc": null }));
        };
        let small = (1280u16, 720u16);
        let label = b"1280x720";
        let info = ModeInfo {
            width: small.0,
            height: small.1,
            dot_clock: 74_250_000,
            hsync_start: 1390,
            hsync_end: 1430,
            htotal: 1650,
            vsync_start: 725,
            vsync_end: 730,
            vtotal: 750,
            name_len: label.len() as u16,
            ..Default::default()
        };
        let mode = x
            .conn
            .randr_create_mode(x.root, info, label)
            .ok()
            .and_then(|r| r.reply().ok())
            .map(|r| r.mode);
        let added = mode.is_some_and(|m| {
            x.conn
                .randr_add_output_mode(c.output, m)
                .ok()
                .is_some_and(|r| r.check().is_ok())
        });
        let mut seen = serde_json::Map::new();
        let mut ok = added;
        if let (true, Some(m)) = (added, mode) {
            for (step, mode, size) in [("smaller", m, small), ("back", c.mode, first)] {
                let set = set_screen(x, &c, mode, size, first);
                let followed = set && follows(&mut heard, size);
                let parked = slide::parked(&heard, Rect::new(0.0, 0.0, 0.0, 0.0));
                let displays = hudkata_linux::driver::displays(&heard, Scale::ONE);
                let corner = parking_corner(&displays);
                let right = parked == (i32::from(size.0), i32::from(size.1))
                    && corner == (f64::from(size.0), f64::from(size.1));
                ok &= followed && right;
                seen.insert(
                    step.into(),
                    json!({ "asked": [size.0, size.1], "set": set, "followed": followed,
                            "size": [heard.size.0, heard.size.1], "parked at": [parked.0, parked.1],
                            "the displays' parking corner": [corner.0, corner.1],
                            "displays": displays.iter().map(|d| rect(Some(d.frame))).collect::<Vec<_>>() }),
                );
                if !set {
                    break;
                }
            }
        }
        // Back as it was whatever happened: the CRTC's own mode at the screen's first size, and
        // the mode made for the check taken away.
        if root_now(x) != first || active_crtc(x).is_none_or(|now| now.mode != c.mode) {
            let _ = set_screen(x, &c, c.mode, first, first);
        }
        if let Some(m) = mode {
            let _ = x.conn.randr_delete_output_mode(c.output, m);
            let _ = x.conn.randr_destroy_mode(m);
            let _ = x.conn.flush();
        }
        seen.insert("mode made".into(), json!(added));
        run.check(name, ok, Value::Object(seen));
    }

    pub fn run() -> i32 {
        let dir =
            std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "results".into()));
        std::fs::create_dir_all(&dir).expect("the results folder");
        let mut run = Run {
            passed: true,
            seen: Default::default(),
            gaps: KnownGaps::for_test(
                std::path::Path::new(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../tests/linux/known-gaps"
                )),
                "x11_calls",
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
        let (sw, sh) = (x.size.0 as f64, x.size.1 as f64);
        run.measure("the display", json!([sw, sh]));
        // R5.2, A4.1: the window manager's way with a parked window, found as the driver finds it,
        // with a window of HudKata's own, before any app's: moved under KWin and xfwm4, withdrawn
        // under Muffin, Marco and Openbox (scripts/linux-session.sh's HUDKATA_WM, KWin when unset).
        let wm = std::env::var("HUDKATA_WM").unwrap_or_else(|_| "kwin".into());
        let started = Instant::now();
        let found = withdraw::parked_in_view(&x, Scale::ONE);
        let parked_in_view = found.answer;
        let want = match wm.as_str() {
            "kwin" | "xfwm4" => Some(false),
            "muffin" | "marco" | "openbox" => Some(true),
            _ => None,
        };
        run.check(
            "the window manager's way with a parked window, found with a window of HudKata's own: moved under KWin and xfwm4, withdrawn under Muffin, Marco and Openbox",
            parked_in_view.is_some() && want.is_none_or(|w| parked_in_view == Some(w)),
            json!({ "window manager": wm, "withdrawn": parked_in_view, "ms": started.elapsed().as_millis() as u64,
                    "test window": [found.size.0, found.size.1], "kept at": rect(found.kept) }),
        );
        let note = dir.join("note.txt");
        std::fs::write(&note, "A HudKata test window.\n").expect("the note");
        let kwrite = open("kwrite", &[note.to_str().unwrap()]).expect("KWrite starts");
        let other = open("xmessage", &["-geometry", "+1300+700", "The other window"])
            .expect("xmessage starts");
        let w = window_of(&x, kwrite.0.id());
        run.check("KWrite's window is listed", w.is_some(), json!(null));
        let Some(w) = w else { return 1 };
        // xmessage doesn't say its process (`_NET_WM_PID`): found by its title.
        let o = until(|| x.clients().into_iter().find(|c| x.title(*c) == "xmessage"));
        run.check("the other window is listed", o.is_some(), json!(null));
        run.measure("its title", json!(x.title(w)));
        let first = until(|| x.frame(w).filter(|f| f.w > 100.0));
        run.check("its frame", first.is_some(), rect(first));
        // What KWin's decoration adds round it, its title bar on top (left, right, top, bottom).
        run.measure("its decoration", json!(x.extents(w)));

        // Moving it: where KWin lets a window go.
        let to = moved(&x, w, (200, 150));
        run.check(
            "moved within the display, it goes there",
            to.is_some_and(|f| (f.x - 200.0).abs() <= 1.0 && (f.y - 150.0).abs() <= 1.0),
            rect(to),
        );
        // Wholly past an edge, as a parked window goes: what each window manager allows (R5.2).
        let fh = first.map_or(700, |f| f.h as i32);
        let fw = first.map_or(1200, |f| f.w as i32);
        for (name, at) in [
            ("moved wholly above the display's top", (200, -(fh + 100))),
            (
                "moved wholly past the display's right",
                (sw as i32 + 100, 150),
            ),
            ("moved wholly past the display's left", (-(fw + 100), 150)),
            ("moved above the display's top", (200, -300)),
            ("moved past the display's right", (sw as i32 + 50, 150)),
            ("moved past the display's bottom", (200, sh as i32 + 50)),
            ("moved past the display's left", (-2000, 150)),
            (
                "moved to the bottom-right corner, 40 pixels left in view",
                (sw as i32 - 40, sh as i32 - 40),
            ),
        ] {
            let got = moved(&x, w, at);
            run.measure(name, json!({ "asked": [at.0, at.1], "got": rect(got) }));
        }
        moved(&x, w, (200, 150));

        // Hidden as minimizing does, and shown again with the focus.
        let _ = x.activate(w);
        let focused = until(|| (x.active() == Some(w)).then_some(()));
        run.check(
            "given the focus, it has it",
            focused.is_some(),
            json!(x.active()),
        );
        let _ = x.minimize(w);
        let hidden = until(|| x.hidden(w).then_some(()));
        run.check(
            "minimized, it's hidden",
            hidden.is_some(),
            json!(x.hidden(w)),
        );
        let _ = x.activate(w);
        let back = until(|| (!x.hidden(w) && x.active() == Some(w)).then_some(()));
        run.check(
            "activated, it's shown with the focus",
            back.is_some(),
            json!({ "hidden": x.hidden(w), "active": x.active() }),
        );
        let after = x.frame(w);
        run.check(
            "shown again, it's where it was",
            after.is_some_and(|f| (f.x - 200.0).abs() <= 1.0 && (f.y - 150.0).abs() <= 1.0),
            rect(after),
        );

        // The focus given away and back, as a pager may (R3.3).
        if let Some(o) = o {
            let _ = x.activate(o);
            let away = until(|| (x.active() == Some(o)).then_some(()));
            let _ = x.activate(w);
            let returned = until(|| (x.active() == Some(w)).then_some(()));
            run.check(
                "the focus goes to another window and back",
                away.is_some() && returned.is_some(),
                json!({ "active": x.active() }),
            );
        }

        // The prefix: Ctrl, Ctrl, from the raw key events (R3.6).
        let keys = Keys::listen(&x);
        run.check(
            "the raw key events are ours",
            keys.is_ok(),
            json!(keys.as_ref().err().map(|e| e.to_string())),
        );
        if let (Ok(mut keys), Some(ctrl)) = (keys, keys::code_of(&x, CONTROL_L)) {
            // Read once both taps are typed, as a busy HudKata would: timed by the X server's
            // stamps, they are still the prefix.
            let mut prefix = Prefix::new(Modifier::Ctrl);
            let _ = keys::taps(&x, ctrl, 2);
            let mut fired = false;
            let mut heard = Vec::new();
            let end = Instant::now() + Duration::from_secs(2);
            while Instant::now() < end && !fired {
                match x.conn.poll_for_event() {
                    Ok(Some(e)) => match keys.read(&e) {
                        Some(Raw::Flags(held, at)) => {
                            heard.push(at.as_millis() as u64);
                            fired = prefix.flags(held, at) == Step::Prefix;
                        }
                        Some(Raw::KeyDown) => {
                            prefix.key();
                        }
                        Some(Raw::Press | Raw::Solo(..)) => {}
                        None => {}
                    },
                    _ => std::thread::sleep(Duration::from_millis(5)),
                }
            }
            run.check(
                "Ctrl, Ctrl is the prefix",
                fired,
                json!({ "events": heard.len(), "ms": heard.iter().map(|t| t.saturating_sub(heard[0])).collect::<Vec<_>>() }),
            );
        }

        // Its picture, from the Composite extension.
        let _ = x.activate(w);
        std::thread::sleep(Duration::from_millis(300));
        let started = Instant::now();
        let p = picture::picture(&x, w);
        let took = started.elapsed().as_secs_f64() * 1000.0;
        let frame = x.frame(w);
        match p {
            Ok(p) => {
                let colors = p.colors(16);
                run.check(
                    "its picture is its frame's size, and not blank",
                    frame.is_some_and(|f| {
                        (f.w - p.size.0 as f64).abs() <= 2.0 && (f.h - p.size.1 as f64).abs() <= 2.0
                    }) && colors > 1,
                    json!({ "size": [p.size.0, p.size.1], "frame": rect(frame), "colors": colors }),
                );
                run.measure("its picture took, ms", json!(took));
            }
            Err(e) => run.check(
                "its picture is its frame's size, and not blank",
                false,
                json!(e.to_string()),
            ),
        }

        // Its picture made a third its size on the X server, through XRender, as the rolodex's cards
        // are (R10.7): that size, and on the whole the same colors.
        let mean = |p: &picture::Picture| {
            let px = p.pixels.as_chunks::<4>().0;
            let n = px.len().max(1) as f64;
            (0..3)
                .map(|k| px.iter().map(|q| f64::from(q[k])).sum::<f64>() / n)
                .collect::<Vec<_>>()
        };
        let held = x.top_level(w).and_then(|top| overlay::hold(&x, top).ok());
        match held {
            None => run.check(
                "its picture made smaller on the X server",
                false,
                json!("not held"),
            ),
            Some(h) => {
                let to = (h.size.0 / 3, h.size.1 / 3);
                let started = Instant::now();
                let small = picture::Scaler::new(&x)
                    .and_then(|s| s.scale(&x, h.pixmap, h.visual, h.size, to));
                let took = started.elapsed().as_secs_f64() * 1000.0;
                let whole = picture::picture(&x, w).ok();
                match (small, whole) {
                    (Ok(s), Some(full)) => {
                        let _ = s.save_png(&dir.join("rolodex-card.png"));
                        let (a, b) = (mean(&s), mean(&full));
                        let off = a
                            .iter()
                            .zip(&b)
                            .map(|(a, b)| (a - b).abs())
                            .fold(0.0, f64::max);
                        run.check(
                            "its picture made smaller on the X server",
                            s.size == to && s.colors(16) > 1 && off < 12.0,
                            json!({ "size": [s.size.0, s.size.1], "mean": a, "whole": b }),
                        );
                        run.measure("made smaller on the X server, ms", json!(took));
                    }
                    (s, _) => run.check(
                        "its picture made smaller on the X server",
                        false,
                        json!(s.err().map(|e| e.to_string())),
                    ),
                }
                let _ = overlay::release(&x, h);
            }
        }

        // R5.1, R5.4: a still of it, its pixmap copied into one of HudKata's, as a HUD set to slide
        // by a still takes it: the window's size, and the pixels the window shows now, but for the
        // few its text cursor's blink may change between the two.
        let still = x
            .top_level(w)
            .ok_or_else(|| "no top-level window".to_string())
            .and_then(|top| overlay::hold_still(&x, top).map_err(|e| e.to_string()));
        match still {
            Ok(h) => {
                let copy = picture::read(&x, h.pixmap).map_err(|e| e.to_string());
                let now = picture::picture(&x, w).map_err(|e| e.to_string());
                let differ = match (&copy, &now) {
                    (Ok(c), Ok(n)) if c.size == n.size && c.colors(16) > 1 => {
                        let (a, b) = (c.pixels.as_chunks::<4>().0, n.pixels.as_chunks::<4>().0);
                        let off = a.iter().zip(b).filter(|(p, q)| p[..3] != q[..3]).count();
                        Some(off as f64 / a.len().max(1) as f64)
                    }
                    _ => None,
                };
                let same = differ.is_some_and(|d| d < 0.01);
                run.check(
                    "a still of it is a copy of its pixmap, the same as it shows",
                    same,
                    json!({
                        "still": copy.as_ref().map(|c| [c.size.0, c.size.1]).map_err(Clone::clone),
                        "now": now.as_ref().map(|n| [n.size.0, n.size.1]).map_err(Clone::clone),
                        "differ": differ,
                    }),
                );
                let _ = overlay::release(&x, h);
            }
            Err(e) => run.check(
                "a still of it is a copy of its pixmap, the same as it shows",
                false,
                json!(e),
            ),
        }

        // The slide (R4.2, A1.5): out of the top edge and back, in HudKata's overlay.
        let area = Rect::new(0.0, 0.0, sw, sh);
        let duration = SlideDuration::new(Duration::from_millis(250)).expect("a duration");
        match Overlay::new(&x, area) {
            Err(e) => run.check("HudKata's overlay", false, json!(e.to_string())),
            Ok(mut overlay) => {
                run.check(
                    "the overlay lets every click through",
                    overlay.takes_clicks(&x).is_ok_and(|t| !t),
                    json!(null),
                );
                let size = x.frame(w).map(|f| (f.w, f.h)).unwrap_or((600.0, 400.0));
                let shown = Edge::Top.docked(size.0, size.1, area);
                let at = moved(&x, w, (shown.x as i32, shown.y as i32));
                run.check("docked at the top", at == Some(shown), rect(at));
                // The picture draws in the overlay: its window shows the window's pixels.
                let mut picture_colormap = None;
                if let Some(top) = x.top_level(w) {
                    let _ = overlay.show(&x, top, shown);
                    std::thread::sleep(Duration::from_millis(100));
                    let seen = overlay
                        .picture_window()
                        .and_then(|p| picture::shown(&x, p).ok());
                    let source = picture::picture(&x, w).ok();
                    run.check(
                        "the overlay's picture shows the window",
                        seen.as_ref().is_some_and(|p| p.colors(16) > 1)
                            && seen.as_ref().map(|p| p.size) == source.as_ref().map(|p| p.size),
                        json!({ "colors": seen.as_ref().map(|p| p.colors(16)), "size": seen.as_ref().map(|p| [p.size.0, p.size.1]) }),
                    );
                    // Held while the picture shows, gone once it's taken away.
                    let c = overlay.picture_colormap();
                    let before = c.map(|c| !colormap_gone(&x, c));
                    let _ = overlay.hide(&x);
                    picture_colormap = c.zip(before).map(|(c, b)| (b, colormap_gone(&x, c)));
                }
                let summary = |m: &Measured| {
                    let n = m.intervals.len().max(1) as f64;
                    let mean = m.intervals.iter().sum::<f64>() / n;
                    let worst = m.intervals.iter().cloned().fold(0.0, f64::max);
                    json!({ "frames": m.positions.len(), "mean ms": mean, "longest ms": worst,
                            "first": rect(m.positions.first().copied()), "last": rect(m.positions.last().copied()),
                            "map back": m.mapped_back.as_ref().map(|b| json!({ "user time": b.time, "held": b.held, "flags as managed": b.flags_managed,
                                "asked again from": b.asked_from.iter().map(|r| rect(Some(*r))).collect::<Vec<_>>() })) })
                };
                let out = slide::slide_out(
                    &x,
                    &mut overlay,
                    w,
                    shown,
                    Edge::Top,
                    area,
                    duration,
                    parked_in_view,
                );
                match &out {
                    Ok((m, _)) => {
                        run.check(
                            "slid out: the picture starts at the window and ends past the top",
                            near(m.positions.first(), shown)
                                && near(m.positions.last(), Edge::Top.beyond(shown, area)),
                            summary(m),
                        );
                        run.measure("the slide out", summary(m));
                    }
                    Err(e) => run.check("slid out", false, json!(e.to_string())),
                }
                // R5.2, R5.6, A4.1: parked at the bottom-right corner, wholly past the display under
                // KWin, or what the window manager keeps on the display under the HUD window, which
                // covers it (xfwm4), still mapped; or, the window manager keeping more of it in view
                // (Openbox, Muffin, Marco), withdrawn: unmapped, let go, marked, and in the save-set.
                // Which, by the driver's own rule (`places::shows_past_hud_window`).
                let displays = hudkata_linux::driver::displays(&x, Scale::ONE);
                let away = out.as_ref().ok().map(|(_, a)| a);
                let withdrawn = matches!(away, Some(slide::Away::Withdrawn { .. }));
                let out_of_sight = match away {
                    Some(slide::Away::Parked(_)) => {
                        x.frame(w).is_some_and(|f| {
                            !hudkata_core::places::shows_past_hud_window(&displays, f)
                        }) && !x.hidden(w)
                            && x.viewable(w)
                    }
                    Some(slide::Away::Withdrawn { let_go, saved, .. }) => {
                        *let_go && *saved && withdrawn_now(&x, w)
                    }
                    None => false,
                };
                let kept = match away {
                    Some(slide::Away::Parked(k) | slide::Away::Withdrawn { kept: k, .. }) => *k,
                    None => None,
                };
                run.check(
                    "out of sight, it's parked past the display, or under the HUD window, still mapped, or withdrawn",
                    out_of_sight,
                    json!({ "withdrawn": withdrawn, "kept at": rect(kept), "frame": rect(x.frame(w)),
                            "hidden": x.hidden(w), "map state": map_state(&x, w),
                            "managed": x.clients().contains(&w),
                            "marked": withdraw::mark_of(&x, w).is_some() }),
                );
                let a = &x.atoms;
                // KDE's own state for Alt+Tab, which only KWin keeps: other window managers drop
                // a state they don't know, and leave a window out of their switchers by the
                // taskbar's (scripts/linux-session.sh's HUDKATA_WM, KWin when unset).
                let kwin = std::env::var("HUDKATA_WM").map_or(true, |wm| wm == "kwin");
                let mut skips = vec![a._NET_WM_STATE_SKIP_TASKBAR, a._NET_WM_STATE_SKIP_PAGER];
                if kwin {
                    skips.push(a._KDE_NET_WM_STATE_SKIP_SWITCHER);
                }
                // Withdrawn, no window manager holds it to list it anywhere.
                let unlisted = if withdrawn {
                    !x.clients().contains(&w) && !x.stacking().contains(&w)
                } else {
                    until(|| {
                        let s = x.states(w);
                        skips.iter().all(|k| s.contains(k)).then_some(())
                    })
                    .is_some()
                };
                run.check(
                    "out of sight, it's out of the taskbar, the pager and Alt+Tab",
                    unlisted,
                    json!({ "states": x.states(w), "withdrawn": withdrawn }),
                );
                let unmapped = x
                    .conn
                    .get_window_attributes(overlay.window())
                    .ok()
                    .and_then(|c| c.reply().ok())
                    .is_some_and(|a| a.map_state == MapState::UNMAPPED);
                run.check("the overlay goes once it's out", unmapped, json!(null));
                std::thread::sleep(Duration::from_millis(300));
                // Its app's own size hints, as its mark keeps them while it's withdrawn.
                let app_hints = if withdrawn {
                    withdraw::mark_of(&x, w).map(|m| m.hints)
                } else {
                    None
                };
                let back = match &out {
                    Ok((_, away)) => {
                        slide::slide_in(&x, &mut overlay, w, shown, Edge::Top, area, duration, away)
                    }
                    Err(e) => Err(e.to_string().into()),
                };
                match &back {
                    Ok(m) => {
                        run.check(
                            "slid in: the picture ends at the window's frame, and the window is there",
                            near(m.positions.last(), shown) && x.frame(w) == Some(shown),
                            json!({ "slide": summary(m), "window": rect(x.frame(w)) }),
                        );
                        run.measure("the slide in", summary(m));
                        // R5.3, A4.1: withdrawn, the slide in maps it back at its shown frame, under
                        // its still, managed again; what withdrawing it changed put back.
                        if withdrawn {
                            let managed = withdraw::managed(&x, w);
                            let restored = app_hints
                                .as_ref()
                                .is_some_and(|h| withdraw::size_hints(&x, w) == *h);
                            run.check(
                                "withdrawn, the slide in maps it back at its shown frame, its hints its app's again",
                                managed
                                    && x.frame(w) == Some(shown)
                                    && withdraw::mark_of(&x, w).is_none()
                                    && restored,
                                json!({ "managed": managed, "frame": rect(x.frame(w)), "shown": rect(Some(shown)),
                                        "marked": withdraw::mark_of(&x, w).is_some(), "hints back": restored,
                                        "hints": withdraw::size_hints(&x, w) }),
                            );
                        }
                        let listed = until(|| {
                            let s = x.states(w);
                            skips.iter().all(|k| !s.contains(k)).then_some(())
                        });
                        run.check(
                            "back in view, it's in the taskbar, the pager and Alt+Tab again",
                            listed.is_some(),
                            json!(x.states(w)),
                        );
                    }
                    Err(e) => run.check("slid in", false, json!(e.to_string())),
                }
                // Staying docked (R2.6): moved, it's put back.
                if docked::watch(&x, w).is_ok() {
                    let _ = Command::new("xdotool")
                        .args(["windowmove", &w.to_string(), "500", "500"])
                        .status();
                    let mut corrected = 0;
                    let end = Instant::now() + Duration::from_secs(3);
                    while Instant::now() < end {
                        match x.conn.poll_for_event() {
                            Ok(Some(e)) => {
                                if docked::keep(&x, &e, w, shown).unwrap_or(false) {
                                    corrected += 1;
                                }
                            }
                            _ => {
                                if corrected > 0 && x.frame(w) == Some(shown) {
                                    break;
                                }
                                std::thread::sleep(Duration::from_millis(5));
                            }
                        }
                    }
                    run.check(
                        "moved, it's put back on its edge",
                        corrected > 0 && x.frame(w) == Some(shown),
                        json!({ "corrections": corrected, "frame": rect(x.frame(w)) }),
                    );
                }
                // Its colormaps go with its windows, which the X server keeps for as long as HudKata
                // is connected otherwise: the picture's as the picture is taken away, the overlay's
                // as it's let go. Each answers while its window is there, and gets BadColor after.
                let (window, colormap) = (overlay.window(), overlay.colormap());
                let held_before = !colormap_gone(&x, colormap);
                overlay.destroy(&x);
                let (gone, window_gone) = (
                    colormap_gone(&x, colormap),
                    x.conn
                        .get_window_attributes(window)
                        .ok()
                        .is_some_and(|c| c.reply().is_err()),
                );
                run.check(
                    "the overlay's colormaps go with its windows",
                    held_before && gone && window_gone && picture_colormap == Some((true, true)),
                    json!({ "overlay": [held_before, gone], "window gone": window_gone,
                            "picture's": picture_colormap }),
                );
            }
        }

        // HudKata's own windows (A4.1): the HUD window, idle and in HUD mode, drawn in Rust.
        // Its icon for HUD mode (R10.3): its own (`_NET_WM_ICON`, KDE Plasma 5's apps), or its
        // desktop file's (Plasma 6's offer none).
        let icon = x.icon(w);
        run.check(
            "KWrite's icon, its window's or its desktop file's",
            icon.as_ref()
                .is_some_and(|i| i.w > 0 && i.argb.len() == (i.w * i.h) as usize),
            json!(icon.as_ref().map(|i| [i.w, i.h])),
        );
        let spot = Rect::new(sw - 64.0, sh - 108.0, 64.0, 108.0);
        match HudWindow::new(&x, spot, true, Scale::ONE) {
            Err(e) => run.check("the HUD window", false, json!(e.to_string())),
            Ok(mut hw) => {
                let _ = hw.idle(&x);
                std::thread::sleep(Duration::from_millis(200));
                let tab = save(&x, hw.window(), &dir, "hud-window-idle");
                run.check(
                    "the HUD window's tab is dark, in the corner",
                    tab.as_ref()
                        .and_then(|p| pixel(p, 32, 90))
                        .is_some_and(|c| c[0] < 60 && c[3] > 200),
                    json!(tab.as_ref().and_then(|p| pixel(p, 32, 90))),
                );
                let one = HudId::from_char('1').expect("1");
                let two = HudId::from_char('2').expect("2");
                let views: Vec<SectorView> = [(one, icon.clone()), (two, None)]
                    .into_iter()
                    .zip(rings::layout(2))
                    .map(|((id, icon), sector)| SectorView { id, sector, icon })
                    .collect();
                let _ = hw.open(&x, &views, None);
                std::thread::sleep(Duration::from_millis(200));
                let shown = save(&x, hw.window(), &dir, "hud-mode");
                let d = hudwindow::DROPS;
                let colors_right = views.iter().all(|v| {
                    // Just inside its inner edge, at its middle angle: clear of its icon and its id.
                    let (_, am) = v.sector.middle();
                    let r = v.sector.r0 + 5.0;
                    let (px, py) = (d + r * am.cos(), d - r * am.sin());
                    let want = hudwindow::hud_color(v.id);
                    shown
                        .as_ref()
                        .and_then(|p| pixel(p, px as u32, py as u32))
                        .is_some_and(|c| c == [want.0, want.1, want.2, 255])
                });
                run.check(
                    "HUD mode shows each HUD's sector in its color",
                    colors_right,
                    json!(shown.as_ref().map(|p| [p.size.0, p.size.1])),
                );

                // A shown HUD's frame and tab, round KWrite docked at the top (R4.9).
                let mut fonts = Fonts::new();
                if let Some(win) = x.frame(w)
                    && let Some((area, canvas)) =
                        views::frame(&mut fonts, win, Edge::Top, one, false, Scale::ONE)
                    && let Ok(panel) = Panel::new(&x, area, true)
                {
                    let f = hudkata_core::frame::frame(win, Edge::Top);
                    let local = |r: Rect| Rect::new(r.x - area.x, r.y - area.y, r.w, r.h);
                    let mut takes: Vec<Rect> = f.strips.iter().map(|r| local(*r)).collect();
                    takes.push(local(f.tab));
                    let _ = panel.take_clicks_in(&x, &takes);
                    let _ = panel.show(&x, &canvas);
                    std::thread::sleep(Duration::from_millis(200));
                    let p = save(&x, panel.window, &dir, "frame");
                    let want = hudwindow::hud_color(one);
                    let left = p.as_ref().and_then(|p| {
                        pixel(
                            p,
                            (win.x - hudkata_core::frame::PAD - area.x) as u32,
                            (win.y + win.h / 2.0 - area.y) as u32,
                        )
                    });
                    run.check(
                        "a shown HUD's frame runs along its window in its color",
                        left.is_some_and(|c| c[..3] == [want.0, want.1, want.2]),
                        json!(left),
                    );
                    let _ = panel.hide(&x);
                }
                // The id picker, on KWrite's HUD (R10.6), and a sector's label (R10.3).
                if let Some(canvas) = views::picker(&mut fonts, one, &[two], None, 1.0, Scale::ONE)
                    && let Ok(panel) = Panel::new(
                        &x,
                        Rect::new(
                            sw / 2.0 - 182.0,
                            sh / 2.0 - 182.0,
                            canvas.pixmap.width() as f64,
                            canvas.pixmap.height() as f64,
                        ),
                        true,
                    )
                {
                    let _ = panel.show(&x, &canvas);
                    std::thread::sleep(Duration::from_millis(200));
                    let p = save(&x, panel.window, &dir, "picker");
                    run.check(
                        "the id picker shows",
                        p.is_some_and(|p| p.colors(16) > 8),
                        json!(null),
                    );
                    let _ = panel.hide(&x);
                }
                let text = format!("1  {}", x.title(w));
                if let Some(canvas) = views::label(&mut fonts, &text, one, Scale::ONE)
                    && let Ok(panel) = Panel::new(
                        &x,
                        Rect::new(
                            sw - 500.0,
                            sh - 300.0,
                            canvas.pixmap.width() as f64,
                            canvas.pixmap.height() as f64,
                        ),
                        false,
                    )
                {
                    let _ = panel.show(&x, &canvas);
                    std::thread::sleep(Duration::from_millis(200));
                    let p = save(&x, panel.window, &dir, "label");
                    run.check(
                        "a sector's label shows",
                        p.is_some_and(|p| p.colors(16) > 4),
                        json!(text),
                    );
                    // A panel let go frees its graphics context and colormap too: freeing them
                    // again is an error, as they're gone.
                    let (gc, colormap) = (panel.gc, panel.colormap);
                    panel.destroy(&x);
                    let gone = |r: Result<x11rb::cookie::VoidCookie<'_, _>, _>| {
                        r.ok().is_some_and(|c| c.check().is_err())
                    };
                    let (gc_gone, colormap_gone) = (
                        gone(x.conn.free_gc(gc)),
                        gone(x.conn.free_colormap(colormap)),
                    );
                    run.check(
                        "a panel let go frees its graphics context and colormap",
                        gc_gone && colormap_gone,
                        json!({ "gc": gc_gone, "colormap": colormap_gone }),
                    );
                }
            }
        }

        full_screen(&mut run, &x, &dir, o);
        withdrawing(&mut run, &x, w);
        screen_resized(&mut run, &x);

        drop((kwrite, other));
        let code = run.finish();
        let out = serde_json::to_string_pretty(&Value::Object(run.seen)).unwrap_or_default();
        let _ = std::fs::write(dir.join("x11-calls.json"), out);
        code
    }
}
