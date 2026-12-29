//! The three calls of A1.1, against TextEdit, on a Mac whose Accessibility and Screen Recording this
//! process has (the ci workflow's macos job; DEVELOP.md, "Tests"). Its own `main`, so the calls run
//! on the main thread with its run loop, as they will in the app. What each measured is written to
//! `three-calls.json` in the folder given (or `results`), and it exits with 1 if any call failed.

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    std::process::exit(mac::run());
}

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::process::Command;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use hudkata_core::geometry::Rect;
    use hudkata_macos::{ax, cursor, still};
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSScreen;

    fn ms(since: Instant) -> f64 {
        (since.elapsed().as_secs_f64() * 1e5).round() / 100.0
    }

    fn wait_for<T>(seconds: f64, mut get: impl FnMut() -> Option<T>) -> Option<T> {
        let end = Instant::now() + Duration::from_secs_f64(seconds);
        loop {
            if let Some(v) = get() {
                return Some(v);
            }
            if Instant::now() >= end {
                return None;
            }
            ax::run_until(0.2, || false);
        }
    }

    fn pid_of(name: &str) -> Option<libc::pid_t> {
        let out = Command::new("pgrep").args(["-x", name]).output().ok()?;
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .next()?
            .trim()
            .parse()
            .ok()
    }

    /// One call's outcome, as a JSON object's members.
    struct Outcome {
        passed: bool,
        fields: Vec<String>,
    }

    impl Outcome {
        fn new() -> Self {
            Self {
                passed: true,
                fields: vec![],
            }
        }
        fn field(&mut self, name: &str, json: impl std::fmt::Display) {
            self.fields.push(format!("\"{name}\": {json}"));
        }
        fn fail(&mut self, why: impl std::fmt::Display) {
            eprintln!("  failed: {why}");
            self.passed = false;
            let why = why.to_string().replace('\\', "\\\\").replace('"', "\\\"");
            self.field("error", format!("\"{why}\""));
        }
        fn json(mut self) -> String {
            self.field("passed", self.passed);
            format!("{{{}}}", self.fields.join(", "))
        }
    }

    /// How long TextEdit is given to answer for its window's frame. Just opened, or just moved, it
    /// can be busy for a second or two on a slow Mac (AXError -25204, it can't complete): far past
    /// that, as a wait's limit should be.
    const ANSWER_LIMIT: f64 = 10.0;

    /// The window's frame, once TextEdit answers for it, and how long that took (ms), recorded in
    /// OUT as `answered_ms`; a failure naming what it waited for, and the last error, if it never
    /// does within [`ANSWER_LIMIT`].
    fn frame_once_answered(window: &ax::Window, out: &mut Outcome) -> Option<Rect> {
        let start = Instant::now();
        let mut last = None;
        let frame = wait_for(ANSWER_LIMIT, || match window.frame() {
            Ok(f) => Some(f),
            Err(e) => {
                last = Some(e);
                None
            }
        });
        match frame {
            Some(f) => {
                out.field("answered_ms", ms(start));
                Some(f)
            }
            None => {
                let last = last.map_or("none".to_string(), |e| e.to_string());
                out.fail(format!(
                    "TextEdit didn't answer for its window's frame within {ANSWER_LIMIT} s (the last error: {last})"
                ));
                None
            }
        }
    }

    /// Call 2: an Accessibility observer, its notifications on the main run loop.
    fn observer(pid: libc::pid_t, window: &ax::Window) -> Outcome {
        let mut out = Outcome::new();
        let Some(frame) = frame_once_answered(window, &mut out) else {
            return out;
        };
        let seen: Rc<RefCell<Vec<(String, f64)>>> = Rc::default();
        let started: Rc<RefCell<Option<Instant>>> = Rc::default();
        let (seen_in, started_in) = (seen.clone(), started.clone());
        let observer = ax::Observer::new(pid, window, move |name| {
            let after = started_in.borrow().map(ms).unwrap_or(-1.0);
            seen_in.borrow_mut().push((name.to_string(), after));
        });
        let _observer = match observer {
            Ok(o) => o,
            Err(e) => {
                out.fail(e);
                return out;
            }
        };
        *started.borrow_mut() = Some(Instant::now());
        if let Err(e) = window.set_position(frame.x + 40.0, frame.y + 30.0) {
            out.fail(e);
            return out;
        }
        ax::run_until(3.0, || !seen.borrow().is_empty());
        let first = seen.borrow().first().cloned();
        match first {
            Some((name, after)) => {
                out.field("notification", format!("\"{name}\""));
                out.field("ms", after);
                if name != "AXMoved" {
                    out.fail(format!("expected AXMoved, got {name}"));
                }
            }
            None => out.fail("no notification within 3 s of the move"),
        }
        let _ = window.set_position(frame.x, frame.y);
        ax::run_until(1.0, || false);
        out
    }

    /// Call 1: the still of a window, answered later on another thread.
    fn still(pid: libc::pid_t, window: &ax::Window, scale: f64) -> Outcome {
        let mut out = Outcome::new();
        let Some(frame) = frame_once_answered(window, &mut out) else {
            return out;
        };
        let m = still::SHADOW_MARGIN;
        let want = (
            ((frame.w + 2.0 * m) * scale).round() as usize,
            ((frame.h + 2.0 * m) * scale).round() as usize,
        );
        let mut times = vec![];
        let mut captures = vec![];
        for _ in 0..10 {
            let start = Instant::now();
            match still::still(pid, frame, scale, Duration::from_secs(5)) {
                Ok(s) => {
                    times.push(ms(start));
                    captures.push((s.capture.as_secs_f64() * 1e5).round() / 100.0);
                    let got = (s.image.width(), s.image.height());
                    if got != want {
                        out.fail(format!("{got:?} pixels, not {want:?}"));
                        break;
                    }
                    if s.answered_on_main {
                        out.fail("answered on the main thread");
                        break;
                    }
                }
                Err(e) => {
                    out.fail(e);
                    break;
                }
            }
        }
        out.field("pixels", format!("[{}, {}]", want.0, want.1));
        out.field("scale", scale);
        out.field("n", times.len());
        // The whole call, the window first looked up in ScreenCaptureKit's content; and the
        // capture alone.
        for (name, mut values) in [("total", times), ("capture", captures)] {
            values.sort_by(f64::total_cmp);
            if let (Some(min), Some(max)) = (values.first(), values.last()) {
                let median = values[values.len() / 2];
                let json =
                    format!(r#"{{"min_ms": {min}, "median_ms": {median}, "max_ms": {max}}}"#);
                out.field(name, json);
            }
        }
        out
    }

    /// Call 3: the cursor's private property.
    fn cursor() -> Outcome {
        let mut out = Outcome::new();
        if let Err(e) = cursor::allow_in_background() {
            out.fail(e);
        }
        out
    }

    pub fn run() -> i32 {
        let dir = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "results".into()));
        std::fs::create_dir_all(&dir).expect("the results folder");
        let Some(mtm) = MainThreadMarker::new() else {
            eprintln!("not on the main thread");
            return 1;
        };
        if !ax::trusted() {
            eprintln!("no Accessibility for this process");
            return 1;
        }
        let scale = NSScreen::mainScreen(mtm)
            .map(|s| s.backingScaleFactor())
            .unwrap_or(1.0);

        let note = dir.join("note.txt");
        std::fs::write(&note, "A HudKata test window.\n").expect("the note");
        let opened = Command::new("open")
            .args(["-a", "TextEdit"])
            .arg(&note)
            .status();
        if !opened.is_ok_and(|s| s.success()) {
            eprintln!("TextEdit didn't open");
            return 1;
        }
        let Some(pid) = wait_for(10.0, || pid_of("TextEdit")) else {
            eprintln!("TextEdit isn't running");
            return 1;
        };
        let Some(window) = wait_for(10.0, || ax::Window::focused(pid).ok()) else {
            eprintln!("TextEdit has no window");
            return 1;
        };

        println!("observer:");
        let observer = observer(pid, &window);
        println!("still:");
        let still = still(pid, &window, scale);
        println!("cursor:");
        let cursor = cursor();
        let passed = observer.passed && still.passed && cursor.passed;
        let json = format!(
            "{{\"observer\": {}, \"still\": {}, \"cursor\": {}}}\n",
            observer.json(),
            still.json(),
            cursor.json()
        );
        print!("{json}");
        std::fs::write(dir.join("three-calls.json"), json).expect("the results");

        let _ = Command::new("osascript")
            .args(["-e", "quit app \"TextEdit\" saving no"])
            .status();
        if passed { 0 } else { 1 }
    }
}
