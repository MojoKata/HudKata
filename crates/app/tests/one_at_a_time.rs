//! One at a time, end to end (DEVELOP.md, "HudKata-POC"), on a Mac (the ci workflow's macos job):
//! HudKata won't start while HudKata-POC, the proof of concept, runs, and steps aside when it starts. The
//! proof of concept is played by a stand-in: an app with its bundle id, whose program, compiled
//! here with the system's `cc`, waits to be stopped. (A copy of `/bin/sleep` won't do: launchd
//! refuses to start one of the system's own programs signed again.) HudKata runs with `HUDKATA_HEADLESS`, so what it says goes to
//! standard error, which the test reads. Exits with 1 if a check failed.

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    std::process::exit(mac::run());
}

#[cfg(target_os = "macos")]
mod mac {
    use std::io::Read;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    const APP: &str = env!("CARGO_BIN_EXE_hudkata");
    const STAND_IN: &str = "standin";
    /// The ceiling on any wait: only a failure reaches it (docs/process/testing.md, "The rules").
    const CEILING: Duration = Duration::from_secs(30);

    const PLIST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key><string>standin</string>
    <key>CFBundleIdentifier</key><string>com.mojokata.hudkata.poc</string>
    <key>CFBundleName</key><string>HudKata-POC stand-in</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>LSUIElement</key><true/>
</dict>
</plist>
"#;

    fn ok(status: std::io::Result<std::process::ExitStatus>) -> bool {
        status.is_ok_and(|s| s.success())
    }

    /// The stand-in for the proof of concept, made in `dir`.
    fn stand_in(dir: &Path) -> PathBuf {
        let app = dir.join("HudKata-POC stand-in.app");
        let bin = app.join("Contents/MacOS");
        std::fs::create_dir_all(&bin).expect("the stand-in's folders");
        std::fs::write(app.join("Contents/Info.plist"), PLIST).expect("its Info.plist");
        let source = dir.join("standin.c");
        std::fs::write(
            &source,
            "#include <unistd.h>\nint main(void) { for (;;) pause(); }\n",
        )
        .expect("its program's source");
        let built = Command::new("cc")
            .arg(&source)
            .arg("-o")
            .arg(bin.join(STAND_IN))
            .status();
        assert!(ok(built), "the stand-in's program couldn't be compiled");
        let signed = Command::new("codesign")
            .args(["--force", "--sign", "-"])
            .arg(&app)
            .status();
        assert!(ok(signed), "the stand-in couldn't be signed");
        app
    }

    fn stand_in_pid() -> Option<u32> {
        let out = Command::new("pgrep").args(["-x", STAND_IN]).output().ok()?;
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .next()?
            .trim()
            .parse()
            .ok()
    }

    /// Waits for `done`, polling, up to the ceiling.
    fn wait_for<T>(mut done: impl FnMut() -> Option<T>) -> Option<T> {
        let end = Instant::now() + CEILING;
        loop {
            if let Some(v) = done() {
                return Some(v);
            }
            if Instant::now() >= end {
                return None;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Whether Launch Services lists an app with the proof of concept's bundle id, as AppKit's
    /// running applications do.
    fn listed() -> bool {
        Command::new("lsappinfo")
            .args(["find", "bundleid=com.mojokata.hudkata.poc"])
            .output()
            .is_ok_and(|o| !String::from_utf8_lossy(&o.stdout).trim().is_empty())
    }

    /// Opens the stand-in through Launch Services, as an app is opened, and waits until it is
    /// listed as running.
    fn start_stand_in(app: &Path) -> Option<u32> {
        let opened = Command::new("open").args(["-n"]).arg(app).status();
        if !ok(opened) {
            return None;
        }
        let pid = wait_for(stand_in_pid)?;
        wait_for(|| listed().then_some(()))?;
        Some(pid)
    }

    fn stop_stand_in() {
        if let Some(pid) = stand_in_pid() {
            let _ = Command::new("kill").arg(pid.to_string()).status();
            wait_for(|| stand_in_pid().is_none().then_some(()));
        }
    }

    fn start_app() -> Child {
        Command::new(APP)
            .env("HUDKATA_HEADLESS", "1")
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("HudKata starts")
    }

    /// Waits for HudKata to end: its exit code and what it said, or None at the ceiling (it is
    /// stopped then).
    fn ended(mut app_run: Child) -> Option<(i32, String)> {
        let status = wait_for(|| app_run.try_wait().ok().flatten());
        let Some(status) = status else {
            let _ = app_run.kill();
            return None;
        };
        let mut said = String::new();
        let _ = app_run.stderr.take()?.read_to_string(&mut said);
        Some((status.code().unwrap_or(-1), said))
    }

    struct Checks(bool);

    impl Checks {
        fn check(&mut self, what: &str, passed: bool, detail: &str) {
            println!(
                "{} {what}{}",
                if passed { "ok  " } else { "FAIL" },
                if passed {
                    String::new()
                } else {
                    format!(": {detail}")
                }
            );
            self.0 &= passed;
        }
    }

    pub fn run() -> i32 {
        let dir =
            std::env::temp_dir().join(format!("hudkata-one-at-a-time-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder for the stand-in");
        let app = stand_in(&dir);
        stop_stand_in();
        let mut checks = Checks(true);

        // Started while the proof of concept runs: it says so, and exits with 2.
        let started = start_stand_in(&app);
        checks.check(
            "the stand-in starts",
            started.is_some(),
            "no stand-in process",
        );
        let refused = ended(start_app());
        let (code, said) = refused.clone().unwrap_or((-1, String::new()));
        checks.check(
            "HudKata refuses to start beside it",
            code == 2,
            &format!("exit {code}: {said:?}"),
        );
        checks.check(
            "and says how to quit it",
            said.contains("Quit HudKata-POC"),
            &format!("{said:?}"),
        );
        stop_stand_in();

        // Running when the proof of concept starts: it steps aside, saying why, and quits.
        let mut app_run = start_app();
        // A wait that shows nothing happens: it doesn't end on its own.
        std::thread::sleep(Duration::from_secs(2));
        let running = app_run.try_wait().ok().flatten().is_none();
        checks.check(
            "HudKata runs while HudKata-POC doesn't",
            running,
            "it ended",
        );
        let started = start_stand_in(&app);
        checks.check(
            "the stand-in starts beside it",
            started.is_some(),
            "no stand-in process",
        );
        if !running {
            let _ = app_run.kill();
        } else {
            let (code, said) =
                ended(app_run).unwrap_or((-1, "still running at the ceiling".into()));
            checks.check(
                "HudKata steps aside and quits",
                code == 0,
                &format!("exit {code}: {said:?}"),
            );
            checks.check(
                "and says why",
                said.contains("HudKata-POC started"),
                &format!("{said:?}"),
            );
        }
        stop_stand_in();
        let _ = std::fs::remove_dir_all(&dir);
        if checks.0 { 0 } else { 1 }
    }
}
