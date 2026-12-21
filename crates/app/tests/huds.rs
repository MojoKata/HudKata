//! HudKata Next's HUDs, end to end, on a Mac (the ci workflow's macos job): HudKata Next started as
//! the app, TextEdit and Finder as the apps whose windows become HUDs, and the keys and mouse pressed
//! as a person would (synthetic events through the HID event tap). What came of each step is read
//! from the windows themselves, through Accessibility, and from the state HudKata Next writes for the
//! tests (`HUDKATA_REPORT`). Each check prints `ok` or `FAIL`; what was seen goes to the results
//! folder given (or `results`), as `huds.json`. Exits with 1 if a check failed.

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    std::process::exit(mac::run());
}

#[cfg(target_os = "macos")]
mod mac {
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    use hudkata_core::geometry::Rect;
    use hudkata_macos::synth::{self, code};
    use hudkata_macos::{ax, windows};
    use objc2_core_graphics::CGEventFlags;
    use serde_json::{Value, json};

    const NEXT: &str = env!("CARGO_BIN_EXE_hudkata");
    /// The ceiling on any wait: only a failure reaches it (docs/process/testing.md, "The rules").
    const CEILING: f64 = 30.0;

    struct Run {
        dir: PathBuf,
        report: PathBuf,
        app: Option<Child>,
        passed: bool,
        seen: Vec<Value>,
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

    fn sleep(ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }

    fn activate(app: &str) {
        let _ = Command::new("osascript")
            .args(["-e", &format!("tell application \"{app}\" to activate")])
            .status();
        sleep(500);
    }

    fn frame(pid: i32) -> Option<Rect> {
        ax::Window::focused(pid).ok()?.frame().ok()
    }

    fn near(a: Rect, b: Rect) -> bool {
        a.distance(b) < 3.0
    }

    impl Run {
        fn check(&mut self, what: &str, passed: bool, detail: Value) {
            println!(
                "{} {what}{}",
                if passed { "ok  " } else { "FAIL" },
                if passed {
                    String::new()
                } else {
                    format!(": {detail}")
                }
            );
            self.passed &= passed;
            self.seen
                .push(json!({ "check": what, "passed": passed, "seen": detail }));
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

        /// Waits for `done`, polling, up to the ceiling; whether it came.
        fn until(&self, mut done: impl FnMut(&Self) -> bool) -> bool {
            let end = Instant::now() + Duration::from_secs_f64(CEILING);
            while Instant::now() < end {
                if done(self) {
                    return true;
                }
                sleep(100);
            }
            false
        }

        fn start_next(&mut self) {
            let _ = std::fs::remove_file(&self.report);
            let child = Command::new(NEXT)
                .env("HUDKATA_HEADLESS", "1")
                .env("HUDKATA_REPORT", &self.report)
                .env("HUDKATA_STORE", self.dir.join("huds.json"))
                .stdout(
                    std::fs::File::create(self.dir.join("next.log"))
                        .map(Stdio::from)
                        .unwrap_or(Stdio::null()),
                )
                .stderr(
                    std::fs::File::create(self.dir.join("next.err"))
                        .map(Stdio::from)
                        .unwrap_or(Stdio::null()),
                )
                .spawn()
                .expect("HudKata Next starts");
            self.app = Some(child);
        }

        /// Ctrl+C, as in a terminal: every window back, then it quits (R7.3).
        fn stop_next(&mut self) -> bool {
            let Some(mut child) = self.app.take() else {
                return true;
            };
            let _ = Command::new("kill")
                .args(["-INT", &child.id().to_string()])
                .status();
            let end = Instant::now() + Duration::from_secs_f64(CEILING);
            while Instant::now() < end {
                if let Ok(Some(_)) = child.try_wait() {
                    return true;
                }
                sleep(100);
            }
            let _ = child.kill();
            false
        }
    }

    fn quit_app(name: &str) {
        let _ = Command::new("osascript")
            .args(["-e", &format!("quit app \"{name}\" saving no")])
            .status();
    }

    pub fn run() -> i32 {
        let dir = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "results".into()));
        std::fs::create_dir_all(&dir).expect("the results folder");
        let dir = std::fs::canonicalize(&dir).expect("the results folder");
        let mut run = Run {
            report: dir.join("report.json"),
            dir: dir.clone(),
            app: None,
            passed: true,
            seen: Vec::new(),
        };
        let note = dir.join("note.txt");
        std::fs::write(&note, "A HudKata test window.\n").expect("the note");
        quit_app("TextEdit");
        sleep(1000);
        let _ = Command::new("open")
            .args(["-a", "TextEdit"])
            .arg(&note)
            .status();
        let Some(text) = (0..100).find_map(|_| {
            sleep(100);
            pid_of("TextEdit").filter(|p| frame(*p).is_some())
        }) else {
            println!("FAIL TextEdit didn't open");
            return 1;
        };
        let original = frame(text).expect("TextEdit's window");

