//! HudKata's own settings (R7.2), as the Settings window writes them, each file with one writer:
//! `settings.json` (beside the HUDs' file, which is the running HudKata's), the prefix and its side,
//! Reduce motion and Diagnostic logging, written by the Settings window alone and only read by HudKata; and the changes to HUDs asked for in the
//! window, each save's in a file of its own in `requests/`, which HudKata takes (renames, reads and
//! removes) and makes once: a launcher made (a HUD with no window yet, R2.4), the edge, the display
//! and the pin as if chosen from a HUD's menu (R10.3), the rest (a slide's duration, sliding out when
//! the focus leaves, the title pattern, the way it slides, starting its app) set. Starting at login isn't here:
//! it lives in the system (an autostart entry, a login item), which the window reads and sets.

use serde::{Deserialize, Serialize};

use crate::driver::Choice;
use crate::id::HudId;
use crate::prefix::{Modifier, PrefixKey, Side, Solo};
use crate::slide::Edge;

/// The settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// The prefix (R3.6): `cmd` (Super on Linux), `ctrl` or `option` (Alt on Linux) tapped twice;
    /// `scrolllock` or `pause` (F14 or F15 on a Mac) tapped once; or `none`. Unset, the
    /// platform's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    /// The side of the keyboard the prefix's modifier is tapped on (R3.6): `left` or `right`; unset,
    /// either. Only a modifier's double tap has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix_side: Option<String>,
    /// HudKata's own **Reduce motion** (R9.1): on, a HUD fades where it is instead of sliding,
    /// whatever the system says; off, as the system's own setting says.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reduce_motion: bool,
    /// **Diagnostic logging** (R1.4): on, the default, HudKata keeps a log of what it does, window
    /// titles included (on macOS, in `~/Library/Logs/HudKata`); off, it writes none. Written only
    /// when off.
    #[serde(default = "on", skip_serializing_if = "is_on")]
    pub diagnostic_logging: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            prefix: None,
            prefix_side: None,
            reduce_motion: false,
            diagnostic_logging: true,
        }
    }
}

fn on() -> bool {
    true
}

fn is_on(b: &bool) -> bool {
    *b
}

/// A change to a HUD asked for in the Settings window. Each says what the HUD is to be, not what
/// to change, so making it twice is making it once.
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
    /// Pinned or not (R4.9).
    Pin {
        /// The HUD's id.
        id: String,
        /// Whether it is to be pinned.
        pinned: bool,
    },
    /// How long its slide is to take (R4.3).
    Duration {
        /// The HUD's id.
        id: String,
        /// In milliseconds, 0 to 1000: 0, at once.
        ms: u32,
    },
    /// Whether it is to slide out when the focus leaves its window (R4.7).
    SlideOut {
        /// The HUD's id.
        id: String,
        /// Whether it is to.
        on: bool,
    },
    /// Its title pattern (R2.3): set by hand, or, none, learned again from the titles its window
    /// shows.
    Pattern {
        /// The HUD's id.
        id: String,
        /// The pattern; none or empty, learned.
        pattern: Option<String>,
    },
    /// The way it slides (R5.5): `live` or `still`, the best of the platform's ways no better than
    /// it (R5.1); none, the best the platform has.
    Way {
        /// The HUD's id.
        id: String,
        /// The way; none, the best.
        way: Option<String>,
    },
    /// Whether its id starts its app when the app isn't running (R2.4).
    StartApp {
        /// The HUD's id.
        id: String,
        /// Whether it is to.
        on: bool,
    },
    /// A launcher (R2.4): a HUD with no window yet, known by its app (and its title pattern), its
    /// app started when it isn't running; made on the top edge of the main display, its slide's
    /// duration and sliding out the defaults, unless the requests after it say otherwise. A HUD
    /// with no window already at `id` is given this app instead; one with a window stays as it is.
    Launcher {
        /// The HUD's id.
        id: String,
        /// The app: its bundle id on macOS, its desktop entry's id on Linux.
        app: String,
        /// The app's name, as the user knows it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
}

impl Request {
    /// The HUD it is for, if its id is one HudKata knows.
    pub fn id(&self) -> Option<HudId> {
        let (Request::Edge { id, .. }
        | Request::Display { id, .. }
        | Request::Pin { id, .. }
        | Request::Duration { id, .. }
        | Request::SlideOut { id, .. }
        | Request::Pattern { id, .. }
        | Request::Way { id, .. }
        | Request::StartApp { id, .. }
        | Request::Launcher { id, .. }) = self;
        id.chars().next().and_then(HudId::from_char)
    }

