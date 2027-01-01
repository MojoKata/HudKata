//! The permissions HudKata needs on macOS (R8.1), and what it does as it starts when either is
//! missing: one alert asking for both, with a button to each one's place in System Settings, then it
//! quits, to be opened again. Plain, so its tests run anywhere: `mac.rs` reads the grants, makes
//! macOS's own requests, shows the alert and opens the place its button names.

use crate::guard::NAME;

/// A permission HudKata needs on macOS (R8.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    /// To move, hide and focus other apps' windows.
    Accessibility,
    /// For a HUD's pictures (R5.1, A2.4).
    ScreenRecording,
}

impl Permission {
    /// Both, in the order they are listed and asked for.
    pub const ALL: [Permission; 2] = [Permission::Accessibility, Permission::ScreenRecording];

    /// Its name, as HudKata shows it.
    pub fn name(self) -> &'static str {
        match self {
            Permission::Accessibility => "Accessibility",
            Permission::ScreenRecording => "Screen Recording",
        }
    }

    /// Its place in System Settings › Privacy & Security.
    pub fn pane(self) -> &'static str {
        match self {
            Permission::Accessibility => "Privacy_Accessibility",
            Permission::ScreenRecording => "Privacy_ScreenCapture",
        }
    }

    /// The address that opens its place in System Settings.
    pub fn url(self) -> String {
        format!(
            "x-apple.systempreferences:com.apple.preference.security?{}",
            self.pane()
        )
    }
}

/// Which of the permissions HudKata has, as it starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Granted {
    pub accessibility: bool,
    pub screen_recording: bool,
}

impl Granted {
    /// Whether it has `p`.
    pub fn has(self, p: Permission) -> bool {
        match p {
            Permission::Accessibility => self.accessibility,
            Permission::ScreenRecording => self.screen_recording,
        }
    }
}

/// What HudKata does as it starts, by the permissions it has (R8.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AtStart {
    /// It has both: it starts.
    Run,
    /// Either is missing: it asks for both, in one alert, then quits.
    AskThenQuit(Ask),
}

/// What HudKata does as it starts with `granted` (R8.1).
pub fn at_start(granted: Granted) -> AtStart {
    let missing: Vec<Permission> = Permission::ALL
        .into_iter()
        .filter(|&p| !granted.has(p))
        .collect();
    if missing.is_empty() {
        AtStart::Run
    } else {
        AtStart::AskThenQuit(Ask { missing })
    }
}

/// The ask for both permissions, one or both missing (R8.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    /// The ones missing, for each of which macOS's own request is made too, so HudKata is listed in
    /// its place in System Settings.
    pub missing: Vec<Permission>,
}

