//! A fake driver (A1.2): apps and windows as records, a clock that moves only when told, and every
//! call written down, so the manager's tests run without a display.

use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

use crate::driver::{
    Driver, Event, FrameView, FullScreen, MenuEntry, PickerView, PictureRef, Pid, PressTarget,
    RolodexView, SectorView, Start, Timer, Window, WindowRef,
};
use crate::geometry::Rect;
use crate::id::HudId;
use crate::places::Display;
use crate::slide::{Direction, Edge};

/// HudKata's own process, in the fake.
pub const US: Pid = 1;

/// An app.
#[derive(Clone, Debug, Default)]
pub struct App {
    /// Its name.
    pub name: String,
    /// Its bundle id.
    pub bundle: String,
    /// Hidden.
    pub hidden: bool,
    /// When it started.
    pub started: f64,
    /// Its focused window.
    pub focused: Option<WindowRef>,
}

/// A window.
#[derive(Clone, Debug)]
pub struct Win {
    /// What it is.
    pub w: Window,
    /// Its number in the window server.
    pub number: u32,
    /// On the Space the user is on.
    pub here: bool,
    /// Gone.
    pub closed: bool,
    /// In full screen (R6.4): as its frame fills a display, the display has an app in full screen.
    pub full_screen: bool,
}

/// What holds the keyboard, as the Linux driver grabs it for HudKata's own windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holder {
    /// The HUD window, in HUD mode.
    Mode,
    /// The id picker.
    Picker,
    /// The rolodex.
    Rolodex,
    /// A popup menu, until [`Fake::menu_closed`].
    Menu,
}

/// The fake driver.
#[derive(Debug, Default)]
pub struct Fake {
    /// The clock.
    pub now: Duration,
    /// The displays, the main first.
    pub displays: Vec<Display>,
    /// The Dock.
    pub dock: Option<Rect>,
    /// The apps.
    pub apps: BTreeMap<Pid, App>,
    /// The windows, front to back.
    pub windows: Vec<(WindowRef, Win)>,
    /// The app with the keyboard.
    pub keyboard: Option<Pid>,
    /// The active app.
    pub frontmost: Option<Pid>,
    /// Timers asked for: when, and which.
    pub timers: Vec<(Duration, Timer)>,
    /// Every call that changes something, in words.
    pub calls: Vec<String>,
    /// Each slide's duration, in order: a reversal's too (R4.6).
    pub durations: Vec<Duration>,
    /// Each fade, which way and its duration, in order (R9.1).
    pub fades: Vec<(Direction, Duration)>,
    /// When the picture's slide or fade ends, while it runs.
    pub slide_end: Option<Duration>,
    /// Events the platform posts, each at a time: what comes while a slide runs (R4.6).
    pub posted: Vec<(Duration, Event)>,
    /// Events to post that long into the next slide to start, as it starts: a key's own stamp
    /// (`Flags`, `Solo`) counts from the slide's start too.
    pub into_slide: Vec<(Duration, Event)>,
    /// Events put back by a slide, to be handled after the event that slid ([`Fake::next_queued`]).
    pub queued: VecDeque<Event>,
    /// The picture never says it has arrived: a slide waited on goes on waiting.
    pub stuck: bool,
    /// What was logged.
    pub logs: Vec<String>,
    /// How many pictures to fail before one is had.
    pub fail_pictures: usize,
    /// Pictures held.
    pub pictures: Vec<PictureRef>,
    next_picture: u64,
    /// The overlay's picture, if it shows.
    pub overlay: Option<PictureRef>,
    /// HUD mode open, with these sectors.
    pub mode: Option<Vec<SectorView>>,
    /// The HUD window pressed: it has the keyboard.
    pub hud_window_key: bool,
    /// The id picker, if open.
    pub picker: Option<PickerView>,
    /// The rolodex, if open.
    pub rolodex: Option<RolodexView>,
    /// The rolls asked of the rolodex, each by how many cards, animated.
    pub rolls: Vec<i32>,
    /// The rolls asked of the rolodex at once, under reduced motion (R9.1).
    pub jumps: Vec<i32>,
    /// Where the mouse is.
    pub pointer: (f64, f64),
    /// What holds the keyboard: the last of HudKata's windows to take it, and, as one closes, what
    /// is still open, as the Linux driver gives it back; none, the apps have it.
    pub grab: Option<Holder>,
    /// The frames shown.
    pub frames: BTreeMap<HudId, FrameView>,
    /// The HUD window's spot.
    pub hud_window: Option<(Rect, bool)>,
    /// The notices shown.
    pub notices: Vec<String>,
    /// The last menu popped up.
    pub menu: Option<Vec<MenuEntry>>,
    /// The menu bar item's menu.
    pub status: Vec<MenuEntry>,
    /// The settings file.
    pub saved: Option<String>,
    /// How many times it was written.
    pub saves: usize,
    /// The boot that apps' starts count from.
    pub boot: String,
    /// The file of the windows out of sight (R2.7).
    pub away_file: Option<String>,
    /// Each time it was written, what it said, in order: each write is also a call, "out of sight
    /// written N", N its place here.
    pub away_writes: Vec<String>,
    /// Why the file of the windows out of sight can't be written; none, it can.
    pub away_fails: Option<String>,
    /// Quit.
    pub quit: bool,
    /// The mouse is down.
    pub mouse: bool,
    /// What a press lands on.
    pub press: Option<PressTarget>,
    /// Windows watched.
    pub watched: Vec<WindowRef>,
    /// Plays Linux rather than macOS: hides no apps, parks past every display, lists a window or
    /// not, and slides a HUD in over an app in full screen.
    pub plays_linux: bool,
    /// Windows left out of the taskbar, the pager and the switcher.
    pub unlisted: Vec<WindowRef>,
    /// The single-tap prefix's key, taken from the apps.
    pub solo: Option<crate::prefix::Solo>,
    /// Sizes as many apps do: no taller than fits on the display below where the window is.
    pub holds_to_display: bool,
    /// The apps that can be started, by bundle id: what each is once started.
    pub installed: BTreeMap<String, Installed>,
    /// The window each running app shows when asked for one, by its process.
    pub on_reopen: BTreeMap<Pid, (String, Rect)>,
    /// The apps started, by their processes.
    pub launched: Vec<Pid>,
    /// The app a window says it is, where that isn't its process's (a browser's web app's window).
    pub window_apps: BTreeMap<WindowRef, String>,
}