    /// The menu choice that makes it, if its id and edge are ones HudKata knows; for Pin, whose
    /// choice turns the pin over, `pinned` is whether the HUD is pinned now, and there is none when
    /// it already is as asked. The rest have no menu choice: they are set.
    pub fn choice(&self, pinned: bool) -> Option<Choice> {
        let id = self.id()?;
        match self {
            Request::Edge { edge, .. } => Some(Choice::Edge(id, Edge::from_name(edge)?)),
            Request::Display { display, .. } => Some(Choice::Display(id, display.clone())),
            Request::Pin { pinned: to, .. } => (*to != pinned).then_some(Choice::Pin(id)),
            Request::Duration { .. }
            | Request::SlideOut { .. }
            | Request::Pattern { .. }
            | Request::Way { .. }
            | Request::StartApp { .. }
            | Request::Launcher { .. } => None,
        }
    }
}

impl Settings {
    /// The prefix, `default` tapped twice if none is set, on the side set; none at all if it's
    /// `none`.
    pub fn prefix_key(&self, default: Modifier) -> Option<PrefixKey> {
        let side = self.side();
        match self.prefix.as_deref() {
            // "off", as the first Settings wrote it.
            Some("none" | "off") => None,
            Some("cmd") => Some(PrefixKey::Twice(Modifier::Cmd, side)),
            Some("ctrl") => Some(PrefixKey::Twice(Modifier::Ctrl, side)),
            Some("option") => Some(PrefixKey::Twice(Modifier::Option, side)),
            Some("scrolllock") => Some(PrefixKey::Once(Solo::ScrollLock)),
            Some("pause") => Some(PrefixKey::Once(Solo::Pause)),
            _ => Some(PrefixKey::Twice(default, side)),
        }
    }

