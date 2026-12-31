//! The X11 calls of A4.1, end to end (#54's proof of concept), in an X11 session with KWin
//! (`scripts/linux-session.sh`): run by the ci workflow's linux job and `scripts/linux.sh`. It opens
//! KWrite and asks of its window what HudKata will: its frame; whether KWin lets it go where it's
//! moved, beyond the display's edges too; hidden as minimizing does and shown again; the focus given
//! to it and back; the prefix's taps (Ctrl, Ctrl) seen in the raw key events; its picture, and made
//! smaller on the X server through XRender, as the rolodex's cards are; its slide out of the top edge
//! and back in HudKata's overlay, whose colormaps go with its windows; staying docked when moved; and
//! HudKata's own HUD window, idle and in HUD mode, drawn in Rust (kept as pictures in the results),
//! with KWrite's icon; and, for R5.2's proof of concept, windows withdrawn and mapped again
//! (`withdrawn`). Each check prints `ok` or `FAIL`; what was measured goes to the results folder
//! given (or `results`) as `x11-calls.json`. Give it a full path: `cargo test` runs it from
//! `crates/linux`. Exits with 1 if a check failed.

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
fn main() {
    // Run again as a child of its own by R5.2's proof of concept (`linux::child`).
    if let Ok(what) = std::env::var("HUDKATA_PROBE_CHILD") {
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

    fn until<T>(f: impl FnMut() -> Option<T>) -> Option<T> {
        until_within(CEILING, f)
    }

    /// [`until`] with a ceiling of its own, for what takes far longer than a window manager's
    /// answer.
    fn until_within<T>(within: Duration, mut f: impl FnMut() -> Option<T>) -> Option<T> {
        let end = Instant::now() + within;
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

    /// What one of R5.2's proof-of-concept rounds measured, by name.
    type Seen = serde_json::Map<String, Value>;

    /// Where a withdrawn window's client is placed before it's mapped again.
    const ASKED: (i32, i32) = (400, 300);

    /// The longest an app is given to start and show its window: a browser's first start in a
    /// container takes far longer than any window manager's answer (only a failure reaches it).
    const APP_START: Duration = Duration::from_secs(90);

    /// A request's source, for EWMH: a pager, as HudKata acts for the user.
    const PAGER: u32 = 2;

    /// R5.2's proof of concept for a window manager that keeps a window wholly on the display
    /// (Muffin, Marco; and Openbox, which keeps a strip of it in view; the owner, Dec 30): a window
    /// withdrawn as a client withdraws its own (ICCCM 4.1.4: unmapped, and a synthetic UnmapNotify
    /// to the root), then mapped again at a place set while no window manager holds it. Measured,
    /// not checked, under each window manager, in these rounds:
    ///
    /// 1. KWrite's window, as it is: whether the window manager lets it go (out of its client
    ///    list), how long that takes, whether KWrite lives on with its title, where the window
    ///    comes back, and how long.
    /// 2. The same, with its size hints (WM_NORMAL_HINTS) saying the user set that place
    ///    (USPosition), which ICCCM has a window manager keep; the app's hints put back after.
    /// 3. Its state across withdrawing: maximized, kept on top, and on another workspace (two
    ///    asked for, as a pager asks, where there's one), each set as a pager sets it. What the
    ///    window's `_NET_WM_STATE` and `_NET_WM_DESKTOP` hold once it's let go (EWMH has the window
    ///    manager take them off), then what it has once it's mapped again: as it is, then with the
    ///    state it had written on it before mapping, as EWMH lets a client ask for its first state.
    ///    The window is put back to normal, and to its size, after each.
    /// 4. HudKata dying while a window is withdrawn: a child process (this test, run again with
    ///    HUDKATA_PROBE_CHILD) withdraws KWrite's window on a connection of its own, puts it in that
    ///    connection's save-set, places it with USPosition and marks it (`_HUDKATA_WITHDRAWN`, its
    ///    frame before), then is killed. Whether the X server maps it again (the save-set), whether
    ///    the window manager manages it, how long each takes, where it lands, whether the mark is
    ///    still there for a HudKata started again to find, and whether KWrite lives on.
    /// 5. Other kinds of apps, each started afresh (its own settings, in a scratch folder) and
    ///    withdrawn with USPosition: GNOME Text Editor (GTK 4, its own title bar), Xed (GTK 3),
    ///    Firefox and Chromium; `{"installed": false}` for one not on PATH. Besides round 2's
    ///    figures: whether it maps itself again while withdrawn (watched for a fixed 2 s), whether
    ///    it lives on, whether it keeps drawing (its picture before and after, saved in the results
    ///    folder, compared at 16 by 16 points), its frame's extents, and GTK's (`_GTK_FRAME_EXTENTS`,
    ///    its shadows).
    ///
    /// gnome-text-editor, xed, firefox and chromium are in scripts/linux-packages-mint27.txt for this
    /// proof of concept only.
    fn withdrawn(run: &mut Run, x: &X, w: Window, pid: u32, dir: &std::path::Path) {
        for (round, user_set) in [
            ("withdrawn, then mapped again", false),
            (
                "withdrawn, then mapped again, its place the user's (USPosition)",
                true,
            ),
        ] {
            let seen = withdraw_once(x, w, "KWrite", &|| alive(pid), user_set, &mut |_| {});
            run.measure(
                &format!("{round} (R5.2's proof of concept)"),
                Value::Object(seen),
            );
        }
        states_withdrawn(run, x, w);
        withdrawn_by_the_dead(run, x, w, pid);
        apps_withdrawn(run, x, dir);
    }

    /// One round of withdrawing `w` and mapping it again (see [`withdrawn`]), whatever app's: `app`
    /// names it in what's measured, and `lives` says whether it runs. `during` measures more while
    /// it's withdrawn, before its place is set.
    fn withdraw_once(
        x: &X,
        w: Window,
        app: &str,
        lives: &dyn Fn() -> bool,
        user_set: bool,
        during: &mut dyn FnMut(&mut Seen),
    ) -> Seen {
        let before = moved(x, w, (300, 200));
        let title = x.title(w);
        let (gone, gone_ms) = let_go(x, w);
        let alive = lives();
        let lives_on = format!("{app} lives on");
        let parent = x
            .conn
            .query_tree(w)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|t| t.parent == x.root);
        let mut seen = Seen::new();
        during(&mut seen);
        let hints = size_hints(x, w);
        place(x, w, user_set, hints.as_deref());
        let (back, back_ms, landed) = map_again(x, w);
        if user_set {
            put_hints(x, w, hints.as_deref());
        }
        for (k, v) in [
            ("before", rect(before)),
            ("let go", json!(gone)),
            ("let go, ms", json!(gone_ms)),
            ("on the root while withdrawn", json!(parent)),
            (lives_on.as_str(), json!(alive)),
            ("its title the same after", json!(x.title(w) == title)),
            ("managed again", json!(back)),
            ("managed again, ms", json!(back_ms)),
            ("its client asked at", json!([ASKED.0, ASKED.1])),
            ("its client after", json!(client_at(x, w))),
            ("its frame after", rect(landed)),
            ("its extents", json!(x.extents(w))),
        ] {
            seen.insert(k.into(), v);
        }
        seen
    }

    /// Withdraws `w` as a client withdraws its own (ICCCM 4.1.4): unmapped, and a synthetic
    /// UnmapNotify sent to the root, for a window the window manager has unmapped already.
    fn withdraw(x: &X, w: Window) {
        use x11rb::protocol::xproto::{EventMask, UNMAP_NOTIFY_EVENT, UnmapNotifyEvent};
        let _ = x.conn.unmap_window(w);
        let event = UnmapNotifyEvent {
            response_type: UNMAP_NOTIFY_EVENT,
            sequence: 0,
            event: x.root,
            window: w,
            from_configure: false,
        };
        let _ = x.conn.send_event(
            false,
            x.root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            event,
        );
        let _ = x.conn.flush();
    }

    /// Withdraws `w` and waits for the window manager to let it go (out of its client list):
    /// whether it did, and how long it took, in milliseconds.
    fn let_go(x: &X, w: Window) -> (bool, f64) {
        let start = Instant::now();
        withdraw(x, w);
        let gone = until(|| (!x.clients().contains(&w)).then_some(()));
        (gone.is_some(), ms(start))
    }

    fn ms(t: Instant) -> f64 {
        t.elapsed().as_secs_f64() * 1000.0
    }

    /// `w`'s size hints (WM_SIZE_HINTS: 18 values, the flags first, then x and y), as the app set them.
    fn size_hints(x: &X, w: Window) -> Option<Vec<u32>> {
        use x11rb::protocol::xproto::AtomEnum;
        x.conn
            .get_property(
                false,
                w,
                AtomEnum::WM_NORMAL_HINTS,
                AtomEnum::WM_SIZE_HINTS,
                0,
                18,
            )
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32().map(|v| v.collect()))
    }

    /// Places withdrawn `w`'s client at [`ASKED`], while no window manager holds it; with
    /// `user_set`, its size hints (the app's `hints` otherwise kept) say the user set that place
    /// (USPosition, the first flag).
    fn place(x: &X, w: Window, user_set: bool, hints: Option<&[u32]>) {
        use x11rb::protocol::xproto::{AtomEnum, ConfigureWindowAux, PropMode};
        use x11rb::wrapper::ConnectionExt as _;
        let _ = x
            .conn
            .configure_window(w, &ConfigureWindowAux::new().x(ASKED.0).y(ASKED.1));
        if user_set {
            let mut h = hints.map(<[u32]>::to_vec).unwrap_or_default();
            h.resize(18, 0);
            h[0] |= 1;
            h[1] = ASKED.0 as u32;
            h[2] = ASKED.1 as u32;
            let _ = x.conn.change_property32(
                PropMode::REPLACE,
                w,
                AtomEnum::WM_NORMAL_HINTS,
                AtomEnum::WM_SIZE_HINTS,
                &h,
            );
        }
        let _ = x.conn.flush();
    }

    /// The app's own size hints back as they were: none, if it had none.
    fn put_hints(x: &X, w: Window, hints: Option<&[u32]>) {
        use x11rb::protocol::xproto::{AtomEnum, PropMode};
        use x11rb::wrapper::ConnectionExt as _;
        let _ = match hints {
            Some(h) => x.conn.change_property32(
                PropMode::REPLACE,
                w,
                AtomEnum::WM_NORMAL_HINTS,
                AtomEnum::WM_SIZE_HINTS,
                h,
            ),
            None => x.conn.delete_property(w, AtomEnum::WM_NORMAL_HINTS.into()),
        };
        let _ = x.conn.flush();
    }

    /// Maps withdrawn `w` and waits for the window manager to manage it: whether it did, how long
    /// it took, in milliseconds, and where its frame settled.
    fn map_again(x: &X, w: Window) -> (bool, f64, Option<Rect>) {
        let start = Instant::now();
        let _ = x.conn.map_window(w);
        let _ = x.conn.flush();
        let back = until(|| x.clients().contains(&w).then_some(()));
        let back_ms = ms(start);
        (back.is_some(), back_ms, settled(x, w))
    }

    /// Whether the process `pid` runs: there, and not a zombie waiting to be reaped.
    fn alive(pid: u32) -> bool {
        std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .ok()
            .and_then(|s| {
                s.rsplit_once(") ")
                    .map(|(_, rest)| !rest.starts_with(['Z', 'X']))
            })
            .unwrap_or(false)
    }

    /// Whether the X server still has window `w`.
    fn exists(x: &X, w: Window) -> bool {
        x.conn
            .get_window_attributes(w)
            .ok()
            .is_some_and(|c| c.reply().is_ok())
    }

    /// `w`'s own map state: unmapped, unviewable (mapped, its parent not) or viewable; none if
    /// it's gone.
    fn map_state(x: &X, w: Window) -> Option<&'static str> {
        let a = x.conn.get_window_attributes(w).ok()?.reply().ok()?;
        Some(match a.map_state {
            MapState::UNMAPPED => "unmapped",
            MapState::UNVIEWABLE => "unviewable",
            _ => "viewable",
        })
    }

    /// Where `w`'s client window is, on the screen.
    fn client_at(x: &X, w: Window) -> Option<[i16; 2]> {
        let at = x
            .conn
            .translate_coordinates(w, x.root, 0, 0)
            .ok()?
            .reply()
            .ok()?;
        Some([at.dst_x, at.dst_y])
    }

    /// The atom named `name`, made if the X server hasn't one yet.
    fn atom(x: &X, name: &str) -> u32 {
        x.conn
            .intern_atom(false, name.as_bytes())
            .ok()
            .and_then(|c| c.reply().ok())
            .map_or(0, |r| r.atom)
    }

    /// `w`'s 32-bit property `prop`, of any type; none if it isn't set.
    fn property(x: &X, w: Window, prop: u32) -> Option<Vec<u32>> {
        use x11rb::protocol::xproto::AtomEnum;
        x.conn
            .get_property(false, w, prop, AtomEnum::ANY, 0, 1024)
            .ok()?
            .reply()
            .ok()?
            .value32()
            .map(|v| v.collect())
    }

    /// The names of `atoms`, to read in the results.
    fn names(x: &X, atoms: &[u32]) -> Vec<String> {
        atoms
            .iter()
            .map(|a| {
                x.conn
                    .get_atom_name(*a)
                    .ok()
                    .and_then(|c| c.reply().ok())
                    .map_or_else(
                        || a.to_string(),
                        |r| String::from_utf8_lossy(&r.name).into(),
                    )
            })
            .collect()
    }

    /// Asks the window manager, as a pager does: a client message about `w` to the root.
    fn tell(x: &X, w: Window, kind: u32, data: [u32; 5]) {
        use x11rb::protocol::xproto::{ClientMessageEvent, EventMask};
        let e = ClientMessageEvent::new(32, w, kind, data);
        let _ = x.conn.send_event(
            false,
            x.root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            e,
        );
        let _ = x.conn.flush();
    }

    /// A state of a window that withdrawing might lose: states in `_NET_WM_STATE`, or a workspace.
    enum Kept {
        States(Vec<u32>),
        Desktop(u32),
    }

    /// Round 3 of [`withdrawn`]: KWrite's window maximized, kept on top and on another workspace,
    /// each withdrawn and mapped again, as it is and then with its state written on it.
    fn states_withdrawn(run: &mut Run, x: &X, w: Window) {
        let state = x.atoms._NET_WM_STATE;
        let desktop = atom(x, "_NET_WM_DESKTOP");
        let number = atom(x, "_NET_NUMBER_OF_DESKTOPS");
        let size = x.frame(w);
        let desktops = || property(x, x.root, number).and_then(|v| v.first().copied());
        let had = desktops();
        let asked_more = had.is_none_or(|n| n < 2);
        if asked_more {
            tell(x, x.root, number, [2, 0, 0, 0, 0]);
        }
        let have = until(|| desktops().filter(|n| *n >= 2)).or_else(desktops);
        let mut kinds = vec![
            (
                "maximized",
                Kept::States(vec![
                    atom(x, "_NET_WM_STATE_MAXIMIZED_VERT"),
                    atom(x, "_NET_WM_STATE_MAXIMIZED_HORZ"),
                ]),
            ),
            (
                "kept on top",
                Kept::States(vec![atom(x, "_NET_WM_STATE_ABOVE")]),
            ),
        ];
        if have.is_some_and(|n| n >= 2) {
            kinds.push(("on another workspace", Kept::Desktop(1)));
        } else {
            run.measure(
                "withdrawn on another workspace, then mapped again (R5.2's proof of concept)",
                json!({ "desktops": have, "had": had, "asked for 2": asked_more }),
            );
        }
        let read = |x: &X| {
            json!({
                "state": property(x, w, state).map(|s| names(x, &s)),
                "desktop": property(x, w, desktop),
            })
        };
        for (name, kind) in kinds {
            // Set as a pager sets it (EWMH): its states added, or its workspace changed.
            let set = |x: &X| {
                let start = Instant::now();
                match &kind {
                    Kept::States(s) => tell(
                        x,
                        w,
                        state,
                        [1, s[0], s.get(1).copied().unwrap_or(0), PAGER, 0],
                    ),
                    Kept::Desktop(d) => tell(x, w, desktop, [*d, PAGER, 0, 0, 0]),
                }
                let done = until(|| {
                    let on = match &kind {
                        Kept::States(s) => {
                            let now = x.states(w);
                            s.iter().all(|a| now.contains(a))
                        }
                        Kept::Desktop(d) => property(x, w, desktop) == Some(vec![*d]),
                    };
                    on.then_some(())
                });
                json!({ "set": done.is_some(), "ms": ms(start) })
            };
            let mut seen = Seen::new();
            seen.insert("set".into(), set(x));
            seen.insert("before".into(), read(x));
            let saved = (property(x, w, state), property(x, w, desktop));
            let hints = size_hints(x, w);
            for (round, written) in [("as it is", false), ("its state written on it", true)] {
                let mut r = Seen::new();
                if written {
                    // Set again, if mapping it as it was took it away.
                    r.insert("set again".into(), set(x));
                }
                let (gone, gone_ms) = let_go(x, w);
                r.insert("let go".into(), json!(gone));
                r.insert("let go, ms".into(), json!(gone_ms));
                r.insert("just after it's let go".into(), read(x));
                if written {
                    write_state(x, w, state, desktop, &saved);
                }
                place(x, w, true, hints.as_deref());
                let (back, back_ms, landed) = map_again(x, w);
                put_hints(x, w, hints.as_deref());
                r.insert("managed again".into(), json!(back));
                r.insert("managed again, ms".into(), json!(back_ms));
                r.insert("after".into(), read(x));
                r.insert("its frame after".into(), rect(landed));
                r.insert("its client after".into(), json!(client_at(x, w)));
                r.insert("viewable after".into(), json!(x.viewable(w)));
                seen.insert(round.into(), Value::Object(r));
            }
            // Back to normal: its states taken off, on the first workspace, its size as before.
            match &kind {
                Kept::States(s) => tell(
                    x,
                    w,
                    state,
                    [0, s[0], s.get(1).copied().unwrap_or(0), PAGER, 0],
                ),
                Kept::Desktop(_) => tell(x, w, desktop, [0, PAGER, 0, 0, 0]),
            }
            let normal = until(|| {
                let off = match &kind {
                    Kept::States(s) => {
                        let now = x.states(w);
                        s.iter().all(|a| !now.contains(a))
                    }
                    Kept::Desktop(_) => property(x, w, desktop) == Some(vec![0]),
                };
                off.then_some(())
            });
            seen.insert("back to normal".into(), json!(normal.is_some()));
            if let Some(f) = size {
                back_to(x, w, f);
            }
            run.measure(
                &format!("withdrawn {name}, then mapped again (R5.2's proof of concept)"),
                Value::Object(seen),
            );
        }
        if let (true, Some(n)) = (asked_more, had) {
            tell(x, x.root, number, [n, 0, 0, 0, 0]);
        }
    }

    /// Writes the window's `saved` state and workspace on withdrawn `w`, as EWMH lets a client ask
    /// for its first state before mapping it.
    fn write_state(
        x: &X,
        w: Window,
        state: u32,
        desktop: u32,
        saved: &(Option<Vec<u32>>, Option<Vec<u32>>),
    ) {
        use x11rb::protocol::xproto::{AtomEnum, PropMode};
        use x11rb::wrapper::ConnectionExt as _;
        if let Some(s) = &saved.0 {
            let _ = x
                .conn
                .change_property32(PropMode::REPLACE, w, state, AtomEnum::ATOM, s);
        }
        if let Some(d) = &saved.1 {
            let _ = x
                .conn
                .change_property32(PropMode::REPLACE, w, desktop, AtomEnum::CARDINAL, d);
        }
        let _ = x.conn.flush();
    }

    /// `w` back to the frame `f` it had: its size, then its place.
    fn back_to(x: &X, w: Window, f: Rect) {
        let same = |x: &X| x.frame(w).is_some_and(|n| n.w == f.w && n.h == f.h);
        if !same(x) {
            let _ = x.resize(w, f.w as u32, f.h as u32);
            let _ = until(|| same(x).then_some(()));
        }
        moved(x, w, (f.x as i32, f.y as i32));
    }

    /// Round 4 of [`withdrawn`]: KWrite's window withdrawn by a client that is then killed.
    fn withdrawn_by_the_dead(run: &mut Run, x: &X, w: Window, pid: u32) {
        use std::io::BufRead as _;
        let name = "withdrawn by a client then killed, the window in its save-set (R5.2's proof of concept)";
        let marker = atom(x, "_HUDKATA_WITHDRAWN");
        let hints = size_hints(x, w);
        let before = moved(x, w, (300, 200));
        let started = std::env::current_exe().and_then(|exe| {
            Command::new(exe)
                .arg(w.to_string())
                .env("HUDKATA_PROBE_CHILD", "withdraw")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
        });
        let mut child = match started {
            Ok(c) => c,
            Err(e) => return run.measure(name, json!({ "child started": e.to_string() })),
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
        let said = rx.recv_timeout(CEILING * 2).unwrap_or_default();
        let at_kill = json!({
            "managed": x.clients().contains(&w),
            "map state": map_state(x, w),
            "client at": client_at(x, w),
        });
        let killed = Instant::now();
        // SIGKILL: its connection closes as a crash closes it, nothing undone.
        drop(child);
        let mapped = until(|| (map_state(x, w) != Some("unmapped")).then_some(()));
        let mapped_ms = ms(killed);
        let back = until(|| x.clients().contains(&w).then_some(()));
        let back_ms = ms(killed);
        let landed = back.and_then(|()| settled(x, w));
        let mark =
            property(x, w, marker).map(|v| v.into_iter().map(|c| c as i32).collect::<Vec<_>>());
        let lives = alive(pid);
        // Mapped by the test, if nothing did, for what follows; the mark and the hints taken off.
        let mapped_by_the_test = back.is_none();
        if mapped_by_the_test {
            let _ = map_again(x, w);
        }
        let _ = x.conn.delete_property(w, marker);
        put_hints(x, w, hints.as_deref());
        run.measure(
            name,
            json!({
                "before": rect(before),
                "the child said": said.trim(),
                "when it was killed": at_kill,
                "mapped again (save-set)": mapped.is_some(), "mapped again, ms": mapped_ms,
                "managed again": back.is_some(), "managed again, ms": back_ms,
                "its client asked at": [ASKED.0, ASKED.1],
                "its client after": client_at(x, w),
                "its frame after": rect(landed),
                "its extents": x.extents(w),
                "its mark after": mark,
                "KWrite lives on": lives,
                "mapped by the test": mapped_by_the_test,
            }),
        );
    }

    /// The child of round 4 (HUDKATA_PROBE_CHILD=withdraw, the window's id its argument): on a
    /// connection of its own, it puts the window in its save-set, withdraws it, places it with
    /// USPosition, and marks it with its frame before (`_HUDKATA_WITHDRAWN`). It says
    /// `withdrawn <ms>` once the window manager has let it go, then waits to be killed, or for its
    /// parent to close its input.
    pub fn child(what: &str) -> i32 {
        use std::io::{Read as _, Write as _};
        use x11rb::protocol::xproto::{AtomEnum, PropMode, SetMode};
        use x11rb::wrapper::ConnectionExt as _;
        let w: Option<Window> = std::env::args().nth(1).and_then(|a| a.parse().ok());
        let (Some(w), "withdraw", Ok(x)) = (w, what, X::connect()) else {
            println!("not started");
            return 1;
        };
        let frame = x.frame(w);
        let _ = x.conn.change_save_set(SetMode::INSERT, w);
        let (gone, gone_ms) = let_go(&x, w);
        if gone {
            place(&x, w, true, size_hints(&x, w).as_deref());
            if let Some(f) = frame {
                let mark = [f.x as i32, f.y as i32, f.w as i32, f.h as i32].map(|v| v as u32);
                let marker = atom(&x, "_HUDKATA_WITHDRAWN");
                let _ = x.conn.change_property32(
                    PropMode::REPLACE,
                    w,
                    marker,
                    AtomEnum::CARDINAL,
                    &mark,
                );
            }
            // Done on the X server before it says so.
            let _ = x.conn.get_input_focus().ok().map(|c| c.reply());
            println!("withdrawn {gone_ms:.0}");
        } else {
            println!("not let go");
        }
        let _ = std::io::stdout().flush();
        let _ = std::io::stdin().read_to_end(&mut Vec::new());
        0
    }

    /// An app of round 5: its name, the programs that start it (the first on PATH), the words its
    /// window's WM_CLASS has (lowercase), and the ways to start it, tried in turn until one shows
    /// a window.
    struct App {
        name: &'static str,
        programs: &'static [&'static str],
        class: &'static [&'static str],
        ways: fn(&Scratch) -> Vec<Vec<String>>,
    }

    /// An app's scratch folder, and the files it opens.
    struct Scratch {
        dir: std::path::PathBuf,
        note: std::path::PathBuf,
        page: String,
    }

    const APPS: [App; 4] = [
        App {
            name: "GNOME Text Editor",
            programs: &["gnome-text-editor"],
            class: &["gnome-text-editor", "texteditor"],
            ways: |s| {
                let note = s.note.display().to_string();
                // Its own instance, not one found on the session's D-Bus; without it if it hasn't
                // the option.
                vec![vec!["--standalone".into(), note.clone()], vec![note]]
            },
        },
        App {
            name: "Xed",
            programs: &["xed"],
            class: &["xed"],
            ways: |s| vec![vec![s.note.display().to_string()]],
        },
        App {
            name: "Firefox",
            programs: &["firefox"],
            class: &["firefox", "navigator"],
            ways: |s| {
                let profile = s.dir.join("profile");
                let _ = std::fs::create_dir_all(&profile);
                // No first-run pages, default-browser question or data-policy bar over the page.
                let _ = std::fs::write(
                    profile.join("user.js"),
                    "user_pref(\"browser.shell.checkDefaultBrowser\", false);\n\
                     user_pref(\"browser.aboutwelcome.enabled\", false);\n\
                     user_pref(\"startup.homepage_welcome_url\", \"\");\n\
                     user_pref(\"datareporting.policy.dataSubmissionEnabled\", false);\n",
                );
                vec![vec![
                    "--new-instance".into(),
                    "--profile".into(),
                    profile.display().to_string(),
                    s.page.clone(),
                ]]
            },
        },
        App {
            name: "Chromium",
            programs: &["chromium", "chromium-browser"],
            class: &["chromium"],
            ways: |s| {
                let mut args = vec![
                    format!("--user-data-dir={}", s.dir.join("profile").display()),
                    "--no-first-run".into(),
                    "--no-default-browser-check".into(),
                    "--password-store=basic".into(),
                    // A container's /dev/shm is small.
                    "--disable-dev-shm-usage".into(),
                    s.page.clone(),
                ];
                let sandboxed = args.clone();
                // Its sandbox needs user namespaces, which a container may not give it: then
                // without, and the results say so.
                args.insert(0, "--no-sandbox".into());
                vec![sandboxed, args]
            },
        },
    ];

    /// Where `program` is on PATH, if it's there and runs.
    fn on_path(program: &str) -> Option<std::path::PathBuf> {
        use std::os::unix::fs::PermissionsExt as _;
        let path = std::env::var_os("PATH")?;
        std::env::split_paths(&path)
            .map(|d| d.join(program))
            .find(|p| {
                std::fs::metadata(p)
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            })
    }

    /// A program started in a process group of its own, which is killed whole however the test
    /// ends: a browser's other processes go with it.
    struct Group(Child);

    impl Drop for Group {
        fn drop(&mut self) {
            if let Ok(pid) = i32::try_from(self.0.id()) {
                // SAFETY: kill(2) on the group the child leads, which only signals.
                unsafe { libc::kill(-pid, libc::SIGKILL) };
            }
            let _ = self.0.wait();
        }
    }

    /// How an app's window was found.
    #[derive(Clone, Copy)]
    enum Found {
        Window(Window, &'static str),
        Exited(Option<i32>),
    }

    /// Round 5 of [`withdrawn`]: each of [`APPS`] started, withdrawn and mapped again, then stopped.
    fn apps_withdrawn(run: &mut Run, x: &X, dir: &std::path::Path) {
        let root = std::env::temp_dir().join(format!("hudkata-probe-{}", std::process::id()));
        for app in &APPS {
            let seen = app_withdrawn(x, dir, &root, app);
            run.measure(
                &format!(
                    "{}, withdrawn, then mapped again, its place the user's (USPosition) (R5.2's proof of concept)",
                    app.name
                ),
                Value::Object(seen),
            );
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    fn app_withdrawn(x: &X, dir: &std::path::Path, root: &std::path::Path, app: &App) -> Seen {
        use std::os::unix::process::CommandExt as _;
        let mut seen = Seen::new();
        let Some(program) = app.programs.iter().find_map(|p| on_path(p)) else {
            seen.insert("installed".into(), json!(false));
            seen.insert("looked for".into(), json!(app.programs));
            return seen;
        };
        seen.insert("installed".into(), json!(true));
        seen.insert("program".into(), json!(program.display().to_string()));
        let slug = app.name.to_lowercase().replace(' ', "-");
        let scratch = Scratch {
            dir: root.join(&slug),
            note: root.join(&slug).join("note.txt"),
            page: format!("file://{}", root.join(&slug).join("page.html").display()),
        };
        let _ = std::fs::create_dir_all(&scratch.dir);
        let _ = std::fs::write(&scratch.note, "A HudKata test window, withdrawn.\n");
        let _ = std::fs::write(
            scratch.dir.join("page.html"),
            "<!DOCTYPE html><html><head><title>A HudKata test page</title></head>\
             <body style=\"margin:0;background:#2a6\">\
             <div style=\"height:180px;background:#c33\"></div>\
             <p style=\"font:40px sans-serif;margin:20px\">A HudKata test page, withdrawn.</p>\
             <div style=\"height:180px;background:linear-gradient(90deg,#03c,#fc0)\"></div>\
             </body></html>\n",
        );
        let before: Vec<Window> = x.clients();
        let mut tried = Vec::new();
        let mut found = None;
        for (i, args) in (app.ways)(&scratch).into_iter().enumerate() {
            let log = std::fs::File::create(dir.join(format!("{slug}-{i}.log")));
            let xdg = |d: &str| scratch.dir.join(format!("{d}-{i}"));
            let started = Command::new(&program)
                .args(&args)
                .env("XDG_CONFIG_HOME", xdg("config"))
                .env("XDG_DATA_HOME", xdg("data"))
                .env("XDG_CACHE_HOME", xdg("cache"))
                .env("XDG_STATE_HOME", xdg("state"))
                .env("GDK_BACKEND", "x11")
                .env("NO_AT_BRIDGE", "1")
                .stdout(Stdio::null())
                .stderr(log.map_or_else(|_| Stdio::null(), Stdio::from))
                .process_group(0)
                .spawn();
            let Ok(child) = started else {
                tried.push(json!({ "args": args, "started": false }));
                continue;
            };
            let mut group = Group(child);
            let pid = group.0.id();
            let start = Instant::now();
            // Found by its process where its window says it (_NET_WM_PID), else by its WM_CLASS: a
            // browser's window may be another process's. Or it ends with an error: then the next way.
            let got = until_within(APP_START, || {
                let new: Vec<Window> = x
                    .clients()
                    .into_iter()
                    .filter(|c| !before.contains(c) && !x.secondary(*c))
                    .collect();
                if let Some(w) = new.iter().find(|c| x.pid(**c) == Some(pid)) {
                    return Some(Found::Window(*w, "its process (_NET_WM_PID)"));
                }
                let classed = |c: &&Window| {
                    x.wm_class(**c).is_some_and(|(i, k)| {
                        let (i, k) = (i.to_lowercase(), k.to_lowercase());
                        app.class.iter().any(|n| i.contains(n) || k.contains(n))
                    })
                };
                if let Some(w) = new.iter().find(classed) {
                    return Some(Found::Window(*w, "its WM_CLASS"));
                }
                match group.0.try_wait() {
                    Ok(Some(s)) if !s.success() => Some(Found::Exited(s.code())),
                    _ => None,
                }
            });
            let shown: Result<(Window, &str), &str> = match got {
                Some(Found::Window(w, by)) => until(|| x.frame(w).filter(|f| f.w > 100.0))
                    .map(|_| (w, by))
                    .ok_or("no frame wider than 100 pixels"),
                Some(Found::Exited(_)) => Err("it ended with an error"),
                None => Err("no window"),
            };
            tried.push(json!({
                "args": args,
                "started": true,
                "window, ms": ms(start),
                "outcome": match (&shown, &got) {
                    (Ok(_), _) => json!("a window"),
                    (Err(why), Some(Found::Exited(code))) => json!({ "why": why, "exit": code }),
                    (Err(why), _) => json!(why),
                },
            }));
            if let Ok((w, by)) = shown {
                found = Some((group, w, by));
                break;
            }
        }
        seen.insert("started as".into(), json!(tried));
        let Some((group, w, by)) = found else {
            seen.insert("shown".into(), json!(false));
            return seen;
        };
        seen.insert("shown".into(), json!(true));
        seen.insert("found by".into(), json!(by));
        seen.insert("its WM_CLASS".into(), json!(x.wm_class(w)));
        let gtk = atom(x, "_GTK_FRAME_EXTENTS");
        seen.insert("its GTK frame extents".into(), json!(property(x, w, gtk)));
        let started = group.0.id();
        let pid = x.pid(w).unwrap_or(started);
        seen.insert(
            "its window's process is the one started".into(),
            json!(pid == started),
        );
        let lives = || alive(pid) && exists(x, w);
        let (shot, steady, shot_ms) = drawn(x, w);
        if let Some(p) = &shot {
            let _ = p.save_png(&dir.join(format!("withdrawn-{slug}-before.png")));
        }
        seen.insert(
            "its picture before".into(),
            json!({ "size": shot.as_ref().map(|p| [p.size.0, p.size.1]), "steady": steady, "ms": shot_ms }),
        );
        let round = withdraw_once(x, w, app.name, &lives, true, &mut |m| {
            // A check that nothing happens: a fixed 2 s, watched every 50 ms, for the app mapping
            // its window again by itself, or the window manager taking it back.
            let end = Instant::now() + Duration::from_secs(2);
            let (mut mapped, mut managed, mut gone) = (false, false, false);
            while Instant::now() < end {
                match map_state(x, w) {
                    None => gone = true,
                    Some("unmapped") => {}
                    Some(_) => mapped = true,
                }
                managed |= x.clients().contains(&w);
                std::thread::sleep(Duration::from_millis(50));
            }
            m.insert(
                "it stays unmapped while withdrawn (2 s)".into(),
                json!(!mapped && !gone),
            );
            m.insert("mapped itself again".into(), json!(mapped));
            m.insert("managed again by itself".into(), json!(managed));
            m.insert("window gone while withdrawn".into(), json!(gone));
            m.insert("lives while withdrawn".into(), json!(lives()));
        });
        seen.extend(round);
        let (after, steady, after_ms) = drawn(x, w);
        if let Some(p) = &after {
            let _ = p.save_png(&dir.join(format!("withdrawn-{slug}-after.png")));
        }
        let differ = shot.as_ref().zip(after.as_ref()).map(|(a, b)| {
            let (a, b) = (grid(a), grid(b));
            a.iter().zip(&b).filter(|(p, q)| p != q).count()
        });
        seen.insert(
            "keeps drawing".into(),
            json!({
                "not one flat color after": after.as_ref().is_some_and(|p| p.colors(16) > 1),
                "colors after (up to 16)": after.as_ref().map(|p| p.colors(16)),
                "size after": after.as_ref().map(|p| [p.size.0, p.size.1]),
                "steady": steady,
                "ms": after_ms,
                "points that differ from before (of 256)": differ,
            }),
        );
        seen.insert(
            "its GTK frame extents after".into(),
            json!(property(x, w, gtk)),
        );
        seen.insert("lives".into(), json!(lives()));
        seen.insert("it is still listed".into(), json!(x.clients().contains(&w)));
        drop(group);
        seen
    }

    /// The colors of `p` at 16 by 16 points spread evenly over it: red, green, blue.
    fn grid(p: &picture::Picture) -> Vec<[u8; 3]> {
        let (w, h) = (u32::from(p.size.0), u32::from(p.size.1));
        (0..16)
            .flat_map(|j| (0..16).map(move |i| ((2 * i + 1) * w / 32, (2 * j + 1) * h / 32)))
            .map(|(px, py)| pixel(p, px, py).map_or([0; 3], |c| [c[0], c[1], c[2]]))
            .collect()
    }

    /// `w`'s picture once it has drawn: not one flat color, and the same at [`grid`]'s points for
    /// ten polls in a row; or the last one taken, if it never steadies. Whether it steadied, and
    /// how long it took, in milliseconds.
    fn drawn(x: &X, w: Window) -> (Option<picture::Picture>, bool, f64) {
        let start = Instant::now();
        let (mut last, mut still, mut kept) = (None, 0, None);
        let steady = until(|| {
            let p = picture::picture(x, w).ok()?;
            let g = grid(&p);
            still = if p.colors(16) > 1 && last.as_ref() == Some(&g) {
                still + 1
            } else {
                0
            };
            last = Some(g);
            kept = Some(p);
            (still >= 10).then_some(())
        });
        (kept, steady.is_some(), ms(start))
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
        let before = x.frame(w);
        let _ = x.activate(w);
        let _ = until(|| (x.active() == Some(w)).then_some(()));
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
                            "first": rect(m.positions.first().copied()), "last": rect(m.positions.last().copied()) })
                };
                let out = slide::slide_out(&x, &mut overlay, w, shown, Edge::Top, area, duration);
                // Parked at the bottom-right corner: wholly past the display under KWin; what
                // another window manager keeps on the display within the HUD window's corner
                // (R5.6), which covers it.
                let parked = slide::parked(&x, shown);
                let (hw, hh) = hudkata_core::places::HUD_WINDOW;
                let gone = until(|| {
                    x.frame(w)
                        .filter(|f| f.x >= parked.0 as f64 - hw && f.y >= parked.1 as f64 - hh)
                });
                match &out {
                    Ok(m) => {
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
                run.check(
                    "out of sight, it's parked past the display, or under the HUD window, still mapped",
                    gone.is_some() && !x.hidden(w),
                    json!({ "frame": rect(x.frame(w)), "hidden": x.hidden(w) }),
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
                let unlisted = until(|| {
                    let s = x.states(w);
                    skips.iter().all(|k| s.contains(k)).then_some(())
                });
                run.check(
                    "out of sight, it's out of the taskbar, the pager and Alt+Tab",
                    unlisted.is_some(),
                    json!(x.states(w)),
                );
                let unmapped = x
                    .conn
                    .get_window_attributes(overlay.window())
                    .ok()
                    .and_then(|c| c.reply().ok())
                    .is_some_and(|a| a.map_state == MapState::UNMAPPED);
                run.check("the overlay goes once it's out", unmapped, json!(null));
                std::thread::sleep(Duration::from_millis(300));
                let back = slide::slide_in(&x, &mut overlay, w, shown, Edge::Top, area, duration);
                match &back {
                    Ok(m) => {
                        run.check(
                            "slid in: the picture ends at the window's frame, and the window is there",
                            near(m.positions.last(), shown) && x.frame(w) == Some(shown),
                            json!({ "slide": summary(m), "window": rect(x.frame(w)) }),
                        );
                        run.measure("the slide in", summary(m));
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
        withdrawn(&mut run, &x, w, kwrite.0.id(), &dir);

        drop((kwrite, other));
        let code = run.finish();
        let out = serde_json::to_string_pretty(&Value::Object(run.seen)).unwrap_or_default();
        let _ = std::fs::write(dir.join("x11-calls.json"), out);
        code
    }
}