/// An app that can be started, in the fake.
#[derive(Clone, Debug, Default)]
pub struct Installed {
    /// Its process, once started.
    pub pid: Pid,
    /// Its name.
    pub name: String,
    /// The window it shows as it starts; none, it shows none until asked.
    pub window: Option<(String, Rect)>,
    /// The window it shows when asked for one.
    pub reopen: Option<(String, Rect)>,
}

impl Fake {
    /// A popup menu closed: the keyboard back to what is still open.
    pub fn menu_closed(&mut self) {
        self.grab = None;
        self.keyboard_back();
    }

    /// The keyboard back to what of HudKata's is still open, as the Linux driver gives it back: a
    /// menu keeps it; then the rolodex, the id picker, HUD mode; else the apps.
    fn keyboard_back(&mut self) {
        if self.grab == Some(Holder::Menu) {
            return;
        }
        self.grab = if self.rolodex.is_some() {
            Some(Holder::Rolodex)
        } else if self.picker.is_some() {
            Some(Holder::Picker)
        } else if self.mode.is_some() {
            Some(Holder::Mode)
        } else {
            None
        };
    }

    /// One display, 1440 × 900, with a 25-point menu bar.
    pub fn new() -> Self {
        let frame = Rect::new(0.0, 0.0, 1440.0, 900.0);
        let usable = Rect::new(0.0, 25.0, 1440.0, 875.0);
        Self {
            displays: vec![Display {
                key: "main".into(),
                name: "Built-in".into(),
                frame,
                usable,
                scale: 2.0,
            }],
            apps: BTreeMap::from([(
                US,
                App {
                    name: "HudKata".into(),
                    bundle: "us".into(),
                    ..App::default()
                },
            )]),
            ..Self::default()
        }
    }

    /// Adds an app.
    pub fn app(&mut self, pid: Pid, name: &str) {
        self.apps.insert(
            pid,
            App {
                name: name.into(),
                bundle: format!("com.example.{name}"),
                started: 100.0 + pid as f64,
                ..App::default()
            },
        );
    }

