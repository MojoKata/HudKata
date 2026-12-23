//! What HudKata keeps of its HUDs across a restart (R1.4, R2.3), as the text of its settings file:
//! each HUD's id, edge, display and pin; while its window lives, the window's number and its process
//! (the pid, and when that process started, as a pid may be another's after a restart); once it has
//! gone, its fingerprint: the app, the document, the title, the frame it had shown; and the frame it
//! had before it was bound (R2.2). And, in a file of its own, the windows HudKata has out of sight,
//! with how to bring each back (R2.7). The core makes and reads the text; the driver writes the file.

use serde::{Deserialize, Serialize};

use crate::geometry::Rect;

/// One HUD, as kept.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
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
                frame: kept(Rect::new(420.0, 25.0, 600.0, 400.0)),
            },
            OutOfSight {
                pid: 7,
                app_hidden: true,
                ..OutOfSight::default()
            },
        ];
        assert_eq!(read_out_of_sight(&write_out_of_sight(&list)), list);
        assert_eq!(read_out_of_sight(&write_out_of_sight(&[])), vec![]);
        assert!(read_out_of_sight("not json").is_empty());
    }
}
