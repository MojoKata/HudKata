//! Where HudKata keeps its things (R1.4), on each platform: its HUDs (`huds.json`, the running
//! HudKata's), its settings (`settings.json`, the Settings window's), and, while it runs, its process
//! id (`hudkata.pid`), by which the Settings window tells it to read the settings again. `HUDKATA_STORE`
//! puts the HUDs' file elsewhere (the end-to-end tests), the other two beside it.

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

/// Writes the settings, atomically.
pub fn write_settings(s: &hudkata_core::settings::Settings) -> std::io::Result<()> {
    let path = settings();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.new");
    std::fs::write(&tmp, hudkata_core::settings::write(s))?;
    std::fs::rename(tmp, path)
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

/// The settings again, as HudKata takes them: the requests in them made once, so the file is
/// written back without them.
pub fn take_settings() -> hudkata_core::settings::Settings {
    let s = read_settings();
    if !s.requests.is_empty() {
        let kept = hudkata_core::settings::Settings {
            requests: Vec::new(),
            ..s.clone()
        };
        let _ = write_settings(&kept);
    }
    s
}