        run.start_next();
        let started = run.until(|r| r.state() != Value::Null);
        run.check("HudKata Next starts", started, json!(null));
        activate("TextEdit");

        // R2.2: Cmd, Cmd and ↑ bind TextEdit's window, docked at once at the top, the picker on it.
        synth::prefix();
        let opened = run.until(|r| r.state()["modeOpen"] == true);
        run.check(
            "Cmd, Cmd opens HUD mode",
            opened,
            run.state()["events"].clone(),
        );
        synth::key(code::UP, CGEventFlags(0));
        let bound = run.until(|r| r.hud("1")["bound"] == true);
        run.check("↑ binds the focused window as HUD 1", bound, run.state());
        let kept = run.hud("1")["frame"].clone();
        let docked = kept.as_array().map(|a| {
            Rect::new(
                a[0].as_f64().unwrap_or(0.0),
                a[1].as_f64().unwrap_or(0.0),
                a[2].as_f64().unwrap_or(0.0),
                a[3].as_f64().unwrap_or(0.0),
            )
        });
        let now = frame(text);
        let at_top = matches!((now, docked), (Some(n), Some(d)) if near(n, d) && n.y < 60.0);
        run.check("it is docked at the top, at its size", at_top, json!({ "window": format!("{now:?}"), "kept": kept, "before": format!("{original:?}") }));
        let picking = run.state()["picking"] == "1";
        run.check(
            "the id picker opens on it",
            picking,
            run.state()["picking"].clone(),
        );
        synth::key(code::RETURN, CGEventFlags(0));
        let closed = run.until(|r| r.state()["picking"].is_null());
        run.check(
            "Return closes the picker",
            closed,
            run.state()["picking"].clone(),
        );

        // R3.2: its id slides it out (its app hidden, its only window) and in again.
        synth::prefix();
        synth::key(code::DIGITS[0], CGEventFlags(0));
        let out = run.until(|r| r.hud("1")["shown"] == false);
        let hidden = run.until(|_| windows::app_hidden(text));
        run.check("1 slides it out", out && hidden, run.hud("1"));
        synth::prefix();
        synth::key(code::DIGITS[0], CGEventFlags(0));
        let back =
            run.until(|r| r.hud("1")["shown"] == true) && run.until(|_| !windows::app_hidden(text));
        let again = frame(text);
        run.check(
            "1 slides it in, where it was",
            back && matches!((again, docked), (Some(a), Some(d)) if near(a, d)),
            json!(format!("{again:?}")),
        );

        // R4.7: the focus leaving it slides it out.
        sleep(800);
        activate("Finder");
        let left = run.until(|r| r.hud("1")["shown"] == false);
        run.check("the focus leaving slides it out", left, run.hud("1"));

        // R2.5: ⌫ gives it back, at the frame it had before.
        synth::prefix();
        synth::key(code::DIGITS[0], CGEventFlags(0));
        run.until(|r| r.hud("1")["shown"] == true);
        sleep(800);
        synth::prefix();
        synth::key(code::DELETE, CGEventFlags(0));
        let gone = run.until(|r| r.state()["huds"].as_array().is_some_and(|h| h.is_empty()));
        let after = frame(text);
        run.check(
            "⌫ gives it back where it was",
            gone && after.is_some_and(|a| near(a, original)),
            json!(format!("{after:?}")),
        );

        // R7.3: out of sight when HudKata quits, it comes back.
        activate("TextEdit");
        synth::prefix();
        synth::key(code::UP, CGEventFlags(0));
        run.until(|r| r.hud("1")["bound"] == true);
        synth::key(code::RETURN, CGEventFlags(0));
        synth::prefix();
        synth::key(code::DIGITS[0], CGEventFlags(0));
        let out =
            run.until(|r| r.hud("1")["shown"] == false) && run.until(|_| windows::app_hidden(text));
        run.check("bound again, it slides out", out, run.hud("1"));
        let stopped = run.stop_next();
        let visible = run.until(|_| !windows::app_hidden(text));
        run.check(
            "quitting brings the window back",
            stopped && visible,
            json!({ "stopped": stopped }),
        );

        let errors = std::fs::read_to_string(dir.join("next.err")).unwrap_or_default();
        run.check(
            "HudKata Next never panicked",
            !errors.contains("panicked"),
            json!(errors),
        );
        quit_app("TextEdit");
        let _ = std::fs::write(
            dir.join("huds.json"),
            serde_json::to_string_pretty(&run.seen).unwrap_or_default(),
        );
        if let Some(log) = std::fs::read_to_string(dir.join("next.log"))
            .ok()
            .filter(|_| !run.passed)
        {
            println!("--- HudKata Next's log ---\n{log}");
        }
        let _ = Path::new(&dir);
        if run.passed { 0 } else { 1 }
    }
}
