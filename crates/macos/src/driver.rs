//! The core's driver on macOS (A2): the [`Driver`] trait over the pieces of this crate.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use hudkata_core::driver::{
    Cover, DockSeen, Driver, Event, FrameView, FullScreen, LayerRef, MenuEntry, OverFullScreen,
    PickerView, PictureRef, Pid, PressTarget, RolodexView, SectorView, Start, Timer, Window,
    WindowRef,
};
use hudkata_core::geometry::Rect;
use hudkata_core::id::HudId;
use hudkata_core::places::Display;
use hudkata_core::slide::{Direction, Edge, Way};
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSEvent, NSRunningApplication, NSWorkspace,
    NSWorkspaceOpenConfiguration,
};
use objc2_core_graphics::{CGEventSource, CGEventSourceStateID, CGMouseButton};
use objc2_foundation::NSString;

use crate::cg::{self, Listed};
use crate::dispatch::post;
use crate::framing::Frames;
use crate::hudwindow::HudWindow;
use crate::log::Log;
use crate::notice::Notice;
use crate::overlay::Overlay;
use crate::pickerui::Picker;
use crate::rolodexui::{CardLook, Rolodex};
use crate::still::{self, Image};
use crate::{ax, displays, menus, timers, windows};

/// The ways a HUD slides on macOS (R5.1): a still alone. No edge lets a window go past it, so the
/// window itself can't slide (A2.2), and a window out of sight can't be captured, so there is
/// nothing live to show (A2.4).
pub const WAYS: &[Way] = &[Way::Still];

/// Writes `text` to `path` whole and to the disk: to a file beside it, synced, then renamed over it,
/// so a crash or a power loss leaves the old file or the new one, never part of one (R2.7).
fn write_whole(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write as _;
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let tmp = path.with_extension("json.new");
    let mut file = std::fs::File::create(&tmp)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    std::fs::rename(&tmp, path)?;
    // The rename itself to the disk too, where the system lets a folder be synced.
    if let Ok(d) = std::fs::File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}

/// The system's own processes whose windows lie over a display at a raised level and are no app's:
/// the Dock draws itself in one display-sized window at its level (A2.10).
const SYSTEM: [&str; 6] = [
    "Dock",
    "Window Server",
    "WindowManager",
    "Control Center",
    "Notification Center",
    "SystemUIServer",
];

/// How long a HUD's Space is waited for, once asked for (R6.4).
const SPACE_WAIT: f64 = 1.5;

/// The driver.
pub struct MacDriver {
    mtm: MainThreadMarker,
    start: Instant,
    store: PathBuf,
    /// The windows out of sight, written down (R2.7).
    out_of_sight: PathBuf,
    numbers: HashMap<WindowRef, u32>,
    pictures: HashMap<u64, Image>,
    /// Each picture's pixels a point, as it was taken.
    scales: HashMap<u64, f64>,
    next_picture: u64,
    /// Each HUD's overlay, by its layer, kept while it lasts: so several move at once (R4.10).
    overlays: HashMap<LayerRef, Overlay>,
    hud_window: HudWindow,
    picker: Picker,
    rolodex: Rolodex,
    frames: Frames,
    notice: Notice,
    /// The Settings window's process, while it runs (R7.2): one at a time.
    settings: Option<std::process::Child>,
    /// What the manager notes, kept.
    log: Log,
}

impl MacDriver {
    /// The driver, its settings file at `store`, the windows it has out of sight written down in
    /// `out_of_sight` (R2.7), what the manager notes printed, and appended to the diagnostic log at
    /// `log` while `logging` (R1.4).
    pub fn new(
        mtm: MainThreadMarker,
        store: PathBuf,
        out_of_sight: PathBuf,
        log: PathBuf,
        logging: bool,
    ) -> Self {
        Self {
            mtm,
            start: Instant::now(),
            store,
            out_of_sight,
            log: Log::new(log, logging),
            numbers: HashMap::new(),
            pictures: HashMap::new(),
            scales: HashMap::new(),
            next_picture: 0,
            overlays: HashMap::new(),
            hud_window: HudWindow::new(mtm),
            picker: Picker::new(mtm),
            rolodex: Rolodex::new(mtm),
            frames: Frames::default(),
            notice: Notice::new(mtm),
            settings: None,
        }
    }

