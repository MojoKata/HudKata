//! The Settings window (R7.2): `hudkata settings [--hud ID]`, a program of its own, so its toolkit
//! (`egui`) runs its own event loop beside HudKata's. Two tabs:
//!
//! - **Settings:** the prefix (or none), and a modifier's side, each a dropdown, with R3.6's notes
//!   on macOS (Ctrl's double tap is also Dictation's; secure input on hides the taps), starting at
//!   login, Reduce motion (R9.1), and on macOS Diagnostic logging (R1.4), what it is its tooltip,
//!   and the permissions HudKata uses (R8.1), each with whether it has it and a button to its place
//!   in System Settings.
//! - **HUDs:** the id picker, drawn as the real one is (`hudkata_core::picker`), to choose a HUD, and
//!   that HUD's fields: its app, its window's title, edge, display (when there is more than one),
//!   pin, its slide's duration (R4.3), the way it slides (R5.5), whether it slides out when the
//!   focus leaves (R4.7), its title pattern (R2.3), and whether its id starts its app when it isn't
//!   running (R2.4); what the way and the pattern mean, their tooltips. It opens on `--hud`'s HUD, the one whose window had the focus, else the
//!   lowest. An id no HUD has, chosen, sets up a launcher (R2.4): a HUD with no window yet, its app
//!   chosen with "Choose…" (on macOS an open panel of the applications; on Linux the apps' desktop
//!   entries), which Save makes.
//!
//! Save writes the settings (`settings.json`), the HUDs' changes as requests (a file of their own),
//! and starting at login to the system, tells the running HudKata to read them (SIGHUP), and closes;
//! Discard, or the window's close button, closes it with nothing written. Both tabs are kept or
//! dropped together. With nothing changed (or a change undone), Discard is off and Save is Close,
//! which closes it with nothing written. Styled after HUD mode: navy, with its orange; its text 15
//! points.
//!
//! With `HUDKATA_SETTINGS_REPORT` set, it writes there what it shows, for the end-to-end tests: the
//! tab, the HUD chosen, the HUDs changed, whether anything is unsaved, and where its controls are, in
//! pixels from the window's top left.

use std::time::Instant;

use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke, pos2, vec2};
use hudkata_core::id::HudId;
use hudkata_core::picker::{self as idpicker, Piece, Shape};
use hudkata_core::prefix::Side;
use hudkata_core::settings::{Request, Settings};
use hudkata_core::slide::Way;
use hudkata_core::store::{self, SavedHud};

use crate::login::{self, Login};
use crate::paths;
use crate::permissions::Permission;

const NAVY: Color32 = Color32::from_rgb(0x19, 0x21, 0x37);
const DEEP: Color32 = Color32::from_rgb(0x10, 0x15, 0x26);
const ORANGE: Color32 = Color32::from_rgb(255, 140, 26);
/// The ink of an id no HUD has, as on the real picker's taken ids.
const DIM_INK: Color32 = Color32::from_rgb(150, 155, 181);
const EDGES: [&str; 4] = ["top", "bottom", "left", "right"];
/// The buttons' size and the window's margin: the end-to-end tests click Save and Discard there.
pub const BUTTON: [f32; 2] = [84.0, 28.0];
pub const MARGIN: f32 = 12.0;
const GAP: f32 = 8.0;
/// A tab's size.
const TAB: [f32; 2] = [96.0, 28.0];
/// The text's size, and the chosen HUD's heading's, in points: egui's own 13 reads small.
const TEXT: f32 = 15.0;
const HEADING: f32 = 21.0;
/// The picker's square: its disc, and a point round it for the border.
const SIDE: f32 = (idpicker::RADIUS as f32 + 2.0) * 2.0;
/// A piece lit, as on hover: this much toward white (R10.6).
const LIT: f32 = 0.35;
/// The chosen HUD's pulse: 25% darker to 60% lighter, this long each way (R10.6).
const PULSE_SECONDS: f64 = 0.6;
/// A slide's duration moves in steps of this many milliseconds (R4.3).
const STEP_MS: u32 = 50;

/// The prefix's choices on this platform: what the file says, and what the window shows.
fn prefixes() -> [(&'static str, &'static str); 6] {
    if cfg!(target_os = "macos") {
        [
            ("cmd", "Cmd, Cmd"),
            ("ctrl", "Ctrl, Ctrl"),
            ("option", "Option, Option"),
            ("scrolllock", "Scrl Lk (F14)"),
            ("pause", "Pause (F15)"),
            ("none", "None"),
        ]
    } else {
        [
            ("ctrl", "Ctrl, Ctrl"),
            ("cmd", "Super, Super"),
            ("option", "Alt, Alt"),
            ("scrolllock", "Scrl Lk"),
            ("pause", "Pause"),
            ("none", "None"),
        ]
    }
}

/// Whether `key`, a prefix as the settings file names it, is a modifier's double tap (R3.6).
fn double_tap(key: &str) -> bool {
    matches!(key, "cmd" | "ctrl" | "option")
}

/// Whether the secure-input note shows beside the prefix `key` (R3.6, A2.1): with secure input on and
/// a modifier's double tap the prefix, the taps secure input hides; not for a single-tap key or none.
fn secure_note(secure_input: bool, key: &str) -> bool {
    secure_input && double_tap(key)
}

/// The ways a HUD slides on this platform, best first (R5.1): what its driver does.
#[cfg(target_os = "linux")]
fn ways() -> &'static [Way] {
    hudkata_linux::driver::WAYS
}

#[cfg(target_os = "macos")]
fn ways() -> &'static [Way] {
    hudkata_macos::WAYS
}

/// A way as the window shows it, and what it means (R5.1, R5.4).
fn way_text(way: Way) -> (&'static str, &'static str) {
    match way {
        Way::Live => ("A live picture", "The window as it is now."),
        Way::Still => (
            "A still picture",
            "The window as it was when it last slid out; what it drew since shows once it's in.",
        ),
    }
}

/// The way kept as `name` (R5.5), as the window holds it: none for the best of `ways`, which is
/// what none means, so choosing the best asks for nothing.
fn chosen_way(name: Option<&str>, ways: &[Way]) -> Option<Way> {
    name.and_then(Way::from_name)
        .filter(|w| ways.first() != Some(w))
}

/// A side as the window shows it (R3.6).
fn side_text(side: Side) -> &'static str {
    match side {
        Side::Either => "Either",
        Side::Left => "Left",
        Side::Right => "Right",
    }
}

/// How the prefix `key` is tapped, on `side`, as the window says it.
fn how_to_tap(key: &str, side: Side) -> &'static str {
    match (key, side) {
        ("none", _) => "No prefix: HUD mode opens from the HUD window.",
        (key, Side::Left) if double_tap(key) => {
            "Tap the left one twice, then a HUD's id, to slide its window in or out."
        }
        (key, Side::Right) if double_tap(key) => {
            "Tap the right one twice, then a HUD's id, to slide its window in or out."
        }
        (key, _) if double_tap(key) => {
            "Tap it twice, then a HUD's id, to slide its window in or out."
        }
        _ => "Tap it once, then a HUD's id, to slide its window in or out.",
    }
}

fn default_prefix() -> &'static str {
    if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    }
}

/// The displays, by key and name, the main one first (R6.1).
#[cfg(target_os = "linux")]
fn displays() -> Vec<(String, String)> {
    hudkata_linux::x::X::connect()
        .map(|x| hudkata_linux::driver::displays(&x, hudkata_linux::scale::Scale::read(&x)))
        .unwrap_or_default()
        .into_iter()
        .map(|d| (d.key, d.name))
        .collect()
}

#[cfg(target_os = "macos")]
fn displays() -> Vec<(String, String)> {
    objc2::MainThreadMarker::new()
        .map(hudkata_macos::displays::displays)
        .unwrap_or_default()
        .into_iter()
        .map(|d| (d.key, d.name))
        .collect()
}

