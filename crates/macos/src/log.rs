//! HudKata's diagnostic log on macOS (R1.4): each line the manager logs (its notes, and the keys
//! the prefix watches with what each did to it), on a line of its own after
//! its local time, appended to a file (`~/Library/Logs/HudKata/hudkata.log`), so what HudKata did
//! can be looked at afterwards: started from the Finder or at login, what it prints goes nowhere.
//! On unless **Diagnostic logging** is turned off in the Settings window (R7.2): off, nothing is
//! written, nor the file or its folder made; what was written before stays. Past [`LIMIT`], the file
//! is kept as `hudkata.1.log`, over the one kept before, and a new one started.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// How large the log grows before it is kept aside and a new one started.
pub const LIMIT: u64 = 4 * 1024 * 1024;

/// The log, appended to while it is on.
pub struct Log {
    path: PathBuf,
    on: bool,
    /// The file, once a line has been written to it.
    file: Option<File>,
    size: u64,
}

impl Log {
    /// The log at `path`, on or not. Nothing is made until a line is written.
    pub fn new(path: PathBuf, on: bool) -> Self {
        Self {
            path,
            on,
            file: None,
            size: 0,
        }
    }

    /// Turned on or off, which it says in the log.
    pub fn set_on(&mut self, on: bool) {
        if on == self.on {
            return;
        }
        if on {
            self.on = true;
            self.line("diagnostic logging on");
        } else {
            self.line("diagnostic logging off");
            self.on = false;
            self.file = None;
        }
    }

    /// The file opened to append to, its folder made if need be: one past [`LIMIT`] already kept
    /// aside first. A log that can't be opened writes nothing.
    fn open(&mut self) {
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if std::fs::metadata(&self.path).is_ok_and(|m| m.len() > LIMIT) {
            let _ = std::fs::rename(&self.path, kept(&self.path));
        }
        self.file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .ok();
        self.size = self
            .file
            .as_ref()
            .and_then(|f| f.metadata().ok())
            .map_or(0, |m| m.len());
    }

    /// `text`, on a line after the local time, while the log is on.
    pub fn line(&mut self, text: &str) {
        if !self.on {
            return;
        }
        if self.size > LIMIT {
            self.file = None;
            let _ = std::fs::rename(&self.path, kept(&self.path));
        }
        if self.file.is_none() {
            self.open();
        }
        let Some(f) = self.file.as_mut() else { return };
        let line = format!("{} {text}\n", stamp(SystemTime::now()));
        if f.write_all(line.as_bytes()).is_ok() {
            self.size += line.len() as u64;
        }
    }
}

/// Where the log at `path` is kept aside: `hudkata.log` as `hudkata.1.log`.
fn kept(path: &Path) -> PathBuf {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    path.with_file_name(format!("{stem}.1.log"))
}

/// `at` in local time, to the millisecond: `2026-12-28 13:57:01.123`.
fn stamp(at: SystemTime) -> String {
    let since = at.duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = since.as_secs() as libc::time_t;
    // SAFETY: a struct of plain integers and a pointer, zero being a valid value of each.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: both pointers are to values that live through the call, which only writes `tm`.
    if unsafe { libc::localtime_r(&secs, &mut tm) }.is_null() {
        return format!("{}.{:03}", since.as_secs(), since.subsec_millis());
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec,
        since.subsec_millis()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hudkata-log-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// The note of each line, after its time, which is checked for its form.
    fn notes(path: &Path) -> Vec<String> {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        text.lines()
            .map(|l| {
                let b = l.as_bytes();
                assert!(
                    b.len() > 24 && b[4] == b'-' && b[10] == b' ' && b[19] == b'.' && b[23] == b' ',
                    "{l}"
                );
                l[24..].to_string()
            })
            .collect()
    }

    /// Each note on a line of its own after its time, appended to what an earlier run wrote, the
    /// folder made.
    #[test]
    fn notes_are_appended_a_line_each() {
        let dir = folder("append");
        let path = dir.join("Logs/hudkata.log");
        Log::new(path.clone(), true).line("first");
        let mut log = Log::new(path.clone(), true);
        log.line("second");
        log.line("third");
        assert_eq!(notes(&path), ["first", "second", "third"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// R1.4: off, nothing is written, nor its folder made; turned off and on, it says so, and what
    /// was written stays.
    #[test]
    fn off_it_writes_nothing() {
        let dir = folder("off");
        let path = dir.join("Logs/hudkata.log");
        let mut log = Log::new(path.clone(), false);
        log.line("unseen");
        assert!(!dir.exists(), "nothing made");
        log.set_on(true);
        log.line("seen");
        log.set_on(false);
        log.line("unseen again");
        log.set_on(false);
        assert_eq!(
            notes(&path),
            ["diagnostic logging on", "seen", "diagnostic logging off"]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Past the limit, the log is kept aside, over the one kept before, and a new one started: as it
    /// is first written, and as it goes on.
    #[test]
    fn a_full_log_is_kept_aside() {
        let dir = folder("full");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("hudkata.log");
        let old = dir.join("hudkata.1.log");
        std::fs::write(&old, "older").unwrap();
        std::fs::write(&path, vec![b'x'; LIMIT as usize + 1]).unwrap();
        let mut log = Log::new(path.clone(), true);
        log.line("new");
        assert_eq!(std::fs::metadata(&old).unwrap().len(), LIMIT + 1);
        assert_eq!(notes(&path), ["new"]);
        log.size = LIMIT + 1;
        log.line("newer");
        assert_eq!(notes(&old), ["new"]);
        assert_eq!(notes(&path), ["newer"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The local time, to the millisecond.
    #[test]
    fn the_time_is_local_to_the_millisecond() {
        let at = UNIX_EPOCH + std::time::Duration::from_millis(1_798_486_621_123);
        let s = stamp(at);
        assert!(s.ends_with(".123"), "{s}");
        assert!(s.starts_with("2026-12-"), "{s}");
    }
}