    /// The side the prefix's modifier is tapped on (R3.6): either, unless set.
    pub fn side(&self) -> Side {
        self.prefix_side
            .as_deref()
            .and_then(Side::from_name)
            .unwrap_or_default()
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

/// The requests in one save's file: none, if it is unreadable.
pub fn read_requests(text: &str) -> Vec<Request> {
    serde_json::from_str(text).unwrap_or_default()
}

/// `requests` as a save's file holds them.
pub fn write_requests(requests: &[Request]) -> String {
    serde_json::to_string_pretty(requests).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prefix_is_the_default_until_set_and_can_be_none() {
        let mut s = Settings::default();
        let key = |s: &Settings| s.prefix_key(Modifier::Ctrl);
        let twice = |m| Some(PrefixKey::Twice(m, Side::Either));
        assert_eq!(key(&s), twice(Modifier::Ctrl));
        s.prefix = Some("option".into());
        assert_eq!(key(&s), twice(Modifier::Option));
        s.prefix = Some("none".into());
        assert_eq!(key(&s), None);
        s.prefix = Some("off".into());
        assert_eq!(key(&s), None);
        s.prefix = Some("cmd".into());
        assert_eq!(key(&s), twice(Modifier::Cmd));
        s.prefix = Some("scrolllock".into());
        assert_eq!(key(&s), Some(PrefixKey::Once(Solo::ScrollLock)));
        s.prefix = Some("pause".into());
        assert_eq!(key(&s), Some(PrefixKey::Once(Solo::Pause)));
        s.prefix = Some("hyper".into());
        assert_eq!(key(&s), twice(Modifier::Ctrl));
    }

    /// R3.6: the modifier's side, left or right, or either unless set; a single-tap key has none.
    #[test]
    fn the_prefixs_side_is_either_until_set() {
        let mut s = Settings {
            prefix: Some("ctrl".into()),
            ..Settings::default()
        };
        assert_eq!(s.side(), Side::Either);
        s.prefix_side = Some("right".into());
        assert_eq!(
            s.prefix_key(Modifier::Cmd),
            Some(PrefixKey::Twice(Modifier::Ctrl, Side::Right))
        );
        s.prefix = None;
        s.prefix_side = Some("left".into());
        assert_eq!(
            s.prefix_key(Modifier::Cmd),
            Some(PrefixKey::Twice(Modifier::Cmd, Side::Left)),
            "the platform's default, on the side set"
        );
        s.prefix = Some("pause".into());
        assert_eq!(
            s.prefix_key(Modifier::Cmd),
            Some(PrefixKey::Once(Solo::Pause))
        );
        s.prefix_side = Some("middle".into());
        assert_eq!(s.side(), Side::Either, "a side it doesn't know, either");
        let written = Settings {
            prefix: Some("option".into()),
            prefix_side: Some("left".into()),
            reduce_motion: false,
            diagnostic_logging: true,
        };
        assert!(write(&written).contains(r#""prefixSide": "left""#));
        assert_eq!(read(&write(&written)), written);
        assert!(
            !write(&Settings::default()).contains("prefixSide"),
            "either is the default"
        );
    }

    #[test]
    fn requests_become_menu_choices() {
        let one = HudId::from_char('1').unwrap();
        let edge = Request::Edge {
            id: "1".into(),
            edge: "left".into(),
        };
        assert_eq!(edge.choice(false), Some(Choice::Edge(one, Edge::Left)));
        let display = Request::Display {
            id: "1".into(),
            display: "HDMI-1".into(),
        };
        assert_eq!(
            display.choice(false),
            Some(Choice::Display(one, "HDMI-1".into()))
        );
        assert_eq!(
            Request::Edge {
                id: "1".into(),
                edge: "up".into()
            }
            .choice(false),
            None
        );
        assert_eq!(
            Request::Edge {
                id: "".into(),
                edge: "top".into()
            }
            .choice(false),
            None
        );
    }

    /// A pin asked for turns the pin over only when the HUD isn't already as asked.
    #[test]
    fn a_pin_request_says_what_it_is_to_be() {
        let one = HudId::from_char('1').unwrap();
        let pin = Request::Pin {
            id: "1".into(),
            pinned: true,
        };
        assert_eq!(pin.choice(false), Some(Choice::Pin(one)));
        assert_eq!(pin.choice(true), None);
        assert_eq!(pin.id(), Some(one));
        let unpin = Request::Pin {
            id: "1".into(),
            pinned: false,
        };
        assert_eq!(unpin.choice(true), Some(Choice::Pin(one)));
        assert_eq!(unpin.choice(false), None);
        // A choice that isn't for a HUD names none, so a request can't make it.
        assert_eq!(Choice::Pin(one).hud(), Some(one));
        for c in [Choice::MakeHud, Choice::Settings, Choice::Quit] {
            assert_eq!(c.hud(), None);
        }
    }

    #[test]
    fn it_reads_back_what_it_writes_and_survives_a_bad_file() {
        let s = Settings {
            prefix: Some("pause".into()),
            ..Settings::default()
        };
        assert_eq!(read(&write(&s)), s);
        assert!(!write(&s).contains("reduceMotion"), "off is the default");
        // R9.1: HudKata's own Reduce motion, kept on.
        let on = Settings {
            reduce_motion: true,
            ..s.clone()
        };
        assert!(write(&on).contains(r#""reduceMotion": true"#));
        assert_eq!(read(&write(&on)), on);
        // R1.4: Diagnostic logging on unless turned off, and written only then.
        assert!(s.diagnostic_logging && !write(&s).contains("diagnosticLogging"));
        assert!(read("{}").diagnostic_logging, "on by default");
        let off = Settings {
            diagnostic_logging: false,
            ..s.clone()
        };
        assert!(write(&off).contains(r#""diagnosticLogging": false"#));
        assert_eq!(read(&write(&off)), off);
        assert_eq!(read("not json"), Settings::default());
        // The first Settings' file, with what is no longer kept here.
        let old = r#"{"prefix":"off","startAtLogin":true,"requests":[]}"#;
        assert_eq!(read(old).prefix.as_deref(), Some("off"));
        let r = vec![
            Request::Edge {
                id: "2".into(),
                edge: "bottom".into(),
            },
            Request::Pin {
                id: "2".into(),
                pinned: true,
            },
        ];
        assert_eq!(read_requests(&write_requests(&r)), r);
        assert!(write_requests(&r).contains(r#""kind": "pin""#));
        let r = vec![
            Request::Duration {
                id: "A".into(),
                ms: 0,
            },
            Request::SlideOut {
                id: "A".into(),
                on: false,
            },
            Request::Pattern {
                id: "A".into(),
                pattern: Some("* — Mail".into()),
            },
            Request::Pattern {
                id: "A".into(),
                pattern: None,
            },
            Request::StartApp {
                id: "A".into(),
                on: true,
            },
            Request::Way {
                id: "A".into(),
                way: Some("still".into()),
            },
            Request::Way {
                id: "A".into(),
                way: None,
            },
            Request::Launcher {
                id: "A".into(),
                app: "org.kde.kwrite.desktop".into(),
                name: Some("KWrite".into()),
            },
        ];
        assert_eq!(read_requests(&write_requests(&r)), r);
        for q in &r {
            assert_eq!(q.id(), HudId::from_char('A'));
            assert_eq!(q.choice(false), None, "set, not chosen");
        }
        assert!(write_requests(&r).contains(r#""kind": "startApp""#));
        assert!(write_requests(&r).contains(r#""kind": "way""#));
        assert!(write_requests(&r).contains(r#""kind": "launcher""#));
        // A launcher as a test writes it, with no name.
        let text = r#"[{"kind":"launcher","id":"2","app":"com.apple.TextEdit"}]"#;
        assert_eq!(
            read_requests(text),
            vec![Request::Launcher {
                id: "2".into(),
                app: "com.apple.TextEdit".into(),
                name: None
            }]
        );
        assert_eq!(read_requests("{"), vec![]);
    }
}