/// Whether secure input is on (a password field has the focus): macOS then doesn't show HudKata the
/// taps (R3.6, A2.1). Read as the window opens.
#[cfg(target_os = "macos")]
fn secure_input() -> bool {
    #[link(name = "Carbon", kind = "framework")]
    unsafe extern "C" {
        fn IsSecureEventInputEnabled() -> u8;
    }
    // SAFETY: a plain query, with no arguments.
    unsafe { IsSecureEventInputEnabled() != 0 }
}

#[cfg(not(target_os = "macos"))]
fn secure_input() -> bool {
    false
}

/// A permission HudKata uses (R8.1), whose name and place in System Settings are its own, and
/// whether it has it.
struct PermissionState {
    which: Permission,
    granted: bool,
}

/// The permissions HudKata uses on this platform, read now: on macOS, Accessibility and Screen
/// Recording (R8.1); elsewhere none.
#[cfg(target_os = "macos")]
fn permissions() -> Vec<PermissionState> {
    let granted = crate::permissions::Granted {
        accessibility: hudkata_macos::ax::trusted(),
        screen_recording: objc2_core_graphics::CGPreflightScreenCaptureAccess(),
    };
    Permission::ALL
        .into_iter()
        .map(|which| PermissionState {
            which,
            granted: granted.has(which),
        })
        .collect()
}

#[cfg(not(target_os = "macos"))]
fn permissions() -> Vec<PermissionState> {
    Vec::new()
}

/// An app chosen from the Applications, in the system's open panel limited to apps (R2.4): its
/// bundle id and its name; none, if none was chosen or it has no bundle id.
#[cfg(target_os = "macos")]
fn choose_app() -> Option<(String, String)> {
    use objc2_app_kit::{NSModalResponseOK, NSOpenPanel};
    use objc2_foundation::{NSArray, NSBundle, NSFileManager, NSString, NSURL};
    let mtm = objc2::MainThreadMarker::new()?;
    let panel = NSOpenPanel::openPanel(mtm);
    panel.setCanChooseFiles(true);
    panel.setCanChooseDirectories(false);
    panel.setAllowsMultipleSelection(false);
    // Apps only: their bundles, `.app`. (`allowedContentTypes` would need the UTType crate.)
    #[allow(deprecated)]
    panel.setAllowedFileTypes(Some(&NSArray::from_retained_slice(&[NSString::from_str(
        "app",
    )])));
    panel.setDirectoryURL(Some(&NSURL::fileURLWithPath(&NSString::from_str(
        "/Applications",
    ))));
    panel.setPrompt(Some(&NSString::from_str("Choose")));
    if panel.runModal() != NSModalResponseOK {
        return None;
    }
    let url = panel.URL()?;
    let id = NSBundle::bundleWithURL(&url)?
        .bundleIdentifier()?
        .to_string();
    let path = url.path()?;
    let name = NSFileManager::defaultManager()
        .displayNameAtPath(&path)
        .to_string();
    Some((id, name.trim_end_matches(".app").to_string()))
}

/// The apps the user can choose from (R2.4), by their desktop entries: their ids and names.
#[cfg(target_os = "linux")]
fn apps() -> Vec<(String, String)> {
    hudkata_linux::apps::Apps::of_session().listed()
}

/// The tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Settings,
    Huds,
}

/// A HUD as the window shows it: as kept, and as edited.
struct Row {
    kept: SavedHud,
    id: HudId,
    edge: String,
    display: String,
    pinned: bool,
    duration_ms: u32,
    /// The way it slides (R5.5): none, the best this platform has.
    way: Option<Way>,
    slide_out: bool,
    pattern: String,
    /// Whether the pattern's field was edited: only then is the pattern asked for.
    pattern_edited: bool,
    /// Whether its id starts its app when it isn't running (R2.4).
    start_app: bool,
    /// Its app: its bundle id on macOS, its desktop entry's id on Linux; and its name.
    app: Option<(String, String)>,
    /// Whether it has its window: one that hasn't can be given another app.
    bound: bool,
    /// A launcher being set up, at an id no HUD has: made once its app is chosen (R2.4).
    new: bool,
}

impl Row {
    /// `h` as kept, its display the main one if it names none; none if its id isn't one.
    fn new(h: SavedHud, main: &str) -> Option<Self> {
        let id = h.id.chars().next().and_then(HudId::from_char)?;
        Some(Self {
            id,
            edge: h.edge.clone(),
            display: h.display.clone().unwrap_or_else(|| main.to_string()),
            pinned: h.pinned,
            duration_ms: h.duration_ms.min(1000),
            way: chosen_way(h.way.as_deref(), ways()),
            slide_out: h.slide_out_when_focus_leaves,
            pattern: h.pattern_or_title(),
            pattern_edited: false,
            start_app: h.start_app,
            app: h.bundle_id.clone().map(|b| {
                let name = h.app_name.clone().unwrap_or_else(|| b.clone());
                (b, name)
            }),
            bound: h.window_number != 0,
            new: false,
            kept: h,
        })
    }

    /// A launcher to set up at `id`, no app chosen yet: as the core makes one, on the top edge of
    /// the main display, starting its app (R2.4).
    fn launcher(id: HudId, main: &str) -> Self {
        let kept = SavedHud {
            id: id.to_string(),
            edge: "top".into(),
            display: Some(main.to_string()),
            start_app: true,
            ..SavedHud::default()
        };
        Self {
            new: true,
            ..Self::new(kept, main).expect("an id")
        }
    }

    /// Whether the picker shows it as a HUD: one there is, or a launcher with its app chosen.
    fn is_hud(&self) -> bool {
        !self.new || self.app.is_some()
    }

    /// What it is to be, where it differs from what's kept, as requests. The title pattern, only when
    /// its field was edited: what it then holds is set by hand, the learned one it showed too, so it
    /// can be taken as the user's; emptied, one set by hand goes back to being learned (R2.3).
    fn requests(&self, main: &str) -> Vec<Request> {
        let id = self.kept.id.clone();
        let mut out = Vec::new();
        // A launcher first, so the rest are for it (R2.4): made, or, with no window, given another
        // app.
        let kept_app = self.kept.bundle_id.as_deref();
        match &self.app {
            Some((app, name)) if self.new || !self.bound && kept_app != Some(app.as_str()) => out
                .push(Request::Launcher {
                    id: id.clone(),
                    app: app.clone(),
                    name: Some(name.clone()),
                }),
            None if self.new => return out,
            _ => {}
        }
        if self.start_app != self.kept.start_app {
            out.push(Request::StartApp {
                id: id.clone(),
                on: self.start_app,
            });
        }
        if self.edge != self.kept.edge {
            out.push(Request::Edge {
                id: id.clone(),
                edge: self.edge.clone(),
            });
        }
        if self.display != self.kept.display.as_deref().unwrap_or(main) {
            out.push(Request::Display {
                id: id.clone(),
                display: self.display.clone(),
            });
        }
        if self.pinned != self.kept.pinned {
            out.push(Request::Pin {
                id: id.clone(),
                pinned: self.pinned,
            });
        }
        if self.duration_ms != self.kept.duration_ms {
            out.push(Request::Duration {
                id: id.clone(),
                ms: self.duration_ms,
            });
        }
        if self.way != chosen_way(self.kept.way.as_deref(), ways()) {
            out.push(Request::Way {
                id: id.clone(),
                way: self.way.map(|w| w.name().into()),
            });
        }
        if self.slide_out != self.kept.slide_out_when_focus_leaves {
            out.push(Request::SlideOut {
                id: id.clone(),
                on: self.slide_out,
            });
        }
        if self.pattern_edited {
            let typed = self.pattern.trim();
            if typed.is_empty() {
                if self.kept.pattern_set {
                    out.push(Request::Pattern { id, pattern: None });
                }
            } else if !self.kept.pattern_set || typed != self.kept.pattern_or_title().trim() {
                out.push(Request::Pattern {
                    id,
                    pattern: Some(typed.to_string()),
                });
            }
        }
        out
    }
}

