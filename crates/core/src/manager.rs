//! HudKata's HUDs and HUD mode, on any platform, through its [`Driver`]: binding a window (R2.2),
//! sliding it out and in (R3.2, R4, R5), keeping it docked (R2.6), the focus (R3.3, R4.7), HUD mode
//! (R10), the id picker (R10.6), the menus (R7.1, R10.3), displays (R4.1, R6), the HUDs kept across a
//! restart (R1.4, R2.3, R2.8), a window that has gone and launchers, which start their app (R2.4),
//! the windows out of sight written down, and brought back after a crash (R2.7), quitting (R7.3),
//! and reduced motion (R9.1).
//!
//! The manager is handed one [`Event`] at a time. A call to the driver that waits (a window going) lets
//! the platform run meanwhile; what happens then reaches the manager after, as events of their own. A
//! slide runs in a loop of the manager's, which hands on at once what the user does that a slide
//! allows (the prefix, HUD mode, the rolodex, and the sliding HUD's id, which reverses it, R4.6), and
//! leaves the rest for after it, in order.

use std::time::Duration;

use crate::driver::{
    CardView, Choice, Driver, Event, FrameView, FullScreen, Key, KeyPress, MenuEntry, PickerView,
    PictureRef, Pid, PressTarget, RolodexView, SectorView, Start, Timer, WindowRef,
};
use crate::fingerprint::{self, Candidate, Fingerprint, Score};
use crate::geometry::Rect;
use crate::id::HudId;
use crate::places::{self, Display, HUD_WINDOW};
use crate::prefix::{Modifier, Modifiers, Prefix, PrefixKey};
use crate::rings;
use crate::rolodex::Deck;
use crate::slide::{Direction, Edge, FADE, Slide, SlideDuration};
use crate::store::{self, OutOfSight, SavedHud};
use crate::toggle::{State, Toggle, toggle};

/// A focus change settles in a quarter second (R4.7).
pub const SETTLE: Duration = Duration::from_millis(250);
/// After a slide in or a change of Space, the focus moving doesn't count for this long (R4.7).
pub const EARLY: Duration = Duration::from_millis(600);
/// A moved window is put back once it has been still this long (R2.6, R5.2).
pub const STILL: Duration = Duration::from_millis(400);
/// How often a moved window is looked at, until it is still.
pub const POLL: Duration = Duration::from_millis(50);
/// HUD mode closes this long after its last key (R10.5).
pub const MODE_PAUSE: Duration = Duration::from_secs(5);
/// How often which app has the keyboard is looked at, while a HUD is shown (R4.7).
pub const KEYBOARD: Duration = Duration::from_millis(250);
/// How often the HUDs are written, if they changed (R1.4), and the Dock looked at (R10.1).
pub const EVERY: Duration = Duration::from_secs(3);
/// How long a HUD's window is waited for once its app was started or asked for one (R2.4).
pub const LAUNCH_WAIT: Duration = Duration::from_secs(10);
/// How often a window is looked for meanwhile.
pub const LAUNCH_POLL: Duration = Duration::from_millis(200);
/// How long an app HudKata started may run showing no window before it is asked for one (R2.4).
pub const ASK_AFTER: Duration = Duration::from_secs(3);
/// How often a slide looks at what was posted while it runs (R4.6).
pub const SLIDE_LOOK: Duration = Duration::from_millis(10);
/// How long past its end a slide is waited for, at most, should the picture never say it arrived.
const SLIDE_GRACE: Duration = Duration::from_secs(1);

/// How a HUD's window is out of sight (R5.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Away {
    /// Its app hidden: its only window.
    AppHidden,
    /// Parked in the corner past the right-most display.
    Parked,
}

/// A HUD's window being waited for, its app started or asked for one (R2.4).
#[derive(Clone, Copy, Debug)]
struct Launching {
    /// Which wait it is, so a look left over from an earlier one does nothing.
    generation: u64,
    /// When HudKata last did something for a window: started the app, or asked it for one.
    since: Duration,
    /// Whether the app was asked for a window.
    asked: bool,
    /// When the app was first seen running, showing no window.
    running_since: Option<Duration>,
}

/// One HUD.
#[derive(Debug)]
pub struct Hud {
    /// Its id.
    pub id: HudId,
    /// Its edge.
    pub edge: Edge,
    /// Its display's key (R4.1).
    pub display: String,
    /// Pinned (R4.9).
    pub pinned: bool,
    /// How long its slide takes (R4.3): zero, it shows and hides at once.
    pub duration: SlideDuration,
    /// Whether it slides out when the focus leaves its window (R4.7).
    pub slide_out: bool,
    /// Whether its id starts its app when the app isn't running (R2.4).
    pub start_app: bool,
    launching: Option<Launching>,
    /// Its title pattern (R2.3): learned from the titles its window shows, or set by hand; none until
    /// its window's title is seen.
    pub pattern: Option<String>,
    /// Whether the pattern was set by hand: it is then no longer learned over.
    pub pattern_set: bool,
    /// Its window, while it lives.
    pub window: Option<WindowRef>,
    /// Its window's app.
    pub app: Pid,
    /// Its window's frame as it shows, docked.
    pub frame: Rect,
    /// Whether its window shows.
    pub shown: bool,
    /// How it is out of sight.
    pub away: Away,
    picture: Option<(PictureRef, Rect)>,
    number: u32,
    /// The window's frame before it was bound (R2.2).
    pub original: Option<Rect>,
    saved: Option<SavedHud>,
    parked_at: Option<Rect>,
    hide_when_free: Option<Pid>,
    hidden_while_parked: bool,
    last_slide_end: Duration,
    dragged_from: Option<(f64, f64)>,
    /// The tab's drag so far, while it is dragged.
    drag: Option<(f64, f64)>,
    redock_pending: bool,
    repark_pending: bool,
    last_change: Duration,
    change_was_move: bool,
    size_before: (f64, f64),
    /// The window that had the focus as it last slid in (R3.3).
    focus_before: Option<WindowRef>,
    settle: u64,
    keyboard_had: Option<Pid>,
    frame_lowered: Option<bool>,
    /// The app in full screen its display had as it last slid in, that it slid in over (R6.4).
    over_full_screen: Option<Pid>,
}

impl Hud {
    fn new(id: HudId, edge: Edge, display: String) -> Self {
        Self {
            id,
            edge,
            display,
            pinned: false,
            duration: SlideDuration::default(),
            slide_out: true,
            start_app: false,
            launching: None,
            pattern: None,
            pattern_set: false,
            window: None,
            app: 0,
            frame: Rect::new(0.0, 0.0, 0.0, 0.0),
            shown: false,
            away: Away::AppHidden,
            picture: None,
            number: 0,
            original: None,
            saved: None,
            parked_at: None,
            hide_when_free: None,
            hidden_while_parked: false,
            last_slide_end: Duration::ZERO,
            dragged_from: None,
            drag: None,
            redock_pending: false,
            repark_pending: false,
            last_change: Duration::ZERO,
            change_was_move: false,
            size_before: (0.0, 0.0),
            focus_before: None,
            settle: 0,
            keyboard_had: None,
            frame_lowered: None,
            over_full_screen: None,
        }
    }

    /// Whether its frame shows, and lowered (just above its window) or not.
    pub fn frame_shown(&self) -> Option<bool> {
        self.frame_lowered
    }

    /// Whether its window is being waited for, its app started or asked for one (R2.4).
    pub fn launching(&self) -> bool {
        self.launching.is_some()
    }

    /// The app in full screen it shows over (R6.4): one filled its display as it slid in.
    pub fn over_full_screen(&self) -> Option<Pid> {
        self.over_full_screen.filter(|_| self.shown)
    }

    /// Its app, as kept: its bundle id on macOS; on Linux a `WM_CLASS` or a desktop entry's id.
    pub fn bundle(&self) -> Option<&str> {
        self.saved.as_ref().and_then(|s| s.bundle_id.as_deref())
    }
}

/// A slide under way (R4.6): the HUD's, its clock, which a press of its id reverses, and the frame
/// it slides to, or from, past its edge; or, under reduced motion, a fade where it is (R9.1).
#[derive(Clone, Copy, Debug)]
struct Sliding {
    id: HudId,
    slide: Slide,
    shown: Rect,
    edge: Edge,
    duration: SlideDuration,
    /// A fade where it is, under reduced motion (R9.1), rather than a slide.
    fade: bool,
}

/// The rolodex, while it's open (R10.7): its deck, and the pictures taken for it of HUDs in view,
/// dropped as it closes (R8.4).
struct Rolodex {
    deck: Deck,
    fresh: Vec<PictureRef>,
}

/// HudKata's HUDs and HUD mode.
pub struct Manager<D: Driver> {
    driver: D,
    huds: Vec<Hud>,
    /// The prefix, if it isn't turned off (R3.6, R7.2).
    prefix: Option<Prefix>,
    mode_open: bool,
    mode_gen: u64,
    /// HUD mode waits, not closing by itself: opened by a click, or the mouse on its rings (R10.5).
    mode_waits: bool,
    hovered: Option<HudId>,
    remembered: Option<(Pid, WindowRef)>,
    picking: Option<HudId>,
    picker_gen: u64,
    picker_at: Option<(f64, f64)>,
    rolodex: Option<Rolodex>,
    /// The slide under way, while one is (R4.6).
    sliding: Option<Sliding>,
    last_saved: Option<String>,
    /// The windows out of sight, each with how to bring it back, as written down (R2.7).
    away: Vec<(WindowRef, OutOfSight)>,
    loading: bool,
    spot: Option<(Rect, bool)>,
    keyboard_watch: bool,
    launch_generation: u64,
    /// The system's reduce-motion setting, as the driver last told it (R9.1).
    system_reduces_motion: bool,
    /// HudKata's own Reduce motion, from the settings (R7.2, R9.1).
    own_reduce_motion: bool,
    /// What happened, in words, for the end-to-end tests and a developer.
    pub events: Vec<String>,
}

fn rounded(r: Rect) -> Rect {
    Rect::new(r.x.round(), r.y.round(), r.w, r.h)
}

impl<D: Driver> Manager<D> {
    /// A manager on `driver`, with no HUDs yet.
    pub fn new(driver: D) -> Self {
        Self {
            driver,
            huds: Vec::new(),
            prefix: Some(Prefix::new(Modifier::Cmd)),
            mode_open: false,
            mode_gen: 0,
            mode_waits: false,
            hovered: None,
            remembered: None,
            picking: None,
            picker_gen: 0,
            picker_at: None,
            rolodex: None,
            sliding: None,
            last_saved: None,
            away: Vec::new(),
            loading: false,
            spot: None,
            keyboard_watch: false,
            launch_generation: 0,
            system_reduces_motion: false,
            own_reduce_motion: false,
            events: Vec::new(),
        }
    }

    /// Takes `modifier`'s double tap as the prefix (R3.6): the platform's default, Cmd, Cmd on
    /// macOS, Ctrl, Ctrl on Linux, until the settings say otherwise.
    pub fn set_prefix(&mut self, modifier: Modifier) {
        self.take_prefix(Some(PrefixKey::Twice(modifier)));
    }

    /// Takes `key` as the prefix, or none; the driver takes a single-tap key from the apps, and gives
    /// back one it had.
    fn take_prefix(&mut self, key: Option<PrefixKey>) {
        self.prefix = key.map(Prefix::of);
        self.driver
            .set_solo(self.prefix.as_ref().and_then(Prefix::solo));
    }

    /// The prefix, pressed: HUD mode opens, or closes if open (R3.6, R10.2); the rolodex open, it
    /// closes, as Esc would (R10.7).
    fn prefixed(&mut self) {
        self.note("prefix".into());
        if self.rolodex.is_some() {
            self.close_rolodex("the prefix", true)
        } else if self.mode_open {
            self.close_mode(true)
        } else {
            self.open_mode(false)
        }
    }

    /// The driver.
    pub fn driver(&self) -> &D {
        &self.driver
    }

    /// The driver, to change.
    pub fn driver_mut(&mut self) -> &mut D {
        &mut self.driver
    }

    /// The HUDs, in id order.
    pub fn huds(&self) -> &[Hud] {
        &self.huds
    }

    /// The HUD with `id`.
    pub fn hud(&self, id: HudId) -> Option<&Hud> {
        self.huds.iter().find(|h| h.id == id)
    }

    /// Whether HUD mode is open.
    pub fn mode_open(&self) -> bool {
        self.mode_open
    }

    /// The HUD the id picker is open on.
    pub fn picking(&self) -> Option<HudId> {
        self.picking
    }

    /// Whether motion is reduced (R9.1): HudKata's own Reduce motion on, or the system's setting;
    /// a HUD then fades in and out where it is instead of sliding, and the rolodex doesn't turn.
    pub fn motion_reduced(&self) -> bool {
        self.own_reduce_motion || self.system_reduces_motion
    }

    /// The rolodex's cards and the one selected, while it's open (R10.7).
    pub fn rolodex(&self) -> Option<(&[HudId], HudId)> {
        self.rolodex
            .as_ref()
            .map(|r| (r.deck.ids(), r.deck.selected_id()))
    }

    /// What it holds now, as JSON, for the end-to-end tests to read: HUD mode, the id picker, each
    /// HUD, and what happened lately.
    pub fn report(&self) -> String {
        let huds: Vec<serde_json::Value> = self
            .huds
            .iter()
            .map(|h| {
                serde_json::json!({
                    "id": h.id.to_string(),
                    "edge": h.edge.name(),
                    "display": h.display,
                    "pinned": h.pinned,
                    "durationMs": h.duration.get().as_millis() as u64,
                    "slideOut": h.slide_out,
                    "startApp": h.start_app,
                    "launching": h.launching.is_some(),
                    "app": h.bundle(),
                    "pattern": h.pattern,
                    "patternSet": h.pattern_set,
                    "bound": h.window.is_some(),
                    "shown": h.shown,
                    "away": format!("{:?}", h.away),
                    "frame": store::kept(h.frame),
                    "framed": h.frame_lowered.is_some(),
                    "overFullScreen": h.over_full_screen().is_some(),
                })
            })
            .collect();
        let from = self.events.len().saturating_sub(200);
        serde_json::json!({
            "hudWindow": self.spot.map(|(r, _)| store::kept(r)),
            "modeOpen": self.mode_open,
            "modeWaits": self.mode_open && self.mode_waits,
            "hovered": self.hovered.map(|h| h.to_string()),
            "hint": self.hovered.and_then(|h| self.index(h)).map(|i| self.hud_line(&self.huds[i])),
            "picking": self.picking.map(|p| p.to_string()),
            "pickerAt": self.picking.and(self.picker_at).map(|(x, y)| vec![x, y]),
            "rolodex": self.rolodex.as_ref().map(|r| serde_json::json!({
                "cards": r.deck.ids().iter().map(|i| i.to_string()).collect::<Vec<_>>(),
                "selected": r.deck.selected_id().to_string(),
            })),
            "huds": huds,
            "reduceMotion": {
                "system": self.system_reduces_motion,
                "own": self.own_reduce_motion,
                "reduced": self.motion_reduced(),
            },
            "events": self.events[from..],
        })
        .to_string()
    }

