//! The system's reduce-motion setting (R9.1), as the desktop keeps it: KDE Plasma's animation speed
//! at "Instant" (`AnimationDurationFactor=0` in `kdeglobals`' `[KDE]`, the user's file first, then
//! the system's), or, on GNOME, its animations turned off (`org.gnome.desktop.interface
//! enable-animations`, asked of `gsettings`). Watched through inotify on the user's config folder,
//! where KDE writes `kdeglobals` anew (and, on GNOME, on its `dconf` folder, where every setting is
//! written), so a change is read as it's made, from System Settings or by hand.

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How often a config folder that couldn't be watched (not there yet) is tried again.
const RETRY: Duration = Duration::from_secs(1);

/// Whether KDE's settings in `kdeglobals` reduce motion: its animation speed at "Instant", `0`; none
/// if they don't say.
pub fn kde_reduces(kdeglobals: &str) -> Option<bool> {
    let factor = crate::icons::value(kdeglobals, "KDE", "AnimationDurationFactor")?;
    factor.parse::<f64>().ok().map(|f| f <= 0.0)
}

/// Whether GNOME's `enable-animations`, as `gsettings get` prints it, reduces motion: `false` does;
/// none for anything else it might print.
pub fn gnome_reduces(printed: &str) -> Option<bool> {
    match printed.trim() {
        "false" => Some(true),
        "true" => Some(false),
        _ => None,
    }
}

/// Whether `desktop`, `$XDG_CURRENT_DESKTOP` (a list, `:` between), is GNOME's.
pub fn on_gnome(desktop: Option<&str>) -> bool {
    desktop.is_some_and(|d| d.split(':').any(|p| p.eq_ignore_ascii_case("gnome")))
}

/// The `kdeglobals` files, most preferred first: in `$XDG_CONFIG_HOME` (by default `~/.config`),
/// then in each of `$XDG_CONFIG_DIRS` (by default `/etc/xdg`).
pub fn kdeglobals_files(
    home: Option<&str>,
    config_home: Option<&str>,
    dirs: Option<&str>,
) -> Vec<PathBuf> {
    let mut all = Vec::new();
    if let Some(c) = config_home_of(home, config_home) {
        all.push(c.join("kdeglobals"));
    }
    let dirs = dirs.filter(|d| !d.is_empty()).unwrap_or("/etc/xdg");
    all.extend(
        dirs.split(':')
            .filter(|d| !d.is_empty())
            .map(|d| Path::new(d).join("kdeglobals")),
    );
    all
}

/// The user's config folder: `$XDG_CONFIG_HOME`, else `~/.config`.
fn config_home_of(home: Option<&str>, config_home: Option<&str>) -> Option<PathBuf> {
    match (config_home.filter(|c| !c.is_empty()), home) {
        (Some(c), _) => Some(PathBuf::from(c)),
        (None, Some(h)) => Some(Path::new(h).join(".config")),
        (None, None) => None,
    }
}

/// Whether motion is reduced by the first of `files` that says (the user's over the system's); not,
/// if none does.
pub fn kde_now(files: &[PathBuf]) -> bool {
    files
        .iter()
        .filter_map(|f| std::fs::read_to_string(f).ok())
        .find_map(|t| kde_reduces(&t))
        .unwrap_or(false)
}

