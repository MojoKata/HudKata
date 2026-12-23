//! The XDG data folders (the XDG Base Directory Specification), where the user's apps' desktop
//! entries ([`crate::apps`]) and the icon themes ([`crate::icons`]) are.

use std::path::{Path, PathBuf};

/// The folders XDG data is in, most preferred first: `$XDG_DATA_HOME` (by default
/// `~/.local/share`), then `$XDG_DATA_DIRS` (by default `/usr/local/share:/usr/share`).
pub fn data_dirs(home: Option<&str>, data_home: Option<&str>, dirs: Option<&str>) -> Vec<PathBuf> {
    let mut all = Vec::new();
    match (data_home.filter(|d| !d.is_empty()), home) {
        (Some(d), _) => all.push(PathBuf::from(d)),
        (None, Some(h)) => all.push(Path::new(h).join(".local/share")),
        (None, None) => {}
    }
    let dirs = dirs
        .filter(|d| !d.is_empty())
        .unwrap_or("/usr/local/share:/usr/share");
    all.extend(dirs.split(':').filter(|d| !d.is_empty()).map(PathBuf::from));
    all
}

/// This session's XDG data folders ([`data_dirs`]), from its environment.
pub fn session_data_dirs() -> Vec<PathBuf> {
    let env = |k: &str| std::env::var(k).ok();
    data_dirs(
        env("HOME").as_deref(),
        env("XDG_DATA_HOME").as_deref(),
        env("XDG_DATA_DIRS").as_deref(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_data_folders_follow_xdg_and_its_defaults() {
        assert_eq!(
            data_dirs(Some("/home/u"), None, None),
            [
                PathBuf::from("/home/u/.local/share"),
                "/usr/local/share".into(),
                "/usr/share".into()
            ]
        );
        assert_eq!(
            data_dirs(Some("/home/u"), Some("/d"), Some("/a::/b")),
            [PathBuf::from("/d"), "/a".into(), "/b".into()]
        );
        assert_eq!(
            data_dirs(None, Some("/d"), Some("/a::/b")),
            [PathBuf::from("/d"), "/a".into(), "/b".into()]
        );
        assert_eq!(
            data_dirs(None, Some(""), Some("")),
            [PathBuf::from("/usr/local/share"), "/usr/share".into()]
        );
    }
}
