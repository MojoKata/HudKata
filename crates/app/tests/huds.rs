//! HudKata's HUDs, end to end, on a Mac (the ci workflow's macos job): HudKata started as
//! the app, TextEdit and Finder as the apps whose windows become HUDs, and the keys and mouse pressed
//! as a person would (synthetic events through the HID event tap). What came of each step is read
//! from the windows themselves, through Accessibility, and from the state HudKata writes for the
//! tests (`HUDKATA_REPORT`). Each check prints `ok` or `FAIL`, or `skip` and why for one not run, a
//! check before it having failed, and `wait` for a step's start state not met in time, the test going
//! on; what was seen goes to the results folder given (or `results`), as `huds.json`. Each step
//! waits for the state it needs, never a set time (docs/process/testing.md, "The rules"). Exits with
//! 1 if a check failed.

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let [_, flag, seconds] = args.as_slice()
        && flag == "--key-panel"
    {
        mac::key_panel(seconds.parse().unwrap_or(3.0));
    }
    std::process::exit(mac::run());
}

#[cfg(target_os = "macos")]
mod mac {
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    use hudkata_core::frame;
    use hudkata_core::geometry::Rect;
    use hudkata_core::prefix;
    use hudkata_core::rings;
    use hudkata_core::slide::Edge;
    use hudkata_macos::synth::{self, code};
    use hudkata_macos::{ax, cg, keywatch, windows};
    use objc2_core_graphics::CGEventFlags;
    use serde_json::{Value, json};

    const APP: &str = env!("CARGO_BIN_EXE_hudkata");
    /// The ceiling on any wait: only a failure reaches it (docs/process/testing.md, "The rules").
    const CEILING: f64 = 30.0;
    const NONE: CGEventFlags = CGEventFlags(0);

    struct Run {
        dir: PathBuf,
        report: PathBuf,
        app: Option<Child>,
        passed: bool,
        seen: Vec<Value>,
        /// Whether the test's own tap of the modifiers runs (`keywatch`).
        tapped: bool,
    }

    fn pid_of(name: &str) -> Option<i32> {
        let out = Command::new("pgrep").args(["-x", name]).output().ok()?;
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .next()?
            .trim()
            .parse()
            .ok()
    }

    /// How often a wait looks again.
    const POLL: Duration = Duration::from_millis(100);

    /// Waits for `done`, looking every [`POLL`], up to `seconds`; whether it came.
    fn poll(seconds: f64, mut done: impl FnMut() -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs_f64(seconds);
        while Instant::now() < end {
            if done() {
                return true;
            }
            std::thread::sleep(POLL);
        }
        done()
    }

    /// Waits for `done` up to the ceiling, before a step that needs it; whether it came. One that
    /// didn't come prints a `wait` line naming `what`, and the test goes on: the check after it says
    /// what came of the step.
    fn waited(what: &str, done: impl FnMut() -> bool) -> bool {
        let came = poll(CEILING, done);
        if !came {
            println!("wait {what}: not within {CEILING} s, going on");
        }
        came
    }

    /// A "nothing happens" check's watch (docs/process/testing.md, "The rules"): how long it gives
    /// what mustn't come to show, before it looks. Each caller says what it watches for.
    fn watch(ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }

    /// Time for a picture kept for a person to look at, never read by a check: what it shows
    /// (a pulse, a fade) has no state of its own to wait on.
    fn for_the_picture(ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }

    fn osascript(script: &str) {
        let _ = Command::new("osascript").args(["-e", script]).status();
    }