/// The HUD chosen as the window opens: `asked` (the one whose window had the focus) if there is
/// such a HUD, else the lowest id.
fn first_chosen(rows: &[Row], asked: Option<HudId>) -> Option<HudId> {
    asked
        .filter(|a| rows.iter().any(|r| r.id == *a))
        .or_else(|| rows.iter().map(|r| r.id).min())
}

/// Whether the window has changes to save (R7.2): HudKata's settings against those it opened with,
/// starting at login wanted against the system's, or any HUD's fields against what's kept.
fn unsaved(
    (settings, kept): (&Settings, &Settings),
    (login_wanted, login): (bool, &Login),
    rows: &[Row],
    main: &str,
) -> bool {
    settings != kept
        || login_wanted != (*login != Login::Off)
        || rows.iter().any(|r| !r.requests(main).is_empty())
}

/// The chosen HUD's pulse at `seconds`: 0 to 1 and back, 0.6 s each way.
fn pulse(seconds: f64) -> f64 {
    (1.0 - (seconds * std::f64::consts::PI / PULSE_SECONDS).cos()) / 2.0
}

fn lighter(c: Color32, f: f32) -> Color32 {
    let l = |v: u8| (v as f32 + (255.0 - v as f32) * f).round() as u8;
    Color32::from_rgb(l(c.r()), l(c.g()), l(c.b()))
}

/// The id picker's dim color, toward its navy, for an id no HUD has.
fn muted(c: Color32) -> Color32 {
    let mix = |v: u8, dark: f32| (v as f32 * 0.38 + dark * 255.0 * 0.62).round() as u8;
    Color32::from_rgb(mix(c.r(), 0.086), mix(c.g(), 0.094), mix(c.b(), 0.157))
}

/// The chosen HUD's color at `t` of its pulse: from 25% darker to 60% toward white.
fn pulsed(c: Color32, t: f64) -> Color32 {
    let t = t.clamp(0.0, 1.0) as f32;
    let mix = |v: u8| {
        let (dark, light) = (v as f32 * 0.75, v as f32 + (255.0 - v as f32) * 0.6);
        (dark + (light - dark) * t).round() as u8
    };
    Color32::from_rgb(mix(c.r()), mix(c.g()), mix(c.b()))
}

/// How a piece of the picker looks.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    fill: Color32,
    /// The chosen HUD's 2-point border.
    border: Option<Color32>,
    ink: Color32,
}

/// A piece in `color`: dim if no HUD has its id; else the chosen one bordered and pulsing (at `t`)
/// as the real picker's own id, and one `lit` (changed, or under the mouse) 35% brighter; one chosen
/// and lit is both.
fn look(color: Color32, has_hud: bool, chosen: bool, lit: bool, t: f64) -> Look {
    if !has_hud {
        // Chosen, to set up a launcher (R2.4): bordered, as a HUD's own id.
        let fill = muted(color);
        return Look {
            fill: if lit { lighter(fill, LIT) } else { fill },
            border: chosen.then(|| lighter(color, 0.6 + 0.3 * t as f32)),
            ink: DIM_INK,
        };
    }
    let mut fill = if chosen { pulsed(color, t) } else { color };
    if lit {
        fill = lighter(fill, LIT);
    }
    Look {
        fill,
        border: chosen.then(|| lighter(color, 0.6 + 0.3 * t as f32)),
        ink: NAVY,
    }
}

/// A piece's outline, on the screen with the picker's center at `c` (the core's y is up).
fn outline(p: &Piece, c: Pos2) -> Vec<Pos2> {
    let at = |x: f64, y: f64| pos2(c.x + x as f32, c.y - y as f32);
    match p.shape {
        Shape::Arc { r0, r1, a0, a1 } => {
            const N: usize = 16;
            let a = |k: usize| a0 + (a1 - a0) * k as f64 / N as f64;
            let mut pts: Vec<Pos2> = (0..=N)
                .map(|k| at(r1 * a(k).cos(), r1 * a(k).sin()))
                .collect();
            pts.extend((0..=N).rev().map(|k| at(r0 * a(k).cos(), r0 * a(k).sin())));
            pts
        }
        Shape::Pill(b) => {
            // Its two half circles, the ends of a pill as wide as it is tall at most.
            let r = b.h / 2.0;
            let (y, l, rt) = (b.y + r, b.x + r, b.x + b.w - r);
            let half = |cx: f64, from: f64| {
                (0..=12).map(move |k| {
                    let a = from + std::f64::consts::PI * k as f64 / 12.0;
                    (cx + r * a.cos(), y + r * a.sin())
                })
            };
            half(rt, -std::f64::consts::FRAC_PI_2)
                .chain(half(l, std::f64::consts::FRAC_PI_2))
                .map(|(x, y)| at(x, y))
                .collect()
        }
    }
}

/// A piece filled: a ring's pieces aren't convex, so as triangles (`egui::Mesh`), its edge drawn
/// over in its color to smooth it; and, chosen, its border.
fn paint_piece(painter: &egui::Painter, p: &Piece, c: Pos2, look: Look) {
    let pts = outline(p, c);
    let mut mesh = egui::Mesh::default();
    match p.shape {
        Shape::Arc { .. } => {
            // The outer arc, then the inner one backwards: a strip between them.
            let n = pts.len() / 2;
            for q in &pts {
                mesh.colored_vertex(*q, look.fill);
            }
            for k in 0..n as u32 - 1 {
                let (o0, o1) = (k, k + 1);
                let (i0, i1) = (2 * n as u32 - 1 - k, 2 * n as u32 - 2 - k);
                mesh.add_triangle(o0, o1, i0);
                mesh.add_triangle(i0, o1, i1);
            }
        }
        Shape::Pill(_) => {
            // Convex: a fan from its middle.
            let mid = pts.iter().fold(pos2(0.0, 0.0), |s, q| s + q.to_vec2()) / pts.len() as f32;
            mesh.colored_vertex(mid, look.fill);
            for q in &pts {
                mesh.colored_vertex(*q, look.fill);
            }
            let n = pts.len() as u32;
            for k in 0..n {
                mesh.add_triangle(0, 1 + k, 1 + (k + 1) % n);
            }
        }
    }
    painter.add(egui::Shape::mesh(mesh));
    painter.add(egui::Shape::closed_line(
        pts.clone(),
        Stroke::new(1.0, look.fill),
    ));
    if let Some(b) = look.border {
        painter.add(egui::Shape::closed_line(pts, Stroke::new(2.0, b)));
    }
    painter.text(
        pos2(c.x + p.at.0 as f32, c.y - p.at.1 as f32),
        egui::Align2::CENTER_CENTER,
        p.id.to_string(),
        egui::FontId::proportional(p.size as f32),
        look.ink,
    );
}

struct Window {
    settings: Settings,
    /// The settings as read when it opened: what `settings` is compared with for changes.
    kept: Settings,
    rows: Vec<Row>,
    displays: Vec<(String, String)>,
    login: Login,
    login_wanted: bool,
    said: String,
    tab: Tab,
    chosen: Option<HudId>,
    hovered: Option<HudId>,
    opened: Instant,
    secure_input: bool,
    permissions: Vec<PermissionState>,
    permissions_read: Instant,
    report: Option<std::path::PathBuf>,
    reported: String,
    /// Where its controls are, this frame, for the report.
    places: Vec<(&'static str, Rect)>,
    /// The apps to choose from, and the text they're filtered by, while they're listed (Linux).
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    choosing: Option<(Vec<(String, String)>, String)>,
}

impl Window {
    fn new(asked: Option<HudId>) -> Self {
        let settings = paths::read_settings();
        let displays = displays();
        let main = displays.first().map(|d| d.0.clone()).unwrap_or_default();
        let mut rows: Vec<Row> = std::fs::read_to_string(paths::store())
            .map(|t| store::read(&t))
            .unwrap_or_default()
            .into_iter()
            .filter_map(|h| Row::new(h, &main))
            .collect();
        rows.sort_by_key(|r| r.id);
        let login = login::state();
        let chosen = first_chosen(&rows, asked);
        Self {
            kept: settings.clone(),
            settings,
            rows,
            login_wanted: login != Login::Off,
            login,
            displays,
            said: String::new(),
            tab: Tab::Settings,
            chosen,
            hovered: None,
            opened: Instant::now(),
            secure_input: secure_input(),
            permissions: permissions(),
            permissions_read: Instant::now(),
            report: std::env::var_os("HUDKATA_SETTINGS_REPORT").map(Into::into),
            reported: String::new(),
            places: Vec::new(),
            choosing: None,
        }
    }

