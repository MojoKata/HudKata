//! The Settings window (R7.2): `hudkata settings`, a program of its own, so its toolkit (`egui`) runs
//! its own event loop beside HudKata's. It shows the prefix (or off), starting at login (Linux), and
//! each HUD with its edge; Save writes the settings (`settings.json`), the HUDs' changes as requests,
//! and tells the running HudKata to read them (SIGHUP). Styled after HUD mode: navy, with its orange.

use eframe::egui::{self, Color32, RichText};
use hudkata_core::settings::{Request, Settings};
use hudkata_core::store::{self, SavedHud};

use crate::paths;

const NAVY: Color32 = Color32::from_rgb(0x19, 0x21, 0x37);
const DEEP: Color32 = Color32::from_rgb(0x10, 0x15, 0x26);
const ORANGE: Color32 = Color32::from_rgb(255, 140, 26);
const EDGES: [&str; 4] = ["top", "bottom", "left", "right"];

/// The prefix's choices on this platform: what the file says, and what the window shows.
fn prefixes() -> [(&'static str, &'static str); 4] {
    if cfg!(target_os = "macos") {
        [
            ("cmd", "Cmd, Cmd"),
            ("ctrl", "Ctrl, Ctrl"),
            ("option", "Option, Option"),
            ("off", "Off"),
        ]
    } else {
        [
            ("ctrl", "Ctrl, Ctrl"),
            ("cmd", "Super, Super"),
            ("option", "Alt, Alt"),
            ("off", "Off"),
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

struct Window {
    settings: Settings,
    huds: Vec<SavedHud>,
    /// Each HUD's edge as the window shows it, changed or not.
    edges: Vec<String>,
    said: String,
}

impl Window {
    fn new() -> Self {
        let mut settings = paths::read_settings();
        settings.requests.clear();
        let huds = std::fs::read_to_string(paths::store())
            .map(|t| store::read(&t))
            .unwrap_or_default();
        let edges = huds.iter().map(|h| h.edge.clone()).collect();
        Self {
            settings,
            huds,
            edges,
            said: String::new(),
        }
    }

    fn save(&mut self) {
        let mut s = self.settings.clone();
        s.requests = self
            .huds
            .iter()
            .zip(&self.edges)
            .filter(|(h, e)| h.edge != **e)
            .map(|(h, e)| Request::Edge {
                id: h.id.clone(),
                edge: e.clone(),
            })
            .collect();
        if let Err(e) = paths::write_settings(&s) {
            self.said = format!("Not saved: {e}");
            return;
        }
        for (h, e) in self.huds.iter_mut().zip(&self.edges) {
            h.edge = e.clone();
        }
        let told = std::fs::read_to_string(paths::pid())
            .ok()
            .and_then(|p| p.trim().parse::<i32>().ok())
            .filter(|pid| is_hudkata(*pid))
            // SAFETY: a signal to the running HudKata, checked to be one.
            .is_some_and(|pid| unsafe { libc::kill(pid, libc::SIGHUP) } == 0);
        self.said = if told {
            "Saved. HudKata has them.".into()
        } else {
            "Saved. HudKata isn't running: it takes them when it starts.".into()
        };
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
        egui::CentralPanel::default().show(root, |ui| {
            ui.heading(RichText::new("HudKata").color(ORANGE).strong());
            ui.add_space(8.0);
            ui.label(RichText::new("The prefix").strong());
            let current = self
                .settings
                .prefix
                .clone()
                .unwrap_or_else(|| default_prefix().into());
            ui.horizontal(|ui| {
                for (key, name) in prefixes() {
                    if ui.radio(current == key, name).clicked() {
                        self.settings.prefix = Some(key.into());
                    }
                }
            });
            ui.label(
                RichText::new("Tap it twice, then a HUD's id, to slide its window in or out.")
                    .weak(),
            );
            if !cfg!(target_os = "macos") {
                ui.add_space(8.0);
                ui.checkbox(&mut self.settings.start_at_login, "Start HudKata at login");
            }
            ui.add_space(12.0);
            ui.label(RichText::new("HUDs").strong());
            if self.huds.is_empty() {
                ui.label(
                    RichText::new("None yet: focus a window, then the prefix and an arrow.").weak(),
                );
            }
            egui::Grid::new("huds")
                .num_columns(3)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    for (i, h) in self.huds.iter().enumerate() {
                        let id =
                            h.id.chars()
                                .next()
                                .and_then(hudkata_core::id::HudId::from_char);
                        let color = id
                            .map(|id| id.color())
                            .map(|c| Color32::from_rgb(c.r, c.g, c.b));
                        ui.label(RichText::new(&h.id).strong().color(color.unwrap_or(ORANGE)));
                        ui.label(&h.title);
                        egui::ComboBox::from_id_salt(("edge", i))
                            .selected_text(&self.edges[i])
                            .show_ui(ui, |ui| {
                                for e in EDGES {
                                    ui.selectable_value(&mut self.edges[i], e.to_string(), e);
                                }
                            });
                        ui.end_row();
                    }
                });
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                if ui.button(RichText::new("Save").strong()).clicked() {
                    self.save();
                }
                if ui.button("Close").clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                ui.label(RichText::new(&self.said).weak());
            });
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
            .with_inner_size([520.0, 420.0]),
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