    fn note(&mut self, s: String) {
        self.driver.log(&s);
        self.events.push(s);
    }

    fn index(&self, id: HudId) -> Option<usize> {
        self.huds.iter().position(|h| h.id == id)
    }

    // MARK: Starting and quitting

    /// HudKata starts: the HUD window placed, the windows a HudKata that crashed left out of sight
    /// brought back (R2.7), the HUDs kept taken back (R2.8), the menu bar item's menu, and the looks
    /// every few seconds.
    pub fn start(&mut self) {
        self.place_hud_window();
        self.bring_back_left_out_of_sight();
        if let Some(text) = self.driver.load() {
            self.load(&text);
        }
        self.status_menu();
        self.driver.after(EVERY, Timer::Save);
        self.driver.after(EVERY, Timer::Dock);
    }

    fn load(&mut self, text: &str) {
        self.loading = true;
        let main = self
            .driver
            .displays()
            .first()
            .map(|d| d.key.clone())
            .unwrap_or_default();
        for s in store::read(text) {
            let Some(id) = s.id.chars().next().and_then(HudId::from_char) else {
                continue;
            };
            if self.index(id).is_some() {
                continue;
            }
            let edge = Edge::from_name(&s.edge).unwrap_or_default();
            let mut hud = Hud::new(id, edge, s.display.clone().unwrap_or_else(|| main.clone()));
            hud.pinned = s.pinned;
            hud.duration = duration_of(s.duration_ms);
            hud.slide_out = s.slide_out_when_focus_leaves;
            hud.start_app = s.start_app;
            hud.pattern = s.pattern.clone();
            hud.pattern_set = s.pattern_set;
            hud.original = s.original.as_deref().and_then(store::frame_of);
            hud.saved = Some(s.clone());
            self.huds.push(hud);
            self.huds.sort_by_key(|h| h.id);
            match self.find(&s, true) {
                Some(found) => {
                    let i = self.index(id).expect("loaded");
                    self.learn_again_unless_matched(i, &found);
                    let did = self.adopt(id, found.w, found.app, found.number, &s);
                    self.note(format!("HUD {id} as HudKata starts: {}; {did}", found.how));
                }
                None => self.note(format!(
                    "HUD {id} as HudKata starts: its window isn't found; it waits"
                )),
            }
        }
        self.loading = false;
        self.save_now();
    }

    /// Every HUD out of sight back into view (R7.3), and the HUDs kept.
    pub fn restore_all(&mut self) {
        self.save_now();
        for i in 0..self.huds.len() {
            self.restore(i);
        }
    }

    fn quit(&mut self) {
        self.note("quit".into());
        self.close_rolodex("quitting", false);
        self.close_mode(true);
        self.restore_all();
        self.driver.quit();
    }

    // MARK: Events

    /// Handles one event.
    pub fn handle(&mut self, event: Event) {
        match event {
            // Timed by when the keys moved, which the event says: handled late (a slow draw before
            // it), a quick tap is still one.
            Event::Flags(held, at) => {
                if self.prefix.as_mut().is_some_and(|p| p.flags(held, at)) {
                    self.prefixed();
                }
            }
            Event::Solo(key, down, at) => {
                if self
                    .prefix
                    .as_mut()
                    .is_some_and(|p| p.solo_key(key, down, at))
                {
                    self.prefixed();
                }
            }
            Event::KeyDown => {
                if let Some(p) = self.prefix.as_mut() {
                    p.key();
                }
            }
            Event::HudWindowClick => {
                if self.rolodex.is_some() {
                    self.close_rolodex("a click on the HUD window", true)
                } else if self.mode_open {
                    self.close_mode(true)
                } else {
                    self.open_mode(true)
                }
            }
            Event::ModePointer(at) => {
                if self.mode_open {
                    self.hovered = at;
                    if !self.mode_waits {
                        self.mode_waits = true;
                        self.mode_gen += 1;
                        self.note("the mouse on the rings: HUD mode waits".into());
                    }
                }
            }
            Event::HudWindowMenu => {
                self.input_elsewhere("the HUD window's menu");
                if self.mode_open {
                    self.close_mode(true);
                }
                let settings = MenuEntry::Item {
                    title: "Settings…".into(),
                    checked: false,
                    choice: Choice::Settings,
                };
                let quit = MenuEntry::Item {
                    title: "Quit HudKata".into(),
                    checked: false,
                    choice: Choice::Quit,
                };
                self.driver.menu(vec![settings, quit]);
            }
            Event::HudWindowResigned => {
                if self.mode_open {
                    // A click outside: the focus stays where the click put it (R10.5).
                    self.note("HUD window lost the keyboard".into());
                    self.close_mode(false);
                }
            }
            Event::ModeKey(k) => self.mode_key(k),
            Event::SectorClick(id) => {
                self.note(format!("sector {id} clicked"));
                self.close_mode(false);
                self.toggle(id);
            }
            Event::SectorMenu(id) => self.hud_menu(id),
            Event::TabClick(id) => self.tab_clicked(id),
            Event::TabGrab(id, on) => {
                if on {
                    self.input_elsewhere(&format!("HUD {id}'s tab pressed"));
                }
                if let Some(i) = self.index(id) {
                    // Let go: the drag's last size asked once more, as a window manager busy with
                    // the app's last resize may have let a later one go (KWin, R2.6).
                    if !on && let Some((dx, dy)) = self.huds[i].drag.take() {
                        self.resize(id, dx, dy);
                    }
                    let size = self.huds[i]
                        .window
                        .and_then(|w| self.driver.window(w))
                        .map(|w| (w.frame.w, w.frame.h));
                    self.huds[i].dragged_from = if on { size } else { None };
                }
            }
            Event::TabDrag(id, dx, dy) => self.resize(id, dx, dy),
            Event::TabMenu(id) => self.hud_menu(id),
            Event::Chose(c) => {
                self.input_elsewhere("a menu's choice");
                self.chose(c)
            }
            Event::PickerKey(k) => self.picker_key(k),
            Event::PickerClick(id) => self.pick(id),
            Event::PickerNear => self.picker_gen += 1,
            Event::RolodexKey(k) => self.rolodex_key(k),
            Event::RolodexClick(Some(id)) => self.choose_card(id, "clicked"),
            Event::RolodexClick(None) => self.close_rolodex("a click outside", true),
            Event::RolodexScroll(by) => self.roll(by),
            Event::RolodexResigned => self.close_rolodex("another window took the keyboard", false),
            Event::Moved(w) => self.changed(w, true),
            Event::Resized(w) => self.changed(w, false),
            Event::Closed(w) => {
                if let Some(i) = self.huds.iter().position(|h| h.window == Some(w)) {
                    self.lose(i, "closed");
                }
            }
            Event::FocusMoved(app) => {
                let ids: Vec<HudId> = self
                    .huds
                    .iter()
                    .filter(|h| h.app == app && h.window.is_some())
                    .map(|h| h.id)
                    .collect();
                for id in ids {
                    self.focus_moved(id);
                }
            }
            Event::AppQuit(app) => {
                while let Some(i) = self
                    .huds
                    .iter()
                    .position(|h| h.app == app && h.window.is_some())
                {
                    self.lose(i, "its app quit");
                }
            }
            Event::SpaceChanged => {
                self.note("another Space".into());
                let ids: Vec<HudId> = self.huds.iter().map(|h| h.id).collect();
                for id in ids {
                    self.focus_moved(id);
                }
            }
            Event::DisplaysChanged => self.displays_changed(),
            Event::ReduceMotion(on) => {
                if on != self.system_reduces_motion {
                    self.system_reduces_motion = on;
                    self.note(format!(
                        "the system's reduce motion: {}",
                        if on { "on" } else { "off" }
                    ));
                }
            }
            Event::MouseDown(x, y) => self.pressed((x, y)),
            Event::Timer(t) => self.timer(t),
            Event::Quit => self.quit(),
            Event::Configure(settings, default) => self.configure(&settings, default),
            Event::Requested(requests) => self.requested(&requests),
        }
    }

    fn timer(&mut self, t: Timer) {
        match t {
            Timer::CloseMode(g) if g == self.mode_gen && self.mode_open => {
                self.note("a pause".into());
                self.close_mode(true);
            }
            Timer::ClosePicker(g) if g == self.picker_gen && self.picking.is_some() => {
                self.close_picker("5 seconds")
            }
            Timer::Settle(id, g) => self.settled(id, g),
            Timer::Redock(id) => self.redock(id),
            Timer::Repark(id) => self.repark(id),
            Timer::Launch(g) => self.launch_tick(g),
            Timer::Keyboard => self.keyboard_tick(),
            Timer::Save => {
                self.save_now();
                self.driver.after(EVERY, Timer::Save);
            }
            Timer::Dock => {
                if !self.mode_open {
                    self.place_hud_window();
                }
                self.driver.after(EVERY, Timer::Dock);
            }
            _ => {}
        }
    }

    // MARK: The HUD window and HUD mode (R10)

    fn place_hud_window(&mut self) {
        let displays = self.driver.displays();
        let spot = places::hud_window_spot(&displays, self.driver.dock());
        if self.spot != Some(spot) {
            self.spot = Some(spot);
            self.driver.place_hud_window(spot.0, spot.1);
        }
    }

    fn has_keyboard(&self) -> bool {
        self.driver.hud_window_has_keyboard() || self.picking.is_some() || self.rolodex.is_some()
    }

    /// The focused window of the app that has the keyboard, if it is on this Space (R10.2).
    fn focused_here(&self) -> Option<(Pid, WindowRef)> {
        let ours = self.driver.our_app();
        let holder = self
            .driver
            .keyboard_app()
            .filter(|&p| p != ours)
            .or_else(|| self.driver.frontmost_app())?;
        if holder == ours {
            return None;
        }
        let w = self.driver.focused_window(holder)?;
        self.driver.number(w).map(|_| (holder, w))
    }

    /// HUD mode (R10.2): `clicked`, by a click on the HUD window, it waits; by the prefix, it closes
    /// by itself after a pause, until the mouse comes onto its rings (R10.5).
    fn open_mode(&mut self, clicked: bool) {
        if self.picking.is_some() {
            self.close_picker("HUD mode");
        }
        self.remembered = self.focused_here();
        let laid = rings::layout(self.huds.len());
        let sectors = self
            .huds
            .iter()
            .zip(laid)
            .map(|(h, sector)| SectorView {
                id: h.id,
                app: h.window.map(|_| h.app),
                bundle: h.saved.as_ref().and_then(|s| s.bundle_id.clone()),
                sector,
                hint: self.hud_line(h),
            })
            .collect();
        self.mode_open = true;
        self.mode_waits = clicked;
        self.hovered = None;
        self.driver.open_mode(sectors);
        let what = match self.remembered {
            Some((_, w)) => self.driver.window(w).map(|w| w.title).unwrap_or_default(),
            None => "nothing".into(),
        };
        self.note(format!(
            "open ({} HUDs; remembered {what}{})",
            self.huds.len(),
            if clicked { "; clicked, it waits" } else { "" }
        ));
        self.restart_mode_pause();
    }

    fn restart_mode_pause(&mut self) {
        self.mode_gen += 1;
        if self.mode_waits {
            return;
        }
        self.driver
            .after(MODE_PAUSE, Timer::CloseMode(self.mode_gen));
    }

    fn close_mode(&mut self, give_focus_back: bool) {
        if !self.mode_open {
            return;
        }
        self.mode_open = false;
        self.mode_gen += 1;
        self.mode_waits = false;
        self.hovered = None;
        self.driver.close_mode();
        if give_focus_back
            && let Some((app, w)) = self.remembered
            && self.driver.number(w).is_some()
        {
            self.driver.raise(w);
            self.driver.activate(app);
        }
        self.note("close".into());
    }

    fn remembered_hud(&self) -> Option<HudId> {
        let (_, w) = self.remembered?;
        self.huds.iter().find(|h| h.window == Some(w)).map(|h| h.id)
    }

    fn mode_key(&mut self, k: KeyPress) {
        if !self.mode_open {
            return;
        }
        self.restart_mode_pause();
        let Modifiers {
            cmd, ctrl, option, ..
        } = k.mods;
        if cmd && !ctrl && !option && k.key == Key::Char('q') || cmd && k.key == Key::Char('Q') {
            self.quit();
            return;
        }
        if cmd || ctrl || option {
            self.note("a key with a modifier does nothing".into());
            return;
        }
        match k.key {
            Key::Escape => match self.remembered_hud() {
                // Sliding in, it slides back out (R4.6); sliding out, it goes already.
                Some(id) if self.sliding.is_some_and(|s| s.id == id) => {
                    self.close_mode(false);
                    let did = if self
                        .sliding
                        .is_some_and(|s| s.slide.direction() == Direction::In)
                    {
                        self.reverse_slide()
                    } else {
                        "going already".into()
                    };
                    self.note(format!("Esc: HUD {id} out: {did}"));
                }
                Some(id) if self.hud(id).is_some_and(|h| h.shown) => {
                    self.close_mode(false);
                    self.note(format!("Esc: HUD {id} out"));
                    if let Some(i) = self.index(id) {
                        self.slide_out(i);
                    }
                }
                _ => self.close_mode(true),
            },
            Key::Char(c) => match HudId::from_char(c) {
                Some(id) if self.index(id).is_some() => {
                    self.close_mode(false);
                    self.toggle(id);
                }
                // An id with no HUD: HUD mode stays open, for the right one (R10.4).
                Some(id) => self.note(format!("no HUD {id}")),
                None => self.note(format!("key {c} does nothing")),
            },
            Key::Delete | Key::ForwardDelete => {
                self.close_mode(false);
                match self.remembered_hud() {
                    Some(id) => self.give_back(id),
                    None => self.note("give back: not a HUD".into()),
                }
            }
            Key::Up | Key::Down | Key::Left | Key::Right => {
                let edge = match k.key {
                    Key::Up => Edge::Top,
                    Key::Down => Edge::Bottom,
                    Key::Left => Edge::Left,
                    _ => Edge::Right,
                };
                self.close_mode(false);
                self.bind_on_edge(edge);
            }
            Key::Tab => self.open_rolodex(k.mods.shift),
            Key::Return | Key::Other => self.note("a key that does nothing yet".into()),
        }
    }