    /// The diagnostic log turned on or off, as the settings say (R1.4, R7.2).
    pub fn set_logging(&mut self, on: bool) {
        self.log.set_on(on);
    }

    fn running(app: Pid) -> Option<objc2::rc::Retained<NSRunningApplication>> {
        NSRunningApplication::runningApplicationWithProcessIdentifier(app)
    }

    /// HudKata's hold on the keyboard let go, as the focus goes to another app: every hand-back of
    /// the focus activates that app (R10.6, R10.5, R4.10). A panel of HudKata's left key keeps the
    /// keys from the app activated, though that app is in front: AppKit makes another panel key as
    /// one is ordered out (the id picker closing on Enter, say), and activating an app already in
    /// front doesn't end it (in the Intel VM, Dec 25, it held the keyboard 107 seconds, until HUD
    /// mode next closed). Not while HUD mode, the id picker or the rolodex is open: each holds the
    /// keyboard while it is (R10.2, R10.6, R10.7).
    fn resign_keyboard(&self) {
        if self.hud_window.is_open() || self.picker.is_open() || self.rolodex.is_open() {
            return;
        }
        if let Some(w) = NSApplication::sharedApplication(self.mtm).keyWindow() {
            w.resignKeyWindow();
        }
    }

    /// `w`'s entry in the window server's list of windows on the screen: by the number it had, or, if
    /// that one isn't there (an app may show another for it), by its frame.
    fn listed(&self, w: WindowRef) -> Option<Listed> {
        let win = windows::window(w)?;
        let list = cg::on_screen();
        if let Some(n) = self.numbers.get(&w)
            && let Some(l) = list.iter().find(|l| l.number == *n && l.owner == win.app)
        {
            return Some(l.clone());
        }
        list.into_iter()
            .find(|l| l.owner == win.app && l.layer == 0 && cg::near(l.frame, win.frame, 2.0))
    }

    fn on_screen_now(number: u32) -> Option<Listed> {
        cg::on_screen().into_iter().find(|l| l.number == number)
    }
}

impl Driver for MacDriver {
    fn now(&self) -> Duration {
        self.start.elapsed()
    }
    fn log(&mut self, text: &str) {
        println!("{text}");
        self.log.line(text);
    }
    fn after(&mut self, delay: Duration, timer: Timer) {
        timers::after(delay.as_secs_f64(), move || {
            post(Event::Timer(timer.clone()))
        });
    }
    fn pump(&mut self, seconds: f64) {
        ax::run_until(seconds, || false);
    }

    fn displays(&self) -> Vec<Display> {
        displays::displays(self.mtm)
    }
    fn dock(&self) -> DockSeen {
        displays::dock(self.mtm)
    }