    /// Adds a window of `app` at `frame`, in front, and makes it its app's focused window.
    pub fn add_window(&mut self, app: Pid, title: &str, frame: Rect) -> WindowRef {
        let r = WindowRef(self.windows.len() as u64 + 100);
        let w = Window {
            app,
            frame,
            title: title.into(),
            document: None,
            minimized: false,
            secondary: false,
        };
        self.windows.insert(
            0,
            (
                r,
                Win {
                    w,
                    number: r.0 as u32 + 1000,
                    here: true,
                    closed: false,
                    full_screen: false,
                },
            ),
        );
        self.apps.get_mut(&app).expect("an app").focused = Some(r);
        r
    }

    /// Makes `app` the active one, with the keyboard, its window `w` focused.
    pub fn focus(&mut self, app: Pid, w: Option<WindowRef>) {
        self.frontmost = Some(app);
        self.keyboard = Some(app);
        if let Some(w) = w {
            self.apps.get_mut(&app).expect("an app").focused = Some(w);
        }
    }

    /// The window `w`.
    pub fn win(&self, w: WindowRef) -> &Win {
        &self
            .windows
            .iter()
            .find(|(r, _)| *r == w)
            .expect("a window")
            .1
    }

    /// The window `w`, to change.
    pub fn win_mut(&mut self, w: WindowRef) -> &mut Win {
        &mut self
            .windows
            .iter_mut()
            .find(|(r, _)| *r == w)
            .expect("a window")
            .1
    }

    /// Whether `w` is out of sight: its app hidden, or parked past the display.
    pub fn out_of_sight(&self, w: WindowRef) -> bool {
        let win = self.win(w);
        let hidden = self.apps.get(&win.w.app).is_some_and(|a| a.hidden);
        let main = self.displays[0].frame;
        hidden || win.w.frame.x >= main.x + main.w - 1.0
    }

    /// The timers due by now, earliest first, taken off the list.
    pub fn due(&mut self) -> Vec<Timer> {
        self.timers.sort_by_key(|(at, _)| *at);
        let n = self
            .timers
            .iter()
            .take_while(|(at, _)| *at <= self.now)
            .count();
        self.timers.drain(..n).map(|(_, t)| t).collect()
    }

    fn call(&mut self, s: String) {
        self.calls.push(s);
    }

    /// The picture's slide or fade started, or taken over, to end `duration` from now; the first of
    /// a run posts what [`Fake::into_slide`] holds, timed from its start.
    fn start_motion(&mut self, duration: Duration) {
        if self.slide_end.is_none() {
            let now = self.now;
            self.posted.extend(self.into_slide.drain(..).map(|(d, e)| {
                let e = match e {
                    Event::Flags(held, at) => Event::Flags(held, now + at),
                    Event::Solo(key, down, at) => Event::Solo(key, down, now + at),
                    e => e,
                };
                (now + d, e)
            }));
        }
        self.slide_end = Some(self.now + duration);
    }

    /// The next event a slide put back, as the platform hands it on once the one before is handled.
    pub fn next_queued(&mut self) -> Option<Event> {
        self.queued.pop_front()
    }
}