    // MARK: The rolodex (R10.7)

    /// TAB in HUD mode: HUD mode closes, the HUD it had the focus from still remembered, and the
    /// rolodex opens on the display under the mouse, every HUD a card in id order, that HUD's card
    /// selected, in front, whether TAB or Shift+TAB opened it, if it is shown; with no HUD shown with
    /// the focus, the first, or, `from_last` (Shift+TAB), the last. A HUD out of sight isn't
    /// focused, though its window, parked, may still hold the focus (as KWin leaves it). Each card is its window's picture: the one it took as it
    /// slid out (R5.1), or, for a HUD in view, one taken now, kept only while the rolodex is open
    /// (R8.4); none, its window gone, its app's icon. With no HUDs, or no display under the mouse,
    /// HUD mode stays open.
    fn open_rolodex(&mut self, from_last: bool) {
        let ids = self.huds.iter().map(|h| h.id).collect();
        let focused = self
            .remembered_hud()
            .filter(|&id| self.index(id).is_some_and(|i| self.huds[i].shown));
        let Some(deck) = Deck::new(ids, focused, from_last) else {
            return self.note("TAB: no HUDs".into());
        };
        let displays = self.driver.displays();
        let (mx, my) = self.driver.mouse_at();
        let Some(display) =
            places::display_holding(&displays, Rect::new(mx, my, 1.0, 1.0)).cloned()
        else {
            return self.note("TAB: no display".into());
        };
        self.close_mode(false);
        let mut fresh = Vec::new();
        let mut cards = Vec::with_capacity(self.huds.len());
        for i in 0..self.huds.len() {
            let picture = match self.huds[i].window {
                None => None,
                Some(w) if self.huds[i].shown && self.in_view(i) => {
                    let scale = self.display_of(i).map(|d| d.scale).unwrap_or(1.0);
                    let frame = self.driver.window(w).map(|w| w.frame);
                    let got = frame.and_then(|f| self.driver.picture(w, f, scale));
                    if let Some((p, _)) = got {
                        fresh.push(p);
                    }
                    got
                }
                Some(_) => self.huds[i].picture,
            };
            let h = &self.huds[i];
            cards.push(CardView {
                id: h.id,
                picture,
                app: h.window.map(|_| h.app),
                bundle: h
                    .saved
                    .as_ref()
                    .and_then(|s| s.bundle_id.clone())
                    .or_else(|| h.window.and_then(|_| self.driver.bundle(h.app))),
            });
        }
        let selected = deck.selected();
        let first = deck.selected_id();
        self.rolodex = Some(Rolodex { deck, fresh });
        self.driver.open_rolodex(RolodexView {
            display,
            cards,
            selected,
        });
        self.note(format!(
            "rolodex ({} cards; HUD {first} selected)",
            self.huds.len()
        ));
    }

    /// A key in the rolodex: ↓, TAB and the wheel toward the viewer roll forward, ↑ and Shift+TAB back;
    /// Enter chooses the card in front; Esc closes it (R10.7). Other keys do nothing.
    fn rolodex_key(&mut self, k: KeyPress) {
        if self.rolodex.is_none() {
            return;
        }
        match k.key {
            Key::Down => self.roll(1),
            Key::Up => self.roll(-1),
            Key::Tab => self.roll(if k.mods.shift { -1 } else { 1 }),
            Key::Return => {
                if let Some(id) = self.rolodex.as_ref().map(|r| r.deck.selected_id()) {
                    self.choose_card(id, "Enter");
                }
            }
            Key::Escape => self.close_rolodex("Esc", true),
            _ => self.note("a key that does nothing in the rolodex".into()),
        }
    }

    /// The rolodex rolled `by` cards, round the deck, animated.
    fn roll(&mut self, by: i32) {
        let Some(r) = self.rolodex.as_mut() else {
            return;
        };
        if r.deck.roll(by) {
            let id = r.deck.selected_id();
            let animated = !self.motion_reduced();
            self.driver.roll_rolodex(by, animated);
            self.note(format!("rolodex: HUD {id}"));
        }
    }

    /// A card chosen, by Enter or a click: the rolodex closes and its HUD slides in, as its id would
    /// (R3.2).
    fn choose_card(&mut self, id: HudId, by: &str) {
        if self.rolodex.is_none() {
            return;
        }
        self.close_rolodex(&format!("HUD {id} chosen ({by})"), false);
        self.toggle(id);
    }

    /// Something else of HudKata's takes the keyboard or the mouse (a menu, the id picker, a HUD's
    /// tab): the rolodex closes, as another window taking the keyboard closes it, the focus left where
    /// it goes (R10.7). Every such path comes here, so the rolodex never stays open without the
    /// keyboard.
    fn input_elsewhere(&mut self, by: &str) {
        self.close_rolodex(by, false);
    }

    /// The rolodex closes, the pictures taken for it dropped (R8.4), and, `give_focus_back`, the focus
    /// back to the window HUD mode had it from (R10.5).
    fn close_rolodex(&mut self, by: &str, give_focus_back: bool) {
        let Some(r) = self.rolodex.take() else { return };
        self.driver.close_rolodex();
        for p in r.fresh {
            self.driver.drop_picture(p);
        }
        if give_focus_back
            && let Some((app, w)) = self.remembered
            && self.driver.number(w).is_some()
        {
            self.driver.raise(w);
            self.driver.activate(app);
        }
        self.note(format!("rolodex closed: {by}"));
    }

    // MARK: Binding (R2.2)

    fn bind_on_edge(&mut self, edge: Edge) {
        let Some((app, w)) = self.remembered else {
            return self.note(format!("{}: no window", edge.name()));
        };
        if let Some(id) = self.remembered_hud() {
            return self.move_hud(id, Some(edge), None);
        }
        self.bind_new(app, w, edge);
    }

    fn bind_new(&mut self, app: Pid, w: WindowRef, edge: Edge) {
        let used: Vec<HudId> = self.huds.iter().map(|h| h.id).collect();
        let Some(id) = HudId::next_free(&used) else {
            return self.note(format!("{} HUDs already", HudId::COUNT));
        };
        let Some(win) = self.driver.window(w) else {
            return self.note("bind: the window has gone".into());
        };
        let displays = self.driver.displays();
        let display = places::display_holding(&displays, win.frame)
            .map(|d| d.key.clone())
            .unwrap_or_default();
        self.huds.push(Hud::new(id, edge, display));
        self.huds.sort_by_key(|h| h.id);
        let i = self.index(id).expect("just added");
        let did = self.bind(i, w, app, Some(win.frame));
        self.note(format!("HUD {id} ({}): {did}", edge.name()));
        self.save_now();
        self.status_menu();
        self.open_picker(id, true);
    }

    /// Binds `w` of `app` to HUD `i`, and docks it at once (R2.2).
    fn bind(&mut self, i: usize, w: WindowRef, app: Pid, original: Option<Rect>) -> String {
        self.attach(i, w, app, original);
        self.dock(i);
        self.decorate(i, None);
        self.watch_keyboard();
        let title = self.driver.window(w).map(|w| w.title).unwrap_or_default();
        format!(
            "bind {title} of pid {app} to the {}",
            self.huds[i].edge.name()
        )
    }

    /// HUD `i` takes `w` of `app`, shown where it stands.
    fn attach(&mut self, i: usize, w: WindowRef, app: Pid, original: Option<Rect>) {
        let h = &mut self.huds[i];
        h.window = Some(w);
        h.app = app;
        h.shown = true;
        h.original = original.or(h.original);
        h.number = self.driver.number(w).unwrap_or(0);
        if let Some(f) = self.driver.window(w).map(|w| w.frame) {
            self.huds[i].frame = f;
        }
        self.driver.watch(w);
    }

    fn display_of(&self, i: usize) -> Option<Display> {
        let displays = self.driver.displays();
        places::display_or_main(&displays, &self.huds[i].display).cloned()
    }

    /// Where HUD `i`'s window docks at `size` (R4.4): flush with its edge of its display's usable area,
    /// centered along it, at whole points.
    fn docked(&self, i: usize, size: (f64, f64)) -> Option<Rect> {
        let d = self.display_of(i)?;
        let size = places::fitted(size, d.usable);
        Some(rounded(self.huds[i].edge.docked(size.0, size.1, d.usable)))
    }

    /// Docks HUD `i`'s window: made to fit its display (R6.1), then flush with its edge (R4.4).
    fn dock(&mut self, i: usize) {
        let Some(w) = self.huds[i].window else { return };
        let Some(win) = self.driver.window(w) else {
            return;
        };
        let Some(at) = self.docked(i, (win.frame.w, win.frame.h)) else {
            return;
        };
        if (at.w, at.h) != (win.frame.w, win.frame.h) {
            self.driver.set_size(w, at.w, at.h);
        }
        self.driver.set_position(w, at.x, at.y);
        self.huds[i].frame = self.driver.window(w).map(|w| w.frame).unwrap_or(at);
    }

    fn set_frame(&mut self, w: WindowRef, f: Rect) {
        // Position, size, then position again: an app may hold the size to its display from where
        // the window is, so a window parked half off a display shrinks.
        self.driver.set_position(w, f.x, f.y);
        self.driver.set_size(w, f.w, f.h);
        self.driver.set_position(w, f.x, f.y);
    }

    /// HUD `id` to another edge, or display, or both (R4.1): out, it slides in first; its window no
    /// more than 90% of its display either way; then docked there.
    fn move_hud(&mut self, id: HudId, edge: Option<Edge>, display: Option<String>) {
        let Some(i) = self.index(id) else { return };
        if self.huds[i].window.is_none() {
            // No window to dock: kept for when it has one (R2.4).
            if let Some(e) = edge {
                self.huds[i].edge = e;
            }
            if let Some(k) = display {
                self.huds[i].display = k;
            }
            let h = &self.huds[i];
            let what = format!(
                "HUD {id}: {} of {}, for when it has its window",
                h.edge.name(),
                h.display
            );
            self.note(what);
            return self.save_now();
        }
        self.close_mode(false);
        if !self.huds[i].shown {
            self.slide_in(i);
        }
        let Some(i) = self.index(id) else { return };
        let Some(w) = self.huds[i].window.filter(|_| self.huds[i].shown) else {
            return;
        };
        if let Some(e) = edge {
            self.huds[i].edge = e;
        }
        if let Some(k) = display {
            self.huds[i].display = k;
        }
        if let (Some(d), Some(win)) = (self.display_of(i), self.driver.window(w)) {
            let capped = places::capped((win.frame.w, win.frame.h), &d);
            if capped != (win.frame.w, win.frame.h) {
                self.driver.set_size(w, capped.0, capped.1);
            }
        }
        self.dock(i);
        self.decorate(i, None);
        let h = &self.huds[i];
        let what = format!(
            "HUD {id}: {} of {}, at {:?}",
            h.edge.name(),
            h.display,
            h.frame
        );
        self.note(what);
        self.save_now();
    }

    // MARK: The toggle (R3.2)

    fn in_view(&self, i: usize) -> bool {
        self.huds[i]
            .window
            .and_then(|w| self.driver.number(w))
            .is_some()
    }

    fn has_focus(&self, i: usize) -> bool {
        let h = &self.huds[i];
        let Some(w) = h.window else { return false };
        let ours = self.driver.our_app();
        if let Some(k) = self.driver.keyboard_app()
            && k != h.app
            && k != ours
        {
            return false;
        }
        self.driver.frontmost_app() == Some(h.app) && self.driver.focused_window(h.app) == Some(w)
    }

    /// HUD `id`'s id pressed: in, out, the focus, or to its Space (R3.2, R6.3.1); its window gone, the
    /// best match bound again (R2.4).
    fn toggle(&mut self, id: HudId) {
        let Some(i) = self.index(id) else {
            return self.note(format!("no HUD {id}"));
        };
        let state = match self.sliding.filter(|s| s.id == id) {
            Some(s) if s.slide.direction() == Direction::In => State::SlidingIn,
            Some(_) => State::SlidingOut,
            None if self.huds[i].window.is_none() => return self.bind_again(id),
            None if self.huds[i].shown && !self.in_view(i) => {
                let did = self.go_to_it(i);
                return self.note(format!("HUD {id}: {did}"));
            }
            None if self.huds[i].shown => State::Shown,
            None => State::OutOfSight,
        };
        let did = match toggle(state, self.has_focus(i)) {
            Toggle::SlideIn => self.slide_in(i),
            Toggle::SlideOut => self.slide_out(i),
            Toggle::Focus => {
                let (w, app) = (self.huds[i].window.expect("bound"), self.huds[i].app);
                self.driver.raise(w);
                self.driver.activate(app);
                "the focus".into()
            }
            Toggle::Reverse => self.reverse_slide(),
        };
        self.note(format!("HUD {id}: {did}"));
    }

    fn go_to_it(&mut self, i: usize) -> String {
        let (w, app) = (self.huds[i].window.expect("bound"), self.huds[i].app);
        if self.driver.app_hidden(app) {
            self.driver.set_app_hidden(app, false);
        }
        if self.driver.window(w).is_some_and(|w| w.minimized) {
            self.driver.set_minimized(w, false);
        }
        self.driver.raise(w);
        self.driver.activate(app);
        let there = self.wait_in_view(i, 2.5);
        self.huds[i].last_slide_end = self.driver.now();
        self.decorate(i, None);
        format!(
            "to its Space ({})",
            if there {
                "in view"
            } else {
                "not in view after 2.5 s"
            }
        )
    }

    fn wait_in_view(&mut self, i: usize, seconds: f64) -> bool {
        let end = self.driver.now() + Duration::from_secs_f64(seconds);
        loop {
            if self.in_view(i) {
                return true;
            }
            if self.driver.now() >= end {
                return false;
            }
            self.driver.pump(0.02);
        }
    }

    // MARK: The slides (R4, R5)

    fn take_picture(&mut self, i: usize) -> Option<(PictureRef, Rect)> {
        let w = self.huds[i].window?;
        let scale = self.display_of(i).map(|d| d.scale).unwrap_or(1.0);
        let frame = self.huds[i].frame;
        // A capture that fails is tried once more (R5.1).
        let got = self
            .driver
            .picture(w, frame, scale)
            .or_else(|| self.driver.picture(w, frame, scale));
        if let Some(got) = got {
            self.set_picture(i, Some(got));
        }
        got
    }

