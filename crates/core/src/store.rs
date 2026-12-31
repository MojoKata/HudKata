//! What HudKata keeps of its HUDs across a restart (R1.4, R2.3), as the text of its settings file:
//! each HUD's id, edge, display and pin, its slide's duration (R4.3), whether it slides out when
//! the focus leaves (R4.7), whether its app is started when it isn't running (R2.4) and the way it
//! slides, if one was chosen (R5.5); while its
//! window lives, the window's number and its process
//! (the pid, and when that process started, as a pid may be another's after a restart); once it has
//! gone, its fingerprint: the app, the document, the title and its title pattern (learned, or set by
//! hand), the frame it had shown; and the frame it had before it was bound (R2.2). And, in a file
//! of its own, the windows HudKata has out of sight, with how to bring each back (R2.7). The core
//! makes and reads the text; the driver writes the file.

use serde::{Deserialize, Serialize};

use crate::geometry::Rect;

/// A slide's duration, unless set (R4.3), in milliseconds.
pub const DURATION_MS: u32 = 200;

fn duration_ms() -> u32 {
    DURATION_MS
}

fn yes() -> bool {
    true
}

fn no(b: &bool) -> bool {
    !*b
}

/// One HUD, as kept.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedHud {
    /// Its id, as shown: "1" to "9", "0", "A" to "Z".
    pub id: String,
    /// Its edge: "top", "bottom", "left" or "right".
    pub edge: String,
    /// Its display's key (R6.1); none, the main display.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
    /// Whether it is pinned (R4.9).
    pub pinned: bool,
    /// Its window's process.
    pub pid: i32,
    /// When that process started, in seconds, as the driver gives it (`Driver::started`).
    pub started: f64,
    /// The boot it counts from (`Driver::boot`); none where the platform has none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub boot: String,
    /// Its window's number in the window server; 0, not known.
    pub window_number: u32,
    /// Its app's bundle id.
    #[serde(rename = "bundleID")]
    pub bundle_id: Option<String>,
    /// Its window's title, as last seen.
    pub title: String,
    /// The file its window showed, if it said.
    pub document: Option<String>,
    /// Its window's frame as it last showed: x, y, width, height.
    pub frame: Vec<f64>,
    /// Its window's frame before it was bound.
    pub original: Option<Vec<f64>>,
    /// Its title pattern (R2.3): learned from the titles its window showed, or set by hand; none, its
    /// title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    /// Whether the pattern was set by hand, and isn't learned over.
    #[serde(default, skip_serializing_if = "no")]
    pub pattern_set: bool,
    /// How long its slide takes, in milliseconds (R4.3): 0, at once.
    #[serde(default = "duration_ms")]
    pub duration_ms: u32,
    /// Whether it slides out when the focus leaves its window (R4.7).
    #[serde(default = "yes")]
    pub slide_out_when_focus_leaves: bool,
    /// Whether its id starts its app when the app isn't running (R2.4): on for a launcher, a HUD set
    /// up in Settings with no window yet.
    #[serde(default, skip_serializing_if = "no")]
    pub start_app: bool,
    /// The way it slides, as chosen in Settings (R5.5): "live" or "still", and none further down the
    /// platform's ways (R5.1); none, the best the platform has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub way: Option<String>,
    /// Its app's name, as the user knows it, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_name: Option<String>,
}

impl Default for SavedHud {
    fn default() -> Self {
        Self {
            id: String::new(),
            edge: String::new(),
            display: None,
            pinned: false,
            pid: 0,
            started: 0.0,
            boot: String::new(),
            window_number: 0,
            bundle_id: None,
            title: String::new(),
            document: None,
            frame: Vec::new(),
            original: None,
            pattern: None,
            pattern_set: false,
            duration_ms: DURATION_MS,
            slide_out_when_focus_leaves: true,
            start_app: false,
            way: None,
            app_name: None,
        }
    }
}

impl SavedHud {
    /// Its title pattern: as learned or set, or else its title, as the pattern that stands for it
    /// alone (R2.3).
    pub fn pattern_or_title(&self) -> String {
        self.pattern
            .clone()
            .unwrap_or_else(|| crate::pattern::escape(&self.title))
    }
}

/// A frame as kept.
pub fn kept(r: Rect) -> Vec<f64> {
    vec![r.x, r.y, r.w, r.h]
}

/// A frame kept, if it is one.
pub fn frame_of(v: &[f64]) -> Option<Rect> {
    match v {
        [x, y, w, h] => Some(Rect::new(*x, *y, *w, *h)),
        _ => None,
    }
}

/// The HUDs as the settings file's text.
pub fn write(huds: &[SavedHud]) -> String {
    serde_json::to_string_pretty(huds).expect("plain data")
}

/// The HUDs a settings file's text holds; none if it can't be read.
pub fn read(text: &str) -> Vec<SavedHud> {
    serde_json::from_str(text).unwrap_or_default()
}

/// A window HudKata put out of sight, and how to bring it back (R2.7).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutOfSight {
    /// Its process.
    pub pid: i32,
    /// When that process started, in seconds, as the driver gives it (`Driver::started`): a pid may
    /// be another's after a restart.
    pub started: f64,
    /// The boot it counts from (`Driver::boot`); none where the platform has none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub boot: String,
    /// Its number in the window server.
    pub window_number: u32,
    /// Its title, for whoever reads the file.
    pub title: String,
    /// Parked: moved back to `frame`, and listed again (A4.1).
    pub parked: bool,
    /// Its app hidden: shown again.
    pub app_hidden: bool,
    /// Withdrawn (A4.1): mapped back at `frame` if it's still unmapped, what withdrawing it changed
    /// put back, then as a parked one, moved back to `frame` and listed again.
    #[serde(default, skip_serializing_if = "no")]
    pub withdrawn: bool,
    /// Where it showed: x, y, width, height.
    pub frame: Vec<f64>,
}