    fn main_display(&self) -> &str {
        self.displays.first().map(|d| d.0.as_str()).unwrap_or("")
    }

    /// The HUDs' changes, as requests: what each is to be, where it differs from what's kept.
    fn requests(&self) -> Vec<Request> {
        let main = self.main_display();
        self.rows.iter().flat_map(|r| r.requests(main)).collect()
    }

    /// The HUDs with changes not yet saved.
    fn changed(&self) -> Vec<HudId> {
        let main = self.main_display();
        self.rows
            .iter()
            .filter(|r| !r.requests(main).is_empty())
            .map(|r| r.id)
            .collect()
    }

    /// Whether anything differs from what it opened with: HudKata's settings, starting at login, or a
    /// HUD's fields. A change undone is none. With none, Discard is off and Save is Close.
    fn unsaved(&self) -> bool {
        unsaved(
            (&self.settings, &self.kept),
            (self.login_wanted, &self.login),
            &self.rows,
            self.main_display(),
        )
    }

    /// Writes it all and tells HudKata: false, with why said, if something couldn't be written.
    fn save(&mut self) -> bool {
        if let Err(e) = paths::write_settings(&self.settings) {
            self.said = format!("Not saved: {e}");
            return false;
        }
        if let Err(e) = paths::write_requests(&self.requests()) {
            self.said = format!("The HUDs' changes weren't saved: {e}");
            return false;
        }
        if self.login_wanted != (self.login != Login::Off) {
            match login::set(self.login_wanted) {
                Ok(now) => self.login = now,
                Err(e) => {
                    self.said = format!("Start at login couldn't be changed: {e}");
                    return false;
                }
            }
        }
        // HudKata, if it runs, reads them now; if not, as it starts.
        let pid = std::fs::read_to_string(paths::pid())
            .ok()
            .and_then(|p| p.trim().parse::<i32>().ok())
            .filter(|pid| is_hudkata(*pid));
        if let Some(pid) = pid {
            // SAFETY: a signal to the running HudKata, checked to be one.
            unsafe { libc::kill(pid, libc::SIGHUP) };
        }
        true
    }

    // MARK: The Settings tab

    /// The prefix, and for a modifier's double tap its side, each a dropdown. Choosing what it already
    /// is changes nothing, so the default chosen isn't a change to save.
    fn prefix(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("The prefix").strong());
        let current = self
            .settings
            .prefix
            .clone()
            .map(|p| if p == "off" { "none".into() } else { p })
            .unwrap_or_else(|| default_prefix().into());
        let side = self.settings.side();
        ui.horizontal(|ui| {
            let shown = prefixes()
                .into_iter()
                .find(|p| p.0 == current)
                .map_or(current.clone(), |p| p.1.to_string());
            let c = egui::ComboBox::from_id_salt("prefix")
                .selected_text(shown)
                .width(160.0)
                .show_ui(ui, |ui| {
                    for (key, name) in prefixes() {
                        if ui.selectable_label(current == key, name).clicked() && current != key {
                            self.settings.prefix = Some(key.into());
                        }
                    }
                });
            self.places.push(("prefix", c.response.rect));
            // R3.6: a modifier's side, left, right or either, for its double tap alone.
            if double_tap(&current) {
                ui.add_space(16.0);
                ui.label("Side");
                let c = egui::ComboBox::from_id_salt("side")
                    .selected_text(side_text(side))
                    .width(100.0)
                    .show_ui(ui, |ui| {
                        for s in Side::ALL {
                            if ui.selectable_label(side == s, side_text(s)).clicked() && side != s {
                                self.settings.prefix_side =
                                    (s != Side::Either).then(|| s.name().to_string());
                            }
                        }
                    });
                self.places.push(("side", c.response.rect));
            }
        });
        ui.label(RichText::new(how_to_tap(&current, side)).weak());
        // R3.6: a double tap of Ctrl is macOS's Dictation shortcut on a keyboard without a Globe key.
        if cfg!(target_os = "macos") && current == "ctrl" {
            ui.label(
                RichText::new(
                    "A double tap of Ctrl is also macOS's Dictation shortcut on a keyboard \
                     without a Globe key.",
                )
                .color(ORANGE),
            );
        }
        // R3.6, A2.1: while secure input is on, the taps can't be seen.
        if secure_note(self.secure_input, &current) {
            ui.label(
                RichText::new(
                    "Secure input is on (a password field has the focus): HudKata can't see the \
                     taps now; a click on the HUD window still opens HUD mode.",
                )
                .color(ORANGE),
            );
        }
    }

