//! The Settings window (R7.2): `hudkata settings`, a program of its own, so its toolkit (`egui`) runs
//! its own event loop beside HudKata's. It shows the prefix (or none), starting at login, and each
//! HUD with its edge, its display (when there is more than one) and its pin. Save writes the
//! settings (`settings.json`), the HUDs' changes as requests (a file of their own), and starting at
//! login to the system, tells the running HudKata to read them (SIGHUP), and closes; Discard, or the
//! window's close button, closes it with nothing written. Styled after HUD mode: navy, with its
//! orange.

use eframe::egui::{self, Color32, RichText};
use hudkata_core::settings::{Request, Settings};
use hudkata_core::store::{self, SavedHud};

use crate::login::{self, Login};
use crate::paths;

const NAVY: Color32 = Color32::from_rgb(0x19, 0x21, 0x37);
const DEEP: Color32 = Color32::from_rgb(0x10, 0x15, 0x26);
const ORANGE: Color32 = Color32::from_rgb(255, 140, 26);
const EDGES: [&str; 4] = ["top", "bottom", "left", "right"];
/// The buttons' size and the window's margin: the end-to-end tests click Save and Discard there.
pub const BUTTON: [f32; 2] = [84.0, 28.0];
pub const MARGIN: f32 = 12.0;
const GAP: f32 = 8.0;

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
        .map(|x| hudkata_linux::driver::displays(&x))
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

/// A HUD as the window shows it: as kept, and as edited.
struct Row {
    kept: SavedHud,
    edge: String,
    display: String,
    pinned: bool,
}

struct Window {
    settings: Settings,
    rows: Vec<Row>,
    displays: Vec<(String, String)>,
    login: Login,
    login_wanted: bool,
    said: String,
}

impl Window {
    fn new() -> Self {
        let settings = paths::read_settings();
        let displays = displays();
        let main = displays.first().map(|d| d.0.clone()).unwrap_or_default();
        let rows = std::fs::read_to_string(paths::store())
            .map(|t| store::read(&t))
            .unwrap_or_default()
            .into_iter()
            .map(|h| Row {
                edge: h.edge.clone(),
                display: h.display.clone().unwrap_or_else(|| main.clone()),
                pinned: h.pinned,
                kept: h,
            })
            .collect();
        let login = login::state();
        Self {
            settings,
            rows,
            login_wanted: login != Login::Off,
            login,
            displays,
            said: String::new(),
        }
    }

    /// The HUDs' changes, as requests: what each is to be, where it differs from what's kept.
    fn requests(&self) -> Vec<Request> {
        let main = self.displays.first().map(|d| d.0.as_str()).unwrap_or("");
        let mut out = Vec::new();
        for r in &self.rows {
            let id = r.kept.id.clone();
            if r.edge != r.kept.edge {
                out.push(Request::Edge {
                    id: id.clone(),
                    edge: r.edge.clone(),
                });
            }
            if r.display != r.kept.display.as_deref().unwrap_or(main) {
                out.push(Request::Display {
                    id: id.clone(),
                    display: r.display.clone(),
                });
            }
            if r.pinned != r.kept.pinned {
                out.push(Request::Pin {
                    id,
                    pinned: r.pinned,
                });
            }
        }
        out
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

    fn prefix(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("The prefix").strong());
        let current = self
            .settings
            .prefix
            .clone()
            .map(|p| if p == "off" { "none".into() } else { p })
            .unwrap_or_else(|| default_prefix().into());
        ui.horizontal_wrapped(|ui| {
            for (key, name) in prefixes() {
                if ui.radio(current == key, name).clicked() {
                    self.settings.prefix = Some(key.into());
                }
            }
        });
        let how = match current.as_str() {
            "none" => "No prefix: HUD mode opens from the HUD window.",
            "scrolllock" | "pause" => {
                "Tap it once, then a HUD's id, to slide its window in or out."
            }
            _ => "Tap it twice, then a HUD's id, to slide its window in or out.",
        };
        ui.label(RichText::new(how).weak());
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

    fn huds(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("HUDs").strong());
        if self.rows.is_empty() {
            ui.label(
                RichText::new("None yet: focus a window, then the prefix and an arrow.").weak(),
            );
            return;
        }
        let several = self.displays.len() > 1;
        let displays = self.displays.clone();
        egui::Grid::new("huds")
            .num_columns(if several { 5 } else { 4 })
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                for (i, r) in self.rows.iter_mut().enumerate() {
                    let color = r
                        .kept
                        .id
                        .chars()
                        .next()
                        .and_then(hudkata_core::id::HudId::from_char)
                        .map(|id| id.color())
                        .map(|c| Color32::from_rgb(c.r, c.g, c.b));
                    ui.label(
                        RichText::new(&r.kept.id)
                            .strong()
                            .color(color.unwrap_or(ORANGE)),
                    );
                    ui.label(&r.kept.title);
                    egui::ComboBox::from_id_salt(("edge", i))
                        .selected_text(&r.edge)
                        .show_ui(ui, |ui| {
                            for e in EDGES {
                                ui.selectable_value(&mut r.edge, e.to_string(), e);
                            }
                        });
                    if several {
                        let shown = displays
                            .iter()
                            .find(|d| d.0 == r.display)
                            .map(|d| d.1.clone())
                            .unwrap_or_else(|| r.display.clone());
                        egui::ComboBox::from_id_salt(("display", i))
                            .selected_text(shown)
                            .show_ui(ui, |ui| {
                                for (key, name) in &displays {
                                    ui.selectable_value(&mut r.display, key.clone(), name);
                                }
                            });
                    }
                    ui.checkbox(&mut r.pinned, "Pinned");
                    ui.end_row();
                }
            });
    }
}

impl eframe::App for Window {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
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
        let frame = egui::Frame::new()
            .fill(NAVY)
            .inner_margin(egui::Margin::same(MARGIN as i8));
        egui::Panel::bottom("buttons")
            .frame(frame)
            .show_separator_line(false)
            .show(root, |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = GAP;
                    let save =
                        egui::Button::new(RichText::new("Save").strong()).min_size(BUTTON.into());
                    if ui.add(save).clicked() && self.save() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if ui
                        .add(egui::Button::new("Discard").min_size(BUTTON.into()))
                        .clicked()
                    {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(RichText::new(&self.said).color(ORANGE));
                    });
                });
            });
        egui::CentralPanel::default().frame(frame).show(root, |ui| {
            ui.heading(RichText::new("HudKata").color(ORANGE).strong());
            ui.add_space(8.0);
            self.prefix(ui);
            ui.add_space(8.0);
            self.login(ui);
            ui.add_space(12.0);
            self.huds(ui);
        });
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

/// Runs the Settings window until it's closed: its exit code.
pub fn run() -> i32 {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("HudKata Settings")
            .with_inner_size([600.0, 440.0]),
        ..Default::default()
    };
    match eframe::run_native(
        "HudKata Settings",
        options,
        Box::new(|_| Ok(Box::new(Window::new()))),
    ) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("the Settings window couldn't open: {e}");
            1
        }
    }
}