    /// What `script` printed, trimmed; none if it failed.
    fn osascript_out(script: &str) -> Option<String> {
        let out = Command::new("osascript")
            .args(["-e", script])
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    /// The Dock's edge and size as they were before the test changed them, put back once: by
    /// [`DockAsWas::restore`], or as it is dropped, a check failing or the test panicking.
    struct DockAsWas {
        edge: String,
        size: f64,
        restored: bool,
    }

    impl DockAsWas {
        const PREFS: &str = "tell application \"System Events\" to tell dock preferences to";

        /// The Dock as it is now; none if System Events doesn't say.
        fn read() -> Option<Self> {
            let edge = osascript_out(&format!("{} get screen edge", Self::PREFS))?;
            let size = osascript_out(&format!("{} get dock size", Self::PREFS))?
                .replace(',', ".")
                .parse()
                .ok()?;
            ["bottom", "left", "right"]
                .contains(&edge.as_str())
                .then_some(Self {
                    edge,
                    size,
                    restored: false,
                })
        }

        fn set(edge: &str, size: f64) {
            osascript(&format!("{} set dock size to {size}", Self::PREFS));
            osascript(&format!("{} set screen edge to {edge}", Self::PREFS));
        }

        fn restore(&mut self) {
            if !self.restored {
                Self::set(&self.edge, self.size);
                self.restored = true;
            }
        }
    }

    impl Drop for DockAsWas {
        fn drop(&mut self) {
            self.restore();
        }
    }

    /// `app` activated; whether it then has the keyboard ([`keyboard_holder`]), waited for. Not given
    /// it, the `wait` line says who has it.
    fn activate(app: &str) -> bool {
        osascript(&format!("tell application \"{app}\" to activate"));
        let came = poll(CEILING, || {
            pid_of(app).is_some_and(|p| keyboard_holder() == Some(p))
        });
        if !came {
            println!(
                "wait {app} to have the keyboard: not within {CEILING} s, going on; it is {}, {app} {:?}",
                keyboard_seen(),
                pid_of(app),
            );
        }
        came
    }

    /// Whether `f` lies wholly on the main display, as the window server has it.
    fn on_the_main_display(f: Option<Rect>) -> bool {
        let main = hudkata_macos::virtualdisplay::frames()
            .first()
            .map(|(_, m)| *m);
        matches!((main, f), (Some(m), Some(f)) if m.contains(f))
    }

    /// The app AppKit has as the frontmost.
    fn frontmost() -> Option<i32> {
        objc2_app_kit::NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .map(|a| a.processIdentifier())
    }

    /// The app that has the keyboard, by HudKata's own rule: the one Accessibility names, or, naming
    /// none, the frontmost. In the CI Macs Accessibility names no app for a while after the run
    /// starts, even before HudKata does, with TextEdit frontmost (run 52212259001). A HudKata panel
    /// holding the keyboard is read from its report's `keyboard`, which Accessibility may not show.
    fn keyboard_holder() -> Option<i32> {
        windows::keyboard_app().or_else(frontmost)
    }

    /// Who has the keyboard, as Accessibility names its app and as AppKit names the frontmost app,
    /// for a check's details.
    fn keyboard_seen() -> Value {
        json!({ "accessibility": who(windows::keyboard_app()), "front": who(frontmost()) })
    }

    /// Whether the mouse is at `at`, as the window server has it: a move posted has arrived.
    fn mouse_is_at(at: (f64, f64)) -> bool {
        synth::mouse_at().is_some_and(|(x, y)| (x - at.0).abs() < 1.0 && (y - at.1).abs() < 1.0)
    }

    /// Who process `pid` is: its app's bundle id and name, as AppKit has them, and its process name
    /// (`proc_name`), for a check's details where a pid alone says nothing.
    fn who(pid: Option<i32>) -> Value {
        let Some(pid) = pid else {
            return Value::Null;
        };
        let app = objc2_app_kit::NSRunningApplication::runningApplicationWithProcessIdentifier(pid);
        let mut name = [0u8; 256];
        // SAFETY: room for the name, and its size.
        let n = unsafe { libc::proc_name(pid, name.as_mut_ptr().cast(), name.len() as u32) };
        let process = (n > 0).then(|| String::from_utf8_lossy(&name[..n as usize]).to_string());
        json!({
            "pid": pid,
            "bundle": app.as_ref().and_then(|a| a.bundleIdentifier()).map(|b| b.to_string()),
            "app": app.as_ref().and_then(|a| a.localizedName()).map(|b| b.to_string()),
            "process": process,
        })
    }

    fn frame(pid: i32) -> Option<Rect> {
        ax::Window::focused(pid).ok()?.frame().ok()
    }

    fn near(a: Rect, b: Rect) -> bool {
        a.distance(b) < 3.0
    }

    fn rect(v: &Value) -> Option<Rect> {
        let a = v.as_array()?;
        Some(Rect::new(
            a.first()?.as_f64()?,
            a.get(1)?.as_f64()?,
            a.get(2)?.as_f64()?,
            a.get(3)?.as_f64()?,
        ))
    }

    fn mid(r: Rect) -> (f64, f64) {
        (r.x + r.w / 2.0, r.y + r.h / 2.0)
    }

    /// The modifier changes in `lines` ("cmd at 406181 ms", as the test's tap and HudKata's report's
    /// `keys` have them) from `sent` on: which were held, and when (ms since the system started).
    fn changes<S: AsRef<str>>(lines: &[S], sent: u64) -> Vec<(String, u64)> {
        lines
            .iter()
            .filter_map(|l| {
                let (held, at) = l.as_ref().rsplit_once(" at ")?;
                let at: u64 = at.trim_end_matches(" ms").parse().ok()?;
                (at >= sent).then(|| (held.to_string(), at))
            })
            .collect()
    }

    /// Whether the first four of `changes` are the prefix's taps: Cmd down and up twice, each tap
    /// held no longer than [`prefix::TAP`], the second begun within [`prefix::BETWEEN`] of the
    /// first's release. None until there are four.
    fn passed_as_prefix(changes: &[(String, u64)]) -> Option<bool> {
        let within = |from: u64, to: u64, limit: Duration| {
            Duration::from_millis(to.saturating_sub(from)) <= limit
        };
        Some(match changes.get(..4)? {
            [(a, d1), (b, u1), (c, d2), (e, u2)]
                if a == "cmd" && b == "none" && c == "cmd" && e == "none" =>
            {
                within(*d1, *u1, prefix::TAP)
                    && within(*u1, *d2, prefix::BETWEEN)
                    && within(*d2, *u2, prefix::TAP)
            }
            _ => false,
        })
    }

    /// The window the window server lists frontmost at `at`: on the screen, holding the point, not
    /// wholly clear. Not always the one a press there hits: the Dock's and Notification Center's
    /// layers over the whole display, and the cursor, are in front of every window, and take no
    /// clicks (run 53107590679).
    fn window_at(at: (f64, f64)) -> Option<cg::Listed> {
        cg::on_screen()
            .into_iter()
            .find(|l| l.alpha > 0.0 && l.frame.contains(Rect::new(at.0, at.1, 0.0, 0.0)))
    }

    /// The window a press at `at` hits, as AppKit answers it: the frontmost window "that would be
    /// hit by a mouse-down" there (`NSWindow`'s `windowNumberAtPoint:belowWindowWithWindowNumber:`),
    /// passing over windows that take no clicks; as the window server lists it. None if AppKit names
    /// none.
    fn window_hit(at: (f64, f64)) -> Option<cg::Listed> {
        let mtm = objc2::MainThreadMarker::new()?;
        // AppKit's screen coordinates grow up from the main display's bottom.
        let main = hudkata_macos::virtualdisplay::frames().first()?.1;
        let point = objc2_foundation::NSPoint::new(at.0, main.y + main.h - at.1);
        let n =
            objc2_app_kit::NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(point, 0, mtm);
        cg::on_screen()
            .into_iter()
            .find(|l| n > 0 && l.number as isize == n)
    }

    /// A window, for a check's details: its owner, number, level and frame.
    fn described(l: Option<cg::Listed>) -> Value {
        l.map_or(Value::Null, |l| {
            json!({
                "owner": l.owner_name,
                "pid": l.owner,
                "number": l.number,
                "layer": l.layer,
                "frame": format!("{:?}", l.frame),
            })
        })
    }

    /// What is at `at`, for a check's details: the window a press there hits ([`window_hit`]), and
    /// the one the window server lists frontmost ([`window_at`]).
    fn seen_at(at: (f64, f64)) -> Value {
        json!({ "hit": described(window_hit(at)), "front": described(window_at(at)) })
    }

    fn id_key(n: usize) {
        synth::key(code::DIGITS[n - 1], NONE);
    }

    /// Whether secure input is on: macOS then shows HudKata's event monitors no keys, the prefix's
    /// taps among them (A2.1).
    fn secure_input() -> bool {
        #[link(name = "Carbon", kind = "framework")]
        unsafe extern "C" {
            fn IsSecureEventInputEnabled() -> u8;
        }
        // SAFETY: a plain query, with no arguments.
        unsafe { IsSecureEventInputEnabled() != 0 }
    }

    impl Run {
        fn check(&mut self, what: &str, passed: bool, detail: Value) {
            let why = if passed {
                String::new()
            } else {
                format!(": {detail}")
            };
            println!("{} {what}{why}", if passed { "ok  " } else { "FAIL" });
            self.passed &= passed;
            self.seen
                .push(json!({ "check": what, "passed": passed, "seen": detail }));
        }

        /// A check not run, as the one before it failed and left it nothing to start from: why.
        fn skip(&mut self, what: &str, why: &str) {
            println!("skip {what}: {why}");
            self.seen
                .push(json!({ "check": what, "passed": Value::Null, "skipped": why }));
        }

        fn state(&self) -> Value {
            std::fs::read_to_string(&self.report)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or(Value::Null)
        }

        fn hud(&self, id: &str) -> Value {
            let s = self.state();
            s["huds"]
                .as_array()
                .and_then(|h| h.iter().find(|x| x["id"] == id).cloned())
                .unwrap_or(Value::Null)
        }

        fn shown(&self, id: &str) -> Option<bool> {
            self.hud(id)["shown"].as_bool()
        }

        /// Waits for `done`, polling, up to `seconds`; whether it came.
        fn within(&self, seconds: f64, mut done: impl FnMut(&Self) -> bool) -> bool {
            poll(seconds, || done(self))
        }

        fn until(&self, done: impl FnMut(&Self) -> bool) -> bool {
            self.within(CEILING, done)
        }

        /// Every HUD where its slide or fade left it, shown or out of sight, none on its way: what a
        /// step after a slide starts from.
        fn settled(&self) -> bool {
            self.state()["huds"].as_array().is_some_and(|h| {
                h.iter()
                    .all(|h| h["state"] == "shown" || h["state"] == "hidden")
            })
        }

        /// [`Run::settled`], waited for before a step.
        fn settle(&self) -> bool {
            waited("every HUD's slide to arrive", || self.settled())
        }

        /// [`Run::settle`], then R4.7's early window past, before a step that moves the focus to see
        /// a HUD answer: in the first `EARLY` after a slide arrives, the focus moving doesn't count,
        /// by design. Its length is the app's own, counted from the arrival as seen here, which is
        /// after the arrival itself.
        fn past_early(&self) {
            self.settle();
            std::thread::sleep(hudkata_core::manager::EARLY);
        }

        /// A picture of the screen's area `(x, y, w, h)` (points from the main display's top left),
        /// kept with the results as `name`.png, for a person to look at.
        fn shot(&self, name: &str, (x, y, w, h): (f64, f64, f64, f64)) {
            let area = format!("{},{},{},{}", x.round(), y.round(), w.round(), h.round());
            let _ = Command::new("screencapture")
                .args(["-x", "-R", &area])
                .arg(self.dir.join(format!("{name}.png")))
                .status();
        }

        fn start_app(&mut self) {
            let _ = std::fs::remove_file(&self.report);
            let file = |name: &str| {
                std::fs::File::create(self.dir.join(name))
                    .map(Stdio::from)
                    .unwrap_or(Stdio::null())
            };
            let child = Command::new(APP)
                .env("HUDKATA_HEADLESS", "1")
                .env("HUDKATA_REPORT", &self.report)
                .env("HUDKATA_STORE", self.dir.join("kept.json"))
                .stdout(file(&format!("hudkata-{}.log", self.seen.len())))
                .stderr(file(&format!("hudkata-{}.err", self.seen.len())))
                .spawn()
                .expect("HudKata starts");
            self.app = Some(child);
        }

        /// Ctrl+C, as in a terminal: every window back, then it quits (R7.3).
        fn stop_app(&mut self) -> bool {
            let Some(mut child) = self.app.take() else {
                return true;
            };
            let _ = Command::new("kill")
                .args(["-INT", &child.id().to_string()])
                .status();
            let ended = poll(CEILING, || matches!(child.try_wait(), Ok(Some(_))));
            if !ended {
                let _ = child.kill();
            }
            ended
        }

        /// Waits for `holder`, one of HudKata's own panels (`"hudWindow"`, `"picker"`, `"rolodex"`),
        /// to hold the keyboard as HudKata reports it, and `more`, before a key meant for it; whether
        /// they came. A key reaches the panel only once it is key: one sent sooner goes to the app
        /// that had the keyboard (run 52050720746, Intel: ⌫ just after a second display was added
        /// went to TextEdit, and HUD mode closed on its pause). HudKata's own word, as AppKit tells it,
        /// not Accessibility's: right after HudKata starts, Accessibility names no app at all though
        /// the HUD window is key. Not met, the `wait` line says which panel held it, and who had it.
        fn keyed(&self, holder: &str, mut more: impl FnMut(&Self) -> bool) -> bool {
            let came = self.within(CEILING, |r| r.state()["keyboard"] == holder && more(r));
            if !came {
                let s = self.state();
                println!(
                    "wait {holder} to hold the keyboard: not within {CEILING} s, going on; {} holds it, modeOpen {}, picking {}, the keyboard {}",
                    s["keyboard"],
                    s["modeOpen"],
                    s["picking"],
                    keyboard_seen(),
                );
            }
            came
        }

        /// The prefix, then HUD mode open with its HUD window holding the keyboard, waited for,
        /// before a key HUD mode reads; whether both came. A prefix the system passed on at a pace
        /// that isn't a prefix's, by the test's own tap ([`passed_as_prefix`]), is sent again, up
        /// to the ceiling, once HudKata has been given all four changes and opened nothing: it
        /// never reached HudKata as a prefix. In the Intel VM, Dec 31, the system held the first
        /// tap's release back 335 ms, then passed the rest on 2 ms apart (run 52905051751; run
        /// 52908901933 the same, twice, one 255 ms), and HudKata, given the same times, rightly
        /// opened nothing. A prefix passed on as one, HUD mode not opening, is HudKata's to answer
        /// for: it is not sent again.
        fn mode(&self) -> bool {
            let end = Instant::now() + Duration::from_secs_f64(CEILING);
            loop {
                let sent = keywatch::uptime_ms();
                synth::prefix();
                let opened = || {
                    let s = self.state();
                    s["keyboard"] == "hudWindow" && s["modeOpen"] == true
                };
                let tap = || passed_as_prefix(&changes(&keywatch::since(sent), sent));
                // HudKata given all four, as its report's `keys` has them: it has judged them.
                let judged = || {
                    let keys: Vec<String> = self.state()["keys"]
                        .as_array()
                        .map(|k| {
                            k.iter()
                                .filter_map(|v| v.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default();
                    // A few ms' slack: HudKata's times are the events' own, rounded down.
                    changes(&keys, sent.saturating_sub(20)).len() >= 4
                };
                let broken = self.tapped
                    && poll(CEILING, || opened() || (tap().is_some() && judged()))
                    && tap() == Some(false)
                    && !opened();
                if broken && Instant::now() < end {
                    println!(
                        "probe: the system passed the prefix sent at {sent} ms on as {:?}, not a prefix's taps; sent again",
                        keywatch::since(sent),
                    );
                    continue;
                }
                let came = self.keyed("hudWindow", |r| r.state()["modeOpen"] == true);
                if !came {
                    self.probe_prefix(sent);
                }
                return came;
            }
        }

        /// What became of a prefix sent at `sent` (ms since the system started) that opened no HUD
        /// mode: the modifier changes the system passed through the session (the test's own tap),
        /// those HudKata's monitors gave it (its report's `keys`, on the same clock), and who had the
        /// keyboard. The system passing none on is a press it dropped; passing them on with HudKata
        /// given none, its monitors missed them (the Intel VM, Dec 28, with Finder half activated).
        fn probe_prefix(&self, sent: u64) {
            println!(
                "probe: the prefix sent at {sent} ms; the system passed on {:?}; HudKata was given {}; the keyboard {}",
                keywatch::since(sent),
                self.state()["keys"],
                keyboard_seen(),
            );
        }

        /// Waits for HUD `id`'s tab, at `tab`, to be the window a press on its middle hits
        /// ([`window_hit`]: HudKata's, at the tab's place and size), before a press on it; whether
        /// it came. Its frame shown in HudKata's report is HudKata's word, not the system's. Not
        /// met, the `wait` line says which window a press there hits, and which is listed in front.
        fn tab_ready(&self, id: &str, tab: Rect) -> bool {
            let ours = self.app.as_ref().map(|c| c.id() as i32);
            let on_top = || {
                window_hit(mid(tab))
                    .is_some_and(|l| Some(l.owner) == ours && cg::near(l.frame, tab, 2.0))
            };
            let came = poll(CEILING, on_top);
            if !came {
                println!(
                    "wait HUD {id}'s tab to be the window a press at its middle hits: not within {CEILING} s, going on; there is {}",
                    seen_at(mid(tab)),
                );
            }
            came
        }

        /// HUD `n` in or out by its id in HUD mode; whether it came to be `shown`.
        fn press_id(&self, n: usize, shown: bool) -> bool {
            self.mode();
            id_key(n);
            self.until(|r| r.shown(&n.to_string()) == Some(shown))
        }

        /// HUD 1 given back by ⌫ (R2.5), checked as `what`. ⌫ gives back the HUD of the window that
        /// had the keyboard as HUD mode opened, so TextEdit is activated first and its having the
        /// keyboard waited for; ⌫ isn't sent if it doesn't get it (in the Intel VM, Dec 25, the
        /// keyboard was elsewhere after Mission Control, HudKata saw no prefix, and ⌫ did nothing).
        fn give_back(&mut self, what: &str, text: i32) -> bool {
            let before = keyboard_seen();
            let focused = activate("TextEdit");
            let mut ready = false;
            let given = focused && {
                ready = self.mode();
                synth::key(code::DELETE, NONE);
                self.until(|r| r.hud("1").is_null())
            };
            let detail = json!({
                "textEditHasTheKeyboard": focused,
                "hudModeHadTheKeyboard": ready,
                "hud": self.hud("1"),
                "keyboardBefore": before,
                "keyboard": keyboard_seen(),
                "textEdit": text,
                "events": self.state()["events"],
            });
            self.check(what, given, detail);
            given
        }

        /// The focused window bound by `arrow` as HUD `id`, the picker closed.
        fn bind(&self, arrow: u16, id: &str) -> bool {
            self.mode();
            synth::key(arrow, NONE);
            let bound = self.until(|r| r.hud(id)["bound"] == true);
            self.keyed("picker", |r| r.state()["picking"] == id);
            synth::key(code::RETURN, NONE);
            self.until(|r| r.state()["picking"].is_null());
            bound
        }
    }

    /// Another app's panel that takes the keyboard without making its app the active one, as iTerm2's
    /// hotkey window does (R4.7): this test's own program, run again with `--key-panel SECONDS`.
    pub fn key_panel(seconds: f64) -> ! {
        let mtm = objc2::MainThreadMarker::new().expect("the main thread");
        let app = objc2_app_kit::NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(objc2_app_kit::NSApplicationActivationPolicy::Accessory);
        let panel = hudkata_macos::panels::key_panel(mtm, Rect::new(200.0, 300.0, 420.0, 180.0));
        panel.setLevel(3);
        panel.makeKeyAndOrderFront(None);
        hudkata_macos::timers::after(seconds, || std::process::exit(0));
        app.run();
        std::process::exit(0);
    }

    fn quit_app(name: &str) {
        osascript(&format!("quit app \"{name}\" saving no"));
    }

    pub fn run() -> i32 {
        let dir = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "results".into()));
        std::fs::create_dir_all(&dir).expect("the results folder");
        let dir = std::fs::canonicalize(&dir).expect("the results folder");
        // The test's own tap of the modifiers, for a prefix HudKata doesn't see (`mode`).
        let tapped = keywatch::start();
        let mut run = Run {
            report: dir.join("report.json"),
            dir: dir.clone(),
            app: None,
            passed: true,
            seen: Vec::new(),
            tapped: tapped.is_some(),
        };
        println!(
            "the test's tap of the modifiers: {}",
            tapped.unwrap_or("none given")
        );
        // A run before this one's windows out of sight gone: none is brought back as it starts.
        let list = dir.join("out-of-sight.json");
        let _ = std::fs::remove_file(&list);
        let note = dir.join("note.txt");
        std::fs::write(&note, "A HudKata test window.\n").expect("the note");
        quit_app("TextEdit");
        waited("TextEdit to quit", || pid_of("TextEdit").is_none());
        // Asked for a window (R2.4), TextEdit makes an untitled document, not its open panel.
        let _ = Command::new("defaults")
            .args([
                "write",
                "com.apple.TextEdit",
                "NSShowAppCentricOpenPanelInsteadOfUntitledFile",
                "-bool",
                "false",
            ])
            .status();
        let _ = Command::new("open")
            .args(["-a", "TextEdit"])
            .arg(&note)
            .status();
        let mut opened = None;
        poll(CEILING, || {
            opened = pid_of("TextEdit").filter(|p| frame(*p).is_some());
            opened.is_some()
        });
        let Some(text) = opened else {
            println!("FAIL TextEdit didn't open");
            return 1;
        };
        let original = frame(text).expect("TextEdit's window");

        let before = keyboard_holder();
        let seen_before = keyboard_seen();
        run.start_app();
        let started = run.until(|r| r.state() != Value::Null);
        run.check("HudKata starts", started, json!(null));
        // HudKata starting leaves the keyboard where it was: with TextEdit, opened last. A "nothing
        // happens" check: it watches 1 s, HudKata up, for the keyboard leaving TextEdit.
        watch(1000);
        run.check(
            "HudKata started, the app before it keeps the keyboard",
            started
                && before == Some(text)
                && keyboard_holder() == Some(text)
                && run.state()["keyboard"].is_null(),
            json!({
                "before": seen_before,
                "now": keyboard_seen(),
                "hudKataPanel": run.state()["keyboard"],
                "textEdit": text,
            }),
        );
        activate("TextEdit");

        // R3.6: Option, Option isn't the prefix; Cmd, Cmd is.
        synth::double_tap(code::OPTION);
        // A "nothing happens" check: it watches 1.5 s for HUD mode opening.
        let opened = run.within(1.5, |r| r.state()["modeOpen"] == true);
        run.check(
            "Option, Option doesn't open HUD mode",
            !opened,
            run.state()["modeOpen"].clone(),
        );
        let opened = run.mode();
        run.check(
            "Cmd, Cmd opens HUD mode, its HUD window holding the keyboard",
            opened,
            json!({ "events": run.state()["events"], "keyboard": run.state()["keyboard"] }),
        );

        // R2.2: ↑ binds TextEdit's window, docked at once at the top, the picker on it.
        synth::key(code::UP, NONE);
        let bound = run.until(|r| r.hud("1")["bound"] == true);
        run.check("↑ binds the focused window as HUD 1", bound, run.state());
        let docked = rect(&run.hud("1")["frame"]);
        let now = frame(text);
        let at_top = matches!((now, docked), (Some(n), Some(d)) if near(n, d) && n.y < 60.0);
        run.check(
            "it is docked at the top, at its size",
            at_top,
            json!({ "window": format!("{now:?}"), "kept": format!("{docked:?}") }),
        );
        let framed = run.hud("1")["framed"] == true;
        run.check("its frame shows", framed, run.hud("1"));
        let picking = run.state()["picking"] == "1";
        run.check(
            "the id picker opens on it",
            picking,
            run.state()["picking"].clone(),
        );
        // R10.6: pictures of the picker, its id bordered and pulsing at two moments, 5 under the mouse.
        let at = run.state()["pickerAt"]
            .as_array()
            .and_then(|a| Some((a.first()?.as_f64()?, a.get(1)?.as_f64()?)));
        if let Some((cx, cy)) = at {
            if let Some(p) = hudkata_core::picker::layout()
                .into_iter()
                .find(|p| p.id.to_string() == "5")
            {
                synth::hover((cx + p.at.0, cy - p.at.1));
            }
            let area = (cx - 200.0, cy - 200.0, 400.0, 400.0);
            run.shot("picker-a", area);
            // The pulse at another moment.
            for_the_picture(600);
            run.shot("picker-b", area);
        }
        run.keyed("picker", |r| r.state()["picking"] == "1");
        synth::key(code::RETURN, NONE);
        let closed = run.until(|r| r.state()["picking"].is_null());
        run.check(
            "Return closes the picker",
            closed,
            run.state()["picking"].clone(),
        );
        // R10.6: "As it closes, the focus goes back to the HUD's window, if the HUD is shown": the
        // keyboard too, none of it kept by HudKata (in the Intel VM, Dec 25, it kept it until HUD
        // mode next closed).
        let back =
            run.until(|r| r.state()["keyboard"].is_null() && keyboard_holder() == Some(text));
        run.check(
            "Return closes the picker; the keyboard is back with TextEdit",
            back,
            json!({
                "keyboard": keyboard_seen(),
                "hudKataPanel": run.state()["keyboard"],
                "textEdit": text,
            }),
        );

        // R3.2: its id slides it out (its app hidden, its only window) and in again.
        let out = run.press_id(1, false) && run.until(|_| windows::app_hidden(text));
        run.check("1 slides it out", out, run.hud("1"));
        let back = run.press_id(1, true) && run.until(|_| !windows::app_hidden(text));
        let again = frame(text);
        run.check(
            "1 slides it in, where it was",
            back && matches!((again, docked), (Some(a), Some(d)) if near(a, d)),
            json!(format!("{again:?}")),
        );

        // R9.1: HudKata's own Reduce motion on, as the Settings window saves it: its id fades it out
        // and in where it is, back where it was; off again for what follows.
        let tell = |run: &Run, settings: Value| {
            let _ = std::fs::write(run.dir.join("settings.json"), settings.to_string());
            if let Some(child) = &run.app {
                let _ = Command::new("kill")
                    .args(["-HUP", &child.id().to_string()])
                    .status();
            }
        };
        run.settle();
        tell(&run, json!({ "reduceMotion": true }));
        let reduced = run.until(|r| r.state()["reduceMotion"]["own"] == true);
        let faded = |r: &Run, how: &str| {
            r.state()["events"].as_array().is_some_and(|e| {
                e.iter().rev().find_map(|n| {
                    n.as_str()
                        .filter(|n| n.starts_with("HUD 1: ") && n.contains(how))
                        .map(|n| n.contains("faded where it is: reduced motion"))
                }) == Some(true)
            })
        };
        let out = run.press_id(1, false) && run.until(|_| windows::app_hidden(text));
        let faded_out = run.until(|r| faded(r, "out of the"));
        run.settle();
        let back = run.press_id(1, true) && run.until(|_| !windows::app_hidden(text));
        let faded_in = run.until(|r| faded(r, "in from the"));
        let again = frame(text);
        run.check(
            "with Reduce motion on, 1 fades it out and in where it is, back where it was",
            reduced
                && out
                && faded_out
                && back
                && faded_in
                && matches!((again, docked), (Some(a), Some(d)) if near(a, d)),
            json!({ "window": format!("{again:?}"), "reduceMotion": run.state()["reduceMotion"], "events": run.state()["events"] }),
        );
        tell(&run, json!({}));
        let _ = run.until(|r| r.state()["reduceMotion"]["own"] == false);
        let _ = std::fs::remove_file(dir.join("settings.json"));

        // R10.7: the prefix and TAB show the rolodex, HUD 1's card selected; Esc closes it, nothing
        // slid.
        run.settle();
        run.mode();
        synth::key(code::TAB, NONE);
        let open = run.keyed("rolodex", |r| {
            r.state()["rolodex"]["cards"] == json!(["1"]) && r.state()["rolodex"]["selected"] == "1"
        });
        // The rolodex drawn, as it comes in.
        for_the_picture(500);
        run.shot("rolodex", (0.0, 0.0, 1440.0, 900.0));
        synth::key(code::ESCAPE, NONE);
        let closed = run.until(|r| r.state()["rolodex"].is_null());
        run.check(
            "the prefix and TAB show the rolodex, HUD 1 selected; Esc closes it",
            open && closed && run.shown("1") == Some(true),
            run.state()["rolodex"].clone(),
        );

        // R2.6, R4.9: the tab resizes it, centered on its edge; its own right edge doesn't.
        // Its frame there to grab: HUD 1 arrived, its frame drawn, and its tab the window a press
        // there reaches.
        run.settle();
        waited("HUD 1's frame to show", || run.hud("1")["framed"] == true);
        if let Some(w) = frame(text) {
            let tab = frame::frame(w, Edge::Top).tab;
            run.tab_ready("1", tab);
            // What the press will reach, and what HudKata then noted, for a drag that changes
            // nothing (#125: run 53032089299's press reached no tab, and HudKata noted nothing).
            let under = seen_at(mid(tab));
            synth::drag(mid(tab), (mid(tab).0 + 40.0, mid(tab).1 + 30.0), 12);
            let grown = |a: Rect| {
                (a.w - (w.w + 80.0)).abs() < 4.0 && (a.h - (w.h + 30.0)).abs() < 4.0 && a.y < 60.0
            };
            let grew = run.until(|_| frame(text).is_some_and(grown));
            let after = frame(text);
            let centered =
                after.is_some_and(|a| ((a.x + a.w / 2.0) - (w.x + w.w / 2.0)).abs() < 3.0);
            run.check(
                "the tab resizes it, both ways along its edge",
                grew && centered,
                json!({
                    "before": format!("{w:?}"),
                    "after": format!("{after:?}"),
                    "pressedOn": under,
                    "events": run.state()["events"],
                }),
            );
            let w = after.unwrap_or(w);
            synth::drag(
                (w.x + w.w + 1.0, w.y + w.h / 2.0),
                (w.x + w.w + 61.0, w.y + w.h / 2.0),
                10,
            );
            // A "nothing happens" check: it watches 800 ms for the window resizing.
            watch(800);
            let after = frame(text);
            run.check(
                "its own edge doesn't resize it",
                after.is_some_and(|a| (a.w - w.w).abs() < 3.0),
                json!(format!("{after:?}")),
            );
            // R2.6: dragged away by its title bar, it goes back to its edge.
            let w = after.unwrap_or(w);
            synth::drag(
                (w.x + w.w / 2.0, w.y + 12.0),
                (w.x + w.w / 2.0 + 150.0, w.y + 200.0),
                15,
            );
            let redocked = run.until(|_| frame(text).is_some_and(|f| near(f, w)));
            run.check(
                "dragged away, it goes back to its edge",
                redocked,
                json!(format!("{:?}", frame(text))),
            );
        }

        // R4.9: a click on its tab pins it: the focus leaving, it stays; a click again, it slides out.
        if let Some(w) = frame(text) {
            let tab = frame::frame(w, Edge::Top).tab;
            run.tab_ready("1", tab);
            synth::click(mid(tab));
            let pinned = run.until(|r| r.hud("1")["pinned"] == true);
            activate("Finder");
            // A "nothing happens" check: it watches 1.5 s, the focus gone, for HUD 1 sliding out.
            watch(1500);
            let stays = run.shown("1") == Some(true);
            // A2.11: a click isn't a drag, the window's size untouched (run 53107590679: the drag
            // before it, done again at its release, grew it 80 × 30, and the next click missed the
            // tab).
            let kept = frame(text).is_some_and(|f| near(f, w));
            run.check(
                "a click on its tab pins it, at its size; it stays as the focus leaves",
                pinned && stays && kept,
                json!({ "hud": run.hud("1"), "before": format!("{w:?}"), "window": format!("{:?}", frame(text)) }),
            );
            run.tab_ready("1", tab);
            synth::click(mid(tab));
            let unpinned =
                run.until(|r| r.hud("1")["pinned"] == false && r.shown("1") == Some(false));
            run.check(
                "a click again takes the pin away and slides it out",
                unpinned,
                run.hud("1"),
            );
        }

        // R4.7: in, then the focus leaving slides it out.
        run.press_id(1, true);
        run.past_early();
        activate("Finder");
        let left = run.until(|r| r.shown("1") == Some(false));
        run.check("the focus leaving slides it out", left, run.hud("1"));

        // R10.1, R10.3: the HUD window clicked opens HUD mode; HUD 1's sector clicked slides it in.
        if let Some(spot) = rect(&run.state()["hudWindow"]) {
            synth::click(mid(spot));
            let opened = run.until(|r| r.state()["modeOpen"] == true);
            run.check(
                "a click on the HUD window opens HUD mode",
                opened,
                run.state()["hudWindow"].clone(),
            );
            let corner = (spot.x + spot.w, spot.y + spot.h);
            let count = run.state()["huds"].as_array().map(|h| h.len()).unwrap_or(1);
            let (rm, am) = rings::layout(count)[0].middle();
            let one = (corner.0 + rm * am.cos(), corner.1 - rm * am.sin());
            // R10.5: opened by a click, it waits past the pause. A "nothing happens" check: it
            // watches 6 s, past the 5 s pause, for HUD mode closing.
            watch(6_000);
            run.check(
                "opened by a click, HUD mode waits past 5 s",
                run.state()["modeOpen"] == true,
                run.state()["modeWaits"].clone(),
            );
            // R10.3: resting on HUD 1's sector, its label is its line in the menu bar item's menu.
            synth::hover(one);
            let labeled = run.until(|r| {
                r.state()["hovered"] == "1"
                    && r.state()["hint"]
                        .as_str()
                        .is_some_and(|h| h.starts_with("1  TextEdit"))
            });
            run.check(
                "the mouse on HUD 1's sector: its label is its menu line",
                labeled,
                json!({ "hovered": run.state()["hovered"], "hint": run.state()["hint"] }),
            );
            // The label drawn, as it fades in.
            for_the_picture(700);
            run.shot("label", (corner.0 - 620.0, corner.1 - 620.0, 620.0, 620.0));
            synth::click(one);
            let in_ = run.until(|r| r.shown("1") == Some(true) && r.state()["modeOpen"] == false);
            run.check("a click on its sector slides it in", in_, run.hud("1"));

            // R10.5: opened by the prefix, the mouse onto the rings holds HUD mode open; the prefix
            // again closes it.
            let away = (spot.x - 700.0, spot.y - 400.0);
            synth::hover(away);
            waited("the mouse away from the rings", || mouse_is_at(away));
            synth::prefix();
            let opened = run.until(|r| r.state()["modeOpen"] == true);
            synth::hover(one);
            let waits = run.until(|r| r.state()["modeWaits"] == true);
            // A "nothing happens" check: it watches 6 s, past the 5 s pause, for HUD mode closing.
            watch(6_000);
            run.check(
                "by the prefix, the mouse on the rings holds HUD mode open",
                opened && waits && run.state()["modeOpen"] == true,
                json!({ "modeOpen": run.state()["modeOpen"], "modeWaits": run.state()["modeWaits"] }),
            );
            synth::hover(away);
            waited("the mouse away from the rings", || mouse_is_at(away));
            synth::prefix();
            let closed = run.until(|r| r.state()["modeOpen"] == false);
            run.check(
                "the prefix again closes it",
                closed,
                run.state()["modeOpen"].clone(),
            );

            // R10.5: the mouse resting where the rings come, not moving, doesn't hold HUD mode open.
            synth::hover(one);
            waited("the mouse where the rings come", || mouse_is_at(one));
            synth::prefix();
            let opened = run.until(|r| r.state()["modeOpen"] == true);
            let since = Instant::now();
            let closed = run.until(|r| r.state()["modeOpen"] == false);
            run.check(
                "the mouse resting where the rings come: HUD mode still closes after 5 s",
                opened && closed,
                json!({
                    "modeOpen": run.state()["modeOpen"],
                    "modeWaits": run.state()["modeWaits"],
                    "closedAfter": since.elapsed().as_secs_f64(),
                }),
            );
            synth::hover(away);
        }

        // R4.1, R10.4: the arrows move it to each edge.
        run.settle();
        activate("TextEdit");
        for (arrow, edge) in [
            (code::LEFT, "left"),
            (code::RIGHT, "right"),
            (code::DOWN, "bottom"),
            (code::UP, "top"),
        ] {
            run.mode();
            synth::key(arrow, NONE);
            let moved = run.until(|r| {
                r.hud("1")["edge"] == edge
                    && matches!((frame(text), rect(&r.hud("1")["frame"])), (Some(a), Some(b)) if near(a, b))
            });
            let f = frame(text);
            let kept = rect(&run.hud("1")["frame"]);
            run.check(
                &format!("{edge}: docked there"),
                moved,
                json!({ "window": format!("{f:?}"), "kept": format!("{kept:?}") }),
            );
            run.settle();
        }

        // R5.2: a window with others in its app is parked in the corner, and back at its size.
        let finder = pid_of("Finder");
        let had = finder.map_or(0, |f| windows::windows(f).len());
        osascript("tell application \"Finder\" to make new Finder window");
        osascript("tell application \"Finder\" to make new Finder window");
        waited("Finder's two new windows", || {
            finder.is_some_and(|f| windows::windows(f).len() >= had + 2)
        });
        activate("Finder");
        if let Some(finder) = finder {
            let bound = run.bind(code::DOWN, "2");
            let docked = frame(finder);
            let out = run.press_id(2, false);
            let parked = frame(finder);
            let in_corner = parked.is_some_and(|p| p.x > 500.0) && !windows::app_hidden(finder);
            run.check(
                "a Finder window binds, and is parked when out",
                bound && out && in_corner,
                json!({ "docked": format!("{docked:?}"), "parked": format!("{parked:?}") }),
            );
            let back = run.press_id(2, true);
            let again = frame(finder);
            run.check(
                "back, at its size",
                back && matches!((again, docked), (Some(a), Some(d)) if near(a, d)),
                json!(format!("{again:?}")),
            );
        }

        // R4.7, R5.2: another app's panel taking the keyboard slides HUD 1 out, parked, its app left
        // active for the panel; once the panel lets the keyboard go, its app is hidden.
        activate("TextEdit");
        run.press_id(1, true);
        activate("TextEdit");
        run.past_early();
        let me = std::env::current_exe().expect("this program");
        let panel = Command::new(me).args(["--key-panel", "4"]).spawn();
        let out = run.until(|r| r.shown("1") == Some(false));
        let parked = run.hud("1")["away"] == "Parked" && !windows::app_hidden(text);
        run.check(
            "a panel taking the keyboard slides it out, parked",
            out && parked,
            run.hud("1"),
        );
        if let Ok(mut p) = panel {
            let _ = p.wait();
        }
        let hidden = run.until(|_| windows::app_hidden(text));
        run.check(
            "and once the panel lets go, its app is hidden",
            hidden,
            run.hud("1"),
        );

        // R10.1: the HUD window follows the Dock: on the right at its largest, so its bar reaches the
        // corner on any display (centred at its size, it doesn't on 1920 x 1080), the HUD window is
        // where `hud_window_spot` puts it for the Dock HudKata read, beside it; the Dock as it was,
        // the HUD window is back.
        let before = rect(&run.state()["hudWindow"]);
        let main = hudkata_macos::virtualdisplay::frames()
            .first()
            .map(|(_, f)| *f);
        let was = DockAsWas::read();
        if let (Some(before), Some(main), Some(mut was)) = (before, main, was) {
            let displays = [hudkata_core::places::Display {
                key: "main".into(),
                name: "main".into(),
                frame: main,
                usable: main,
                scale: 1.0,
            }];
            // Where the HUD window should be for the Dock HudKata read: beside it, on the right.
            let beside_it = |r: &Run| {
                let dock = rect(&r.state()["dock"])?;
                let (spot, flush) = hudkata_core::places::hud_window_spot(&displays, Some(dock));
                (dock.h > dock.w && dock.x > main.x + main.w / 2.0 && !flush).then_some(spot)
            };
            DockAsWas::set("right", 1.0);
            let moved = run.until(|r| {
                matches!((beside_it(r), rect(&r.state()["hudWindow"])), (Some(e), Some(h)) if near(e, h))
            });
            let beside = json!({
                "hudWindow": run.state()["hudWindow"],
                "dock": run.state()["dock"],
                "expected": format!("{:?}", beside_it(&run)),
            });
            was.restore();
            let back =
                run.until(|r| rect(&r.state()["hudWindow"]).is_some_and(|h| near(h, before)));
            run.check(
                "the HUD window follows the Dock, and back",
                moved && back,
                json!({
                    "before": format!("{before:?}"),
                    "dockWas": { "edge": was.edge, "size": was.size },
                    "beside": beside,
                    "after": { "hudWindow": run.state()["hudWindow"], "dock": run.state()["dock"] },
                }),
            );
        } else {
            run.check(
                "the HUD window follows the Dock, and back",
                false,
                json!({
                    "why": "the HUD window's spot, the main display or the Dock's edge and size unread",
                    "hudWindow": run.state()["hudWindow"],
                    "main": format!("{main:?}"),
                }),
            );
        }

        // R4.9, R2.8: HUD 2 pinned by its tab stays shown across the restart.
        if run.shown("2") != Some(true) {
            run.press_id(2, true);
        }
        if let Some(w) = rect(&run.hud("2")["frame"]) {
            let tab = frame::frame(w, Edge::Bottom).tab;
            run.tab_ready("2", tab);
            synth::click(mid(tab));
        }
        let pinned = run.until(|r| r.hud("2")["pinned"] == true);
        run.check("HUD 2 pinned by its tab", pinned, run.hud("2"));

        // R1.4, R2.8: kept across a restart: taken back, out of sight; pinned, shown.
        let stopped = run.stop_app();
        run.check(
            "quitting brings the windows back",
            stopped && !windows::app_hidden(text),
            json!({ "stopped": stopped }),
        );
        run.start_app();
        let taken = run.until(|r| r.hud("1")["bound"] == true && r.shown("1") == Some(false));
        run.check(
            "restarted, HUD 1 takes its window back, out of sight",
            taken,
            run.state(),
        );
        let pinned = run.until(|r| r.hud("2")["bound"] == true && r.shown("2") == Some(true));
        run.check("and HUD 2, pinned, stays shown", pinned, run.hud("2"));
        let in_ = run.press_id(1, true) && run.until(|_| !windows::app_hidden(text));
        // Failed, what HudKata noted since it started (a prefix or none), the modifiers' changes and
        // keys it last saw, and how the keys reached it:
        // run 51464703694 saw no prefix at all here, twice, and the next once TextEdit was activated.
        run.check(
            "and 1 slides it in",
            in_,
            json!({
                "hud": run.hud("1"),
                "events": run.state()["events"],
                "keys": run.state()["keys"],
                "secureInput": secure_input(),
                "keyboard": keyboard_seen(),
                "textEdit": text,
            }),
        );

        // R2.5: ⌫ gives it back, at the frame it had before.
        run.settle();
        run.mode();
        synth::key(code::DELETE, NONE);
        let gone = run.until(|r| r.hud("1").is_null());
        let after = frame(text);
        run.check(
            "⌫ gives it back where it was",
            gone && after.is_some_and(|a| near(a, original)),
            json!(format!("{after:?}")),
        );

        // R6.3: on another Space, a HUD left in view there is put away; its sector clicked here slides it
        // in and takes the user to its Space (R6.3.1, R6.3.2). Each step runs only from the state the
        // one before it left: a click on HUD 1's sector while it is in view slides it out, hiding
        // TextEdit for the steps after.
        activate("TextEdit");
        let bound = run.bind(code::UP, "1")
            && run.until(|r| {
                matches!((frame(text), rect(&r.hud("1")["frame"])), (Some(f), Some(k)) if near(f, k))
            });
        run.check(
            "↑ binds it again as HUD 1, docked",
            bound,
            json!({ "hud": run.hud("1"), "window": format!("{:?}", frame(text)) }),
        );
        let mut trace = hudkata_macos::missioncontrol::Trace::default();
        let spaces = hudkata_macos::missioncontrol::add(&mut trace);
        let two = spaces.is_ok_and(|n| n >= 2);
        run.check(
            "a second Space, made through Mission Control",
            two,
            json!({ "spaces": format!("{spaces:?}"), "seen": trace.seen }),
        );
        const WENT: &str = "Mission Control goes to the second Space";
        const AWAY: &str = "on the second Space, HUD 1 is put away";
        const SECTOR: &str = "its sector slides it in, on its Space";
        if !two {
            for what in [WENT, AWAY, SECTOR] {
                run.skip(what, "no second Space");
            }
        } else {
            // HudKata's own word of a Space changed (AppKit's notice of it), for the details.
            let spaces_noted = |r: &Run| {
                r.state()["events"].as_array().map_or(0, |e| {
                    e.iter()
                        .filter(|e| e.as_str() == Some("another Space"))
                        .count()
                })
            };
            let first = hudkata_macos::missioncontrol::active_space();
            let noted = spaces_noted(&run);
            let mut trace = hudkata_macos::missioncontrol::Trace::default();
            let went = hudkata_macos::missioncontrol::go(1, &mut trace);
            run.check(
                WENT,
                went.is_ok(),
                json!({
                    "went": format!("{went:?}"),
                    "from": first,
                    "now": hudkata_macos::missioncontrol::active_space(),
                    "hudKataNoted": { "before": noted, "after": spaces_noted(&run) },
                    "keyboard": keyboard_seen(),
                    "seen": trace.seen,
                }),
            );
            // Back on HUD 1's Space as the window server has it, if that is how the change was seen.
            let by_id = went.is_ok_and(|w| w.by_space_id);
            let away = went.is_ok() && run.until(|r| r.shown("1") == Some(false));
            if went.is_err() {
                run.skip(AWAY, "Mission Control didn't go to the second Space");
                run.skip(SECTOR, "not on the second Space");
            } else if !away {
                run.check(AWAY, false, run.hud("1"));
                run.skip(
                    SECTOR,
                    "HUD 1 wasn't put away: a click on its sector would slide it out",
                );
            } else if let Some(spot) = rect(&run.state()["hudWindow"]) {
                run.check(AWAY, true, run.hud("1"));
                synth::click(mid(spot));
                let opened = run.until(|r| r.state()["modeOpen"] == true);
                let corner = (spot.x + spot.w, spot.y + spot.h);
                let count = run.state()["huds"].as_array().map(|h| h.len()).unwrap_or(1);
                let (rm, am) = rings::layout(count)[0].middle();
                synth::click((corner.0 + rm * am.cos(), corner.1 - rm * am.sin()));
                let back = opened
                    && run.until(|r| r.shown("1") == Some(true))
                    && run.until(|_| frame(text).is_some_and(|f| f.y < 60.0))
                    && (!by_id
                        || run.until(|_| hudkata_macos::missioncontrol::active_space() == first));
                run.check(
                    SECTOR,
                    back,
                    json!({
                        "modeOpened": opened,
                        "hud": run.hud("1"),
                        "window": format!("{:?}", frame(text)),
                        "space": hudkata_macos::missioncontrol::active_space(),
                        "itsSpace": first,
                    }),
                );
            } else {
                run.check(AWAY, true, run.hud("1"));
                run.check(
                    SECTOR,
                    false,
                    json!({ "why": "no HUD window", "state": run.state() }),
                );
            }
        }

        // R4.1, R6.1, R6.5: a HUD on a second display keeps it; that display turned off, the HUD docks on
        // the main one; on again, it goes back; let go at last, the HUD docks on the main one.
        let main = hudkata_macos::virtualdisplay::frames()
            .first()
            .map(|(_, f)| *f);
        let second = hudkata_macos::virtualdisplay::VirtualDisplay::new(1600, 1000, 7);
        run.check(
            "a second display, in software",
            second.is_some() && main.is_some(),
            json!(null),
        );
        if let (Some(vd), Some(main)) = (second, main) {
            let placed = vd.place(main.w as i32, 0);
            // The displays as they are now: a second one can change the main one's size.
            let id = vd.id;
            let find = || {
                hudkata_macos::virtualdisplay::frames()
                    .into_iter()
                    .find(|(d, _)| *d == id)
                    .map(|(_, f)| f)
            };
            let main_now = || {
                hudkata_macos::virtualdisplay::frames()
                    .first()
                    .map(|(_, f)| *f)
            };
            let seen = run.until(|_| find().is_some());
            let sd = find();
            run.check("the second display is there", seen, json!({ "placed": placed, "displays": format!("{:?}", hudkata_macos::virtualdisplay::frames()) }));
            if let Some(sd) = sd {
                // HudKata has the displays as they are once its HUD window is in the new corner, the
                // second display's bottom right (it is right of the main one).
                let corner = (sd.x + sd.w, sd.y + sd.h);
                let seen_by_hudkata = run.until(|r| {
                    rect(&r.state()["hudWindow"]).is_some_and(|h| {
                        (h.x + h.w - corner.0).abs() < 1.0 && (h.y + h.h - corner.1).abs() < 1.0
                    })
                });
                run.check(
                    "HudKata sees it: the HUD window is in its corner",
                    seen_by_hudkata,
                    json!({ "corner": [corner.0, corner.1], "hudWindow": run.state()["hudWindow"] }),
                );
                // R2.5: HUD 1 given back, so the window binds afresh on the second display.
                let given = run.give_back("⌫ gives HUD 1 back, for the second display", text);
                if let Ok(w) = ax::Window::focused(text) {
                    let _ = w.set_position(sd.x + 100.0, sd.y + 100.0);
                }
                let there = run.until(|_| frame(text).is_some_and(|f| sd.intersects(f)));
                // Bound only from no HUD 1: one still there, ↑ would move it to the top, not bind.
                let on_second = given && {
                    run.bind(code::UP, "1");
                    run.hud("1")["display"] == "3456-1234-7"
                };
                let f = frame(text);
                let docked_there =
                    there && on_second && f.is_some_and(|f| f.x >= sd.x && f.y <= sd.y + 60.0);
                const BOUND: &str = "bound on the second display, it docks there";
                if given {
                    run.check(
                        BOUND,
                        docked_there,
                        json!({ "second": format!("{sd:?}"), "moved": there, "hud": run.hud("1"), "window": format!("{f:?}") }),
                    );
                } else {
                    run.check(
                        BOUND,
                        false,
                        json!({ "why": "HUD 1 is still bound: ⌫ didn't give it back", "hud": run.hud("1") }),
                    );
                }
                const OUT_IN: &str = "out and in, on the second display";
                if docked_there {
                    let out = run.press_id(1, false);
                    let in_ = run.press_id(1, true)
                        && run.until(|_| frame(text).is_some_and(|f| f.x >= sd.x));
                    run.check(OUT_IN, out && in_, run.hud("1"));
                } else {
                    run.skip(OUT_IN, "HUD 1 isn't docked on the second display");
                }
                // Docked at the top of display `d`: on it, side to side, and at its top.
                let at_top_of = |d: Option<Rect>| {
                    matches!((frame(text), d), (Some(f), Some(d))
                        if f.x >= d.x && f.x + f.w <= d.x + d.w + 1.0 && f.y <= d.y + 60.0)
                };
                // R6.5: the display turned off, as one unplugged is to the apps, and on again; let go
                // only last, as nothing makes a display after it (`VirtualDisplay::disconnect`).
                const OFF: &str = "its display turned off, it docks at the top of the main one";
                const ON: &str = "plugged back, it goes back to it";
                let off = if docked_there {
                    let off = vd.disconnect();
                    let moved = off.is_ok()
                        && run.until(|r| r.hud("1")["edge"] == "top" && at_top_of(main_now()));
                    run.check(
                        OFF,
                        off.is_ok() && moved,
                        json!({
                            "off": format!("{off:?}"),
                            "displays": format!("{:?}", hudkata_macos::virtualdisplay::frames()),
                            "hud": run.hud("1"),
                            "window": format!("{:?}", frame(text)),
                        }),
                    );
                    Some((off, moved))
                } else {
                    run.skip(OFF, "HUD 1 isn't docked on the second display");
                    None
                };
                match off {
                    // Turned off: on again, so it is let go on, as a display unplugged is; checked
                    // only if HUD 1 left it.
                    Some((Ok(()), moved)) => {
                        let on = vd.reconnect();
                        if moved {
                            let back = on.is_ok()
                                && run.until(|r| r.hud("1")["edge"] == "top" && at_top_of(find()));
                            run.check(
                                ON,
                                back,
                                json!({
                                    "on": format!("{on:?}"),
                                    "second": format!("{:?}", find()),
                                    "hud": run.hud("1"),
                                    "window": format!("{:?}", frame(text)),
                                }),
                            );
                        } else {
                            run.skip(ON, "HUD 1 didn't leave it when it was turned off");
                        }
                    }
                    Some((Err(_), _)) => run.skip(ON, "it wasn't turned off: it is still active"),
                    None => run.skip(ON, "HUD 1 isn't docked on the second display"),
                }
                const UNPLUGGED: &str = "its display unplugged, it docks on the main one";
                let from_second = docked_there && at_top_of(find());
                vd.unplug();
                if from_second {
                    let moved = run.until(|_| match (frame(text), main_now()) {
                        (Some(f), Some(m)) => f.x >= m.x && f.x + f.w <= m.x + m.w + 1.0,
                        _ => false,
                    });
                    run.check(
                        UNPLUGGED,
                        moved,
                        json!({
                            "displays": format!("{:?}", hudkata_macos::virtualdisplay::frames()),
                            "window": format!("{:?}", frame(text)),
                        }),
                    );
                } else {
                    run.skip(UNPLUGGED, "HUD 1 isn't docked on the second display");
                }
                // R2.5: HUD 1 given back, for the steps after, which bind it afresh.
                if !run.hud("1").is_null() {
                    run.give_back("⌫ gives HUD 1 back, after the second display", text);
                }
            } else {
                vd.unplug();
            }
        }

        // R2.3, R2.4: its window closed, TextEdit still running with none, a HUD's id asks it for a
        // window, as a click on its Dock icon does, and slides the one it makes in; that closed too,
        // the document opened again, its id finds it and slides it in from its edge.
        activate("TextEdit");
        run.bind(code::UP, "1");
        let closed = windows::focused_window(text).is_some_and(windows::close);
        let lost = closed && run.until(|r| r.hud("1")["bound"] == false);
        run.mode();
        id_key(1);
        let said = |r: &Run| {
            r.state()["events"].as_array().is_some_and(|e| {
                e.iter()
                    .any(|x| x.as_str().is_some_and(|s| s.contains("asked for a window")))
            })
        };
        let asked = run.until(said);
        let given = run.until(|r| r.hud("1")["bound"] == true && r.shown("1") == Some(true));
        // R6.5: on the main display, the second one gone. TextEdit may put its new window where the
        // second display was, while AppKit still lists it (the Intel VM, Dec 28): HudKata docks it on
        // the main display all the same.
        let on_main = run.until(|_| on_the_main_display(frame(text)));
        run.check(
            "its window closed, its id asks TextEdit for a window and slides it in",
            lost && asked && given && on_main,
            json!({ "hud": run.hud("1"), "window": format!("{:?}", frame(text)), "displays": format!("{:?}", hudkata_macos::virtualdisplay::frames()) }),
        );
        run.settle();
        let closed = windows::focused_window(text).is_some_and(windows::close);
        let _ = closed && run.until(|r| r.hud("1")["bound"] == false);
        let _ = Command::new("open")
            .args(["-a", "TextEdit"])
            .arg(&note)
            .status();
        let reopened = run.until(|_| frame(text).is_some());
        waited(
            "TextEdit, its document opened again, to have the keyboard",
            || keyboard_holder() == Some(text),
        );
        run.settle();
        run.mode();
        id_key(1);
        let found = run.until(|r| r.hud("1")["bound"] == true && r.shown("1") == Some(true))
            && run.until(|_| {
                frame(text).is_some_and(|f| f.y < 60.0) && on_the_main_display(frame(text))
            });
        run.check(
            "opened again, its id finds it and slides it in",
            reopened && found,
            json!({ "hud": run.hud("1"), "window": format!("{:?}", frame(text)) }),
        );

        // R10.4: Esc slides out the focused HUD.
        run.settle();
        activate("TextEdit");
        run.mode();
        synth::key(code::ESCAPE, NONE);
        let out = run.until(|r| r.shown("1") == Some(false));
        run.check(
            "Esc slides out the HUD that has the focus",
            out,
            run.hud("1"),
        );

        // R10.6: a click on an id's piece in the picker gives the HUD that id.
        run.press_id(1, true);
        run.settle();
        activate("TextEdit");
        run.mode();
        synth::key(code::DELETE, NONE);
        run.until(|r| r.hud("1").is_null());
        activate("TextEdit");
        run.mode();
        synth::key(code::UP, NONE);
        run.until(|r| r.state()["picking"] == "1");
        let at = run.state()["pickerAt"]
            .as_array()
            .and_then(|a| Some((a.first()?.as_f64()?, a.get(1)?.as_f64()?)));
        if let Some((cx, cy)) = at {
            let five = hudkata_core::picker::layout()
                .into_iter()
                .find(|p| p.id.to_string() == "5");
            if let Some(p) = five {
                synth::click((cx + p.at.0, cy - p.at.1));
            }
        }
        let renamed = run.until(|r| r.hud("5")["bound"] == true && r.hud("1").is_null());
        run.check(
            "a click on 5 in the picker makes it HUD 5",
            renamed,
            run.state()["huds"].clone(),
        );

        // R7.3, R10.4: Cmd+Q in HUD mode quits, every window back first.
        let out = run.press_id(5, false) && run.until(|_| windows::app_hidden(text));
        run.check("HUD 5 slides out", out, run.hud("5"));

        // R2.7: killed (SIGKILL) with HUD 5 out of sight, TextEdit stays hidden, written down; started
        // again, it is brought back into view first, then HUD 5 takes it back out of sight (R2.8).
        let written = || {
            std::fs::read_to_string(&list)
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                .and_then(|v| v.as_array().cloned())
                .is_some_and(|a| a.iter().any(|e| e["pid"] == text && e["appHidden"] == true))
        };
        let killed = run.app.take().is_some_and(|mut child| {
            let _ = Command::new("kill")
                .args(["-KILL", &child.id().to_string()])
                .status();
            let ended = poll(CEILING, || matches!(child.try_wait(), Ok(Some(_))));
            if !ended {
                let _ = child.kill();
            }
            ended
        });
        // A "nothing happens" check: it watches 600 ms, HudKata gone, for TextEdit coming back into
        // view.
        watch(600);
        run.check(
            "killed (SIGKILL) with HUD 5 out of sight, TextEdit stays hidden, written down",
            killed && windows::app_hidden(text) && written(),
            json!({ "killed": killed, "list": std::fs::read_to_string(&list).ok() }),
        );
        run.start_app();
        // TextEdit shown again, as Accessibility has it, before HUD 5 takes it back: watched closely,
        // as HUD 5 hides it again soon after (R2.8).
        let shown_again = {
            let end = Instant::now() + Duration::from_secs_f64(CEILING);
            let mut seen = false;
            while !seen && Instant::now() < end && run.shown("5") != Some(false) {
                seen = !windows::app_hidden(text);
                std::thread::sleep(Duration::from_millis(5));
            }
            seen
        };
        let taken = run.until(|r| r.hud("5")["bound"] == true && r.shown("5") == Some(false));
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
            .position(|e| e.starts_with("HUD 5 as HudKata starts"));
        run.check(
            "started again, TextEdit is shown again first, then HUD 5 takes it out of sight",
            shown_again
                && taken
                && back.is_some()
                && back < hud
                && windows::app_hidden(text)
                && written(),
            json!({ "shownAgain": shown_again, "taken": taken, "events": events }),
        );
        run.mode();
        synth::key(code::Q, CGEventFlags::MaskCommand);
        let ended = poll(CEILING, || {
            run.app
                .as_mut()
                .is_some_and(|c| matches!(c.try_wait(), Ok(Some(_))))
        });
        let visible = run.until(|_| !windows::app_hidden(text));
        run.check(
            "Cmd+Q in HUD mode quits, bringing it back",
            ended && visible,
            json!({ "ended": ended }),
        );
        // Not ended, it is stopped, as Ctrl+C would: left running, it would answer the Settings
        // window's SIGHUP and the steps below beside the HudKata they start.
        if ended {
            run.app = None;
        } else {
            let _ = run.stop_app();
        }

        // R7.2: the Settings window, a program of its own (`hudkata settings`): it opens, drawn;
        // nothing changed, Discard is off and Close closes it with nothing written; a change made,
        // Save writes the settings and closes it.
        let _ = std::fs::remove_file(dir.join("settings.json"));
        let settings_window = |run: &Run, n: usize| {
            let file = std::fs::File::create(run.dir.join(format!("settings-{n}.err")))
                .map(Stdio::from)
                .unwrap_or(Stdio::null());
            let child = Command::new(APP)
                .arg("settings")
                .env("HUDKATA_STORE", run.dir.join("kept.json"))
                .stderr(file)
                .spawn();
            let mut child = child.ok()?;
            let pid = child.id() as i32;
            let mut found = None;
            poll(CEILING, || {
                found = windows::windows(pid)
                    .into_iter()
                    .filter_map(windows::window)
                    .find(|w| w.title == "HudKata Settings")
                    .map(|w| w.frame);
                found.is_some()
            });
            match found {
                Some(frame) => {
                    // Laid out and drawn once its buttons are there, as Accessibility (AccessKit)
                    // has them: then a click on one takes. Nothing changed yet, Save is Close.
                    waited("the Settings window's Close and Discard", || {
                        ax::shows(pid, "AXButton", "Close") && ax::shows(pid, "AXButton", "Discard")
                    });
                    Some((child, frame))
                }
                None => {
                    let _ = child.kill();
                    None
                }
            }
        };
        // Button `n` from the right (0, Save or Close; 1, Discard), as the window lays them out.
        let button = |f: hudkata_core::geometry::Rect, n: f64| {
            let (bw, bh, margin, gap) = (84.0, 28.0, 12.0, 8.0);
            (
                f.x + f.w - margin - bw / 2.0 - n * (bw + gap),
                f.y + f.h - margin - bh / 2.0,
            )
        };
        let closes = |child: &mut Child| {
            let closed = poll(CEILING, || matches!(child.try_wait(), Ok(Some(_))));
            if !closed {
                let _ = child.kill();
            }
            closed
        };
        let opened = settings_window(&run, 0);
        run.check(
            "the Settings window opens",
            opened.is_some(),
            json!(opened.as_ref().map(|(_, f)| [f.x, f.y, f.w, f.h])),
        );
        if let Some((mut child, f)) = opened {
            run.shot("settings", (f.x, f.y, f.w, f.h));
            synth::click(button(f, 1.0));
            // Watching for the window to close: Discard, off, mustn't close it.
            watch(1000);
            let stayed = matches!(child.try_wait(), Ok(None));
            synth::click(button(f, 0.0));
            let closed = closes(&mut child);
            run.check(
                "nothing changed, Discard is off and Close closes it, nothing written",
                stayed && closed && !dir.join("settings.json").exists(),
                json!({ "stayed": stayed, "closed": closed }),
            );
        }
        if let Some((mut child, f)) = settings_window(&run, 1) {
            // A change: Reduce motion turned on; then the button is Save.
            let pid = child.id() as i32;
            let mut boxed = None;
            waited("the Settings window's Reduce motion", || {
                boxed = ax::place(pid, "AXCheckBox", "Reduce motion");
                boxed.is_some()
            });
            if let Some(b) = boxed {
                synth::click((b.x + 8.0, b.y + b.h / 2.0));
            }
            // R1.4: Diagnostic logging, on, turned off.
            let mut logging = None;
            waited("the Settings window's Diagnostic logging", || {
                logging = ax::place(pid, "AXCheckBox", "Diagnostic logging");
                logging.is_some()
            });
            if let Some(b) = logging {
                synth::click((b.x + 8.0, b.y + b.h / 2.0));
            }
            let save = waited("the Settings window's Save", || {
                ax::shows(pid, "AXButton", "Save")
            });
            synth::click(button(f, 0.0));
            let closed = closes(&mut child);
            let written = std::fs::read_to_string(dir.join("settings.json")).ok();
            run.check(
                "a change made, Save writes the settings and closes it",
                save && closed
                    && written.as_deref().is_some_and(|w| {
                        w.contains("\"reduceMotion\": true")
                            && w.contains("\"diagnosticLogging\": false")
                    }),
                json!({
                    "box": boxed.map(|b| [b.x, b.y, b.w, b.h]),
                    "logging": logging.map(|b| [b.x, b.y, b.w, b.h]),
                    "save": save,
                    "closed": closed,
                    "settings": written,
                }),
            );
            // Reduce motion off and Diagnostic logging on again for what follows.
            let _ = std::fs::remove_file(dir.join("settings.json"));
        }

        // R2.4: a launcher for TextEdit, set up by a saved request (as Settings saves one); TextEdit
        // quit; the launcher's id starts TextEdit and slides its window in.
        run.start_app();
        // Up once it has read its settings as it starts: the request below is then read on the
        // SIGHUP, as the Settings window's Save has it read, not by chance as HudKata starts.
        let up = run.until(|r| {
            r.state()["events"].as_array().is_some_and(|e| {
                e.iter()
                    .any(|e| e.as_str().is_some_and(|e| e.starts_with("settings: ")))
            })
        });
        quit_app("TextEdit");
        let quit = run.until(|_| pid_of("TextEdit").is_none());
        let _ = std::fs::create_dir_all(dir.join("requests"));
        let _ = std::fs::write(
            dir.join("requests/1.json"),
            json!([{ "kind": "launcher", "id": "9", "app": "com.apple.TextEdit", "name": "TextEdit" }])
                .to_string(),
        );
        if let Some(child) = &run.app {
            let _ = Command::new("kill")
                .args(["-HUP", &child.id().to_string()])
                .status();
        }
        let made = run.until(|r| r.hud("9")["startApp"] == true && r.hud("9")["bound"] == false);
        run.check(
            "a launcher for TextEdit, saved, is a HUD with no window that starts its app",
            up && quit && made,
            run.hud("9"),
        );
        run.mode();
        id_key(9);
        let started = run.until(|_| pid_of("TextEdit").is_some());
        let slid = run.until(|r| r.hud("9")["bound"] == true && r.shown("9") == Some(true));
        run.check(
            "its id starts TextEdit and slides its window in",
            started && slid,
            json!({ "hud": run.hud("9"), "events": run.state()["events"] }),
        );
        let stopped = run.stop_app();
        run.check("HudKata quits", stopped, json!(null));

        // Its log, beside its HUDs' file: every run's notes, as each printed them, after the time.
        let log = std::fs::read_to_string(dir.join("hudkata.log")).unwrap_or_default();
        let mut printed = 0;
        let mut missing = Vec::new();
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !(name.starts_with("hudkata-") && name.ends_with(".log")) {
                continue;
            }
            let said = std::fs::read_to_string(e.path()).unwrap_or_default();
            for line in said.lines().filter(|l| !l.is_empty()) {
                printed += 1;
                if !log.contains(line) && missing.len() < 5 {
                    missing.push(line.to_string());
                }
            }
        }
        // `2026-12-28 13:57:01.123 ` first.
        let timed = |l: &str| {
            let b = l.as_bytes();
            b.len() > 24 && b[4] == b'-' && b[10] == b' ' && b[19] == b'.' && b[23] == b' '
        };
        let first = log.lines().next().unwrap_or_default();
        run.check(
            "its notes are kept in its log, each after its local time",
            printed > 0 && missing.is_empty() && timed(first),
            json!({ "printed": printed, "logged": log.lines().count(), "missing": missing, "first": first }),
        );
        // R1.4: the prefix's keys are in it too, each with what it did to the prefix.
        let keys: Vec<&str> = log.lines().filter(|l| l.contains(" keys: ")).collect();
        run.check(
            "its log has the prefix's keys, each with what it did",
            keys.iter().any(|l| l.ends_with(": the prefix")),
            json!({ "lines": keys.len(), "first": keys.iter().take(4).collect::<Vec<_>>() }),
        );

        let mut errors = String::new();
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            if e.path().extension().is_some_and(|x| x == "err") {
                errors += &std::fs::read_to_string(e.path()).unwrap_or_default();
            }
        }
        run.check(
            "HudKata never panicked",
            !errors.contains("panicked"),
            json!(errors),
        );
        quit_app("TextEdit");
        osascript("tell application \"Finder\" to close every window");
        println!(
            "the test's tap of the modifiers saw {} changes",
            keywatch::count()
        );
        let _ = std::fs::write(
            dir.join("huds.json"),
            serde_json::to_string_pretty(&run.seen).unwrap_or_default(),
        );
        if run.passed { 0 } else { 1 }
    }
}