    fn login(&mut self, ui: &mut egui::Ui) {
        ui.checkbox(&mut self.login_wanted, "Start HudKata at login");
        if self.login == Login::NeedsApproval {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Waiting for your approval in System Settings.").weak());
                #[cfg(target_os = "macos")]
                if ui.button("Open Login Items").clicked() {
                    login::open_login_items();
                }
            });
        }
    }

    /// R9.1: HudKata's own Reduce motion: on, HUDs fade where they are whatever the system says; off,
    /// as the system's own setting says.
    fn motion(&mut self, ui: &mut egui::Ui) {
        let b = ui.checkbox(&mut self.settings.reduce_motion, "Reduce motion");
        self.places.push(("reduceMotion", b.rect));
        let system = if cfg!(target_os = "macos") {
            "Reduce motion in System Settings › Accessibility › Display"
        } else {
            "the desktop's own setting (KDE's animation speed at Instant, or GNOME's animations off)"
        };
        ui.label(
            RichText::new(format!(
                "HUDs fade in and out where they are instead of sliding, and the rolodex doesn't \
                 turn. Off, HudKata follows {system}."
            ))
            .weak(),
        );
    }

    /// R8.1: each permission, whether HudKata has it, and a button to its place in System Settings;
    /// read again every few seconds, as the user turns them on there.
    fn permissions(&mut self, ui: &mut egui::Ui) {
        if self.permissions.is_empty() {
            return;
        }
        if self.permissions_read.elapsed().as_secs_f64() > 2.0 {
            self.permissions = permissions();
            self.permissions_read = Instant::now();
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs(2));
        ui.label(RichText::new("Permissions").strong());
        egui::Grid::new("permissions")
            .num_columns(3)
            .spacing([16.0, 8.0])
            .show(ui, |ui| {
                for p in &self.permissions {
                    ui.label(p.which.name());
                    let (dot, said) = if p.granted {
                        (Color32::from_rgb(64, 190, 100), "Allowed")
                    } else {
                        (Color32::from_rgb(220, 80, 70), "Not allowed")
                    };
                    ui.label(RichText::new(format!("● {said}")).color(dot));
                    if ui
                        .button(format!("Open {} settings", p.which.name()))
                        .clicked()
                    {
                        #[cfg(target_os = "macos")]
                        crate::mac::open_privacy(p.which);
                    }
                    ui.end_row();
                }
            });
        ui.label(RichText::new("Screen Recording takes effect once HudKata starts again.").weak());
    }

    fn settings_tab(&mut self, ui: &mut egui::Ui) {
        self.prefix(ui);
        ui.add_space(12.0);
        self.login(ui);
        ui.add_space(12.0);
        self.motion(ui);
        ui.add_space(12.0);
        if cfg!(target_os = "macos") {
            self.logging(ui);
            ui.add_space(12.0);
        }
        self.permissions(ui);
    }

    /// R1.4: Diagnostic logging, on unless turned off: HudKata's log of what it does, which only
    /// macOS keeps; what it is, its tooltip.
    fn logging(&mut self, ui: &mut egui::Ui) {
        let b = ui
            .checkbox(&mut self.settings.diagnostic_logging, "Diagnostic logging")
            .on_hover_text(
                "HudKata keeps a log of what it does, window titles included, in \
                 ~/Library/Logs/HudKata, to look at or send when something goes wrong: the \
                 modifier keys and the prefix's presses too, never what is typed. It never \
                 leaves this Mac. Off, nothing more is written; what was written stays.",
            );
        self.places.push(("diagnosticLogging", b.rect));
    }

    // MARK: The HUDs tab

    /// The id picker: the HUDs' ids in their colors, the rest dim; a click on a HUD's chooses it, and
    /// one on a dim id sets up a launcher there (R2.4).
    fn picker(&mut self, ui: &mut egui::Ui) {
        let (rect, response) = ui.allocate_exact_size(vec2(SIDE, SIDE), egui::Sense::click());
        self.places.push(("picker", rect));
        let c = rect.center();
        let pieces = idpicker::layout();
        let under = |p: Pos2| idpicker::hit(&pieces, (p.x - c.x) as f64, (c.y - p.y) as f64);
        self.hovered = response.hover_pos().and_then(under);
        if self.hovered.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if response.clicked()
            && let Some(id) = response.interact_pointer_pos().and_then(under)
        {
            self.choose(id);
        }
        let has = |id: HudId| self.rows.iter().any(|r| r.id == id && r.is_hud());
        let painter = ui.painter_at(rect.expand(2.0));
        painter.circle_filled(c, idpicker::RADIUS as f32, DEEP);
        let t = pulse(self.opened.elapsed().as_secs_f64());
        let changed = self.changed();
        // The chosen one last, so its border is over its neighbors.
        let mut order: Vec<&Piece> = pieces.iter().collect();
        order.sort_by_key(|p| Some(p.id) == self.chosen);
        for p in order {
            let rgb = p.id.color();
            let color = Color32::from_rgb(rgb.r, rgb.g, rgb.b);
            let lit = changed.contains(&p.id) || self.hovered == Some(p.id);
            let l = look(color, has(p.id), self.chosen == Some(p.id), lit, t);
            paint_piece(&painter, p, c, l);
        }
        // The pulse runs while a HUD is chosen.
        if self.chosen.is_some() {
            ui.ctx().request_repaint();
        }
    }

    /// Chooses `id`: a HUD's, or, no HUD having it, a launcher's to set up there (R2.4). One set up
    /// with no app chosen goes when another is chosen.
    fn choose(&mut self, id: HudId) {
        if self.chosen == Some(id) {
            return;
        }
        self.rows.retain(|r| r.is_hud() || r.id == id);
        if !self.rows.iter().any(|r| r.id == id) {
            let main = self.main_display().to_string();
            self.rows.push(Row::launcher(id, &main));
            self.rows.sort_by_key(|r| r.id);
        }
        self.chosen = Some(id);
        self.choosing = None;
    }

    /// The chosen HUD's app chosen (R2.4): on macOS from the open panel at once; on Linux from the
    /// list of apps, shown below the fields until one is clicked.
    fn choose_app(&mut self) {
        #[cfg(target_os = "macos")]
        if let Some(app) = choose_app()
            && let Some(r) = self.rows.iter_mut().find(|r| Some(r.id) == self.chosen)
        {
            r.app = Some(app);
        }
        #[cfg(target_os = "linux")]
        {
            self.choosing = Some((apps(), String::new()));
        }
    }

    /// The apps to choose from, filtered by what's typed (Linux): a click on one is the chosen
    /// HUD's app.
    #[cfg(target_os = "linux")]
    fn app_list(&mut self, ui: &mut egui::Ui) {
        let Some((list, filter)) = self.choosing.as_mut() else {
            return;
        };
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label("Find");
            let e = ui.add(egui::TextEdit::singleline(filter).desired_width(200.0));
            self.places.push(("findApp", e.rect));
        });
        let needle = filter.to_lowercase();
        let mut picked = None;
        egui::ScrollArea::vertical()
            .max_height(180.0)
            .show(ui, |ui| {
                for (id, name) in list.iter() {
                    if !needle.is_empty() && !name.to_lowercase().contains(&needle) {
                        continue;
                    }
                    if ui.selectable_label(false, name).clicked() {
                        picked = Some((id.clone(), name.clone()));
                    }
                }
                if list.is_empty() {
                    ui.label(RichText::new("No apps found.").weak());
                }
            });
        if let Some(app) = picked {
            if let Some(r) = self.rows.iter_mut().find(|r| Some(r.id) == self.chosen) {
                r.app = Some(app);
            }
            self.choosing = None;
        }
    }

    /// The chosen HUD's fields.
    fn fields(&mut self, ui: &mut egui::Ui) {
        let several = self.displays.len() > 1;
        let displays = self.displays.clone();
        let mut choose = false;
        let Some(r) = self.rows.iter_mut().find(|r| Some(r.id) == self.chosen) else {
            ui.label(
                RichText::new(
                    "No HUDs yet: focus a window, then the prefix and an arrow; or choose an id \
                     to set up a launcher.",
                )
                .weak(),
            );
            return;
        };
        let rgb = r.id.color();
        ui.label(
            RichText::new(format!("HUD {}", r.id))
                .size(HEADING)
                .strong()
                .color(Color32::from_rgb(rgb.r, rgb.g, rgb.b)),
        );
        ui.add_space(8.0);
        let mut places = Vec::new();
        egui::Grid::new("hud")
            .num_columns(2)
            .spacing([16.0, 10.0])
            .show(ui, |ui| {
                // R2.4: its app; with no window, chosen here.
                ui.label("App");
                ui.horizontal(|ui| {
                    let name = r.app.as_ref().map(|a| a.1.as_str());
                    ui.label(name.unwrap_or("(none chosen)"));
                    if !r.bound {
                        let b = ui.button("Choose…");
                        places.push(("app", b.rect));
                        choose |= b.clicked();
                    }
                });
                ui.end_row();

                ui.label("Window");
                let title = if r.new || !r.bound && r.kept.title.is_empty() {
                    "(none yet)"
                } else if r.kept.title.is_empty() {
                    "(no title)"
                } else {
                    &r.kept.title
                };
                ui.label(title);
                ui.end_row();

                ui.label("Edge");
                egui::ComboBox::from_id_salt("edge")
                    .selected_text(&r.edge)
                    .width(200.0)
                    .show_ui(ui, |ui| {
                        for e in EDGES {
                            ui.selectable_value(&mut r.edge, e.to_string(), e);
                        }
                    });
                ui.end_row();

                if several {
                    ui.label("Display");
                    let shown = displays
                        .iter()
                        .find(|d| d.0 == r.display)
                        .map(|d| d.1.clone())
                        .unwrap_or_else(|| r.display.clone());
                    egui::ComboBox::from_id_salt("display")
                        .selected_text(shown)
                        .width(200.0)
                        .show_ui(ui, |ui| {
                            for (key, name) in &displays {
                                ui.selectable_value(&mut r.display, key.clone(), name);
                            }
                        });
                    ui.end_row();
                }

                ui.label("Pinned");
                ui.checkbox(&mut r.pinned, "");
                ui.end_row();

                // R4.3: 0 to 1000 ms, in steps of 50.
                ui.label("Duration");
                ui.vertical(|ui| {
                    let s = ui.add(
                        egui::Slider::new(&mut r.duration_ms, 0..=1000)
                            .step_by(STEP_MS as f64)
                            .suffix(" ms"),
                    );
                    places.push(("duration", s.rect));
                    ui.label(RichText::new("0 ms: at once").weak());
                });
                ui.end_row();

                // R5.5: the way it slides on this platform, and those further down R5.1's list; what
                // each means, its tooltip.
                let ways = ways();
                let now = Way::pick(r.way, ways);
                let means = |w: Way| {
                    let mut said = way_text(w).1.to_string();
                    if ways.len() == 1 {
                        said.push_str(" The one way on this platform.");
                    }
                    said
                };
                let l = ui.label("Slides by");
                if let Some(w) = now {
                    l.on_hover_text(means(w));
                }
                ui.vertical(|ui| {
                    if ways.len() > 1 {
                        for &w in ways {
                            let b = ui.radio(now == Some(w), way_text(w).0);
                            places.push((
                                match w {
                                    Way::Live => "way.live",
                                    Way::Still => "way.still",
                                },
                                b.rect,
                            ));
                            if b.on_hover_text(means(w)).clicked() {
                                r.way = (ways.first() != Some(&w)).then_some(w);
                            }
                        }
                    } else if let Some(w) = now {
                        ui.label(way_text(w).0).on_hover_text(means(w));
                    }
                });
                ui.end_row();

                // R4.7.
                ui.label("Slide out");
                let b = ui.checkbox(&mut r.slide_out, "when the focus leaves");
                places.push(("slideOut", b.rect));
                ui.end_row();

                // R2.3: how it's set, and how it's written, its tooltip.
                let how = format!(
                    "{}\n* any text, ? one character, any case; \\* and \\? themselves.",
                    if r.kept.pattern_set {
                        "Set by hand; empty it to have it learned again."
                    } else {
                        "Learned from its titles; type to set your own."
                    }
                );
                ui.label("Title pattern").on_hover_text(&how);
                let e = ui.add(
                    egui::TextEdit::singleline(&mut r.pattern)
                        .desired_width(220.0)
                        .hint_text(RichText::new("learned from its titles").weak()),
                );
                places.push(("pattern", e.rect));
                r.pattern_edited |= e.changed();
                e.on_hover_text(how);
                ui.end_row();

                // R2.4.
                ui.label("Start the app");
                let b = ui.checkbox(&mut r.start_app, "when it isn't running");
                places.push(("startApp", b.rect));
                ui.end_row();
            });
        self.places.extend(places);
        if choose {
            self.choose_app();
        }
        #[cfg(target_os = "linux")]
        self.app_list(ui);
    }

    fn huds_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_top(|ui| {
            self.picker(ui);
            ui.add_space(24.0);
            ui.vertical(|ui| self.fields(ui));
        });
    }

    /// What it shows, for the end-to-end tests, written when it changes: in pixels. `discard_on`:
    /// whether this pass drew Discard on, which a press in the next pass is judged by.
    fn write_report(&mut self, ppp: f32, discard_on: bool) {
        let Some(path) = &self.report else { return };
        let ids = |v: &[HudId]| {
            v.iter()
                .map(|i| format!("\"{i}\""))
                .collect::<Vec<_>>()
                .join(",")
        };
        let places = self
            .places
            .iter()
            .map(|(name, r)| {
                format!(
                    "\"{name}\":[{},{},{},{}]",
                    r.min.x * ppp,
                    r.min.y * ppp,
                    r.width() * ppp,
                    r.height() * ppp
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let text = format!(
            "{{\"tab\":\"{}\",\"chosen\":{},\"changed\":[{}],\"unsaved\":{},\"discardOn\":{discard_on},\"places\":{{{places}}}}}",
            match self.tab {
                Tab::Settings => "settings",
                Tab::Huds => "huds",
            },
            self.chosen
                .map(|c| format!("\"{c}\""))
                .unwrap_or("null".into()),
            ids(&self.changed()),
            self.unsaved(),
        );
        if text != self.reported {
            let tmp = path.with_extension("part");
            if std::fs::write(&tmp, &text).is_ok() && std::fs::rename(&tmp, path).is_ok() {
                self.reported = text;
            }
        }
    }
}

impl eframe::App for Window {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(root);
    }
}

impl Window {
    /// One pass of the window: its controls drawn, what was done with them taken, its report
    /// written.
    fn draw(&mut self, root: &mut egui::Ui) {
        let ctx = root.ctx().clone();
        let mut style = egui::Visuals::dark();
        style.panel_fill = NAVY;
        style.window_fill = NAVY;
        style.extreme_bg_color = DEEP;
        style.selection.bg_fill = ORANGE;
        style.selection.stroke.color = NAVY;
        style.widgets.hovered.bg_stroke.color = ORANGE;
        style.widgets.active.bg_fill = ORANGE;
        ctx.set_visuals(style);
        self.places.clear();
        let frame = egui::Frame::new()
            .fill(NAVY)
            .inner_margin(egui::Margin::same(MARGIN as i8));
        // With nothing changed, Save is Close, writing nothing, and Discard is off. The buttons are
        // laid out before the controls above them, so they show the state as the pass began.
        let unsaved = self.unsaved();
        egui::Panel::bottom("buttons")
            .frame(frame)
            .show_separator_line(false)
            .show(root, |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = GAP;
                    let save = egui::Button::new(
                        RichText::new(if unsaved { "Save" } else { "Close" }).strong(),
                    )
                    .min_size(BUTTON.into());
                    let save = ui.add(save);
                    self.places.push(("save", save.rect));
                    if save.clicked() && (!unsaved || self.save()) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    let discard = ui.add_enabled(
                        unsaved,
                        egui::Button::new("Discard").min_size(BUTTON.into()),
                    );
                    self.places.push(("discard", discard.rect));
                    if discard.clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(RichText::new(&self.said).color(ORANGE));
                    });
                });
            });
        egui::CentralPanel::default().frame(frame).show(root, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for (tab, name, key) in [
                    (Tab::Settings, "Settings", "tab.settings"),
                    (Tab::Huds, "HUDs", "tab.huds"),
                ] {
                    let b = ui.add(
                        egui::Button::selectable(self.tab == tab, RichText::new(name).strong())
                            .min_size(TAB.into()),
                    );
                    self.places.push((key, b.rect));
                    if b.clicked() {
                        self.tab = tab;
                    }
                }
            });
            ui.separator();
            ui.add_space(8.0);
            match self.tab {
                Tab::Settings => self.settings_tab(ui),
                Tab::Huds => self.huds_tab(ui),
            }
        });
        // A change made by a control this pass: the buttons, drawn before it, are drawn again at
        // once, in a pass of their own before anything shows. egui judges a press by the pass
        // before it, so a press on Discard right after the first change otherwise found it off,
        // and was lost.
        if self.unsaved() != unsaved {
            ctx.request_discard("Save and Discard follow the change made");
        }
        self.write_report(ctx.pixels_per_point(), unsaved);
    }
}