/// GNOME's, asked of `gsettings`; not, if it can't say.
fn gnome_now() -> bool {
    std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "enable-animations"])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()
        .and_then(|o| gnome_reduces(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or(false)
}

/// The setting, watched.
pub struct Watch {
    gnome: bool,
    files: Vec<PathBuf>,
    /// The folders watched, each with its watch, once it could be had.
    folders: Vec<(PathBuf, Option<i32>)>,
    fd: Option<i32>,
    tried: Instant,
    last: Option<bool>,
}

impl Watch {
    /// This session's: its desktop, its config folders.
    pub fn of_session() -> Self {
        let env = |k: &str| std::env::var(k).ok();
        let home = env("HOME");
        let config_home = env("XDG_CONFIG_HOME");
        let gnome = on_gnome(env("XDG_CURRENT_DESKTOP").as_deref());
        let files = kdeglobals_files(
            home.as_deref(),
            config_home.as_deref(),
            env("XDG_CONFIG_DIRS").as_deref(),
        );
        let mut folders = Vec::new();
        if let Some(c) = config_home_of(home.as_deref(), config_home.as_deref()) {
            if gnome {
                folders.push((c.join("dconf"), None));
            }
            folders.push((c, None));
        }
        // SAFETY: a plain system call; its descriptor is closed as the watch is dropped.
        let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        let mut w = Self {
            gnome,
            files,
            folders,
            fd: (fd >= 0).then_some(fd),
            tried: Instant::now(),
            last: None,
        };
        w.add_watches();
        w
    }

    fn add_watches(&mut self) {
        let Some(fd) = self.fd else { return };
        self.tried = Instant::now();
        let mask = libc::IN_CLOSE_WRITE
            | libc::IN_MOVED_TO
            | libc::IN_MOVED_FROM
            | libc::IN_CREATE
            | libc::IN_DELETE;
        for (folder, wd) in self.folders.iter_mut().filter(|(_, wd)| wd.is_none()) {
            let Ok(path) = CString::new(folder.as_os_str().as_bytes()) else {
                continue;
            };
            // SAFETY: a valid descriptor and a nul-ended path.
            let got = unsafe { libc::inotify_add_watch(fd, path.as_ptr(), mask) };
            *wd = (got >= 0).then_some(got);
        }
    }

    /// Whether the system reduces motion now, read afresh.
    pub fn now(&self) -> bool {
        if self.gnome {
            gnome_now()
        } else {
            kde_now(&self.files)
        }
    }

    /// The setting as it is first, then each time it changes; none while it stays as it was.
    pub fn changed(&mut self) -> Option<bool> {
        let mut look = self.last.is_none();
        if let Some(fd) = self.fd {
            let mut buf = [0u8; 4096];
            loop {
                // SAFETY: reads into a buffer of its length, from a descriptor of its own.
                let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
                if n <= 0 {
                    break;
                }
                look |= self.touches(&buf[..n as usize]);
            }
            // A folder made since: watched now, and read, as the file may have come with it.
            if self.folders.iter().any(|(_, wd)| wd.is_none()) && self.tried.elapsed() >= RETRY {
                let before = self.folders.iter().filter(|(_, wd)| wd.is_some()).count();
                self.add_watches();
                look |= self.folders.iter().filter(|(_, wd)| wd.is_some()).count() > before;
            }
        }
        if !look {
            return None;
        }
        let now = self.now();
        if self.last == Some(now) {
            return None;
        }
        self.last = Some(now);
        Some(now)
    }

    /// Whether the inotify events in `buf` touch the setting's files: `kdeglobals`, or dconf's
    /// `user`.
    fn touches(&self, buf: &[u8]) -> bool {
        let head = std::mem::size_of::<libc::inotify_event>();
        let mut at = 0;
        let mut any = false;
        while at + head <= buf.len() {
            // SAFETY: an event's head, as the kernel wrote it; read unaligned from the buffer.
            let e: libc::inotify_event =
                unsafe { std::ptr::read_unaligned(buf[at..].as_ptr().cast()) };
            let name_end = (at + head + e.len as usize).min(buf.len());
            let name = &buf[at + head..name_end];
            let name = name.split(|b| *b == 0).next().unwrap_or_default();
            any |= name == b"kdeglobals" || (self.gnome && name == b"user");
            at = name_end;
        }
        any
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        if let Some(fd) = self.fd {
            // SAFETY: its own descriptor, closed once.
            unsafe { libc::close(fd) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R9.1: KDE's animation speed at "Instant" reduces motion; any other speed doesn't; a file that
    /// doesn't say, or says it oddly, says nothing.
    #[test]
    fn kdes_instant_animations_reduce_motion() {
        assert_eq!(
            kde_reduces("[KDE]\nAnimationDurationFactor=0\n"),
            Some(true)
        );
        assert_eq!(
            kde_reduces(
                "[General]\nX=1\n[KDE]\nLookAndFeelPackage=a\nAnimationDurationFactor=0.0\n"
            ),
            Some(true)
        );
        assert_eq!(
            kde_reduces("[KDE]\nAnimationDurationFactor=0.5\n"),
            Some(false)
        );
        assert_eq!(
            kde_reduces("[KDE]\nAnimationDurationFactor=1\n"),
            Some(false)
        );
        assert_eq!(kde_reduces("[KDE]\nAnimationDurationFactor=fast\n"), None);
        assert_eq!(kde_reduces("[Other]\nAnimationDurationFactor=0\n"), None);
        assert_eq!(kde_reduces(""), None);
    }

    /// R9.1: GNOME's animations off reduce motion.
    #[test]
    fn gnomes_animations_off_reduce_motion() {
        assert_eq!(gnome_reduces("false\n"), Some(true));
        assert_eq!(gnome_reduces("true\n"), Some(false));
        assert_eq!(gnome_reduces(""), None);
        assert!(on_gnome(Some("ubuntu:GNOME")));
        assert!(!on_gnome(Some("KDE")));
        assert!(!on_gnome(None));
    }

    /// The user's `kdeglobals` first, then the system's, by XDG's folders and their defaults.
    #[test]
    fn the_users_kdeglobals_comes_before_the_systems() {
        assert_eq!(
            kdeglobals_files(Some("/home/u"), None, None),
            [
                PathBuf::from("/home/u/.config/kdeglobals"),
                "/etc/xdg/kdeglobals".into()
            ]
        );
        assert_eq!(
            kdeglobals_files(Some("/home/u"), Some("/c"), Some("/a::/b")),
            [
                PathBuf::from("/c/kdeglobals"),
                "/a/kdeglobals".into(),
                "/b/kdeglobals".into()
            ]
        );
    }

    /// R9.1: the first file that says decides; none, motion isn't reduced.
    #[test]
    fn the_first_file_that_says_decides() {
        let dir = std::env::temp_dir().join(format!("hudkata-motion-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (user, system) = (dir.join("user"), dir.join("system"));
        std::fs::write(&system, "[KDE]\nAnimationDurationFactor=0\n").unwrap();
        std::fs::write(&user, "[Icons]\nTheme=breeze\n").unwrap();
        let files = [dir.join("missing"), user.clone(), system.clone()];
        assert!(kde_now(&files), "the system's, the user's not saying");
        std::fs::write(&user, "[KDE]\nAnimationDurationFactor=1\n").unwrap();
        assert!(!kde_now(&files), "the user's over the system's");
        assert!(!kde_now(&[dir.join("missing")]));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