/// The windows out of sight, as their file's text.
pub fn write_out_of_sight(list: &[OutOfSight]) -> String {
    serde_json::to_string_pretty(list).expect("plain data")
}

/// The windows out of sight a file's text holds; none if it can't be read.
pub fn read_out_of_sight(text: &str) -> Vec<OutOfSight> {
    serde_json::from_str(text).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hud() -> SavedHud {
        SavedHud {
            id: "1".into(),
            edge: "top".into(),
            display: Some("main".into()),
            pinned: false,
            pid: 42,
            started: 1_700_000_000.5,
            boot: String::new(),
            window_number: 1234,
            bundle_id: Some("com.apple.TextEdit".into()),
            title: "note.txt".into(),
            document: Some("file:///tmp/note.txt".into()),
            frame: kept(Rect::new(420.0, 25.0, 600.0, 400.0)),
            original: Some(kept(Rect::new(100.0, 100.0, 600.0, 400.0))),
            pattern: Some("*.txt".into()),
            pattern_set: true,
            duration_ms: 0,
            slide_out_when_focus_leaves: false,
            start_app: true,
            way: Some("still".into()),
            app_name: Some("TextEdit".into()),
        }
    }

    /// R1.4: the HUDs written and read back are the same.
    #[test]
    fn huds_read_back_as_written() {
        let huds = vec![
            hud(),
            SavedHud {
                id: "2".into(),
                display: None,
                boot: "a1b2".into(),
                original: None,
                ..hud()
            },
        ];
        assert_eq!(read(&write(&huds)), huds);
    }

    /// The proof of concept's file, with no display, reads: its HUDs go to the main display.
    #[test]
    fn the_proof_of_concepts_file_reads() {
        let text = r#"[{"bundleID":"com.apple.TextEdit","document":null,"edge":"left","frame":[0,25,600,400],
            "id":"A","original":null,"pid":7,"pinned":true,"started":12.5,"title":"t","windowNumber":9}]"#;
        let huds = read(text);
        assert_eq!(huds.len(), 1);
        assert_eq!(
            (huds[0].id.as_str(), huds[0].edge.as_str(), huds[0].pinned),
            ("A", "left", true)
        );
        assert_eq!(huds[0].display, None);
        // R4.3, R4.7, R2.3, R2.4: what it didn't keep, the defaults.
        assert_eq!(huds[0].duration_ms, 200);
        assert!(huds[0].slide_out_when_focus_leaves);
        assert!(!huds[0].start_app);
        assert_eq!(huds[0].app_name, None);
        // R5.5: the best way the platform has.
        assert_eq!(huds[0].way, None);
        assert_eq!(
            (huds[0].pattern.as_deref(), huds[0].pattern_set),
            (None, false)
        );
        assert_eq!(huds[0].pattern_or_title(), "t");
        let starred = SavedHud {
            title: "a*b?".into(),
            ..SavedHud::default()
        };
        assert_eq!(
            starred.pattern_or_title(),
            "a\\*b\\?",
            "the title's own, escaped"
        );
        assert_eq!(
            frame_of(&huds[0].frame),
            Some(Rect::new(0.0, 25.0, 600.0, 400.0))
        );
    }

    #[test]
    fn a_file_that_cant_be_read_holds_no_huds() {
        assert!(read("not json").is_empty());
        assert!(read("").is_empty());
        assert_eq!(frame_of(&[1.0, 2.0]), None);
    }

    /// R2.7: the windows out of sight written and read back are the same; a file that can't be read
    /// holds none.
    #[test]
    fn the_windows_out_of_sight_read_back_as_written() {
        let list = vec![
            OutOfSight {
                pid: 42,
                started: 1_700_000_000.5,
                boot: "a1b2".into(),
                window_number: 1234,
                title: "note.txt".into(),
                parked: true,
                app_hidden: false,
                withdrawn: false,
                frame: kept(Rect::new(420.0, 25.0, 600.0, 400.0)),
            },
            OutOfSight {
                pid: 7,
                app_hidden: true,
                ..OutOfSight::default()
            },
            OutOfSight {
                pid: 9,
                window_number: 4321,
                withdrawn: true,
                frame: kept(Rect::new(0.0, 0.0, 648.0, 515.0)),
                ..OutOfSight::default()
            },
        ];
        assert_eq!(read_out_of_sight(&write_out_of_sight(&list)), list);
        assert_eq!(read_out_of_sight(&write_out_of_sight(&[])), vec![]);
        assert!(read_out_of_sight("not json").is_empty());
    }

    /// R2.7, A4.1: a window withdrawn is written down so, and only one withdrawn: a list written
    /// before withdrawing was a way, without the field, reads as no window withdrawn.
    #[test]
    fn a_withdrawn_window_is_written_down_so() {
        let withdrawn = OutOfSight {
            withdrawn: true,
            ..OutOfSight::default()
        };
        let text = write_out_of_sight(std::slice::from_ref(&withdrawn));
        assert!(text.contains("\"withdrawn\": true"), "{text}");
        let parked = write_out_of_sight(&[OutOfSight {
            parked: true,
            ..OutOfSight::default()
        }]);
        assert!(!parked.contains("withdrawn"), "{parked}");
        let before = r#"[{"pid":7,"started":1.5,"windowNumber":9,"title":"t","parked":true,
            "appHidden":false,"frame":[0,25,600,400]}]"#;
        let read = read_out_of_sight(before);
        assert_eq!(read.len(), 1);
        assert!(read[0].parked && !read[0].withdrawn);
    }
}
