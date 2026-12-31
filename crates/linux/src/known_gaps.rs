//! The end-to-end tests' known gaps under a window manager other than KWin (docs/process/testing.md,
//! `linux-wm`): the checks that fail under it for a reason written down, listed so its job holds to
//! exactly them. A listed check that fails is known; one not listed that fails fails the run; a
//! listed check that passes, or that the run never reached, fails it too, so a list only shrinks as
//! the gaps are fixed.
//!
//! A list is a text file, `tests/linux/known-gaps/<window manager>-<test>.txt` (`muffin-x11_calls.txt`,
//! `openbox-linux_huds.txt`), a check a line: its name as the test prints it, then ` | ` and why it
//! fails there. Empty lines and lines starting with `#` are left out. Under KWin, or a window manager
//! with no list, nothing is known, and every check must pass.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// What one check's outcome means for the run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Passed, and not listed.
    Passed,
    /// Failed, and listed, with why.
    Known(String),
    /// Failed, and not listed.
    Failed,
    /// Passed, though listed: the gap is fixed, and the line goes.
    NowPasses,
}

impl Verdict {
    /// Whether the run still passes with it.
    pub fn ok(&self) -> bool {
        matches!(self, Self::Passed | Self::Known(_))
    }
}

/// The checks expected to fail in one test under one window manager, and those seen so far.
#[derive(Debug, Default)]
pub struct KnownGaps {
    listed: BTreeMap<String, String>,
    seen: BTreeSet<String>,
}

impl KnownGaps {
    /// The list read from `text`.
    pub fn parse(text: &str) -> Self {
        let listed = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(|l| match l.split_once(" | ") {
                Some((name, why)) => (name.trim().to_string(), why.trim().to_string()),
                None => (l.to_string(), String::new()),
            })
            .collect();
        Self {
            listed,
            seen: BTreeSet::new(),
        }
    }

    /// The list for `test` (`x11_calls`, `linux_huds`) under the session's window manager
    /// (`HUDKATA_WM`, scripts/linux-session.sh; KWin when unset), in `dir`.
    pub fn for_test(dir: &Path, test: &str) -> Self {
        let wm = std::env::var("HUDKATA_WM").unwrap_or_else(|_| "kwin".into());
        Self::for_wm(dir, &wm, test)
    }

    /// The list for `test` under `wm`, in `dir`; none under KWin or with no file.
    pub fn for_wm(dir: &Path, wm: &str, test: &str) -> Self {
        if wm == "kwin" {
            return Self::default();
        }
        std::fs::read_to_string(dir.join(format!("{wm}-{test}.txt")))
            .map(|t| Self::parse(&t))
            .unwrap_or_default()
    }

    /// What `name`'s outcome, `ok`, means.
    pub fn verdict(&mut self, name: &str, ok: bool) -> Verdict {
        self.seen.insert(name.to_string());
        match (self.listed.get(name), ok) {
            (None, true) => Verdict::Passed,
            (None, false) => Verdict::Failed,
            (Some(why), false) => Verdict::Known(why.clone()),
            (Some(_), true) => Verdict::NowPasses,
        }
    }

    /// The listed checks the run never reached: a list naming a check that's gone, or one an
    /// earlier failure kept from running.
    pub fn unseen(&self) -> Vec<&str> {
        self.listed
            .keys()
            .filter(|k| !self.seen.contains(*k))
            .map(String::as_str)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "# Muffin's gaps\n\
        \n\
        its picture is its frame's size, and not blank | the frame's invisible border\n\
        out of sight, parked | Muffin keeps a window on the display\n";

    #[test]
    fn a_list_names_each_check_with_why_and_leaves_out_comments_and_empty_lines() {
        let g = KnownGaps::parse(LIST);
        assert_eq!(g.listed.len(), 2);
        assert_eq!(
            g.listed["out of sight, parked"],
            "Muffin keeps a window on the display"
        );
    }

    #[test]
    fn each_outcome_is_classed_once_by_whether_it_passed_and_whether_it_is_listed() {
        let mut g = KnownGaps::parse(LIST);
        assert_eq!(g.verdict("docked at the top", true), Verdict::Passed);
        assert_eq!(g.verdict("moved", false), Verdict::Failed);
        assert_eq!(
            g.verdict("out of sight, parked", false),
            Verdict::Known("Muffin keeps a window on the display".into())
        );
        assert_eq!(
            g.verdict("its picture is its frame's size, and not blank", true),
            Verdict::NowPasses
        );
        let oks: Vec<bool> = [
            Verdict::Passed,
            Verdict::Known(String::new()),
            Verdict::Failed,
            Verdict::NowPasses,
        ]
        .iter()
        .map(Verdict::ok)
        .collect();
        assert_eq!(oks, [true, true, false, false]);
    }

    #[test]
    fn a_listed_check_the_run_never_reached_is_named() {
        let mut g = KnownGaps::parse(LIST);
        g.verdict("out of sight, parked", false);
        assert_eq!(
            g.unseen(),
            ["its picture is its frame's size, and not blank"]
        );
    }

    #[test]
    fn a_line_with_no_reason_still_lists_its_check() {
        let mut g = KnownGaps::parse("shown again, it's where it was\n");
        assert_eq!(
            g.verdict("shown again, it's where it was", false),
            Verdict::Known(String::new())
        );
    }

    #[test]
    fn under_kwin_or_with_no_list_nothing_is_known_and_a_list_is_its_window_managers_and_tests() {
        let dir = std::env::temp_dir().join(format!("hudkata-gaps-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("kwin-x11_calls.txt"), LIST).unwrap();
        std::fs::write(dir.join("muffin-x11_calls.txt"), LIST).unwrap();
        assert!(
            KnownGaps::for_wm(&dir, "kwin", "x11_calls")
                .listed
                .is_empty()
        );
        assert!(
            KnownGaps::for_wm(&dir, "xfwm4", "x11_calls")
                .listed
                .is_empty()
        );
        assert!(
            KnownGaps::for_wm(&dir, "muffin", "linux_huds")
                .listed
                .is_empty()
        );
        assert_eq!(
            KnownGaps::for_wm(&dir, "muffin", "x11_calls").listed.len(),
            2
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