    fn set_picture(&mut self, i: usize, p: Option<(PictureRef, Rect)>) {
        if let Some((old, _)) = self.huds[i].picture
            && p.is_none_or(|(new, _)| new != old)
        {
            self.driver.drop_picture(old);
        }
        self.huds[i].picture = p;
    }

    fn others(&self, i: usize) -> usize {
        let h = &self.huds[i];
        self.driver
            .windows(h.app)
            .into_iter()
            .filter(|&o| Some(o) != h.window)
            .filter(|&o| self.driver.window(o).is_some_and(|w| !w.minimized))
            .count()
    }

    /// HUD `i`'s window written down as it will go out of sight, by [`Self::put_out_of_sight`] with
    /// `park` (R2.7): false, it couldn't be, and mustn't go.
    fn write_down(&mut self, i: usize, park: bool) -> bool {
        let parks = park || !self.driver.hides_apps();
        self.remember_away(i, parks, !parks)
    }

    /// Out of sight, once written down ([`Self::write_down`]): parked, or its app hidden (R5.2);
    /// always parked where the platform doesn't hide apps.
    fn put_out_of_sight(&mut self, i: usize, park: bool) -> f64 {
        let w = self.huds[i].window.expect("bound");
        let app = self.huds[i].app;
        let frame = self.huds[i].frame;
        if park || !self.driver.hides_apps() {
            self.huds[i].away = Away::Parked;
            let spot = self.driver.parking_spot(&self.driver.displays());
            self.driver.set_position(w, spot.0, spot.1);
            let ms = self.driver.wait_moved(w, Some((frame.x, frame.y)), None);
            self.huds[i].parked_at = self.settle_in_corner(w);
            self.driver.set_listed(w, false);
            ms
        } else {
            self.huds[i].away = Away::AppHidden;
            self.driver.set_app_hidden(app, true);
            // The app says it's hidden before its window has gone from the screen: wait for it.
            self.driver.wait_on_screen(w, false, 1.0)
        }
    }

    /// The picture over the window, the window out of sight under it, then the picture out past the
    /// edge (R4.2, R5.3); with no picture to be had, out of sight at once (R5.1). Then the focus back
    /// to the window that had it before the HUD slid in (R3.3). Reversed on the way (R4.6), it ends
    /// as a slide in does.
    fn slide_out(&mut self, i: usize) -> String {
        let Some(w) = self.huds[i].window else {
            return "out: no window".into();
        };
        let Some(win) = self.driver.window(w) else {
            return "out: no window".into();
        };
        let Some(number) = self.driver.number(w) else {
            return "out: not on this Space".into();
        };
        let id = self.huds[i].id;
        // Only a HUD told to go while it has the focus has the focus to give back (R3.3): one going
        // as the focus left it (R4.7) would take the focus from wherever it went.
        let had_focus = self.has_focus(i);
        self.huds[i].frame = win.frame;
        self.huds[i].number = number;
        let others = self.others(i);
        let ours = self.driver.our_app();
        let app = self.huds[i].app;
        let holder = self.driver.keyboard_app();
        let panel_holds = holder.is_some_and(|k| k != app && k != ours)
            && self.driver.frontmost_app() == Some(app);
        let park = others > 0 || panel_holds;
        // Written down before anything goes (R2.7): not written, it stays in view.
        if !self.write_down(i, park) {
            return "out: not written down, so it stays".into();
        }
        // A slide set to take no time: out of sight at once, with no picture (R4.3).
        let at_once = self.huds[i].duration.get().is_zero();
        let picture = if at_once {
            self.set_picture(i, None);
            None
        } else {
            self.take_picture(i)
        };
        self.hide_frame(i);
        self.huds[i].hide_when_free = None;
        self.huds[i].hidden_while_parked = false;
        let display = self.display_of(i);
        if let (Some((p, window_in)), Some(d)) = (picture, display.as_ref()) {
            // Where the window is among the others: what covers it covers its slide (R4.2.3).
            self.driver
                .overlay_show(d, p, window_in, win.frame, Start::Over, false, Some(w));
            self.driver.pump(0.03);
        }
        let gone = self.put_out_of_sight(i, park);
        // Its app hidden once the panel lets the keyboard go, where the platform hides apps: where it
        // doesn't, there is nothing to do then, nor to write down.
        if park && others == 0 && self.driver.hides_apps() {
            self.huds[i].hide_when_free = holder;
        }
        let edge = self.huds[i].edge;
        // Under reduced motion, the picture fades where the window was, instead of sliding (R9.1).
        let fade = picture.is_some() && self.motion_reduced();
        let ended = if picture.is_some() {
            self.driver.overlay_shadow(true);
            self.driver.pump(0.02);
            self.run_slide(i, Direction::Out, win.frame, fade)
        } else {
            Direction::Out
        };
        if ended == Direction::In {
            // Reversed (R4.6): back in under the picture, as a slide in ends, crossed off the list.
            // Told to go with the focus, the window that had it before still has the focus to come
            // back to; gone as the focus left it (R4.7), the window with the focus now does.
            if !had_focus {
                self.huds[i].focus_before = self.focus_now(i);
            }
            let (here, there) = self.arrive(i, w, win.frame, true);
            return format!(
                "out of the {}, reversed: in again ({:?}{}) (HUD {id})",
                edge.name(),
                self.huds[i].away,
                where_it_came(here, there)
            );
        }
        if picture.is_some() {
            self.driver.overlay_hide();
        }
        self.huds[i].shown = false;
        if had_focus {
            self.give_focus_back(i);
        }
        let how = if fade {
            ", faded where it is: reduced motion"
        } else if picture.is_some() {
            ""
        } else if at_once {
            ", at once: 0 ms"
        } else {
            ", at once: no picture"
        };
        format!(
            "out of the {} ({:?}, {others} other windows; gone after {gone} ms{how}) (HUD {id})",
            edge.name(),
            self.huds[i].away
        )
    }

    /// The focus back to the window that had it before the HUD slid in, if it still lives (R3.3). That
    /// window a HUD now out of sight, the window that HUD noted, in turn: HUD 2 brought in over HUD 1,
    /// which then went as the focus left it, gives the focus back to what had it before HUD 1.
    fn give_focus_back(&mut self, i: usize) {
        let mut before = self.huds[i].focus_before.take();
        for _ in 0..self.huds.len() {
            let Some(b) = before else { break };
            match self
                .huds
                .iter()
                .position(|h| h.window == Some(b) && !h.shown)
            {
                Some(j) if j != i => before = self.huds[j].focus_before,
                _ => break,
            }
        }
        let Some(before) = before else {
            return;
        };
        if Some(before) == self.huds[i].window {
            return;
        }
        if let Some(win) = self.driver.window(before) {
            self.driver.raise(before);
            self.driver.activate(win.app);
        }
    }

    /// The window that has the focus now, if it isn't HUD `i`'s own (R3.3).
    fn focus_now(&self, i: usize) -> Option<WindowRef> {
        let ours = self.driver.our_app();
        let app = self
            .driver
            .keyboard_app()
            .filter(|&p| p != ours)
            .or_else(|| self.driver.frontmost_app())?;
        if app == ours {
            return None;
        }
        self.driver
            .focused_window(app)
            .filter(|&w| Some(w) != self.huds[i].window)
    }

    /// The picture in from past the edge, the window back under it, then the picture gone (R4.2,
    /// R5.3). The window first made to fit its display (R6.1), on its display or, that one gone, the
    /// main one (R6.5). Without a picture, the window alone, at once (R5.1). Reversed on the way
    /// (R4.6), the picture goes back out, the window never having come back. An app in full screen
    /// on its display: over it where the platform allows, else a short notice (R6.4); a slide or
    /// fade reversed on its way isn't a new slide in, and isn't asked again.
    fn slide_in(&mut self, i: usize) -> String {
        let Some(w) = self.huds[i].window else {
            return "in: no window".into();
        };
        // An app in full screen on its display (R6.4): over it, where the platform lets a HUD slide
        // there, or fade there under reduced motion (R9.1); where it doesn't, a short notice, the
        // HUD staying out of sight.
        let over = self.full_screen_under(i);
        if over.is_some() && !self.driver.slides_over_full_screen() {
            return self.not_over_full_screen(i);
        }
        self.huds[i].over_full_screen = over.map(|f| f.app);
        self.huds[i].focus_before = self.focus_now(i);
        let size = (self.huds[i].frame.w, self.huds[i].frame.h);
        let target = self.docked(i, size).unwrap_or(self.huds[i].frame);
        let refit = (target.w, target.h) != size;
        if target != self.huds[i].frame {
            self.huds[i].frame = target;
        }
        let edge = self.huds[i].edge;
        let display = self.display_of(i);
        let at_once = self.huds[i].duration.get().is_zero();
        let picture = if refit || at_once {
            None
        } else {
            self.huds[i].picture
        };
        // Under reduced motion, the picture fades in where the window comes, instead of sliding
        // (R9.1).
        let fade = picture.is_some() && display.is_some() && self.motion_reduced();
        if let (Some((p, window_in)), Some(d)) = (picture, display.as_ref()) {
            let start = if fade {
                Start::Clear
            } else {
                Start::Beyond(edge)
            };
            self.driver
                .overlay_show(d, p, window_in, target, start, true, None);
            self.driver.pump(0.02);
            if self.run_slide(i, Direction::In, target, fade) == Direction::Out {
                // Reversed (R4.6): the picture back past the edge, the window never brought back,
                // so still out of sight as it was, and still written down (R2.7); the focus back to
                // the window that had it, as a slide out gives it (R3.3).
                self.driver.overlay_hide();
                self.give_focus_back(i);
                return format!(
                    "in from the {}, reversed: out again ({:?})",
                    edge.name(),
                    self.huds[i].away
                );
            }
        }
        let (here, there) = self.arrive(i, w, target, picture.is_some());
        let how = if fade {
            ", faded where it is: reduced motion"
        } else if picture.is_some() {
            ""
        } else if at_once {
            ", at once: 0 ms"
        } else {
            ", at once"
        };
        let away = self.huds[i].away;
        format!(
            "in from the {} ({away:?}{}{how}){}",
            edge.name(),
            where_it_came(here, there),
            if over.is_some() {
                ", over a full-screen app"
            } else {
                ""
            }
        )
    }

    /// The app in full screen on HUD `i`'s display, filling it, unless that is the HUD's own window
    /// (R6.4).
    fn full_screen_under(&self, i: usize) -> Option<FullScreen> {
        let d = self.display_of(i)?;
        let own = self.huds[i].window.and_then(|w| self.driver.number(w));
        self.driver
            .full_screen(&d)
            .filter(|f| own != Some(f.number))
    }

    /// Whether HUD `i` can't slide in: an app in full screen fills its display, where the platform
    /// lets no HUD slide over one (R6.4).
    fn kept_out_by_full_screen(&self, i: usize) -> bool {
        !self.driver.slides_over_full_screen() && self.full_screen_under(i).is_some()
    }

    /// The short notice that HUD `i` can't slide in over the app in full screen on its display, by its
    /// edge there (R6.4).
    fn not_over_full_screen(&mut self, i: usize) -> String {
        let (id, edge) = (self.huds[i].id, self.huds[i].edge);
        if let Some(d) = self.display_of(i) {
            self.driver.notice(
                &format!("HUD {id} can't slide in over a full-screen app"),
                places::notice(&d, edge),
            );
        }
        "not in: an app in full screen, a notice instead".into()
    }

    /// HUD `w`'s window back into view at `target`, under the picture if one slid: shown again where
    /// it was hidden, moved back and listed where it was parked (R5.2); in front, its app the active
    /// one (R3.3); then the picture gone (A1.5), the window crossed off the list (R2.7), its frame
    /// (R4.9). How a slide in ends, and a slide out reversed (R4.6). Whether it was in view at once,
    /// and whether it came into view at all.
    fn arrive(&mut self, i: usize, w: WindowRef, target: Rect, picture: bool) -> (bool, bool) {
        let app = self.huds[i].app;
        if self.huds[i].away == Away::Parked {
            self.huds[i].hide_when_free = None;
            if self.huds[i].hidden_while_parked {
                self.driver.set_app_hidden(app, false);
                self.driver.wait_on_screen(w, true, 0.5);
                self.huds[i].hidden_while_parked = false;
            }
            let here = self.in_view(i);
            self.set_frame(w, target);
            if here {
                self.driver.wait_moved(w, None, Some((target.x, target.y)));
            }
            if let Some(back) = self.driver.window(w)
                && ((back.frame.w - target.w).abs() > 0.5 || (back.frame.h - target.h).abs() > 0.5)
            {
                self.set_frame(w, target);
            }
            self.driver.set_listed(w, true);
            self.huds[i].parked_at = None;
        } else {
            // Hidden where it stood, or made to fit: to its frame first, and again once shown.
            let moved = self
                .driver
                .window(w)
                .is_some_and(|win| win.frame.distance(target) > 0.5);
            if moved {
                self.set_frame(w, target);
            }
            self.driver.set_app_hidden(app, false);
            self.driver.wait_on_screen(w, true, 0.5);
            if moved {
                self.set_frame(w, target);
            }
        }
        let here = self.in_view(i);
        self.driver.raise(w);
        self.driver.activate(app);
        let there = here || self.wait_in_view(i, 2.5);
        if picture {
            // The window's own shadow is back: the picture's goes, then the picture.
            self.driver.overlay_shadow(false);
            self.driver.pump(0.1);
            self.driver.overlay_hide();
        }
        let h = &mut self.huds[i];
        h.shown = true;
        h.last_slide_end = self.driver.now();
        self.cross_off(w);
        self.decorate(i, None);
        self.watch_keyboard();
        (here, there)
    }