impl Ask {
    /// The alert's title.
    pub fn title(&self) -> &'static str {
        "HudKata needs two permissions"
    }

    /// The alert's text: both turned on, HudKata opened again, and macOS's reminder about Screen
    /// Recording (A2.4), whichever is missing.
    pub fn text(&self) -> &'static str {
        "In System Settings › Privacy & Security, turn on HudKata under Accessibility and under \
         Screen & System Audio Recording, then open HudKata again.\n\n\
         macOS asks again from time to time whether to keep allowing Screen Recording: allow it, or \
         HUDs show and hide at once, with no slide.\n\n\
         If HudKata is listed and turned on but still asks, an older build's permissions are in \
         the way: remove it from both lists (the − button), then open it again."
    }

    /// The alert's buttons, in order: each one's title, and the permission whose place in System
    /// Settings it opens; Quit, last, opens none. Each quits HudKata.
    pub fn buttons(&self) -> [(&'static str, Option<Permission>); 3] {
        [
            ("Open Accessibility", Some(Permission::Accessibility)),
            ("Open Screen Recording", Some(Permission::ScreenRecording)),
            ("Quit", None),
        ]
    }

    /// The permission whose place the button at `index` opens, counted from the first: none for
    /// Quit, or an index no button has.
    pub fn opens(&self, index: usize) -> Option<Permission> {
        self.buttons().get(index).and_then(|&(_, p)| p)
    }

    /// What is said instead of the alert, on standard error, with `HUDKATA_HEADLESS` set.
    pub fn headless(&self) -> String {
        let has = |p| !self.missing.contains(&p);
        format!(
            "{NAME} needs Accessibility and Screen Recording (accessibility {}, screen {})",
            has(Permission::Accessibility),
            has(Permission::ScreenRecording)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn granted(accessibility: bool, screen_recording: bool) -> Granted {
        Granted {
            accessibility,
            screen_recording,
        }
    }

    fn ask(accessibility: bool, screen_recording: bool) -> Ask {
        match at_start(granted(accessibility, screen_recording)) {
            AtStart::AskThenQuit(ask) => ask,
            AtStart::Run => panic!("expected an ask, with one missing"),
        }
    }

    /// R8.1: with both permissions, HudKata starts, asking nothing.
    #[test]
    fn with_both_permissions_it_starts() {
        assert_eq!(at_start(granted(true, true)), AtStart::Run);
    }

    /// R8.1: either permission missing, or both, HudKata asks, then quits; macOS's own request is
    /// made for each one missing, and only for those.
    #[test]
    fn either_missing_asks_then_quits() {
        assert_eq!(ask(false, true).missing, [Permission::Accessibility]);
        assert_eq!(ask(true, false).missing, [Permission::ScreenRecording]);
        assert_eq!(
            ask(false, false).missing,
            [Permission::Accessibility, Permission::ScreenRecording]
        );
    }

    /// R8.1: the alert asks for both together, whichever is missing: the same words and buttons.
    #[test]
    fn the_alert_asks_for_both_whichever_is_missing() {
        let (one, other, both) = (ask(false, true), ask(true, false), ask(false, false));
        for a in [&other, &both] {
            assert_eq!(a.title(), one.title());
            assert_eq!(a.text(), one.text());
            assert_eq!(a.buttons(), one.buttons());
        }
        assert!(one.title().contains("two permissions"));
    }

    /// R8.1: the alert has a button to each permission's place in System Settings, then Quit.
    #[test]
    fn the_alert_has_a_button_to_each_permissions_place() {
        let a = ask(false, false);
        let buttons = a.buttons();
        assert_eq!(
            buttons.map(|(title, _)| title),
            ["Open Accessibility", "Open Screen Recording", "Quit"]
        );
        assert_eq!(a.opens(0), Some(Permission::Accessibility));
        assert_eq!(a.opens(1), Some(Permission::ScreenRecording));
        assert_eq!(a.opens(2), None, "Quit opens nothing");
        assert_eq!(a.opens(3), None, "no such button");
    }

    /// R8.1: each button opens its permission's place in Privacy & Security.
    #[test]
    fn each_place_is_its_pane_of_privacy_and_security() {
        assert_eq!(
            Permission::Accessibility.url(),
            "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"
        );
        assert_eq!(
            Permission::ScreenRecording.url(),
            "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture"
        );
    }

    /// R8.1, A2.4: the alert says to turn HudKata on in both and open it again, and that macOS asks
    /// again from time to time about Screen Recording.
    #[test]
    fn the_alert_says_to_turn_on_both_and_open_again_and_that_macos_asks_again() {
        let text = ask(true, false).text();
        assert!(text.contains("turn on HudKata under Accessibility and under"));
        assert!(text.contains("Screen & System Audio Recording"));
        assert!(text.contains("then open HudKata again"));
        assert!(text.contains("macOS asks again from time to time"));
        assert!(text.contains("keep allowing Screen Recording"));
    }

    /// R8.1: headless, what it says names both and which it has.
    #[test]
    fn headless_it_says_which_it_has() {
        assert_eq!(
            ask(true, false).headless(),
            "HudKata needs Accessibility and Screen Recording (accessibility true, screen false)"
        );
        assert_eq!(
            ask(false, false).headless(),
            "HudKata needs Accessibility and Screen Recording (accessibility false, screen false)"
        );
    }
}