    fn our_app(&self) -> Pid {
        std::process::id() as Pid
    }
    fn keyboard_app(&self) -> Option<Pid> {
        windows::keyboard_app()
    }
    fn frontmost_app(&self) -> Option<Pid> {
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .map(|a| a.processIdentifier())
    }
    fn activate(&mut self, app: Pid) {
        self.resign_keyboard();
        if let Some(a) = Self::running(app) {
            a.activateWithOptions(NSApplicationActivationOptions::empty());
        }
    }
    fn app_hidden(&self, app: Pid) -> bool {
        windows::app_hidden(app)
    }
    fn hides_apps(&self) -> bool {
        true
    }
    fn parking_spot(&self, displays: &[Display]) -> (f64, f64) {
        hudkata_core::places::parking_corner(displays)
    }
    fn set_listed(&mut self, _w: WindowRef, _listed: bool) {}
    /// macOS can't withdraw another app's window (R5.2): a parked one is kept in its corner, under
    /// the HUD window, and never withdrawn.
    fn can_withdraw(&self) -> bool {
        false
    }
    fn withdraw(&mut self, _w: WindowRef, _shown: Rect) -> bool {
        false
    }
    fn map_back(&mut self, _w: WindowRef, _frame: Rect) -> bool {
        false
    }
    fn parked_in_view(&self) -> Option<bool> {
        None
    }
    fn set_app_hidden(&mut self, app: Pid, hidden: bool) {
        if windows::app_hidden(app) == hidden {
            return;
        }
        windows::set_app_hidden(app, hidden);
        let end = Instant::now() + Duration::from_secs(2);
        while windows::app_hidden(app) != hidden && Instant::now() < end {
            ax::run_until(0.005, || false);
        }
    }
    fn app_name(&self, app: Pid) -> Option<String> {
        Self::running(app)?.localizedName().map(|s| s.to_string())
    }
    fn bundle(&self, app: Pid) -> Option<String> {
        Self::running(app)?
            .bundleIdentifier()
            .map(|s| s.to_string())
    }
    fn apps_with(&self, bundle: &str) -> Vec<Pid> {
        NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(bundle))
            .iter()
            .filter(|a| !a.isTerminated())
            .map(|a| a.processIdentifier())
            .collect()
    }
    fn start_app(&mut self, bundle: &str) -> bool {
        open_app(bundle)
    }
    fn reopen(&mut self, _app: Pid, bundle: &str, _taken: &[WindowRef]) {
        // Opened again by Launch Services, a running app is sent the reopen event, as a click on
        // its Dock icon sends it: it shows a window, making one if it has none. Which window is the
        // app's choice; the core parks first a HUD's window that its app hidden keeps out of sight,
        // as the app is shown.
        open_app(bundle);
    }
    fn started(&self, app: Pid) -> Option<f64> {
        // SAFETY: an all-zero proc_bsdinfo is valid, and the call fills it.
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
        // SAFETY: `info` is `size` bytes.
        let got = unsafe {
            libc::proc_pidinfo(app, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size)
        };
        (app > 0 && got == size)
            .then(|| info.pbi_start_tvsec as f64 + info.pbi_start_tvusec as f64 / 1e6)
    }
    fn boot(&self) -> String {
        // A process's start is the time of day the system noted as it started, which a change to the
        // clock after doesn't move: no boot to count from.
        String::new()
    }

    fn focused_window(&self, app: Pid) -> Option<WindowRef> {
        windows::focused_window(app)
    }
    fn windows(&self, app: Pid) -> Vec<WindowRef> {
        windows::windows(app)
    }
    fn windows_of(&self, app: Pid, _bundle: &str) -> Vec<WindowRef> {
        // An app's windows are all its bundle's.
        windows::windows(app)
    }
    fn window(&self, w: WindowRef) -> Option<Window> {
        windows::window(w)
    }
    fn number(&self, w: WindowRef) -> Option<u32> {
        let n = self.listed(w)?.number;
        Some(n)
    }
    fn cover(&self, display: &Display) -> Option<Cover> {
        // The display captured, or a window above HudKata's own level covering it, as a game or a
        // presentation may put up: nothing of HudKata's shows over it (A2.6).
        if displays::captured(self.mtm, display) {
            return Some(Cover::Above);
        }
        let ours = std::process::id() as Pid;
        let on = cg::on_screen();
        let above = on.iter().any(|l| {
            l.owner != ours
                && l.layer > crate::panels::top_level() as i64
                && l.alpha > 0.0
                && !SYSTEM.contains(&l.owner_name.as_str())
                && l.frame.outset(1.0).contains(display.frame)
        });
        if above {
            return Some(Cover::Above);
        }
        // The window server's front-most app window on the display, if its app says, through
        // Accessibility, that it has a window there in full screen, on a Space of its own (A2.6).
        let middle_on = |r: Rect| {
            let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
            let d = display.frame;
            x >= d.x && x < d.x + d.w && y >= d.y && y < d.y + d.h
        };
        on.into_iter()
            .find(|l| l.layer == 0 && l.owner != ours && l.alpha > 0.0 && middle_on(l.frame))
            .filter(|l| windows::full_screen_on(l.owner, display.frame))
            .map(|l| {
                Cover::FullScreen(FullScreen {
                    app: l.owner,
                    number: l.number,
                })
            })
    }
    fn over_full_screen(&self) -> OverFullScreen {
        // An app in full screen has a Space of its own, where no other app's window goes: a HUD
        // shows on its own Space, the user taken there (A2.6).
        OverFullScreen::ItsSpace
    }
    fn to_space_of(&mut self, w: WindowRef) -> bool {
        // Its window raised and its app activated, macOS goes to the window's Space; the user is
        // there once the window is on the screen (A2.6).
        let Some(app) = windows::window(w).map(|win| win.app) else {
            return false;
        };
        windows::raise(w);
        self.activate(app);
        let mut there = self.listed(w).is_some();
        if !there {
            ax::run_until(SPACE_WAIT, || self.listed(w).is_some());
            there = self.listed(w).is_some();
        }
        there
    }
    fn window_numbered(&self, app: Pid, number: u32) -> Option<WindowRef> {
        let listed = cg::all()
            .into_iter()
            .find(|l| l.number == number && l.owner == app)?;
        windows::windows(app)
            .into_iter()
            .find(|w| windows::window(*w).is_some_and(|win| cg::near(win.frame, listed.frame, 4.0)))
    }
    fn front_to_back(&self, app: Pid) -> Vec<Rect> {
        cg::on_screen()
            .into_iter()
            .filter(|l| l.owner == app && l.layer == 0)
            .map(|l| l.frame)
            .collect()
    }
    fn set_position(&mut self, w: WindowRef, x: f64, y: f64) {
        if let Some(l) = self.listed(w) {
            self.numbers.insert(w, l.number);
        }
        windows::set_position(w, x, y);
    }
    fn set_size(&mut self, w: WindowRef, width: f64, height: f64) {
        windows::set_size(w, width, height);
    }
    fn set_minimized(&mut self, w: WindowRef, minimized: bool) {
        windows::set_minimized(w, minimized);
    }
    fn raise(&mut self, w: WindowRef) {
        windows::raise(w);
    }
    fn watch(&mut self, w: WindowRef) {
        if let Some(l) = self.listed(w) {
            self.numbers.insert(w, l.number);
        }
        windows::watch(w);
    }
    fn unwatch(&mut self, w: WindowRef) {
        windows::unwatch(w);
        self.numbers.remove(&w);
    }
    fn mouse_at(&self) -> (f64, f64) {
        let p = NSEvent::mouseLocation();
        (p.x, displays::main_height(self.mtm) - p.y)
    }
    fn mouse_down(&self) -> bool {
        NSEvent::pressedMouseButtons() != 0
            || CGEventSource::button_state(
                CGEventSourceStateID::CombinedSessionState,
                CGMouseButton::Left,
            )
    }
    fn press_target(&self, at: (f64, f64), app: Pid, w: WindowRef) -> PressTarget {
        let ours = self.our_app();
        let own = self.numbers.get(&w).copied();
        for l in cg::on_screen() {
            if l.owner == ours
                || l.alpha <= 0.0
                || !l.frame.contains(Rect::new(at.0, at.1, 0.0, 0.0))
            {
                continue;
            }
            // A menu, the menu bar and the Dock are above the windows' level.
            if l.layer != 0 {
                return PressTarget::Keeps;
            }
            if l.owner == app {
                // Another of its app's windows, which Accessibility lists, as it doesn't a sheet.
                let other = Some(l.number) != own
                    && windows::windows(app).into_iter().any(|o| {
                        o != w
                            && windows::window(o)
                                .is_some_and(|win| cg::near(win.frame, l.frame, 4.0))
                    });
                return if other {
                    PressTarget::Other
                } else {
                    PressTarget::Keeps
                };
            }
            return PressTarget::Other;
        }
        PressTarget::Keeps
    }
    fn wait_on_screen(&mut self, w: WindowRef, on: bool, seconds: f64) -> f64 {
        let t0 = Instant::now();
        let number = self
            .numbers
            .get(&w)
            .copied()
            .or_else(|| self.listed(w).map(|l| l.number));
        let Some(number) = number else { return 0.0 };
        while t0.elapsed().as_secs_f64() < seconds {
            if Self::on_screen_now(number).is_some() == on {
                break;
            }
            ax::run_until(0.004, || false);
        }
        t0.elapsed().as_secs_f64() * 1000.0
    }
    fn wait_moved(
        &mut self,
        w: WindowRef,
        from: Option<(f64, f64)>,
        to: Option<(f64, f64)>,
    ) -> f64 {
        let t0 = Instant::now();
        let Some(number) = self.numbers.get(&w).copied() else {
            return 0.0;
        };
        while t0.elapsed() < Duration::from_secs(1) {
            if let Some(l) = Self::on_screen_now(number) {
                if let Some(f) = from
                    && ((l.frame.x - f.0).abs() > 0.5 || (l.frame.y - f.1).abs() > 0.5)
                {
                    break;
                }
                if let Some(t) = to
                    && (l.frame.x - t.0).abs() < 0.5
                    && (l.frame.y - t.1).abs() < 0.5
                {
                    break;
                }
            }
            ax::run_until(0.004, || false);
        }
        t0.elapsed().as_secs_f64() * 1000.0
    }

    fn ways(&self) -> &'static [Way] {
        WAYS
    }
    /// A still, whatever `way` asks: the one way there is (A2.2).
    fn picture(
        &mut self,
        w: WindowRef,
        frame: Rect,
        scale: f64,
        _way: Way,
    ) -> Option<(PictureRef, Rect)> {
        let app = windows::window(w)?.app;
        match still::still(app, frame, scale, Duration::from_secs(5)) {
            Ok(s) => {
                self.next_picture += 1;
                self.pictures.insert(self.next_picture, s.image);
                self.scales.insert(self.next_picture, scale);
                Some((PictureRef(self.next_picture), s.window))
            }
            Err(e) => {
                self.log(&format!("no picture: {e}"));
                None
            }
        }
    }
    fn picture_alone(&mut self, w: WindowRef, scale: f64) -> Option<PictureRef> {
        let number = self.numbers.get(&w).copied()?;
        match still::alone(number, scale, Duration::from_secs(1)) {
            Ok(image) => {
                self.next_picture += 1;
                self.pictures.insert(self.next_picture, image);
                self.scales.insert(self.next_picture, scale);
                Some(PictureRef(self.next_picture))
            }
            Err(e) => {
                self.log(&format!("no picture on another Space: {e}"));
                None
            }
        }
    }
    fn drop_picture(&mut self, p: PictureRef) {
        self.pictures.remove(&p.0);
        self.scales.remove(&p.0);
    }
    fn overlay_show(
        &mut self,
        layer: LayerRef,
        display: &Display,
        p: PictureRef,
        window_in: Rect,
        at: Rect,
        start: Start,
        shadow: bool,
        above: Option<WindowRef>,
    ) {
        let Some(image) = self.pictures.get(&p.0) else {
            return;
        };
        let image = image.0.clone();
        if !self.overlays.get(&layer).is_some_and(|o| o.is_for(display)) {
            if let Some(mut o) = self.overlays.remove(&layer) {
                o.hide();
            }
            self.overlays.insert(layer, Overlay::new(self.mtm, display));
        }
        let above = above.and_then(|w| {
            self.numbers
                .get(&w)
                .copied()
                .or_else(|| self.listed(w).map(|l| l.number))
        });
        if let Some(o) = self.overlays.get_mut(&layer) {
            o.show(&image, window_in, at, start, shadow, above);
        }
    }
    fn overlay_shadow(&mut self, layer: LayerRef, on: bool) {
        if let Some(o) = self.overlays.get_mut(&layer) {
            o.set_shadow(on);
        }
    }
    fn overlay_slide(
        &mut self,
        layer: LayerRef,
        to: Rect,
        beyond: Option<Edge>,
        direction: Direction,
        duration: Duration,
    ) {
        if let Some(o) = self.overlays.get_mut(&layer) {
            o.slide(to, beyond, direction, duration);
        }
    }
    fn overlay_fade(&mut self, layer: LayerRef, direction: Direction, duration: Duration) {
        if let Some(o) = self.overlays.get_mut(&layer) {
            o.fade(direction, duration);
        }
    }
    fn overlay_hide(&mut self, layer: LayerRef) {
        if let Some(o) = self.overlays.get_mut(&layer) {
            o.hide();
        }
    }

    fn place_hud_window(&mut self, spot: Rect, flush: bool) {
        self.hud_window.place(spot, flush);
    }
    fn open_mode(&mut self, sectors: Vec<SectorView>) {
        self.hud_window.open(sectors);
    }
    fn close_mode(&mut self) {
        self.hud_window.close();
    }
    fn hud_window_has_keyboard(&self) -> bool {
        self.hud_window.has_keyboard()
    }
    fn open_picker(&mut self, view: PickerView) {
        self.picker.open(&view);
    }
    fn close_picker(&mut self) {
        self.picker.close();
    }
    fn open_rolodex(&mut self, view: RolodexView) {
        let cards = view
            .cards
            .iter()
            .map(|c| {
                // The window alone, cut from its picture with its shadow, as the overlay does.
                let picture = c.picture.and_then(|(p, window_in)| {
                    let image = self.pictures.get(&p.0)?;
                    let s = self.scales.get(&p.0).copied().unwrap_or(1.0);
                    let cut = objc2_core_foundation::CGRect::new(
                        objc2_core_foundation::CGPoint::new(window_in.x * s, window_in.y * s),
                        objc2_core_foundation::CGSize::new(window_in.w * s, window_in.h * s),
                    );
                    let alone =
                        objc2_core_graphics::CGImage::with_image_in_rect(Some(&image.0), cut)
                            .unwrap_or_else(|| image.0.clone());
                    Some((alone, (window_in.w, window_in.h)))
                });
                let icon = if picture.is_none() {
                    crate::hudwindow::app_icon(c.app, c.bundle.as_deref())
                } else {
                    None
                };
                CardLook {
                    id: c.id,
                    picture,
                    icon,
                    pinned: c.pinned,
                }
            })
            .collect();
        self.rolodex
            .open(view.display.frame, view.display.scale, cards, view.selected);
    }
    fn roll_rolodex(&mut self, by: i32, animated: bool) {
        self.rolodex.roll(by, animated);
    }
    fn close_rolodex(&mut self) {
        self.rolodex.close();
    }
    fn show_frame(&mut self, view: FrameView) {
        let above = view.above.and_then(|w| {
            self.numbers
                .get(&w)
                .copied()
                .or_else(|| self.listed(w).map(|l| l.number))
        });
        self.frames.show(self.mtm, &view, above);
    }
    fn hide_frame(&mut self, id: HudId) {
        self.frames.hide(id);
    }
    fn notice(&mut self, text: &str, at: Rect) {
        self.notice.show(text, at);
    }
    fn menu(&mut self, entries: Vec<MenuEntry>) {
        // After the event that asked for it: a menu runs its own loop until it is chosen from.
        let mtm = self.mtm;
        timers::after(0.0, move || menus::pop_up(mtm, entries.clone()));
    }
    fn status_menu(&mut self, entries: Vec<MenuEntry>) {
        menus::status(self.mtm, entries);
    }

    fn save(&mut self, text: &str) {
        if let Some(dir) = self.store.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = self.store.with_extension("json.new");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, &self.store);
        }
    }
    fn load(&self) -> Option<String> {
        std::fs::read_to_string(&self.store).ok()
    }
    fn save_out_of_sight(&mut self, text: &str) -> Result<(), String> {
        write_whole(&self.out_of_sight, text).map_err(|e| e.to_string())
    }
    fn load_out_of_sight(&self) -> Option<String> {
        std::fs::read_to_string(&self.out_of_sight).ok()
    }
    fn open_settings(&mut self, focused: Option<HudId>) {
        // The one it opened, still running: brought to the front.
        if let Some(child) = self.settings.as_mut()
            && matches!(child.try_wait(), Ok(None))
        {
            if let Some(app) = Self::running(child.id() as Pid) {
                app.activateWithOptions(NSApplicationActivationOptions::ActivateAllWindows);
            }
            return;
        }
        // The Settings window: this program again, as `settings` (R7.2), on the focused HUD.
        self.settings = std::env::current_exe().ok().and_then(|me| {
            let mut c = std::process::Command::new(me);
            c.arg("settings");
            if let Some(id) = focused {
                c.args(["--hud", &id.to_string()]);
            }
            c.spawn().ok()
        });
    }
    fn set_solo(&mut self, key: Option<hudkata_core::prefix::Solo>) {
        crate::hotkey::take(key);
    }
    fn quit(&mut self) {
        NSApplication::sharedApplication(self.mtm).terminate(None);
    }
}

/// Opens the app with bundle id `bundle` through Launch Services (R2.4): started if it isn't
/// running, sent the reopen event if it is, and made the active app. Whether it was found.
fn open_app(bundle: &str) -> bool {
    let ws = NSWorkspace::sharedWorkspace();
    let Some(url) = ws.URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle)) else {
        return false;
    };
    let config = NSWorkspaceOpenConfiguration::configuration();
    config.setActivates(true);
    ws.openApplicationAtURL_configuration_completionHandler(&url, &config, None);
    true
}