    /// The picture of HUD `i` slid `direction`, to `shown` or from it past the HUD's edge, as its
    /// duration says (R4.3), the slide's clock the core's (R4.5); and meanwhile, what was posted
    /// looked at every [`SLIDE_LOOK`] (R4.6). What the user does that only works HudKata's own windows
    /// (the prefix, HUD mode, the rolodex) is handled at once, and so is anything that would toggle
    /// this HUD (its id, its sector, its card, its line in the menu bar item's menu, Esc on it),
    /// which reverses the slide from where it is ([`Self::reverse_slide`]). Everything else is put
    /// back, in order, for after the slide (a window's moves, the focus, the timers, another HUD's
    /// id): once one of the user's waits, so does every one of the user's after it, so HudKata does
    /// what was asked in the order it was asked. With `fade`, under reduced motion (R9.1), the
    /// picture fades where it is, in [`FADE`], rather than sliding, and all of this holds of the
    /// fade: its progress is its alpha. Which way the slide ended.
    fn run_slide(&mut self, i: usize, direction: Direction, shown: Rect, fade: bool) -> Direction {
        debug_assert!(self.sliding.is_none(), "one slide at a time");
        let (id, edge) = (self.huds[i].id, self.huds[i].edge);
        let duration = if fade {
            SlideDuration::new(FADE).unwrap_or_default()
        } else {
            self.huds[i].duration
        };
        let slide = Slide::new(direction, self.driver.now(), duration);
        let sliding = Sliding {
            id,
            slide,
            shown,
            edge,
            duration,
            fade,
        };
        self.start_motion(sliding);
        self.sliding = Some(sliding);
        let mut later = Vec::new();
        let mut held = false;
        let mut over_since = None;
        loop {
            for e in self.driver.take_posted() {
                match (held, self.while_sliding(id, &e)) {
                    (false, Some(true)) => self.handle(e),
                    (_, Some(_)) => {
                        held = true;
                        later.push(e);
                    }
                    (_, None) => later.push(e),
                }
            }
            let now = self.driver.now();
            let left = self.sliding.expect("sliding").slide.left(now);
            // A picture that never says it arrived isn't waited for long past the slide's end.
            if left.is_zero() {
                let since = *over_since.get_or_insert(now);
                if now.saturating_sub(since) >= SLIDE_GRACE {
                    break;
                }
            } else {
                over_since = None;
            }
            if !self
                .driver
                .overlay_wait(left.clamp(Duration::from_millis(1), SLIDE_LOOK))
            {
                break;
            }
        }
        let ended = self.sliding.take().expect("sliding").slide.direction();
        self.driver.put_back(later);
        ended
    }

    /// Whether `e`, posted while HUD `id` slides, is the user's, and if so whether it is handled at
    /// once (R4.6): see [`Self::run_slide`]. None, it isn't the user's, and waits.
    fn while_sliding(&self, id: HudId, e: &Event) -> Option<bool> {
        let toggles = |other: HudId| Some(other == id);
        match e {
            Event::Flags(..)
            | Event::Solo(..)
            | Event::KeyDown
            | Event::HudWindowClick
            | Event::ModePointer(_)
            | Event::HudWindowResigned
            | Event::RolodexScroll(_)
            | Event::RolodexResigned
            | Event::RolodexClick(None)
            | Event::Timer(Timer::CloseMode(_)) => Some(true),
            Event::SectorClick(other) | Event::RolodexClick(Some(other)) => toggles(*other),
            Event::Chose(Choice::Toggle(other)) => toggles(*other),
            Event::ModeKey(k) => Some(self.mode_key_while_sliding(id, *k)),
            Event::RolodexKey(k) => Some(match k.key {
                Key::Return => self
                    .rolodex
                    .as_ref()
                    .is_none_or(|r| r.deck.selected_id() == id),
                _ => true,
            }),
            Event::HudWindowMenu
            | Event::SectorMenu(_)
            | Event::TabClick(_)
            | Event::TabGrab(..)
            | Event::TabDrag(..)
            | Event::TabMenu(_)
            | Event::Chose(_)
            | Event::PickerKey(_)
            | Event::PickerClick(_)
            | Event::Quit => Some(false),
            // A press elsewhere, the mouse near the picker: the user's, but asking nothing of
            // HudKata, so they hold nothing up.
            _ => None,
        }
    }

    /// Whether a key in HUD mode is handled while HUD `id` slides (R4.6): one that only works HUD
    /// mode, or opens the rolodex; the sliding HUD's id; Esc on it, or on no HUD. Another HUD's id,
    /// Esc on another, the arrows, ⌫ and quitting wait for the slide's end.
    fn mode_key_while_sliding(&self, id: HudId, k: KeyPress) -> bool {
        if !self.mode_open {
            return true;
        }
        let Modifiers {
            cmd, ctrl, option, ..
        } = k.mods;
        if cmd && matches!(k.key, Key::Char('q' | 'Q')) {
            return false;
        }
        if cmd || ctrl || option {
            return true;
        }
        match k.key {
            Key::Char(c) => match HudId::from_char(c) {
                Some(other) => other == id || self.index(other).is_none(),
                None => true,
            },
            Key::Escape => match self.remembered_hud() {
                Some(other) => other == id || !self.hud(other).is_some_and(|h| h.shown),
                None => true,
            },
            Key::Delete | Key::ForwardDelete | Key::Up | Key::Down | Key::Left | Key::Right => {
                false
            }
            Key::Tab | Key::Return | Key::Other => true,
        }
    }

    /// The picture set going as `s` says, from where it is: slid to its shown frame or past its
    /// edge, or, under reduced motion, faded where it is (R9.1); over what is left of `s`.
    fn start_motion(&mut self, s: Sliding) {
        let direction = s.slide.direction();
        let length = s.slide.length();
        if s.fade {
            self.driver.overlay_fade(direction, length);
        } else {
            let beyond = (direction == Direction::Out).then_some(s.edge);
            self.driver
                .overlay_slide(s.shown, beyond, direction, length);
        }
    }

    /// The slide under way reversed (R4.6): back the other way from where the picture is now, in
    /// the share of the HUD's duration the distance back is of the whole way. A fade (R9.1) the
    /// same, from the alpha it has, in that share of [`FADE`].
    fn reverse_slide(&mut self) -> String {
        let s = self.sliding.as_mut().expect("a slide to reverse");
        let now = self.driver.now();
        let at = s.slide.progress(now);
        s.slide = s.slide.reverse(now, s.duration);
        let s = *s;
        self.start_motion(s);
        format!(
            "reversed {:.0}% in: {} again over {} ms{}",
            at * 100.0,
            match s.slide.direction() {
                Direction::In => "in",
                Direction::Out => "out",
            },
            s.slide.length().as_millis(),
            if s.fade { ", fading" } else { "" }
        )
    }

    /// Out of sight with no slide, the user having gone to another Space (R6.3.2): parked, even an
    /// app's only window; an app the user hid is out of sight already; a minimized window stays so.
    fn put_away(&mut self, i: usize) {
        let Some(w) = self.huds[i].window else { return };
        if !self.huds[i].shown {
            return;
        }
        let Some(win) = self.driver.window(w) else {
            return;
        };
        if win.minimized {
            return self.hide_frame(i);
        }
        self.hide_frame(i);
        self.huds[i].frame = win.frame;
        let scale = self.display_of(i).map(|d| d.scale).unwrap_or(1.0);
        match self.driver.picture_alone(w, scale) {
            Some(p) => {
                let alone = Rect::new(0.0, 0.0, win.frame.w, win.frame.h);
                self.set_picture(i, Some((p, alone)));
            }
            None => {
                let keep = self.huds[i].picture.is_some_and(|(_, r)| {
                    (r.w - win.frame.w).abs() <= 1.0 && (r.h - win.frame.h).abs() <= 1.0
                });
                if !keep {
                    self.set_picture(i, None);
                }
            }
        }
        self.huds[i].hide_when_free = None;
        self.huds[i].hidden_while_parked = false;
        if self.driver.app_hidden(self.huds[i].app) {
            self.huds[i].away = Away::AppHidden;
        } else {
            if !self.remember_away(i, true, false) {
                return;
            }
            self.huds[i].away = Away::Parked;
            let spot = self.driver.parking_spot(&self.driver.displays());
            self.driver.set_position(w, spot.0, spot.1);
            self.huds[i].parked_at = self.settle_in_corner(w);
            self.driver.set_listed(w, false);
        }
        self.huds[i].shown = false;
        let id = self.huds[i].id;
        let away = self.huds[i].away;
        self.note(format!("HUD {id}: put away on another Space ({away:?})"));
    }

    /// A window sent to the parking corner, sent again while more of it shows than the HUD window
    /// covers (A2.3).
    fn settle_in_corner(&mut self, w: WindowRef) -> Option<Rect> {
        let displays = self.driver.displays();
        let corner = self.driver.parking_spot(&displays);
        let bottom = displays
            .iter()
            .find(|d| {
                (d.frame.x + d.frame.w - corner.0).abs() < 1.0
                    && (d.frame.y + d.frame.h - corner.1).abs() < 1.0
            })
            .map(|d| d.usable.y + d.usable.h)
            .unwrap_or(corner.1);
        for _ in 1..4 {
            let Some(f) = self.driver.window(w).map(|w| w.frame) else {
                break;
            };
            if bottom - f.y <= HUD_WINDOW.1 {
                break;
            }
            self.driver.pump(0.03);
            self.driver.set_position(w, corner.0, corner.1);
        }
        self.driver.window(w).map(|w| w.frame)
    }

    /// HUD `i`'s window back into view, as quitting must (R7.3).
    fn restore(&mut self, i: usize) {
        let Some(w) = self.huds[i].window else { return };
        if self.huds[i].shown {
            return;
        }
        if self.huds[i].away == Away::Parked {
            let f = self.huds[i].frame;
            self.set_frame(w, f);
            self.driver.set_listed(w, true);
        }
        self.huds[i].hide_when_free = None;
        self.huds[i].hidden_while_parked = false;
        self.driver.set_app_hidden(self.huds[i].app, false);
        self.huds[i].shown = true;
        self.cross_off(w);
    }

    // MARK: Giving back (R2.5), and windows gone (R2.3, R2.4)

    fn give_back(&mut self, id: HudId) {
        let Some(i) = self.index(id) else { return };
        self.close_mode(false);
        if self.picking == Some(id) {
            self.close_picker("given back");
        }
        let hud = &self.huds[i];
        let w = hud.window;
        self.restore(i);
        if let (Some(w), Some(orig)) = (w, self.huds[i].original) {
            self.set_frame(w, orig);
        }
        if let Some(w) = w {
            self.driver.unwatch(w);
        }
        self.hide_frame(i);
        self.set_picture(i, None);
        self.huds.remove(i);
        self.note(format!("HUD {id} given back"));
        self.save_now();
        self.status_menu();
    }

    /// HUD `i`'s window has gone: closed, or its app quit (R2.3). The HUD keeps its id and fingerprint
    /// and waits for its id (R2.4); an app HudKata hid for it is shown again, as is one it hid while
    /// the window was parked (R5.2).
    fn lose(&mut self, i: usize, why: &str) {
        let Some(w) = self.huds[i].window else { return };
        self.snapshot(i);
        self.driver.unwatch(w);
        let h = &self.huds[i];
        if !h.shown && (h.away == Away::AppHidden || h.hidden_while_parked) {
            self.driver.set_app_hidden(h.app, false);
        }
        self.cross_off(w);
        self.hide_frame(i);
        self.set_picture(i, None);
        let h = &mut self.huds[i];
        h.window = None;
        h.number = 0;
        h.parked_at = None;
        h.hide_when_free = None;
        h.hidden_while_parked = false;
        h.shown = false;
        let id = h.id;
        self.note(format!("HUD {id}: its window has gone ({why})"));
    }

    /// The window HUD `s` had (R2.3): while its process lives, the window with its number, on any
    /// Space; else, of its app's windows on any running copy, the one its fingerprint scores best:
    /// for its id (not `strong_only`), of its app's main windows, splash screens and dialogs left
    /// out (R2.4).
    fn find(&self, s: &SavedHud, strong_only: bool) -> Option<Found> {
        let taken: Vec<WindowRef> = self.huds.iter().filter_map(|h| h.window).collect();
        if s.window_number != 0
            && self.same_process(s.pid, s.started, &s.boot)
            && let Some(w) = self.driver.window_numbered(s.pid, s.window_number)
        {
            if taken.contains(&w) {
                return None;
            }
            return Some(Found {
                w,
                app: s.pid,
                number: s.window_number,
                how: format!("the same window ({})", s.window_number),
                score: None,
            });
        }
        let bundle = s.bundle_id.as_deref()?;
        let print = Fingerprint {
            document: s.document.clone(),
            title: s.title.clone(),
            pattern: s.pattern_or_title(),
            frame: store::frame_of(&s.frame),
        };
        let mut found: Vec<(WindowRef, Pid)> = Vec::new();
        let mut candidates = Vec::new();
        for app in self.driver.apps_with(bundle) {
            let order = self.driver.front_to_back(app);
            for w in self.driver.windows_of(app, bundle) {
                if taken.contains(&w) {
                    continue;
                }
                let Some(win) = self.driver.window(w) else {
                    continue;
                };
                // Asked for by its id, a HUD takes its app's window, never a splash screen or a
                // dialog it shows (R2.4).
                if win.secondary && !strong_only {
                    continue;
                }
                let rank = order
                    .iter()
                    .position(|f| fingerprint::same_frame(*f, win.frame));
                candidates.push(Candidate {
                    document: win.document,
                    title: win.title,
                    frame: win.frame,
                    minimized: win.minimized,
                    rank,
                });
                found.push((w, app));
            }
        }
        let (k, score) = fingerprint::best(&print, &candidates, strong_only)?;
        let (w, app) = found[k];
        let mut how: Vec<&str> = Vec::new();
        if score.document {
            how.push("its document");
        }
        if score.exact {
            how.push("its very title");
        } else if score.title {
            how.push("its title");
        }
        if score.frame {
            how.push("its frame");
        }
        let how = if how.is_empty() {
            "its app alone".into()
        } else {
            how.join(", ")
        };
        Some(Found {
            w,
            app,
            number: self.driver.number(w).unwrap_or(0),
            how: format!("its app's window by {how}"),
            score: Some(score),
        })
    }

    /// HUD `i` bound to `found`: if its title pattern didn't match the window's title (found by its
    /// app, document or frame alone), the pattern, unless set by hand, is learned again from the
    /// title the window shows (R2.3), rather than widened by a title it may never have had.
    fn learn_again_unless_matched(&mut self, i: usize, found: &Found) {
        let h = &mut self.huds[i];
        if h.pattern_set || found.score.is_none_or(|s| s.title) {
            return;
        }
        h.pattern = None;
        let id = h.id;
        self.note(format!(
            "HUD {id}: its title didn't match; its title pattern is learned again"
        ));
    }