/// Whether process `pid` is HudKata (this very program): a file left by a HudKata that ended
/// uncleanly may name a process that has since reused its number, which SIGHUP would end.
fn is_hudkata(pid: i32) -> bool {
    let Ok(me) = std::env::current_exe() else {
        return false;
    };
    let name = |p: &std::path::Path| p.file_name().map(|n| n.to_string_lossy().into_owned());
    std::process::Command::new("ps")
        .args(["-o", "comm=", "-p", &pid.to_string()])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .is_some_and(|comm| !comm.is_empty() && name(std::path::Path::new(&comm)) == name(&me))
}

/// Runs the Settings window until it's closed, on HUD `hud` (`--hud`'s), if there is one: its exit
/// code.
pub fn run(hud: Option<&str>) -> i32 {
    let asked = hud
        .and_then(|h| h.chars().next())
        .and_then(HudId::from_char);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("HudKata Settings")
            .with_inner_size([820.0, 540.0]),
        ..Default::default()
    };
    match eframe::run_native(
        "HudKata Settings",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.all_styles_mut(|s| {
                for (style, font) in s.text_styles.iter_mut() {
                    if matches!(
                        style,
                        egui::TextStyle::Body
                            | egui::TextStyle::Button
                            | egui::TextStyle::Monospace
                    ) {
                        font.size = TEXT;
                    }
                }
            });
            Ok(Box::new(Window::new(asked)))
        }),
    ) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("the Settings window couldn't open: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(c: char) -> HudId {
        HudId::from_char(c).unwrap()
    }

    fn kept(i: &str) -> SavedHud {
        SavedHud {
            id: i.into(),
            edge: "top".into(),
            display: Some("main".into()),
            title: "note.txt — KWrite".into(),
            ..SavedHud::default()
        }
    }

    /// R7.2: it opens on the HUD whose window had the focus, else the lowest id.
    #[test]
    fn it_opens_on_the_focused_hud_else_the_lowest() {
        let rows: Vec<Row> = ["A", "2", "1"]
            .iter()
            .filter_map(|i| Row::new(kept(i), "main"))
            .collect();
        assert_eq!(first_chosen(&rows, Some(id('2'))), Some(id('2')));
        assert_eq!(first_chosen(&rows, Some(id('7'))), Some(id('1')));
        assert_eq!(first_chosen(&rows, None), Some(id('1')));
        assert_eq!(first_chosen(&[], Some(id('1'))), None);
    }

    /// R7.2: a HUD as kept asks for nothing; each field changed asks for what it is to be.
    #[test]
    fn each_change_is_a_request() {
        let mut r = Row::new(kept("1"), "main").unwrap();
        assert_eq!(
            r.pattern, "note.txt — KWrite",
            "its title until a pattern is learned"
        );
        assert!(r.requests("main").is_empty());
        r.duration_ms = 0;
        r.slide_out = false;
        r.pattern = " * — KWrite ".into();
        r.pattern_edited = true;
        r.pinned = true;
        r.edge = "left".into();
        r.display = "side".into();
        let asked = r.requests("main");
        assert_eq!(asked.len(), 6);
        assert!(asked.contains(&Request::Duration {
            id: "1".into(),
            ms: 0
        }));
        assert!(asked.contains(&Request::SlideOut {
            id: "1".into(),
            on: false
        }));
        assert!(asked.contains(&Request::Pattern {
            id: "1".into(),
            pattern: Some("* — KWrite".into())
        }));
    }

    /// R2.4, R7.2: a launcher set up at a dim id asks for nothing until its app is chosen; then it
    /// is made first, and the fields that differ from a launcher's own follow it.
    #[test]
    fn a_launcher_is_made_once_its_app_is_chosen() {
        let mut r = Row::launcher(id('2'), "main");
        assert!(r.new && !r.bound && r.start_app);
        assert!(!r.is_hud(), "dim until its app is chosen");
        r.edge = "left".into();
        assert!(r.requests("main").is_empty());
        r.app = Some(("org.kde.kwrite.desktop".into(), "KWrite".into()));
        assert!(r.is_hud());
        r.pattern = "*.txt — KWrite".into();
        r.pattern_edited = true;
        assert_eq!(
            r.requests("main"),
            vec![
                Request::Launcher {
                    id: "2".into(),
                    app: "org.kde.kwrite.desktop".into(),
                    name: Some("KWrite".into())
                },
                Request::Edge {
                    id: "2".into(),
                    edge: "left".into()
                },
                Request::Pattern {
                    id: "2".into(),
                    pattern: Some("*.txt — KWrite".into())
                },
            ]
        );
        r.start_app = false;
        assert!(r.requests("main").contains(&Request::StartApp {
            id: "2".into(),
            on: false
        }));
    }

    /// R2.4: any HUD's Start the app is a request; a HUD with no window can be given another app,
    /// one with its window can't.
    #[test]
    fn start_the_app_and_another_app_are_requests() {
        let mut bound = kept("1");
        bound.window_number = 42;
        bound.bundle_id = Some("kwrite".into());
        let mut r = Row::new(bound, "main").unwrap();
        assert!(r.bound && !r.new && r.is_hud());
        assert_eq!(
            r.app,
            Some(("kwrite".into(), "kwrite".into())),
            "by its key"
        );
        r.start_app = true;
        r.app = Some(("org.kde.kate.desktop".into(), "Kate".into()));
        assert_eq!(
            r.requests("main"),
            vec![Request::StartApp {
                id: "1".into(),
                on: true
            }]
        );
        let mut gone = kept("3");
        gone.bundle_id = Some("kwrite".into());
        gone.app_name = Some("KWrite".into());
        let mut r = Row::new(gone, "main").unwrap();
        assert!(!r.bound);
        assert_eq!(r.app, Some(("kwrite".into(), "KWrite".into())));
        assert!(r.requests("main").is_empty());
        r.app = Some(("org.kde.kate.desktop".into(), "Kate".into()));
        assert_eq!(
            r.requests("main"),
            vec![Request::Launcher {
                id: "3".into(),
                app: "org.kde.kate.desktop".into(),
                name: Some("Kate".into())
            }]
        );
    }

    /// R5.5: the way a HUD slides asks for nothing until another is chosen; the best the platform
    /// has, chosen, is none, as kept; one it hasn't, kept, shows as the one it slides by.
    #[test]
    fn the_way_is_a_request_once_another_is_chosen() {
        let r = Row::new(kept("1"), "main").unwrap();
        assert_eq!(r.way, None, "the best");
        assert_eq!(chosen_way(Some("live"), &[Way::Live, Way::Still]), None);
        assert_eq!(
            chosen_way(Some("still"), &[Way::Live, Way::Still]),
            Some(Way::Still)
        );
        assert_eq!(
            chosen_way(Some("still"), &[Way::Still]),
            None,
            "macOS's one"
        );
        assert_eq!(chosen_way(Some("sideways"), &[Way::Live]), None);
        let mut r = Row::new(kept("1"), "main").unwrap();
        r.way = Some(Way::Still);
        let asked = r.requests("main");
        if ways().len() > 1 {
            assert_eq!(
                asked,
                vec![Request::Way {
                    id: "1".into(),
                    way: Some("still".into())
                }]
            );
        }
        let mut still = kept("1");
        still.way = Some("still".into());
        let mut r = Row::new(still, "main").unwrap();
        assert!(r.requests("main").is_empty(), "as kept");
        if ways().len() > 1 {
            r.way = None;
            assert_eq!(
                r.requests("main"),
                vec![Request::Way {
                    id: "1".into(),
                    way: None
                }],
                "back to the best"
            );
        }
        assert_eq!(way_text(Way::Live).0, "A live picture");
        assert_eq!(way_text(Way::Still).0, "A still picture");
    }

    /// R7.2: with nothing changed, or a change undone, there's nothing to save (Discard off, Save
    /// Close); a setting, starting at login or a HUD's field changed, there is.
    #[test]
    fn only_a_change_is_unsaved() {
        let opened = Settings::default();
        let mut rows: Vec<Row> = Row::new(kept("1"), "main").into_iter().collect();
        let mut settings = opened.clone();
        let none = |s: &Settings, w: bool, rows: &[Row]| {
            !unsaved((s, &opened), (w, &Login::On), rows, "main")
        };
        assert!(none(&settings, true, &rows));
        settings.reduce_motion = true;
        assert!(!none(&settings, true, &rows));
        settings.reduce_motion = false;
        assert!(none(&settings, true, &rows), "undone");
        settings.diagnostic_logging = false;
        assert!(
            !none(&settings, true, &rows),
            "Diagnostic logging turned off"
        );
        settings.diagnostic_logging = true;
        assert!(!none(&settings, false, &rows), "Start at login turned off");
        rows[0].duration_ms = 0;
        assert!(!none(&settings, true, &rows), "a HUD's field");
        rows[0].duration_ms = rows[0].kept.duration_ms;
        assert!(none(&settings, true, &rows));
    }

    /// R3.6: the prefix's tap said with its side; a single-tap key, or none, has none.
    #[test]
    fn how_to_tap_says_the_side() {
        assert!(how_to_tap("ctrl", Side::Either).starts_with("Tap it twice"));
        assert!(how_to_tap("cmd", Side::Left).starts_with("Tap the left one twice"));
        assert!(how_to_tap("option", Side::Right).starts_with("Tap the right one twice"));
        assert!(how_to_tap("pause", Side::Right).starts_with("Tap it once"));
        assert!(how_to_tap("none", Side::Left).starts_with("No prefix"));
        let names: Vec<_> = Side::ALL.into_iter().map(side_text).collect();
        assert_eq!(names, ["Either", "Left", "Right"]);
    }

    /// R2.3: an emptied pattern goes back to being learned if it was set by hand; a learned one
    /// emptied asks for nothing.
    #[test]
    fn an_emptied_pattern_is_learned_again() {
        let mut r = Row::new(kept("1"), "main").unwrap();
        r.pattern.clear();
        r.pattern_edited = true;
        assert!(r.requests("main").is_empty());
        let mut set = kept("1");
        set.pattern = Some("note*".into());
        set.pattern_set = true;
        let mut r = Row::new(set, "main").unwrap();
        assert_eq!(r.pattern, "note*");
        r.pattern = "  ".into();
        r.pattern_edited = true;
        assert_eq!(
            r.requests("main"),
            vec![Request::Pattern {
                id: "1".into(),
                pattern: None
            }]
        );
    }

    /// R2.3: the pattern is asked for only when its field was edited: a title with spaces round it,
    /// shown as the pattern, asks for nothing unedited; the learned one shown, edited back to itself,
    /// is set by hand; one set by hand, edited to the same, asks for nothing.
    #[test]
    fn the_pattern_is_asked_for_only_when_edited() {
        let mut spaced = kept("1");
        spaced.title = " note.txt ".into();
        let mut r = Row::new(spaced, "main").unwrap();
        assert!(r.requests("main").is_empty(), "unedited");
        r.pattern = "note.txt".into();
        assert!(r.requests("main").is_empty(), "not edited in its field");
        let mut r = Row::new(kept("1"), "main").unwrap();
        r.pattern_edited = true;
        assert_eq!(
            r.requests("main"),
            vec![Request::Pattern {
                id: "1".into(),
                pattern: Some("note.txt — KWrite".into())
            }],
            "the learned one taken as the user's"
        );
        let mut set = kept("1");
        set.pattern = Some(" note* ".into());
        set.pattern_set = true;
        let mut r = Row::new(set, "main").unwrap();
        r.pattern = "note*".into();
        r.pattern_edited = true;
        assert!(r.requests("main").is_empty(), "trimmed, the same");
        r.pattern = "notes*".into();
        assert_eq!(r.requests("main").len(), 1);
    }

    /// R3.6, A2.1: the secure-input note shows for a modifier's double tap alone, with secure input on.
    #[test]
    fn the_secure_input_note_is_for_a_double_tap() {
        for key in ["cmd", "ctrl", "option"] {
            assert!(secure_note(true, key), "{key}");
            assert!(!secure_note(false, key), "{key}, secure input off");
        }
        for key in ["scrolllock", "pause", "none"] {
            assert!(!secure_note(true, key), "{key}");
        }
    }

    /// R10.6, R7.2, R2.4: ids no HUD has are dim, lit under the mouse, and chosen, bordered, to set
    /// up a launcher; the chosen one bordered and pulsing; a changed one lit; one both, both.
    #[test]
    fn a_piece_looks_as_its_hud_is() {
        let blue = Color32::from_rgb(0x5F, 0x94, 0xD5);
        let none = look(blue, false, false, false, 0.5);
        assert_eq!(
            (none.fill, none.border, none.ink),
            (muted(blue), None, DIM_INK)
        );
        assert_eq!(
            look(blue, false, false, true, 0.5).fill,
            lighter(muted(blue), LIT)
        );
        assert_eq!(
            look(blue, false, true, false, 0.0).border,
            Some(lighter(blue, 0.6))
        );
        let plain = look(blue, true, false, false, 0.5);
        assert_eq!((plain.fill, plain.border, plain.ink), (blue, None, NAVY));
        assert_eq!(look(blue, true, false, true, 0.0).fill, lighter(blue, LIT));
        let chosen = look(blue, true, true, false, 0.0);
        assert_eq!(chosen.fill, Color32::from_rgb(71, 111, 160), "25% darker");
        assert_eq!(chosen.border, Some(lighter(blue, 0.6)));
        let top = look(blue, true, true, false, 1.0);
        assert_eq!(top.fill, lighter(blue, 0.6), "60% lighter");
        assert_eq!(top.border, Some(lighter(blue, 0.9)));
        let both = look(blue, true, true, true, 0.0);
        assert_eq!(both.fill, lighter(chosen.fill, LIT));
        assert!(both.border.is_some());
    }

    /// R10.6: the pulse goes from 0 to 1 in 0.6 s, and back in 0.6 s.
    #[test]
    fn the_pulse_is_six_tenths_each_way() {
        assert!(pulse(0.0).abs() < 1e-9);
        assert!((pulse(0.6) - 1.0).abs() < 1e-9);
        assert!(pulse(1.2).abs() < 1e-9);
        assert!((pulse(0.3) - 0.5).abs() < 1e-9);
    }

    /// The Settings window as it opens with nothing to read: the default settings, no HUDs.
    fn window() -> Window {
        Window {
            settings: Settings::default(),
            kept: Settings::default(),
            rows: Vec::new(),
            displays: Vec::new(),
            login: Login::Off,
            login_wanted: false,
            said: String::new(),
            tab: Tab::Settings,
            chosen: None,
            hovered: None,
            opened: Instant::now(),
            secure_input: false,
            permissions: Vec::new(),
            permissions_read: Instant::now(),
            report: None,
            reported: String::new(),
            places: Vec::new(),
            choosing: None,
        }
    }

    /// One frame of `w` in `ctx`, given `events`: whether it asked to close the window.
    fn frame(ctx: &egui::Context, w: &mut Window, events: Vec<egui::Event>) -> bool {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(820.0, 540.0))),
            events,
            ..Default::default()
        };
        let out = ctx.run_ui(input, |ui| w.draw(ui));
        let closes = out
            .viewport_output
            .values()
            .any(|v| v.commands.contains(&egui::ViewportCommand::Close));
        out.drop_without_applying_deltas();
        closes
    }

    fn place(w: &Window, name: &str) -> Rect {
        w.places
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, r)| *r)
            .unwrap_or_else(|| panic!("no {name} drawn"))
    }

    fn button(at: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        }
    }

    /// R7.2: a change made, Discard closes the window even when pressed in the very next frame: egui
    /// judges a press by the pass before it, which drew the buttons before the change, with Discard
    /// off, unless the window drew them again. The press comes with the pointer's move to it, as
    /// when the window's frames are slow and the events wait together.
    #[test]
    fn discard_pressed_in_the_frame_after_a_change_closes_the_window() {
        let ctx = egui::Context::default();
        let mut w = window();
        let _ = frame(&ctx, &mut w, vec![]);
        let reduce = place(&w, "reduceMotion").left_center() + vec2(8.0, 0.0);
        let _ = frame(&ctx, &mut w, vec![egui::Event::PointerMoved(reduce)]);
        let _ = frame(&ctx, &mut w, vec![button(reduce, true)]);
        let _ = frame(&ctx, &mut w, vec![button(reduce, false)]);
        assert!(w.unsaved(), "Reduce motion turned on");
        let discard = place(&w, "discard").center();
        let pressed = frame(
            &ctx,
            &mut w,
            vec![egui::Event::PointerMoved(discard), button(discard, true)],
        );
        let released = frame(&ctx, &mut w, vec![button(discard, false)]);
        assert!(
            !pressed && released,
            "Discard, pressed and let go, closes it"
        );
    }

    /// Each piece's outline is closed round its own middle, which hits it.
    #[test]
    fn a_pieces_outline_is_round_its_id() {
        let c = pos2(200.0, 200.0);
        for p in idpicker::layout() {
            let pts = outline(&p, c);
            assert!(pts.len() >= 20);
            let (minx, maxx) = pts
                .iter()
                .fold((f32::MAX, f32::MIN), |(a, b), q| (a.min(q.x), b.max(q.x)));
            let x = c.x + p.at.0 as f32;
            assert!(minx < x && x < maxx, "{:?}", p.id);
        }
    }
}
