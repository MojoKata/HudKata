//! HudKata's own settings (R7.2), as the Settings window writes them (`settings.json`, beside the
//! HUDs' file, which is the running HudKata's): the prefix's modifier, or none; starting at login;
//! and the changes to HUDs asked for in the window, for the running HudKata to make once, as if
//! chosen from a HUD's menu (R10.3).

use serde::{Deserialize, Serialize};

use crate::driver::Choice;
use crate::id::HudId;
use crate::prefix::Modifier;
use crate::slide::Edge;

/// The settings.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// The prefix's modifier (R3.6): `cmd` (Super on Linux), `ctrl`, `option` (Alt on Linux), or
    /// `off`; none, the platform's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    /// Whether HudKata starts at login.
    #[serde(default)]
    pub start_at_login: bool,
    /// Changes to HUDs, to make once.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requests: Vec<Request>,
}

/// A change to a HUD asked for in the Settings window.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Request {
    /// To another edge (R4.1).
    Edge {
        /// The HUD's id.
        id: String,
        /// The edge: `top`, `bottom`, `left` or `right`.
        edge: String,
    },
    /// To another display, by its key (R4.1).
    Display {
        /// The HUD's id.
        id: String,
        /// The display's key.
        display: String,
    },
}

impl Request {
    /// The menu choice that makes it, if its id and edge are ones HudKata knows.
    pub fn choice(&self) -> Option<Choice> {
        let id = |s: &str| s.chars().next().and_then(HudId::from_char);
        match self {
            Request::Edge { id: i, edge } => Some(Choice::Edge(id(i)?, Edge::from_name(edge)?)),
            Request::Display { id: i, display } => Some(Choice::Display(id(i)?, display.clone())),
        }
    }
}

impl Settings {
    /// The prefix's modifier, `default` if none is set; none at all if it's off.
    pub fn modifier(&self, default: Modifier) -> Option<Modifier> {
        match self.prefix.as_deref() {
            Some("off") => None,
            Some("cmd") => Some(Modifier::Cmd),
            Some("ctrl") => Some(Modifier::Ctrl),
            Some("option") => Some(Modifier::Option),
            _ => Some(default),
        }
    }
}

/// The settings in `text`: the defaults, for anything missing or unreadable.
pub fn read(text: &str) -> Settings {
    serde_json::from_str(text).unwrap_or_default()
}

/// `s` as its file holds it.
pub fn write(s: &Settings) -> String {
    serde_json::to_string_pretty(s).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prefix_is_the_default_until_set_and_can_be_off() {
        let mut s = Settings::default();
        assert_eq!(s.modifier(Modifier::Ctrl), Some(Modifier::Ctrl));
        s.prefix = Some("option".into());
        assert_eq!(s.modifier(Modifier::Ctrl), Some(Modifier::Option));
        s.prefix = Some("off".into());
        assert_eq!(s.modifier(Modifier::Ctrl), None);
        s.prefix = Some("cmd".into());
        assert_eq!(s.modifier(Modifier::Ctrl), Some(Modifier::Cmd));
    }

    #[test]
    fn requests_become_menu_choices() {
        let one = HudId::from_char('1').unwrap();
        let edge = Request::Edge {
            id: "1".into(),
            edge: "left".into(),
        };
        assert_eq!(edge.choice(), Some(Choice::Edge(one, Edge::Left)));
        let display = Request::Display {
            id: "1".into(),
            display: "HDMI-1".into(),
        };
        assert_eq!(
            display.choice(),
            Some(Choice::Display(one, "HDMI-1".into()))
        );
        assert_eq!(
            Request::Edge {
                id: "1".into(),
                edge: "up".into()
            }
            .choice(),
            None
        );
        assert_eq!(
            Request::Edge {
                id: "".into(),
                edge: "top".into()
            }
            .choice(),
            None
        );
    }

    #[test]
    fn it_reads_back_what_it_writes_and_survives_a_bad_file() {
        let s = Settings {
            prefix: Some("ctrl".into()),
            start_at_login: true,
            requests: vec![Request::Edge {
                id: "2".into(),
                edge: "bottom".into(),
            }],
        };
        let text = write(&s);
        assert!(text.contains("\"startAtLogin\": true"), "{text}");
        assert!(text.contains("\"kind\": \"edge\""), "{text}");
        assert_eq!(read(&text), s);
        assert_eq!(read("not json"), Settings::default());
        assert_eq!(read("{}"), Settings::default());
    }
}