    /// A HUD's id with its window gone, or a launcher's, which has none yet (R2.4): of its app's
    /// windows, the best match bound and slid in from its edge, as any slide in is (by its title
    /// pattern, else the front-most). With none, its app, if it runs, is asked for a window; if it
    /// doesn't, it is started, if the HUD is to start it; and the window that comes is waited for
    /// ([`Self::launch_tick`]). Else, a short notice by its edge.
    fn bind_again(&mut self, id: HudId) {
        let Some(i) = self.index(id) else { return };
        if self.huds[i].launching.is_some() {
            return self.note(format!("HUD {id}: its window is waited for"));
        }
        let saved = self.snapshot(i);
        if let Some(found) = saved.as_ref().and_then(|s| self.find(s, false)) {
            return self.bind_found(i, found);
        }
        let Some(bundle) = saved.and_then(|s| s.bundle_id) else {
            return self.gone(i);
        };
        let now = self.driver.now();
        let running = self.driver.apps_with(&bundle).first().copied();
        let asked = match running {
            Some(app) => {
                self.ask_for_window(i, app, &bundle);
                self.note(format!("HUD {id}: its app, {bundle}, asked for a window"));
                true
            }
            None if self.huds[i].start_app => {
                if !self.driver.start_app(&bundle) {
                    self.note(format!("HUD {id}: its app, {bundle}, couldn't be started"));
                    return self.gone(i);
                }
                self.note(format!("HUD {id}: its app, {bundle}, started"));
                false
            }
            None => return self.gone(i),
        };
        self.launch_generation += 1;
        let generation = self.launch_generation;
        self.huds[i].launching = Some(Launching {
            generation,
            since: now,
            asked,
            running_since: running.map(|_| now),
        });
        self.driver.after(LAUNCH_POLL, Timer::Launch(generation));
    }

    /// A look for the window of a HUD whose app was started or asked for one (R2.4): bound and slid
    /// in once it shows. An app HudKata started that runs a while showing no window is asked for
    /// one; with no window [`LAUNCH_WAIT`] after the last of those, a short notice by its edge.
    fn launch_tick(&mut self, generation: u64) {
        let Some(i) = self
            .huds
            .iter()
            .position(|h| h.launching.is_some_and(|l| l.generation == generation))
        else {
            return;
        };
        let id = self.huds[i].id;
        let Some(mut l) = self.huds[i].launching.take() else {
            return;
        };
        if self.huds[i].window.is_some() {
            return;
        }
        let saved = self.snapshot(i);
        if let Some(found) = saved.as_ref().and_then(|s| self.find(s, false)) {
            return self.bind_found(i, found);
        }
        let now = self.driver.now();
        if !l.asked
            && let Some(bundle) = saved.and_then(|s| s.bundle_id)
            && let Some(&app) = self.driver.apps_with(&bundle).first()
        {
            let since = *l.running_since.get_or_insert(now);
            if now.saturating_sub(since) >= ASK_AFTER {
                self.ask_for_window(i, app, &bundle);
                self.note(format!(
                    "HUD {id}: its app, {bundle}, shows no window; asked for one"
                ));
                l.asked = true;
                l.since = now;
            }
        }
        if now.saturating_sub(l.since) >= LAUNCH_WAIT {
            self.note(format!(
                "HUD {id}: no window came in {} s",
                LAUNCH_WAIT.as_secs()
            ));
            return self.gone(i);
        }
        self.huds[i].launching = Some(l);
        self.driver.after(LAUNCH_POLL, Timer::Launch(generation));
    }

    /// Asks `app`, a running copy of `bundle`, for a window for HUD `i` (R2.4), never bringing up
    /// another HUD's: the HUDs' windows are skipped, and one out of sight by its app hidden is parked
    /// first, so that the app shown, as asking it shows it, doesn't show that window.
    fn ask_for_window(&mut self, i: usize, app: Pid, bundle: &str) {
        for j in 0..self.huds.len() {
            let h = &self.huds[j];
            if j != i && h.window.is_some() && h.app == app && !h.shown && h.away == Away::AppHidden
            {
                self.park_while_hidden(j);
            }
        }
        let taken: Vec<WindowRef> = self.huds.iter().filter_map(|h| h.window).collect();
        self.driver.reopen(app, bundle, &taken);
    }

    /// HUD `j`'s window, out of sight by its app hidden, parked instead, and its app shown: still
    /// out of sight, as its app is shown for another HUD (R2.4, R5.2). Written down first as parked
    /// with its app hidden, so that a crash at any step brings it back, then, its app shown, as
    /// parked only (R2.7). Not written down, it is brought back into view, as its app shown shows it.
    fn park_while_hidden(&mut self, j: usize) {
        let Some(w) = self.huds[j].window else { return };
        let id = self.huds[j].id;
        if !self.remember_away(j, true, true) {
            self.restore(j);
            self.dock(j);
            self.decorate(j, None);
            return self.note(format!(
                "HUD {id}: not written down, so brought back as its app is shown for another HUD"
            ));
        }
        let spot = self.driver.parking_spot(&self.driver.displays());
        self.driver.set_position(w, spot.0, spot.1);
        self.huds[j].parked_at = self.settle_in_corner(w);
        self.driver.set_listed(w, false);
        self.huds[j].away = Away::Parked;
        self.driver.set_app_hidden(self.huds[j].app, false);
        // Not written, the list still brings it back, its app shown again as it is already.
        self.remember_away(j, true, false);
        self.note(format!("HUD {id}: parked, its app shown for another HUD"));
    }

    /// The short notice that HUD `i`'s window has gone, by its edge (R2.4).
    fn gone(&mut self, i: usize) {
        let (id, edge) = (self.huds[i].id, self.huds[i].edge);
        if let Some(d) = self.display_of(i) {
            self.driver.notice(
                &format!("HUD {id}: its window has gone"),
                places::notice(&d, edge),
            );
        }
        self.note(format!("HUD {id}: its window has gone"));
    }

    /// HUD `i` takes `found`, a window of its app, where it stands: its picture there, out of sight
    /// at once, then in from its edge (R2.4). A launcher's first window keeps the frame it showed at
    /// as the one it had before it was bound (R2.2).
    fn bind_found(&mut self, i: usize, found: Found) {
        let (w, app) = (found.w, found.app);
        let id = self.huds[i].id;
        // A window waited for comes while the rolodex is open: it takes the focus as it slides in,
        // so the rolodex closes, as another window taking the keyboard closes it (R10.7).
        self.input_elsewhere(&format!("HUD {id}'s window came"));
        let original = self.huds[i]
            .original
            .or_else(|| self.driver.window(w).map(|w| w.frame));
        self.attach(i, w, app, original);
        self.learn_again_unless_matched(i, &found);
        // An app in full screen on its display, where no HUD can slide over one: bound where it
        // stands, a short notice saying why it doesn't slide in (R6.4).
        if self.kept_out_by_full_screen(i) {
            let did = self.not_over_full_screen(i);
            self.note(format!(
                "HUD {id} bound again, {}: where it stands, {did}",
                found.how
            ));
            self.save_now();
            return self.status_menu();
        }
        let park = self.others(i) > 0;
        let did = match self.driver.window(w).filter(|_| self.in_view(i)) {
            // Not written down, it can't go out of sight to slide in: it is docked where it is.
            Some(win) if self.write_down(i, park) => {
                if self.take_picture(i).is_none() {
                    self.set_picture(i, None);
                }
                self.put_out_of_sight(i, park);
                self.huds[i].shown = false;
                let docked = self
                    .docked(i, (win.frame.w, win.frame.h))
                    .unwrap_or(win.frame);
                self.huds[i].frame = docked;
                self.slide_in(i)
            }
            _ => {
                self.dock(i);
                self.driver.raise(w);
                self.driver.activate(app);
                self.watch_keyboard();
                "brought forward".into()
            }
        };
        self.note(format!("HUD {id} bound again, {}: {did}", found.how));
        self.save_now();
        self.status_menu();
    }

    /// HUD `id` takes back `w` after a restart (R2.8): out of sight with no slide, but pinned, which
    /// stays shown, and minimized, which is left as it is. A window already out of sight (a crash left
    /// it so) is taken as it is.
    fn adopt(&mut self, id: HudId, w: WindowRef, app: Pid, number: u32, s: &SavedHud) -> String {
        let i = self.index(id).expect("loaded");
        let displays = self.driver.displays();
        let corner = self.driver.parking_spot(&displays);
        let now = self.driver.window(w).map(|w| w.frame);
        let hidden = self.driver.app_hidden(app);
        let parked = now.is_some_and(|f| places::looks_parked(f, corner));
        {
            let h = &mut self.huds[i];
            h.window = Some(w);
            h.app = app;
            h.number = number;
        }
        self.driver.watch(w);
        if hidden || parked {
            let kept = store::frame_of(&s.frame);
            let h = &mut self.huds[i];
            h.frame = kept.or(now).unwrap_or(h.frame);
            h.away = if hidden {
                Away::AppHidden
            } else {
                Away::Parked
            };
            h.parked_at = if parked { now } else { None };
            h.shown = false;
            if !h.pinned {
                // Parked, it is HudKata's to bring back; its app hidden may be the user's doing, so
                // isn't written down to show.
                if !parked || self.remember_away(i, true, false) {
                    return format!("taken back out of sight ({:?})", self.huds[i].away);
                }
                self.restore(i);
                self.dock(i);
                self.decorate(i, None);
                return "taken back out of sight, not written down: brought back".into();
            }
            self.restore(i);
            self.dock(i);
            self.decorate(i, None);
            return "taken back out of sight, and, pinned, brought back".into();
        }
        self.huds[i].shown = true;
        if self.driver.window(w).is_some_and(|w| w.minimized) {
            return "taken back, minimized: left as it is".into();
        }
        self.dock(i);
        if self.huds[i].pinned {
            self.decorate(i, None);
            self.watch_keyboard();
            return "taken back, pinned: shown".into();
        }
        if !self.stow(i) {
            self.decorate(i, None);
            self.watch_keyboard();
            return "taken back, not written down: shown".into();
        }
        format!("taken back, then out of sight ({:?})", self.huds[i].away)
    }

    /// Out of sight with no slide (R2.8): a picture for the next slide in, then parked, or, an app's
    /// only window, its app hidden. False, it couldn't be written down (R2.7), and stays.
    fn stow(&mut self, i: usize) -> bool {
        let Some(w) = self.huds[i].window else {
            return true;
        };
        let Some(win) = self.driver.window(w) else {
            return true;
        };
        self.huds[i].frame = win.frame;
        let park = self.others(i) > 0;
        if !self.write_down(i, park) {
            return false;
        }
        self.hide_frame(i);
        if self.take_picture(i).is_none() {
            self.set_picture(i, None);
        }
        self.huds[i].hide_when_free = None;
        self.huds[i].hidden_while_parked = false;
        self.put_out_of_sight(i, park);
        self.huds[i].shown = false;
        true
    }

    // MARK: Out of sight, written down (R2.7)

    /// Whether `pid` is still the process that started at `started`, in `boot` (R2.3): the driver's
    /// start is one a change to the clock doesn't move.
    fn same_process(&self, pid: Pid, started: f64, boot: &str) -> bool {
        boot == self.driver.boot()
            && self
                .driver
                .started(pid)
                .is_some_and(|s| (s - started).abs() < 1.0)
    }

    /// HUD `i`'s window written down as out of sight, before it is: parked, its app hidden, or both,
    /// and where it showed. False, the list couldn't be written: the list is as it was, the user is
    /// told why, and the window mustn't go.
    ///
    /// A write is the file and its folder synced to the disk, which the slide waits for: some
    /// milliseconds on an SSD (5 ms at the median, 11 at most, on a Linux VM's XFS), more on a busy
    /// or spinning disk. So the list is written only when what it says changes: an entry as it was
    /// isn't written again.
    fn remember_away(&mut self, i: usize, parked: bool, app_hidden: bool) -> bool {
        let h = &self.huds[i];
        let Some(w) = h.window else { return true };
        let entry = OutOfSight {
            pid: h.app,
            started: self.driver.started(h.app).unwrap_or(0.0),
            boot: self.driver.boot(),
            window_number: self.driver.number(w).unwrap_or(h.number),
            title: self.driver.window(w).map(|w| w.title).unwrap_or_default(),
            parked,
            app_hidden,
            frame: store::kept(h.frame),
        };
        if self.away.iter().any(|(x, e)| *x == w && *e == entry) {
            return true;
        }
        let was = self.away.clone();
        self.away.retain(|(x, _)| *x != w);
        self.away.push((w, entry));
        let Err(why) = self.write_away() else {
            return true;
        };
        self.away = was;
        let id = self.huds[i].id;
        let text = format!("HUD {id}: can't remember it out of sight: {why}");
        if let Some(d) = self.display_of(i) {
            let at = places::notice(&d, self.huds[i].edge);
            self.driver.notice(&text, at);
        }
        self.note(text);
        false
    }

    /// `w` crossed off, back in view or gone.
    fn cross_off(&mut self, w: WindowRef) {
        let before = self.away.len();
        self.away.retain(|(x, _)| *x != w);
        if self.away.len() != before {
            self.write_away_or_say();
        }
    }

    fn write_away(&mut self) -> Result<(), String> {
        let list: Vec<OutOfSight> = self.away.iter().map(|(_, e)| e.clone()).collect();
        self.driver
            .save_out_of_sight(&store::write_out_of_sight(&list))
    }

    /// The list written, as a window back in view is crossed off: not written, the window is in view
    /// all the same, and a HudKata after a crash brings back what is in view already; it is noted.
    fn write_away_or_say(&mut self) {
        if let Err(why) = self.write_away() {
            self.note(format!(
                "the windows out of sight couldn't be written: {why}"
            ));
        }
    }

    /// As HudKata starts, the windows a HudKata before it left out of sight (it crashed, or the
    /// computer lost power) brought back into view, each still there: its app shown, and, parked,
    /// moved back where it showed and listed again. Then the list is empty.
    fn bring_back_left_out_of_sight(&mut self) {
        let Some(text) = self.driver.load_out_of_sight() else {
            return;
        };
        let list = store::read_out_of_sight(&text);
        if list.is_empty() {
            return;
        }
        let displays = self.driver.displays();
        for e in list {
            let title = &e.title;
            let w = (e.window_number != 0)
                .then(|| self.driver.window_numbered(e.pid, e.window_number))
                .flatten();
            // Its process by its start; or, should that not match, by its owning the window still,
            // with the title it had: a window number isn't another process's while its own lives.
            let owns = w.is_some_and(|w| {
                self.driver
                    .window(w)
                    .is_some_and(|win| win.app == e.pid && win.title == e.title)
            });
            if !owns && !self.same_process(e.pid, e.started, &e.boot) {
                self.note(format!(
                    "{title}, left out of sight: its app has gone, as HudKata starts"
                ));
                continue;
            }
            if e.app_hidden {
                self.driver.set_app_hidden(e.pid, false);
            }
            match w {
                Some(w) if e.parked => {
                    if let Some(f) = store::frame_of(&e.frame) {
                        let f = places::in_sight(&displays, f);
                        self.set_frame(w, f);
                        self.driver.wait_moved(w, None, Some((f.x, f.y)));
                    }
                    self.driver.set_listed(w, true);
                }
                Some(_) => {}
                None if e.app_hidden => {}
                None => {
                    self.note(format!(
                        "{title}, left out of sight: its window has gone, as HudKata starts"
                    ));
                    continue;
                }
            }
            // The app says it's shown before its window is on the screen again: waited for, so
            // the HUD that takes it back (R2.8) has its picture.
            if e.app_hidden
                && let Some(w) = w
            {
                self.driver.wait_on_screen(w, true, 0.5);
            }
            self.note(format!(
                "{title}, left out of sight: back into view as HudKata starts"
            ));
        }
        self.write_away_or_say();
    }

