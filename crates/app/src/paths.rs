//! Where HudKata keeps its things (R1.4), on each platform, each file with one writer: its HUDs
//! (`huds.json`, the running HudKata's); its settings (`settings.json`, the Settings window's, which
//! HudKata only reads); the changes to HUDs asked for in the Settings window (`requests/`, a file for
//! each save, which HudKata takes); the windows it has out of sight (`out-of-sight.json`, R2.7; on
//! Linux one for each X display, `out-of-sight_0.json` for `:0`, as one HudKata runs on each); and,
//! while it runs, its process id (`hudkata.pid`), by which the Settings window tells it to read them.
//! On macOS, its log is in `~/Library/Logs/HudKata`. `HUDKATA_STORE` puts the HUDs' file elsewhere
//! (the end-to-end tests), the rest beside it, the log included.

use std::path::PathBuf;

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
}

/// The HUDs' file.
pub fn store() -> PathBuf {
    if let Some(p) = std::env::var_os("HUDKATA_STORE") {
        return PathBuf::from(p);
    }
    folder().join("huds.json")
}

/// HudKata's folder: `~/Library/Application Support/HudKata` on macOS, `$XDG_DATA_HOME/HudKata`
/// (`~/.local/share`, by default) on Linux.
fn folder() -> PathBuf {
    if cfg!(target_os = "macos") {
        home().join("Library/Application Support/HudKata")
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home().join(".local/share"))
            .join("HudKata")
    }
}

fn beside(name: &str) -> PathBuf {
    store()
        .parent()
        .map(|d| d.join(name))
        .unwrap_or_else(|| PathBuf::from(name))
}

/// The settings' file.
pub fn settings() -> PathBuf {
    beside("settings.json")
}

/// The windows HudKata has out of sight, each with how to bring it back (R2.7): on Linux, those of the
/// X display it runs on, as a HudKata runs on each (R1.3); on macOS, the user's.
pub fn out_of_sight() -> PathBuf {
    beside(&out_of_sight_name(&display_part(
        std::env::var("DISPLAY").ok().as_deref(),
    )))
}

fn out_of_sight_name(display: &str) -> String {
    format!("out-of-sight{display}.json")
}

/// `display`, the X display HudKata runs on, as part of a file's name (`_0` for `:0`), which keys
/// its lock (R1.3) and its list of windows out of sight on Linux; nothing on macOS, which has one
/// display server for the user.
pub fn display_part(display: Option<&str>) -> String {
    if cfg!(target_os = "macos") {
        return String::new();
    }
    display.unwrap_or_default().replace([':', '/'], "_")
}

/// HudKata's log, on macOS: `~/Library/Logs/HudKata/hudkata.log`, where Console finds it; under
/// `HUDKATA_STORE`, beside the HUDs' file (the end-to-end tests).
#[cfg(target_os = "macos")]
pub fn log() -> PathBuf {
    if std::env::var_os("HUDKATA_STORE").is_some() {
        return beside("hudkata.log");
    }
    home().join("Library/Logs/HudKata/hudkata.log")
}

/// The running HudKata's process id's file.
pub fn pid() -> PathBuf {
    beside("hudkata.pid")
}

/// Reads the settings, the defaults if there are none.
pub fn read_settings() -> hudkata_core::settings::Settings {
    std::fs::read_to_string(settings())
        .map(|t| hudkata_core::settings::read(&t))
        .unwrap_or_default()
}

/// Writes `text` to `path` whole: to a file beside it first, then renamed over it.
fn write_whole(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("part");
    std::fs::write(&tmp, text)?;
    std::fs::rename(tmp, path)
}

/// Writes the settings (the Settings window).
pub fn write_settings(s: &hudkata_core::settings::Settings) -> std::io::Result<()> {
    write_whole(&settings(), &hudkata_core::settings::write(s))
}

/// The folder of the requests' files.
fn requests() -> PathBuf {
    beside("requests")
}

/// Writes one save's requests (the Settings window), in a file of its own, named for when it was
/// written, so none is written over and HudKata takes them in order.
pub fn write_requests(r: &[hudkata_core::settings::Request]) -> std::io::Result<()> {
    if r.is_empty() {
        return Ok(());
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let name = format!("{now:020}-{}.json", std::process::id());
    write_whole(
        &requests().join(name),
        &hudkata_core::settings::write_requests(r),
    )
}

/// Takes the requests (HudKata): each file, oldest first, renamed so no other takes it, read, and
/// removed.
pub fn take_requests() -> Vec<hudkata_core::settings::Request> {
    let dir = requests();
    let mut names: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map(|d| {
            d.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "json"))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    let mut out = Vec::new();
    for p in names {
        let taking = p.with_extension("taking");
        if std::fs::rename(&p, &taking).is_err() {
            continue;
        }
        if let Ok(t) = std::fs::read_to_string(&taking) {
            out.extend(hudkata_core::settings::read_requests(&t));
        }
        let _ = std::fs::remove_file(taking);
    }
    out
}

/// Writes HudKata's state for the end-to-end tests (`HUDKATA_REPORT`) whole, as they may read it at
/// any moment: one read while it was half written saw no state at all.
pub fn write_report(path: &std::path::Path, text: &str) {
    let _ = write_whole(path, text);
}

/// Notes this process as the running HudKata, until it quits.
pub fn note_pid() {
    let path = pid();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, std::process::id().to_string());
}

/// Forgets it, as HudKata quits.
pub fn forget_pid() {
    let _ = std::fs::remove_file(pid());
}

#[cfg(test)]
mod tests {
    use hudkata_core::settings::Request;

    /// Each save's requests in a file of their own; taken in order, once.
    #[test]
    fn requests_are_taken_once_in_order() {
        let dir = std::env::temp_dir().join(format!("hudkata-paths-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: this crate's only test that sets it, and nothing else reads it here.
        unsafe { std::env::set_var("HUDKATA_STORE", dir.join("huds.json")) };
        let edge = |e: &str| Request::Edge {
            id: "1".into(),
            edge: e.into(),
        };
        super::write_requests(&[edge("left")]).unwrap();
        super::write_requests(&[]).unwrap();
        super::write_requests(&[edge("right")]).unwrap();
        assert_eq!(super::take_requests(), vec![edge("left"), edge("right")]);
        assert_eq!(super::take_requests(), vec![]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// R2.7, R1.3: two HudKatas on one user's two X displays each have a list of their own, as each
    /// its own lock; on macOS, one.
    #[test]
    fn each_x_display_has_its_own_list() {
        let name = |d: Option<&str>| super::out_of_sight_name(&super::display_part(d));
        if cfg!(target_os = "macos") {
            assert_eq!(name(Some(":0")), "out-of-sight.json");
        } else {
            assert_eq!(name(Some(":0")), "out-of-sight_0.json");
            assert_eq!(name(Some(":1")), "out-of-sight_1.json");
            assert_eq!(name(None), "out-of-sight.json");
        }
    }
}
