//! The X11 calls of A4.1, end to end (#54's proof of concept), in an X11 session with KWin
//! (`scripts/linux-session.sh`): run by the ci workflow's linux job and `scripts/linux.sh`. It opens
//! KWrite and asks of its window what HudKata will: its frame; whether KWin lets it go where it's
//! moved, beyond the display's edges too; hidden as minimizing does and shown again; the focus given
//! to it and back; the prefix's taps (Ctrl, Ctrl) seen in the raw key events; and its picture. Each
//! check prints `ok` or `FAIL`; what was measured goes to the results folder given (or `results`) as
//! `x11-calls.json`. Exits with 1 if a check failed.

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
fn main() {
    std::process::exit(linux::run());
}

#[cfg(target_os = "linux")]
mod linux {
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    use hudkata_core::geometry::Rect;
    use hudkata_core::prefix::{Modifier, Prefix};
    use hudkata_linux::keys::{self, Keys, Raw};
    use hudkata_linux::picture;
    use hudkata_linux::x::X;
    use serde_json::{Value, json};
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::Window;

    /// The ceiling on any wait: only a failure reaches it (docs/process/testing.md, "The rules").
    const CEILING: Duration = Duration::from_secs(20);
    const CONTROL_L: u32 = 0xffe3;

    struct Run {
        passed: bool,
        seen: serde_json::Map<String, Value>,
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

    fn rect(r: Option<Rect>) -> Value {
        r.map_or(Value::Null, |r| json!([r.x, r.y, r.w, r.h]))
    }

    fn open(program: &str, args: &[&str]) -> Option<Child> {
        Command::new(program)
            .args(args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()
    }

    /// The client window of the process `pid`.
    fn window_of(x: &X, pid: u32) -> Option<Window> {
        until(|| x.clients().into_iter().find(|w| x.pid(*w) == Some(pid)))
    }

    /// Moves `w`'s frame to `to` and waits for it to settle: where it ended up.
    fn moved(x: &X, w: Window, to: (i32, i32)) -> Option<Rect> {
        x.move_to(w, to.0, to.1).ok()?;
        let mut last = None;
        let mut still = 0;
        until(|| {
            let now = x.frame(w);
            still = if now == last { still + 1 } else { 0 };
            last = now;
            (still >= 6).then_some(())
        });
        last
    }

    pub fn run() -> i32 {
        let dir =
            std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "results".into()));
        std::fs::create_dir_all(&dir).expect("the results folder");
        let mut run = Run {
            passed: true,
            seen: Default::default(),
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
        let mut kwrite = open("kwrite", &[note.to_str().unwrap()]).expect("KWrite starts");
        let mut other = open("xmessage", &["-geometry", "+1300+700", "The other window"])
            .expect("xmessage starts");
        let w = window_of(&x, kwrite.id());
        run.check("KWrite's window is listed", w.is_some(), json!(null));
        let Some(w) = w else { return 1 };
        // xmessage doesn't say its process (`_NET_WM_PID`): found by its title.
        let o = until(|| x.clients().into_iter().find(|c| x.title(*c) == "xmessage"));
        run.check("the other window is listed", o.is_some(), json!(null));
        run.measure("its title", json!(x.title(w)));
        let first = until(|| x.frame(w).filter(|f| f.w > 100.0));
        run.check("its frame", first.is_some(), rect(first));

        // Moving it: where KWin lets a window go.
        let to = moved(&x, w, (200, 150));
        run.check(
            "moved within the display, it goes there",
            to.is_some_and(|f| (f.x - 200.0).abs() <= 1.0 && (f.y - 150.0).abs() <= 1.0),
            rect(to),
        );
        for (name, at) in [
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
            let start = Instant::now();
            let mut prefix = Prefix::new(Modifier::Ctrl);
            let _ = keys::tap(&x, ctrl);
            std::thread::sleep(Duration::from_millis(120));
            let _ = keys::tap(&x, ctrl);
            let mut fired = false;
            let mut heard = 0;
            let end = Instant::now() + Duration::from_secs(2);
            while Instant::now() < end && !fired {
                match x.conn.poll_for_event() {
                    Ok(Some(e)) => match keys.read(&e) {
                        Some(Raw::Flags(held)) => {
                            heard += 1;
                            fired = prefix.flags(held, start.elapsed());
                        }
                        Some(Raw::KeyDown) => prefix.key(),
                        None => {}
                    },
                    _ => std::thread::sleep(Duration::from_millis(5)),
                }
            }
            run.check(
                "Ctrl, Ctrl is the prefix",
                fired,
                json!({ "events": heard }),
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

        let _ = kwrite.kill();
        let _ = other.kill();
        let _ = kwrite.wait();
        let _ = other.wait();
        let out = serde_json::to_string_pretty(&Value::Object(run.seen)).unwrap_or_default();
        let _ = std::fs::write(dir.join("x11-calls.json"), out);
        if run.passed { 0 } else { 1 }
    }
}