    // MARK: Kept across a restart (R1.4)

    fn snapshot(&mut self, i: usize) -> Option<SavedHud> {
        let h = &self.huds[i];
        let Some(w) = h.window else {
            let mut s = h.saved.clone()?;
            s.id = h.id.to_string();
            s.edge = h.edge.name().into();
            s.display = Some(h.display.clone());
            s.pinned = h.pinned;
            s.duration_ms = h.duration.get().as_millis() as u32;
            s.slide_out_when_focus_leaves = h.slide_out;
            s.start_app = h.start_app;
            s.pattern = h.pattern.clone();
            s.pattern_set = h.pattern_set;
            // Its window has gone: there is no window to take back by its number (R2.3).
            s.window_number = 0;
            self.huds[i].saved = Some(s.clone());
            return Some(s);
        };
        let win = self.driver.window(w);
        let number = if h.shown {
            self.driver.number(w).unwrap_or(h.number)
        } else {
            h.number
        };
        let old = h.saved.clone().unwrap_or_default();
        let (started, boot) = match self.driver.started(h.app) {
            Some(s) => (s, self.driver.boot()),
            None => (old.started, old.boot),
        };
        let seen = win
            .as_ref()
            .map(|w| w.title.clone())
            .filter(|t| !t.is_empty());
        // The title pattern learned from what the window shows, unless set by hand (R2.3).
        if let Some(t) = &seen
            && !h.pattern_set
        {
            let learned = match &h.pattern {
                Some(p) => crate::pattern::learn(p, t),
                None => crate::pattern::escape(t),
            };
            self.huds[i].pattern = Some(learned);
        }
        let h = &self.huds[i];
        let title = seen.unwrap_or(old.title);
        let s = SavedHud {
            id: h.id.to_string(),
            edge: h.edge.name().into(),
            display: Some(h.display.clone()),
            pinned: h.pinned,
            pid: h.app,
            started,
            boot,
            window_number: number,
            // Its app as first known: a launcher's, as chosen (R2.4).
            bundle_id: old.bundle_id.or_else(|| self.driver.bundle(h.app)),
            title,
            document: win.and_then(|w| w.document).or(old.document),
            frame: store::kept(h.frame),
            original: h.original.map(store::kept),
            pattern: h.pattern.clone(),
            pattern_set: h.pattern_set,
            duration_ms: h.duration.get().as_millis() as u32,
            slide_out_when_focus_leaves: h.slide_out,
            start_app: h.start_app,
            app_name: old.app_name.or_else(|| self.driver.app_name(h.app)),
        };
        let h = &mut self.huds[i];
        h.number = number;
        h.saved = Some(s.clone());
        Some(s)
    }

    /// The HUDs, written if they changed since last time (R1.4).
    pub fn save_now(&mut self) {
        if self.loading {
            return;
        }
        let list: Vec<SavedHud> = (0..self.huds.len())
            .filter_map(|i| self.snapshot(i))
            .collect();
        let text = store::write(&list);
        if self.last_saved.as_deref() != Some(text.as_str()) {
            self.driver.save(&text);
            self.last_saved = Some(text);
        }
    }

    // MARK: The frame (R4.9), and resizing by its tab (R2.6)

    fn decorate(&mut self, i: usize, lowered: Option<bool>) {
        let h = &self.huds[i];
        let Some(w) = h.window else {
            return self.hide_frame(i);
        };
        if !h.shown || h.dragged_from.is_none() && !self.in_view(i) {
            return self.hide_frame(i);
        }
        let lowered = lowered.unwrap_or(self.huds[i].frame_lowered == Some(true));
        let h = &self.huds[i];
        let view = FrameView {
            id: h.id,
            window: h.frame,
            edge: h.edge,
            pinned: h.pinned,
            above: if lowered { Some(w) } else { None },
        };
        self.driver.show_frame(view);
        self.huds[i].frame_lowered = Some(lowered);
    }

    fn hide_frame(&mut self, i: usize) {
        if self.huds[i].frame_lowered.take().is_some() {
            self.driver.hide_frame(self.huds[i].id);
        }
    }

    fn resize(&mut self, id: HudId, dx: f64, dy: f64) {
        let Some(i) = self.index(id) else { return };
        let (Some(w), Some(start)) = (self.huds[i].window, self.huds[i].dragged_from) else {
            return;
        };
        if !self.huds[i].shown {
            return;
        }
        self.huds[i].drag = Some((dx, dy));
        let Some(d) = self.display_of(i) else { return };
        // No more than 90% of its display either way, as a moved HUD (R4.1), and within its usable
        // area.
        let room = places::capped((d.usable.w, d.usable.h), &d);
        let size = crate::frame::resized(self.huds[i].edge, start, (dx, dy), room);
        // Moved first, then sized, then moved again: an app holds a window's size to what fits on
        // its display from where it is, so a bottom HUD sized where it stands couldn't grow.
        if let Some(target) = self.docked(i, size) {
            self.set_frame(w, target);
        }
        let actual = self
            .driver
            .window(w)
            .map(|w| (w.frame.w, w.frame.h))
            .unwrap_or(size);
        if let Some(at) = self.docked(i, actual) {
            self.driver.set_position(w, at.x, at.y);
        }
        self.huds[i].frame = self
            .driver
            .window(w)
            .map(|w| w.frame)
            .unwrap_or(self.huds[i].frame);
        self.decorate(i, None);
    }

    /// A click on a HUD's tab (R4.9): unpinned, it is pinned; pinned, the pin goes and it slides out.
    fn tab_clicked(&mut self, id: HudId) {
        self.input_elsewhere(&format!("HUD {id}'s tab clicked"));
        let Some(i) = self.index(id) else { return };
        if !self.huds[i].shown {
            return;
        }
        if !self.huds[i].pinned {
            self.set_pinned(i, true);
            return;
        }
        self.set_pinned(i, false);
        if self.huds[i].shown && self.in_view(i) {
            let did = self.slide_out(i);
            self.note(format!("HUD {id}: {did}"));
        }
    }

    fn set_pinned(&mut self, i: usize, on: bool) {
        if self.huds[i].pinned == on {
            return;
        }
        self.huds[i].pinned = on;
        let id = self.huds[i].id;
        self.note(format!(
            "HUD {id}: {}",
            if on { "pinned" } else { "unpinned" }
        ));
        if self.huds[i].frame_lowered.is_some() {
            self.decorate(i, None);
        }
        self.save_now();
    }

    // MARK: Staying docked (R2.6), and parked (R5.2)

    fn changed(&mut self, w: WindowRef, moved: bool) {
        let Some(i) = self.huds.iter().position(|h| h.window == Some(w)) else {
            return;
        };
        let now = self.driver.now();
        self.huds[i].last_change = now;
        if self.huds[i].dragged_from.is_some() {
            return;
        }
        let id = self.huds[i].id;
        if !self.huds[i].shown {
            if self.huds[i].away == Away::Parked && !self.huds[i].repark_pending {
                self.huds[i].repark_pending = true;
                self.driver.after(POLL, Timer::Repark(id));
            }
            return;
        }
        if self.huds[i].redock_pending {
            return;
        }
        self.huds[i].redock_pending = true;
        self.huds[i].change_was_move = moved;
        self.huds[i].size_before = (self.huds[i].frame.w, self.huds[i].frame.h);
        self.driver.after(POLL, Timer::Redock(id));
    }

    /// A move or resize HudKata didn't make: once the mouse is up and the window has been still for
    /// 400 ms, back to its edge (R2.6). A drag that began as a move and changed the size is the system
    /// tiling it: the size from before comes back.
    fn redock(&mut self, id: HudId) {
        let Some(i) = self.index(id) else { return };
        let now = self.driver.now();
        if self.driver.mouse_down() || now.saturating_sub(self.huds[i].last_change) < STILL {
            self.driver.after(POLL, Timer::Redock(id));
            return;
        }
        self.huds[i].redock_pending = false;
        let Some(w) = self.huds[i].window.filter(|_| self.huds[i].shown) else {
            return;
        };
        let Some(current) = self.driver.window(w).map(|w| w.frame) else {
            return;
        };
        let before = self.huds[i].size_before;
        let mut size = (current.w, current.h);
        let tiled = self.huds[i].change_was_move && size != before && before != (0.0, 0.0);
        if tiled {
            size = before;
            self.driver.set_size(w, size.0, size.1);
        }
        let Some(target) = self.docked(i, size) else {
            return;
        };
        if !tiled && (current.x - target.x).abs() <= 0.5 && (current.y - target.y).abs() <= 0.5 {
            self.huds[i].frame = current;
            return;
        }
        self.driver.set_position(w, target.x, target.y);
        self.huds[i].frame = self.driver.window(w).map(|w| w.frame).unwrap_or(target);
        let frame = self.huds[i].frame;
        self.note(format!(
            "HUD {id}: redocked{} at {frame:?}",
            if tiled { ", untiled" } else { "" }
        ));
        self.decorate(i, None);
    }

    /// A parked window the system moved: once still, back where it was parked (R5.2).
    fn repark(&mut self, id: HudId) {
        let Some(i) = self.index(id) else { return };
        let now = self.driver.now();
        if now.saturating_sub(self.huds[i].last_change) < STILL {
            self.driver.after(POLL, Timer::Repark(id));
            return;
        }
        self.huds[i].repark_pending = false;
        let h = &self.huds[i];
        let (Some(w), Some(want)) = (h.window, h.parked_at) else {
            return;
        };
        if h.shown || h.away != Away::Parked {
            return;
        }
        let Some(now) = self.driver.window(w).map(|w| w.frame) else {
            return;
        };
        if now.distance(want) <= 2.0 {
            return;
        }
        self.set_frame(w, want);
        self.note(format!("HUD {id}: re-parked from {now:?}"));
    }

    // MARK: The focus (R4.7)

    fn watch_keyboard(&mut self) {
        if !self.keyboard_watch {
            self.keyboard_watch = true;
            for h in &mut self.huds {
                h.keyboard_had = None;
            }
            self.driver.after(KEYBOARD, Timer::Keyboard);
        }
    }

    /// While a HUD is shown, a look at which app has the keyboard: another app's panel can take it
    /// without making its app active, which no notification tells (R4.7).
    fn keyboard_tick(&mut self) {
        let any = self
            .huds
            .iter()
            .any(|h| h.window.is_some() && (h.shown || h.hide_when_free.is_some()));
        if !any {
            self.keyboard_watch = false;
            return;
        }
        self.driver.after(KEYBOARD, Timer::Keyboard);
        let Some(k) = self.driver.keyboard_app() else {
            return;
        };
        let ours = self.driver.our_app();
        for i in 0..self.huds.len() {
            let h = &self.huds[i];
            if h.window.is_none() || h.keyboard_had == Some(k) {
                continue;
            }
            self.huds[i].keyboard_had = Some(k);
            let h = &self.huds[i];
            if !h.shown {
                // An only window parked while a panel held the keyboard: its app hidden once the panel
                // lets it go (R5.2).
                if let Some(holder) = h.hide_when_free
                    && k != holder
                    && k != ours
                {
                    let (app, id) = (h.app, h.id);
                    self.huds[i].hide_when_free = None;
                    // Not written down, it stays parked, its app not hidden (R2.7).
                    if self.remember_away(i, true, true) {
                        self.driver.set_app_hidden(app, true);
                        self.huds[i].hidden_while_parked = true;
                        self.note(format!(
                            "HUD {id}: the panel let the keyboard go; its app hidden"
                        ));
                    }
                }
                continue;
            }
            if k != h.app && k != ours {
                let id = h.id;
                self.focus_moved(id);
            }
        }
    }

    /// The focus moved. The frame goes at once when the focus leaves, and comes back with it (R4.9);
    /// once the focus has settled, a shown HUD whose window hasn't it slides out (R4.7). While
    /// HudKata has the keyboard, it hasn't left: it is judged once that's over. A HUD left on another
    /// Space is put away there (R6.3.2).
    fn focus_moved(&mut self, id: HudId) {
        let Some(i) = self.index(id) else { return };
        if !self.huds[i].shown || self.huds[i].window.is_none() {
            return;
        }
        if !self.in_view(i) {
            self.hide_frame(i);
        } else if !self.early(i) && !self.has_keyboard() && !self.has_focus(i) {
            if self.huds[i].pinned {
                self.decorate(i, Some(true))
            } else {
                self.hide_frame(i)
            }
        }
        self.huds[i].settle += 1;
        let g = self.huds[i].settle;
        self.driver.after(SETTLE, Timer::Settle(id, g));
    }

    fn early(&self, i: usize) -> bool {
        self.driver
            .now()
            .saturating_sub(self.huds[i].last_slide_end)
            <= EARLY
    }

    fn settled(&mut self, id: HudId, g: u64) {
        let Some(i) = self.index(id) else { return };
        if self.huds[i].settle != g {
            return;
        }
        if self.has_keyboard() {
            self.driver.after(SETTLE, Timer::Settle(id, g));
            return;
        }
        if !self.huds[i].shown || self.huds[i].window.is_none() {
            return;
        }
        if !self.in_view(i) {
            return self.put_away(i);
        }
        if self.has_focus(i) {
            return self.decorate(i, Some(false));
        }
        if self.huds[i].pinned {
            return self.decorate(i, Some(true));
        }
        self.hide_frame(i);
        if self.early(i) {
            return;
        }
        if !self.huds[i].slide_out {
            return self.note(format!("HUD {id}: the focus left it; it stays, as set"));
        }
        self.note(format!("HUD {id}: the focus left it; sliding out"));
        let did = self.slide_out(i);
        self.note(format!("HUD {id}: {did}"));
    }