impl Driver for Fake {
    fn now(&self) -> Duration {
        self.now
    }
    fn log(&mut self, text: &str) {
        self.logs.push(text.into());
    }
    fn after(&mut self, delay: Duration, timer: Timer) {
        self.timers.push((self.now + delay, timer));
    }
    fn pump(&mut self, seconds: f64) {
        self.now += Duration::from_secs_f64(seconds);
    }
    fn displays(&self) -> Vec<Display> {
        self.displays.clone()
    }
    fn dock(&self) -> Option<Rect> {
        self.dock
    }
    fn our_app(&self) -> Pid {
        US
    }
    fn keyboard_app(&self) -> Option<Pid> {
        if self.mode.is_some()
            || self.picker.is_some()
            || self.rolodex.is_some()
            || self.hud_window_key
        {
            Some(US)
        } else {
            self.keyboard
        }
    }
    fn frontmost_app(&self) -> Option<Pid> {
        self.frontmost
    }
    fn activate(&mut self, app: Pid) {
        self.call(format!("activate {app}"));
        self.frontmost = Some(app);
        self.keyboard = Some(app);
    }
    fn app_hidden(&self, app: Pid) -> bool {
        self.apps.get(&app).is_some_and(|a| a.hidden)
    }
    fn hides_apps(&self) -> bool {
        !self.plays_linux
    }
    fn parking_spot(&self, displays: &[Display]) -> (f64, f64) {
        if self.plays_linux {
            let right = displays
                .iter()
                .map(|d| d.frame.x + d.frame.w)
                .fold(0.0, f64::max);
            (right + 100.0, 0.0)
        } else {
            crate::places::parking_corner(displays)
        }
    }
    fn set_listed(&mut self, w: WindowRef, listed: bool) {
        self.unlisted.retain(|u| *u != w);
        if !listed {
            self.unlisted.push(w);
        }
        self.call(format!("listed {} {listed}", w.0));
    }
    fn set_app_hidden(&mut self, app: Pid, hidden: bool) {
        if let Some(a) = self.apps.get_mut(&app)
            && a.hidden != hidden
        {
            a.hidden = hidden;
            self.call(format!("{} {app}", if hidden { "hide" } else { "show" }));
        }
    }
    fn app_name(&self, app: Pid) -> Option<String> {
        self.apps.get(&app).map(|a| a.name.clone())
    }
    fn bundle(&self, app: Pid) -> Option<String> {
        self.apps.get(&app).map(|a| a.bundle.clone())
    }
    fn apps_with(&self, bundle: &str) -> Vec<Pid> {
        self.apps
            .iter()
            .filter(|(_, a)| a.bundle == bundle)
            .map(|(p, _)| *p)
            .collect()
    }
    fn start_app(&mut self, bundle: &str) -> bool {
        self.call(format!("start {bundle}"));
        let Some(i) = self.installed.get(bundle).cloned() else {
            return false;
        };
        self.app(i.pid, &i.name);
        self.apps.get_mut(&i.pid).expect("just added").bundle = bundle.into();
        self.launched.push(i.pid);
        if let Some((title, frame)) = i.window {
            self.add_window(i.pid, &title, frame);
        }
        if let Some(w) = i.reopen {
            self.on_reopen.insert(i.pid, w);
        }
        true
    }
    fn reopen(&mut self, app: Pid, bundle: &str, taken: &[WindowRef]) {
        self.call(format!("reopen {app} {bundle}"));
        if self.plays_linux {
            // Its minimized window shown, one no HUD holds; else its entry run again, a start, but
            // not for a copy started that shows no window yet.
            if let Some(w) = self
                .windows(app)
                .into_iter()
                .find(|w| self.win(*w).w.minimized && !taken.contains(w))
            {
                return self.win_mut(w).w.minimized = false;
            }
            if self.launched.contains(&app) && self.windows(app).is_empty() {
                return;
            }
            self.call(format!("start {bundle}"));
        } else {
            // Activated, as the reopen event makes it, the app is shown.
            self.set_app_hidden(app, false);
        }
        if let Some((title, frame)) = self.on_reopen.remove(&app) {
            self.add_window(app, &title, frame);
        }
    }
    fn started(&self, app: Pid) -> Option<f64> {
        self.apps.get(&app).map(|a| a.started)
    }
    fn boot(&self) -> String {
        self.boot.clone()
    }
    fn focused_window(&self, app: Pid) -> Option<WindowRef> {
        self.apps
            .get(&app)
            .and_then(|a| a.focused)
            .filter(|w| self.window(*w).is_some())
    }
    fn windows(&self, app: Pid) -> Vec<WindowRef> {
        self.windows
            .iter()
            .filter(|(_, w)| w.w.app == app && w.here && !w.closed)
            .map(|(r, _)| *r)
            .collect()
    }
    fn windows_of(&self, app: Pid, bundle: &str) -> Vec<WindowRef> {
        self.windows(app)
            .into_iter()
            .filter(|w| self.window_apps.get(w).is_none_or(|a| a == bundle))
            .collect()
    }
    fn window(&self, w: WindowRef) -> Option<Window> {
        self.windows
            .iter()
            .find(|(r, x)| *r == w && !x.closed)
            .map(|(_, x)| x.w.clone())
    }
    fn number(&self, w: WindowRef) -> Option<u32> {
        let (_, win) = self.windows.iter().find(|(r, x)| *r == w && !x.closed)?;
        let hidden = self.app_hidden(win.w.app);
        (win.here && !hidden && !win.w.minimized).then_some(win.number)
    }
    fn full_screen(&self, display: &Display) -> Option<FullScreen> {
        self.windows
            .iter()
            .map(|(_, x)| x)
            .find(|x| {
                x.full_screen
                    && x.w.app != US
                    && !x.closed
                    && x.here
                    && !x.w.minimized
                    && !self.app_hidden(x.w.app)
                    && crate::places::fills(display, x.w.frame)
            })
            .map(|x| FullScreen {
                app: x.w.app,
                number: x.number,
            })
    }
    fn slides_over_full_screen(&self) -> bool {
        self.plays_linux
    }
    fn window_numbered(&self, app: Pid, number: u32) -> Option<WindowRef> {
        self.windows
            .iter()
            .find(|(_, x)| x.w.app == app && x.number == number && !x.closed)
            .map(|(r, _)| *r)
    }
    fn front_to_back(&self, app: Pid) -> Vec<Rect> {
        self.windows
            .iter()
            .filter(|(r, x)| x.w.app == app && self.number(*r).is_some())
            .map(|(_, x)| x.w.frame)
            .collect()
    }
    fn set_position(&mut self, w: WindowRef, x: f64, y: f64) {
        self.call(format!("move {} to {x},{y}", w.0));
        let win = self.win_mut(w);
        win.w.frame.x = x;
        win.w.frame.y = y;
    }
    fn set_size(&mut self, w: WindowRef, width: f64, height: f64) {
        self.call(format!("size {} to {width}x{height}", w.0));
        let bottom = self.displays.first().map(|d| d.frame.y + d.frame.h);
        let holds = self.holds_to_display;
        let win = self.win_mut(w);
        win.w.frame.w = width;
        win.w.frame.h = match bottom {
            Some(b) if holds => height.min(b - win.w.frame.y),
            _ => height,
        };
    }
    fn set_minimized(&mut self, w: WindowRef, minimized: bool) {
        self.win_mut(w).w.minimized = minimized;
    }
    fn raise(&mut self, w: WindowRef) {
        self.call(format!("raise {}", w.0));
        let app = self.win(w).w.app;
        self.apps.get_mut(&app).expect("an app").focused = Some(w);
        let at = self
            .windows
            .iter()
            .position(|(r, _)| *r == w)
            .expect("a window");
        let it = self.windows.remove(at);
        self.windows.insert(0, it);
    }
    fn watch(&mut self, w: WindowRef) {
        self.watched.push(w);
    }
    fn unwatch(&mut self, w: WindowRef) {
        self.watched.retain(|x| *x != w);
    }
    fn mouse_down(&self) -> bool {
        self.mouse
    }
    fn mouse_at(&self) -> (f64, f64) {
        self.pointer
    }
    fn press_target(&self, _at: (f64, f64), _app: Pid, _w: WindowRef) -> PressTarget {
        self.press.unwrap_or(PressTarget::Other)
    }
    fn wait_on_screen(&mut self, w: WindowRef, on: bool, _seconds: f64) -> f64 {
        self.call(format!("wait {} on screen {on}", w.0));
        0.0
    }
    fn wait_moved(
        &mut self,
        _w: WindowRef,
        _from: Option<(f64, f64)>,
        _to: Option<(f64, f64)>,
    ) -> f64 {
        0.0
    }
    fn picture(&mut self, w: WindowRef, frame: Rect, _scale: f64) -> Option<(PictureRef, Rect)> {
        self.number(w)?;
        if self.fail_pictures > 0 {
            self.fail_pictures -= 1;
            return None;
        }
        self.next_picture += 1;
        let p = PictureRef(self.next_picture);
        self.pictures.push(p);
        Some((p, Rect::new(60.0, 60.0, frame.w, frame.h)))
    }
    fn picture_alone(&mut self, w: WindowRef, _scale: f64) -> Option<PictureRef> {
        let frame = Driver::window(self, w)?.frame;
        self.picture(w, frame, 1.0).map(|(p, _)| p)
    }
    fn drop_picture(&mut self, p: PictureRef) {
        self.pictures.retain(|x| *x != p);
    }
    fn overlay_show(
        &mut self,
        _display: &Display,
        p: PictureRef,
        _window_in: Rect,
        at: Rect,
        start: Start,
        shadow: bool,
        _above: Option<WindowRef>,
    ) {
        self.call(format!(
            "overlay {} at {at:?} {start:?} shadow {shadow}",
            p.0
        ));
        self.overlay = Some(p);
    }
    fn overlay_shadow(&mut self, on: bool) {
        self.call(format!("shadow {on}"));
    }
    fn overlay_slide(
        &mut self,
        to: Rect,
        beyond: Option<Edge>,
        direction: Direction,
        duration: Duration,
    ) {
        self.call(format!("slide {direction:?} to {to:?} beyond {beyond:?}"));
        self.durations.push(duration);
        self.start_motion(duration);
    }
    fn overlay_wait(&mut self, max: Duration) -> bool {
        let Some(end) = self.slide_end else {
            return false;
        };
        if self.stuck {
            self.now += max;
            return true;
        }
        // On to the slide's end, or the next event posted before it, no further than `max`.
        let next = self
            .posted
            .iter()
            .map(|(at, _)| *at)
            .filter(|at| *at > self.now)
            .min()
            .unwrap_or(end);
        self.now = self.now.max((self.now + max).min(end).min(next));
        if self.now >= end {
            self.slide_end = None;
        }
        self.slide_end.is_some()
    }
    fn take_posted(&mut self) -> Vec<Event> {
        self.posted.sort_by_key(|(at, _)| *at);
        let n = self
            .posted
            .iter()
            .take_while(|(at, _)| *at <= self.now)
            .count();
        self.posted.drain(..n).map(|(_, e)| e).collect()
    }
    fn put_back(&mut self, events: Vec<Event>) {
        for e in events.into_iter().rev() {
            self.queued.push_front(e);
        }
    }
    fn overlay_fade(&mut self, direction: Direction, duration: Duration) {
        self.call(format!("fade {direction:?}"));
        self.fades.push((direction, duration));
        self.start_motion(duration);
    }
    fn overlay_hide(&mut self) {
        self.overlay = None;
        self.slide_end = None;
    }
    fn place_hud_window(&mut self, spot: Rect, flush: bool) {
        self.hud_window = Some((spot, flush));
    }
    fn open_mode(&mut self, sectors: Vec<SectorView>) {
        self.mode = Some(sectors);
        self.grab = Some(Holder::Mode);
    }
    fn close_mode(&mut self) {
        self.mode = None;
        self.hud_window_key = false;
        self.keyboard_back();
    }
    fn hud_window_has_keyboard(&self) -> bool {
        self.mode.is_some() || self.hud_window_key
    }
    fn open_picker(&mut self, view: PickerView) {
        self.picker = Some(view);
        self.grab = Some(Holder::Picker);
    }
    fn close_picker(&mut self) {
        self.picker = None;
        self.keyboard_back();
    }
    fn open_rolodex(&mut self, view: RolodexView) {
        self.rolls.clear();
        self.jumps.clear();
        self.rolodex = Some(view);
        self.grab = Some(Holder::Rolodex);
    }
    fn roll_rolodex(&mut self, by: i32, animated: bool) {
        if animated {
            self.rolls.push(by);
        } else {
            self.jumps.push(by);
        }
    }
    fn close_rolodex(&mut self) {
        self.rolodex = None;
        self.keyboard_back();
    }
    fn show_frame(&mut self, view: FrameView) {
        self.frames.insert(view.id, view);
    }
    fn hide_frame(&mut self, id: HudId) {
        self.frames.remove(&id);
    }
    fn notice(&mut self, text: &str, _at: Rect) {
        self.notices.push(text.into());
    }
    fn menu(&mut self, entries: Vec<MenuEntry>) {
        self.menu = Some(entries);
        self.grab = Some(Holder::Menu);
    }
    fn status_menu(&mut self, entries: Vec<MenuEntry>) {
        self.status = entries;
    }
    fn save(&mut self, text: &str) {
        self.saved = Some(text.into());
        self.saves += 1;
    }
    fn load(&self) -> Option<String> {
        self.saved.clone()
    }
    fn save_out_of_sight(&mut self, text: &str) -> Result<(), String> {
        if let Some(why) = self.away_fails.clone() {
            self.call("out of sight not written".into());
            return Err(why);
        }
        self.call(format!("out of sight written {}", self.away_writes.len()));
        self.away_writes.push(text.into());
        self.away_file = Some(text.into());
        Ok(())
    }
    fn load_out_of_sight(&self) -> Option<String> {
        self.away_file.clone()
    }
    fn open_settings(&mut self, focused: Option<HudId>) {
        self.call(match focused {
            Some(id) => format!("settings on HUD {id}"),
            None => "settings".into(),
        });
    }
    fn set_solo(&mut self, key: Option<crate::prefix::Solo>) {
        self.solo = key;
    }
    fn quit(&mut self) {
        self.quit = true;
    }
}