    /// A press outside HudKata (R4.9): on another window, a shown HUD's frame goes at once (or, pinned,
    /// goes just above its window); the focus is judged after, as ever.
    fn pressed(&mut self, at: (f64, f64)) {
        for i in 0..self.huds.len() {
            let h = &self.huds[i];
            let Some(w) = h.window else { continue };
            if !h.shown || h.frame_lowered != Some(false) {
                continue;
            }
            if self.driver.press_target(at, h.app, w) == PressTarget::Keeps {
                continue;
            }
            let id = h.id;
            if self.huds[i].pinned {
                self.decorate(i, Some(true))
            } else {
                self.hide_frame(i)
            }
            self.focus_moved(id);
        }
    }

    // MARK: Displays (R6.5, R10.1)

    fn displays_changed(&mut self) {
        self.note("the displays changed".into());
        self.place_hud_window();
        // A shown HUD docks again: on its display, or, that one gone, the same edge of the main one.
        for i in 0..self.huds.len() {
            if self.huds[i].shown && self.huds[i].window.is_some() {
                self.dock(i);
                self.decorate(i, None);
            }
        }
    }

    // MARK: Menus (R7.1, R10.3)

    fn hud_menu(&mut self, id: HudId) {
        self.input_elsewhere(&format!("HUD {id}'s menu"));
        let Some(h) = self.hud(id) else { return };
        let mut items = Vec::new();
        for e in Edge::ALL {
            let title = format!("{}{}", e.name()[..1].to_uppercase(), &e.name()[1..]);
            items.push(MenuEntry::Item {
                title,
                checked: h.edge == e,
                choice: Choice::Edge(id, e),
            });
        }
        let displays = self.driver.displays();
        if displays.len() > 1 {
            items.push(MenuEntry::Separator);
            let own = places::display_or_main(&displays, &h.display).map(|d| d.key.clone());
            for d in &displays {
                items.push(MenuEntry::Item {
                    title: d.name.clone(),
                    checked: Some(&d.key) == own.as_ref(),
                    choice: Choice::Display(id, d.key.clone()),
                });
            }
        }
        items.push(MenuEntry::Separator);
        items.push(MenuEntry::Item {
            title: "Pin".into(),
            checked: h.pinned,
            choice: Choice::Pin(id),
        });
        items.push(MenuEntry::Item {
            title: "Change id".into(),
            checked: false,
            choice: Choice::ChangeId(id),
        });
        items.push(MenuEntry::Separator);
        items.push(MenuEntry::Item {
            title: "Remove from HUD".into(),
            checked: false,
            choice: Choice::Remove(id),
        });
        self.note(format!("HUD {id}: its menu"));
        self.driver.menu(items);
    }

    /// A HUD's line in the menu bar item's menu (R7.1), and its sector's label (R10.3).
    fn hud_line(&self, h: &Hud) -> String {
        let app = h.window.and_then(|_| self.driver.app_name(h.app));
        match (app, h.window.and_then(|w| self.driver.window(w))) {
            (Some(a), Some(w)) if !w.title.is_empty() => format!("{}  {a} — {}", h.id, w.title),
            (Some(a), _) => format!("{}  {a}", h.id),
            // A launcher, whose window hasn't come yet: its app (R2.4).
            _ => match h
                .saved
                .as_ref()
                .filter(|s| s.title.is_empty() && s.frame.is_empty())
                .and_then(|s| s.app_name.as_deref())
            {
                Some(name) => format!("{}  {name}", h.id),
                None => format!("{}  (its window has gone)", h.id),
            },
        }
    }

    fn status_menu(&mut self) {
        let mut items = Vec::new();
        for h in &self.huds {
            items.push(MenuEntry::Item {
                title: self.hud_line(h),
                checked: false,
                choice: Choice::Toggle(h.id),
            });
        }
        if !items.is_empty() {
            items.push(MenuEntry::Separator);
        }
        items.push(MenuEntry::Item {
            title: "Make the front window a HUD".into(),
            checked: false,
            choice: Choice::MakeHud,
        });
        items.push(MenuEntry::Item {
            title: "Settings…".into(),
            checked: false,
            choice: Choice::Settings,
        });
        items.push(MenuEntry::Separator);
        items.push(MenuEntry::Item {
            title: "Quit HudKata".into(),
            checked: false,
            choice: Choice::Quit,
        });
        self.driver.status_menu(items);
    }

    /// The settings the Settings window saved (R7.2): the prefix, or none; and HudKata's own Reduce
    /// motion (R9.1).
    fn configure(&mut self, settings: &crate::settings::Settings, default: Modifier) {
        if settings.reduce_motion != self.own_reduce_motion {
            self.own_reduce_motion = settings.reduce_motion;
            self.note(format!(
                "HudKata's own reduce motion: {}",
                if settings.reduce_motion { "on" } else { "off" }
            ));
        }
        let key = settings.prefix_key(default);
        self.take_prefix(key);
        self.note(format!("settings: prefix {key:?}"));
    }

    /// The changes to HUDs the Settings window asked for (R7.2): a launcher made (R2.4), the edge,
    /// the display and the pin made as their menu choices would, the rest set; one for a HUD that's
    /// gone, nothing.
    fn requested(&mut self, requests: &[crate::settings::Request]) {
        use crate::settings::Request;
        // The ids whose launcher was refused: the requests after it were for that launcher, not
        // for the HUD there.
        let mut refused: Vec<HudId> = Vec::new();
        for r in requests {
            if r.id().is_some_and(|id| refused.contains(&id)) {
                continue;
            }
            if let (Request::Launcher { app, name, .. }, Some(id)) = (r, r.id()) {
                if !self.make_launcher(id, app, name.as_deref()) {
                    refused.push(id);
                }
                continue;
            }
            let Some((id, i)) = r.id().and_then(|id| Some((id, self.index(id)?))) else {
                continue;
            };
            match r {
                Request::StartApp { on, .. } => {
                    self.huds[i].start_app = *on;
                    self.note(format!(
                        "HUD {id}: {} its app when it isn't running",
                        if *on { "starts" } else { "doesn't start" }
                    ));
                }
                Request::Duration { ms, .. } => {
                    self.huds[i].duration = duration_of(*ms);
                    self.note(format!("HUD {id}: its slide takes {} ms", ms.min(&1000)));
                }
                Request::SlideOut { on, .. } => {
                    self.huds[i].slide_out = *on;
                    self.note(format!(
                        "HUD {id}: {} when the focus leaves",
                        if *on { "slides out" } else { "stays" }
                    ));
                    // Turned on, the focus is judged at once, as when the pin is taken away.
                    if *on {
                        self.focus_moved(id);
                    }
                }
                Request::Pattern { pattern, .. } => {
                    let by_hand = pattern.as_deref().filter(|p| !p.is_empty());
                    let h = &mut self.huds[i];
                    h.pattern_set = by_hand.is_some();
                    h.pattern = match by_hand {
                        Some(p) => Some(p.to_string()),
                        // Learned again, from the title its window shows now, or last showed.
                        None => h
                            .window
                            .and_then(|w| self.driver.window(w))
                            .map(|w| w.title)
                            .filter(|t| !t.is_empty())
                            .or_else(|| h.saved.as_ref().map(|s| s.title.clone()))
                            .map(|t| crate::pattern::escape(&t)),
                    };
                    self.note(format!(
                        "HUD {id}: its title pattern {}",
                        match by_hand {
                            Some(p) => format!("set: {p}"),
                            None => "learned".into(),
                        }
                    ));
                }
                _ => {
                    if let Some(c) = r.choice(self.huds[i].pinned) {
                        self.chose(c);
                    }
                }
            }
        }
        self.save_now();
    }

    /// A launcher at `id` (R2.4): a HUD with no window yet, known by its app `bundle` (and its title
    /// pattern), which starts its app; on the top edge of the main display. A HUD with no window
    /// already at `id` is given this app instead; one with a window stays as it is. Whether it was
    /// made, or given the app.
    fn make_launcher(&mut self, id: HudId, bundle: &str, name: Option<&str>) -> bool {
        match self.index(id) {
            Some(i) if self.huds[i].window.is_some() => {
                self.note(format!("HUD {id} has its window: not a launcher"));
                return false;
            }
            Some(i) => {
                let h = &mut self.huds[i];
                let mut s = h.saved.clone().unwrap_or_default();
                if s.bundle_id.as_deref() != Some(bundle) {
                    // Another app: what was known of the last one's window is no use.
                    s = SavedHud {
                        id: id.to_string(),
                        bundle_id: Some(bundle.into()),
                        app_name: name.map(Into::into),
                        ..SavedHud::default()
                    };
                    h.original = None;
                    h.launching = None;
                    if !h.pattern_set {
                        h.pattern = None;
                    }
                } else if name.is_some() {
                    s.app_name = name.map(Into::into);
                }
                h.saved = Some(s);
                self.note(format!("HUD {id}: its app is {bundle}"));
            }
            None => {
                let main = self
                    .driver
                    .displays()
                    .first()
                    .map(|d| d.key.clone())
                    .unwrap_or_default();
                let mut h = Hud::new(id, Edge::Top, main);
                h.start_app = true;
                h.saved = Some(SavedHud {
                    id: id.to_string(),
                    bundle_id: Some(bundle.into()),
                    app_name: name.map(Into::into),
                    start_app: true,
                    ..SavedHud::default()
                });
                self.huds.push(h);
                self.huds.sort_by_key(|h| h.id);
                self.note(format!("HUD {id}: a launcher for {bundle}"));
            }
        }
        self.save_now();
        self.status_menu();
        true
    }

    fn chose(&mut self, c: Choice) {
        match c {
            Choice::Edge(id, e) => self.move_hud(id, Some(e), None),
            Choice::Display(id, k) => self.move_hud(id, None, Some(k)),
            Choice::Pin(id) => {
                // Unlike the menu's other choices, Pin leaves HUD mode open (R10.3).
                if let Some(i) = self.index(id) {
                    let on = !self.huds[i].pinned;
                    self.set_pinned(i, on);
                    if !on {
                        self.focus_moved(id);
                    }
                }
            }
            Choice::ChangeId(id) => self.open_picker(id, false),
            Choice::Remove(id) => self.give_back(id),
            Choice::Toggle(id) => self.toggle(id),
            Choice::MakeHud => match self.focused_here() {
                Some((app, w)) => {
                    self.remembered = Some((app, w));
                    match self.remembered_hud() {
                        Some(id) => self.note(format!("HUD {id} already")),
                        None => self.bind_new(app, w, Edge::Top),
                    }
                }
                None => self.note("make a HUD: no window".into()),
            },
            Choice::Settings => {
                // Opened on the HUD whose window has the focus (R7.2).
                let focused = self
                    .focused_here()
                    .and_then(|(_, w)| self.huds.iter().find(|h| h.window == Some(w)))
                    .map(|h| h.id);
                self.driver.open_settings(focused)
            }
            Choice::Quit => self.quit(),
        }
    }

    // MARK: The id picker (R10.6)

    fn open_picker(&mut self, id: HudId, auto_close: bool) {
        self.input_elsewhere("the id picker");
        let Some(i) = self.index(id) else { return };
        self.close_mode(false);
        let h = &self.huds[i];
        let display = self.display_of(i);
        let center = match (h.shown, display.as_ref()) {
            (true, Some(d)) => {
                let f = h.frame;
                places_center(places_mid(f), d)
            }
            (false, Some(d)) => places_center(places_mid(d.frame), d),
            _ => places_mid(h.frame),
        };
        let used = self
            .huds
            .iter()
            .filter(|o| o.id != id)
            .map(|o| o.id)
            .collect();
        self.picking = Some(id);
        self.picker_gen += 1;
        self.picker_at = Some(center);
        self.driver.open_picker(PickerView {
            center,
            current: id,
            used,
        });
        self.note(format!(
            "id picker on HUD {id}{}",
            if auto_close { "" } else { ", waiting" }
        ));
        if auto_close {
            self.driver.after(
                crate::picker::AUTO_CLOSE,
                Timer::ClosePicker(self.picker_gen),
            );
        }
    }

    fn picker_key(&mut self, k: KeyPress) {
        match k.key {
            Key::Escape => self.close_picker("Esc"),
            Key::Return => self.close_picker("Enter"),
            Key::Char(c) if !(k.mods.cmd || k.mods.ctrl || k.mods.option) => {
                if let Some(id) = HudId::from_char(c) {
                    self.pick(id);
                }
            }
            _ => {}
        }
    }

    /// Id `n` for the HUD the picker is on, unless another HUD has it; then the picker closes.
    fn pick(&mut self, n: HudId) {
        let Some(id) = self.picking else { return };
        if self.huds.iter().any(|h| h.id == n && h.id != id) {
            return;
        }
        if n != id
            && let Some(i) = self.index(id)
        {
            self.hide_frame(i);
            self.huds[i].id = n;
            self.huds.sort_by_key(|h| h.id);
            let i = self.index(n).expect("renumbered");
            self.picking = Some(n);
            if self.huds[i].shown {
                self.decorate(i, None);
            }
            self.note(format!("HUD {id} is now HUD {n}"));
            self.save_now();
            self.status_menu();
        }
        self.close_picker(&format!("picked {n}"));
    }

    /// The picker closes, and the focus goes back to its HUD's window, if the HUD is shown (R10.6).
    fn close_picker(&mut self, by: &str) {
        let Some(id) = self.picking.take() else {
            return;
        };
        self.picker_gen += 1;
        self.driver.close_picker();
        self.note(format!("id picker closed: {by}"));
        if let Some(i) = self.index(id)
            && self.huds[i].shown
            && let Some(w) = self.huds[i].window
        {
            let app = self.huds[i].app;
            self.driver.raise(w);
            self.driver.activate(app);
        }
    }
}

/// The window a HUD had, found again (R2.3).
struct Found {
    w: WindowRef,
    app: Pid,
    number: u32,
    /// How, in words.
    how: String,
    /// How its fingerprint scored it; none, the very window, by its number.
    score: Option<Score>,
}

/// Where a window that slid in came: in view at once (nothing said), on its Space, or not in view.
fn where_it_came(here: bool, there: bool) -> &'static str {
    if here {
        ""
    } else if there {
        ", on its Space"
    } else {
        ", not in view"
    }
}

/// A slide's duration from what's kept or asked for, in milliseconds: no longer than 1000 (R4.3).
fn duration_of(ms: u32) -> SlideDuration {
    let ms = u64::from(ms).min(SlideDuration::MAX.as_millis() as u64);
    SlideDuration::new(Duration::from_millis(ms)).unwrap_or_default()
}

fn places_mid(r: Rect) -> (f64, f64) {
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

/// The picker's center on `want`, kept on the display (R10.6): in y-down points, the room flipped
/// as the picker's place takes it.
fn places_center(want: (f64, f64), d: &Display) -> (f64, f64) {
    crate::picker::place(want, d.usable)
}
