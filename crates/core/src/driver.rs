//! The one way from the core to a platform (A1.2): everything HudKata does to other apps' windows,
//! its pictures and overlay, its own windows, and its clock, behind the [`Driver`] trait; and what the
//! platform tells it, as [`Event`]s the app hands to the [`crate::manager::Manager`]. A fake driver,
//! whose windows are records, runs the core's tests.
//!
//! Frames are in points from the main display's top left, y down.

use std::time::Duration;

use crate::geometry::Rect;
use crate::id::HudId;
use crate::places::Display;
use crate::prefix::Modifiers;
use crate::rings::Sector;
use crate::slide::{Direction, Edge, Way};

/// A process.
pub type Pid = i32;

/// A window of another app, as the driver knows it: the same window has the same reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WindowRef(pub u64);

/// A picture of a window the driver holds (R8.4: in memory only).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PictureRef(pub u64);

/// A HUD's own picture in the overlay, which slides or fades on its own, so several HUDs move at
/// once (R4.10): the HUD's for as long as it lives, whatever its id becomes (R10.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LayerRef(pub u64);

/// What a window is now.
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    /// Its app.
    pub app: Pid,
    /// Its frame.
    pub frame: Rect,
    /// Its title.
    pub title: String,
    /// The file it shows, if it says.
    pub document: Option<String>,
    /// Whether it is minimized.
    pub minimized: bool,
    /// Whether it is a splash screen, a dialog or a utility window, or one transient for another: on
    /// Linux, by its `_NET_WM_WINDOW_TYPE` and `WM_TRANSIENT_FOR`; never on macOS. Not one a HUD
    /// binds as its app's window (R2.4).
    pub secondary: bool,
}

/// An app's window in full screen, filling a display (R6.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FullScreen {
    /// Its app.
    pub app: Pid,
    /// The window server's number for it, as [`Driver::number`] gives a window's.
    pub number: u32,
}

/// What covers a display, that a HUD showing there must reckon with (R6.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cover {
    /// An app's window in full screen fills it.
    FullScreen(FullScreen),
    /// A window above the level of HudKata's own covers it, or an app has captured the display:
    /// nothing of HudKata's shows over it (macOS).
    Above,
}

/// What the platform saw of the Dock (R10.1), asked where it is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum DockSeen {
    /// It shows, at this frame.
    Shown(Rect),
    /// It doesn't show: hidden, or none (Linux).
    #[default]
    Hidden,
    /// It couldn't be read: the Dock didn't answer, or had nothing to say (busy, or between
    /// layouts). Not that it has gone: it is where it was last seen.
    Unread,
}

/// Where a HUD shows when an app in full screen fills its display (R6.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverFullScreen {
    /// Over the app, on the display it fills: X11's window manager puts the HUD's window over it
    /// once it has the focus (A4.1).
    SlidesOver,
    /// On the HUD's own Space, the user taken there first: a macOS app in full screen has a Space of
    /// its own, where no other app's window goes (A2.6).
    ItsSpace,
}

/// A key pressed while one of HudKata's own windows has the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A letter or digit, as typed (either case).
    Char(char),
    /// Esc.
    Escape,
    /// Return or Enter.
    Return,
    /// ⌫.
    Delete,
    /// ⌦.
    ForwardDelete,
    /// ↑.
    Up,
    /// ↓.
    Down,
    /// ←.
    Left,
    /// →.
    Right,
    /// Tab (Shift+Tab, with Shift held).
    Tab,
    /// Any other.
    Other,
}

/// A key and the modifiers held with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyPress {
    /// The key.
    pub key: Key,
    /// The modifiers.
    pub mods: Modifiers,
}

impl KeyPress {
    /// `key` with no modifiers.
    pub fn plain(key: Key) -> Self {
        Self {
            key,
            mods: Modifiers::NONE,
        }
    }
}

/// A choice in one of HudKata's menus.
#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    /// A HUD to another edge (R4.1, R10.3).
    Edge(HudId, Edge),
    /// A HUD to another display, by its key (R4.1, R10.3).
    Display(HudId, String),
    /// A HUD's pin on or off (R4.9).
    Pin(HudId),
    /// The id picker on a HUD (R10.6).
    ChangeId(HudId),
    /// A HUD given back (R2.5).
    Remove(HudId),
    /// A HUD slid in or out, from the menu bar item's menu (R7.1).
    Toggle(HudId),
    /// The front window made a HUD, from the menu bar item's menu (R7.1).
    MakeHud,
    /// The Settings window opened (R7.2).
    Settings,
    /// HudKata quits (R7.3).
    Quit,
}

impl Choice {
    /// The HUD it is for, if it is for one.
    pub fn hud(&self) -> Option<HudId> {
        match self {
            Choice::Edge(id, _)
            | Choice::Display(id, _)
            | Choice::Pin(id)
            | Choice::ChangeId(id)
            | Choice::Remove(id)
            | Choice::Toggle(id) => Some(*id),
            Choice::MakeHud | Choice::Settings | Choice::Quit => None,
        }
    }
}

/// A line of a menu.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuEntry {
    /// A choice, with a check by it or not.
    Item {
        /// What it says.
        title: String,
        /// Whether it is checked.
        checked: bool,
        /// What it does.
        choice: Choice,
    },
    /// A line between groups.
    Separator,
}

/// A time HudKata asked the driver to wake it at.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Timer {
    /// HUD mode closes, five seconds after its last key, unless a later key moved it (R10.5).
    CloseMode(u64),
    /// The id picker closes by itself (R10.6), unless the mouse came near it since.
    ClosePicker(u64),
    /// The focus has settled for a HUD: judged now (R4.7).
    Settle(HudId, u64),
    /// A HUD's window moved or resized by the user: put back on its edge once still (R2.6).
    Redock(HudId),
    /// A parked window moved by the system: put back once still (R5.2).
    Repark(HudId),
    /// A look at which app has the keyboard, while a HUD is shown (R4.7).
    Keyboard,
    /// A look for the window of the HUD whose app HudKata started, or asked for a window (R2.4): the
    /// wait's number, which stays with the HUD if its id changes.
    Launch(u64),
    /// The HUDs written, if they changed (R1.4).
    Save,
    /// A look at where the Dock is (R10.1).
    Dock,
    /// A HUD's picture has arrived, shown or out of sight (R4.6, R4.10): the move's number, which
    /// stays with the HUD if its id changes, and is a new one at each flip.
    Arrive(u64),
    /// The focus has settled where it moved (R3.3): the move's number, so a look left over from an
    /// earlier one does nothing.
    Focus(u64),
}

/// One of HudKata's own panels that take the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyHolder {
    /// The HUD window, in HUD mode (R10.4).
    HudWindow,
    /// The id picker (R10.6).
    Picker,
    /// The rolodex (R10.7).
    Rolodex,
}

impl KeyHolder {
    /// Its name in the report.
    pub fn name(self) -> &'static str {
        match self {
            Self::HudWindow => "hudWindow",
            Self::Picker => "picker",
            Self::Rolodex => "rolodex",
        }
    }
}

/// What the platform tells HudKata.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The modifiers held changed, anywhere (R3.6), at the time the system stamped the key with:
    /// the prefix's taps are timed by when the keys moved, never by when the core gets to them, as
    /// a slow draw or a busy queue can hold an event back past a tap's time. Any clock the system
    /// keeps for its input, the same for every `Flags` and `Solo`; only the prefix compares them.
    Flags(Modifiers, Duration),
    /// A key went down, anywhere.
    KeyDown,
    /// The single-tap prefix's key went down (true) or up, anywhere (R3.6), at the time the system
    /// stamped it with, as for `Flags`: the driver takes it from the apps once told
    /// ([`Driver::set_solo`]), and reports no `KeyDown` for it.
    Solo(crate::prefix::Solo, bool, Duration),
    /// The HUD window clicked (R10.1).
    HudWindowClick,
    /// The HUD window right-clicked (R10.1).
    HudWindowMenu,
    /// The HUD window let the keyboard go: a click outside, in HUD mode (R10.5).
    HudWindowResigned,
    /// A key in HUD mode (R10.4).
    ModeKey(KeyPress),
    /// A HUD's sector clicked in HUD mode (R10.3).
    SectorClick(HudId),
    /// The mouse moved over HUD mode's rings: onto a HUD's sector, or off them (R10.3, R10.5).
    ModePointer(Option<HudId>),
    /// A HUD's sector right-clicked in HUD mode (R10.3).
    SectorMenu(HudId),
    /// A HUD's frame's tab clicked (R4.9).
    TabClick(HudId),
    /// A HUD's frame's tab grabbed (true) or let go.
    TabGrab(HudId, bool),
    /// A HUD's frame's tab dragged: the whole drag since it was grabbed, x right, y down.
    TabDrag(HudId, f64, f64),
    /// A HUD's frame's tab right-clicked (R4.9).
    TabMenu(HudId),
    /// A HUD's frame pressed off its tab: on a strip over its window's edge, which does nothing
    /// (R4.9, A2.11).
    FramePressed(HudId),
    /// The mouse moved onto or over a HUD's frame's tab, at (x, y): the tab's view was told, as it
    /// would be of a press there (R4.9).
    TabPointer(HudId, f64, f64),
    /// A menu's choice.
    Chose(Choice),
    /// A key while the id picker has the keyboard (R10.6).
    PickerKey(KeyPress),
    /// An id's piece clicked in the id picker.
    PickerClick(HudId),
    /// The mouse came near the id picker.
    PickerNear,
    /// A key while the rolodex has the keyboard (R10.7).
    RolodexKey(KeyPress),
    /// A click in the rolodex: on a HUD's card, or outside the cards (R10.7).
    RolodexClick(Option<HudId>),
    /// The scroll wheel in the rolodex: cards to roll, forward (toward the viewer) positive (R10.7).
    RolodexScroll(i32),
    /// The rolodex let the keyboard go: another window took it (R10.7).
    RolodexResigned,
    /// One of HudKata's own panels took the keyboard (true) or let it go, as the platform says:
    /// which one holds it, for the report. A key meant for it reaches it only then.
    Keyboard(KeyHolder, bool),
    /// A watched window moved.
    Moved(WindowRef),
    /// A watched window resized.
    Resized(WindowRef),
    /// A watched window closed.
    Closed(WindowRef),
    /// The focus moved in an app with a watched window: another window, or the app activated or
    /// not.
    FocusMoved(Pid),
    /// An app quit.
    AppQuit(Pid),
    /// The user went to another Space (R6.3).
    SpaceChanged,
    /// The displays changed (R6.5, R10.1).
    DisplaysChanged,
    /// The system's reduce-motion setting, as it is now (R9.1): on macOS, Accessibility's Reduce
    /// motion; on Linux, KDE's animation speed at its fastest ("instant"), or GNOME's animations
    /// turned off. Told as HudKata starts and whenever it changes.
    ReduceMotion(bool),
    /// A mouse button went down outside HudKata, at a point (R4.9).
    MouseDown(f64, f64),
    /// A time HudKata asked for.
    Timer(Timer),
    /// HudKata is to quit: Quit, Cmd+Q, Ctrl+C in a terminal, logging out or shutting down (R7.3).
    Quit,
    /// The settings, as the Settings window saved them (R7.2): HudKata starting, or told to read them
    /// again; with the platform's prefix, for when none is set.
    Configure(crate::settings::Settings, crate::prefix::Modifier),
    /// The changes to HUDs the Settings window asked for (R7.2), taken from its files, oldest first.
    Requested(Vec<crate::settings::Request>),
}

/// Where the overlay's picture starts, for the window at a frame (R4.2, R9.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// Over the window, whole: to slide or fade out from.
    Over,
    /// Wholly past this edge of its display: to slide in from.
    Beyond(Edge),
    /// Over the window, clear: to fade in from, under reduced motion.
    Clear,
}

/// What a press outside HudKata lands on, for a shown HUD's frame (R4.9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PressTarget {
    /// The HUD's own window, its sheets or menus, the menu bar or the Dock: the frame stays.
    Keeps,
    /// Another window: the frame goes at once.
    Other,
}

/// A HUD's sector in HUD mode (R10.3).
#[derive(Clone, Debug, PartialEq)]
pub struct SectorView {
    /// The HUD's id.
    pub id: HudId,
    /// Its window's app, for the icon; none, its window has gone.
    pub app: Option<Pid>,
    /// Its app's bundle id, for the icon of a HUD whose window has gone.
    pub bundle: Option<String>,
    /// Where it is on the rings.
    pub sector: Sector,
    /// Its label, shown as the mouse rests on it: its line in the menu bar item's menu (R10.3).
    pub hint: String,
}

/// A shown HUD's frame (R4.9).
#[derive(Clone, Debug, PartialEq)]
pub struct FrameView {
    /// The HUD's id: the tab shows it, in its color.
    pub id: HudId,
    /// Its window's frame.
    pub window: Rect,
    /// Its edge: the frame is open there.
    pub edge: Edge,
    /// Pinned: the tab's colors flipped.
    pub pinned: bool,
    /// Just above this window, at the windows' level, as a pinned HUD's is without the focus; none,
    /// above every window.
    pub above: Option<WindowRef>,
}

/// The id picker as it opens (R10.6).
#[derive(Clone, Debug, PartialEq)]
pub struct PickerView {
    /// Its center.
    pub center: (f64, f64),
    /// The HUD's id, which pulses.
    pub current: HudId,
    /// The other HUDs' ids, dimmed.
    pub used: Vec<HudId>,
}

/// A HUD's card in the rolodex (R10.7).
#[derive(Clone, Debug, PartialEq)]
pub struct CardView {
    /// The HUD's id.
    pub id: HudId,
    /// Its window's picture, and where the window is in it: taken as it slid out, or just now for a
    /// shown HUD; none, the card shows its app's icon.
    pub picture: Option<(PictureRef, Rect)>,
    /// Its window's app, for the icon; none, its window has gone.
    pub app: Option<Pid>,
    /// Its app's bundle id, for the icon of a HUD whose window has gone.
    pub bundle: Option<String>,
    /// Pinned (R4.9): its id's tab, as the HUD's own, has its colors flipped.
    pub pinned: bool,
}

/// The rolodex as it opens (R10.7).
#[derive(Clone, Debug, PartialEq)]
pub struct RolodexView {
    /// The display it's centered on, darkened: the one under the mouse.
    pub display: Display,
    /// The cards, in id order.
    pub cards: Vec<CardView>,
    /// The card selected, in front.
    pub selected: usize,
}

/// Everything the core needs of a platform. Calls that wait (a window going) run the platform's event
/// loop meanwhile; events that come then reach the manager after. A HUD's picture slides or fades on
/// its own, the driver running it (the compositor, or a frame at a time in its event loop), and the
/// core, which never waits on it, is woken as it arrives by a [`Timer::Arrive`] (R4.10).
pub trait Driver {
    /// Now, on a clock that only goes forward.
    fn now(&self) -> Duration;
    /// Says what happened (R1.4): to standard output, and on macOS to the diagnostic log too.
    fn log(&mut self, text: &str);
    /// Wakes HudKata with `timer` after `delay`.
    fn after(&mut self, delay: Duration, timer: Timer);
    /// Lets the platform run for `seconds`.
    fn pump(&mut self, seconds: f64);

    /// The displays, the main one first.
    fn displays(&self) -> Vec<Display>;
    /// The Dock: its frame, if it shows; or that it couldn't be read.
    fn dock(&self) -> DockSeen;

    /// HudKata's own process.
    fn our_app(&self) -> Pid;
    /// The app that has the keyboard: a panel can take it without its app being the active one.
    fn keyboard_app(&self) -> Option<Pid>;
    /// The active app.
    fn frontmost_app(&self) -> Option<Pid>;
    /// Makes `app` the active one.
    fn activate(&mut self, app: Pid);
    /// Whether `app` is hidden.
    fn app_hidden(&self, app: Pid) -> bool;
    /// Hides `app` or shows it, and waits until it is.
    fn set_app_hidden(&mut self, app: Pid, hidden: bool);
    /// Whether the platform hides an app, all its windows at once (R5.2): macOS does. Where it
    /// doesn't, a HUD's window always goes out of sight by parking.
    fn hides_apps(&self) -> bool;
    /// Where a window parks out of sight, its top left: on macOS, the right-most display's bottom-right
    /// corner, where its walls keep a corner in view under the HUD window (A2.3); where windows can go
    /// past every display, past them (A4.1).
    fn parking_spot(&self, displays: &[Display]) -> (f64, f64);
    /// Whether `w` is in the taskbar, the pager and the window switcher: out of sight, a parked
    /// window isn't, where the platform lists windows so (A4.1); a no-op where it doesn't.
    fn set_listed(&mut self, w: WindowRef, listed: bool);
    /// Whether the platform can withdraw a window (A4.1): unmap it, as its own app would, so the
    /// window manager lets it go, and map it back. Where it can, a window parked that stays in view,
    /// more of it than the HUD window covers, is withdrawn instead (R5.2). macOS can't.
    fn can_withdraw(&self) -> bool;
    /// Whether the window manager keeps a parked window in view, more of it than the HUD window
    /// covers (R5.2, A4.1), as the driver found with a window of its own as HudKata started, and
    /// again when the window manager was replaced: true, a HUD's window is withdrawn from its first
    /// park; false, it's moved. None, not known (the driver's window was never managed). False or
    /// none, each window moved is looked at, and one still in view is withdrawn, and every one after.
    fn parked_in_view(&self) -> Option<bool>;
    /// Withdraws `w`, shown at `shown` (A4.1): out of sight, let go by the window manager, and what
    /// the window manager forgets written on the window, so it comes back at `shown` as it was, by
    /// [`Driver::map_back`], or by itself should HudKata die. Its pictures, live ones, become stills
    /// of it as it is now (R5.1). Whether it was: false, it is as it was.
    fn withdraw(&mut self, w: WindowRef, shown: Rect) -> bool;
    /// `w` back from being withdrawn (A4.1), by this HudKata or one before it: mapped at `frame`
    /// and waited for until the window manager manages it there, if it's still unmapped; then,
    /// mapped already or not, what withdrawing it changed put back. A window not withdrawn is left
    /// as it is. Whether it is managed now.
    fn map_back(&mut self, w: WindowRef, frame: Rect) -> bool;
    /// `app`'s name.
    fn app_name(&self, app: Pid) -> Option<String>;
    /// `app`'s bundle id.
    fn bundle(&self, app: Pid) -> Option<String>;
    /// The running apps with bundle id `bundle`: on Linux, a `WM_CLASS`, or a desktop entry's id,
    /// whose windows' `WM_CLASS` it names; with the copies HudKata started that show no window yet.
    fn apps_with(&self, bundle: &str) -> Vec<Pid>;
    /// Starts the app `bundle` (R2.4): on macOS by its bundle id; on Linux its desktop entry's
    /// `Exec`, without its field codes, the entry found by its id or by the `WM_CLASS` it names.
    /// Whether it could be.
    fn start_app(&mut self, bundle: &str) -> bool;
    /// Asks `app`, a running copy of `bundle`, for a window, as a click on its Dock icon does
    /// (R2.4): on macOS the reopen event; on Linux its minimized window shown, one not in `taken`
    /// (the HUDs' windows), else its desktop entry's `Exec` run again, but not for a copy HudKata
    /// started that shows no window yet.
    fn reopen(&mut self, app: Pid, bundle: &str, taken: &[WindowRef]);
    /// When `app` started, in seconds, as a time that a change to the clock (NTP stepping it, the user
    /// setting it) doesn't move: on macOS since 1970, as the system noted it at the start; on Linux
    /// since the boot named by [`Driver::boot`]. None, no such process. Only kept and compared, to
    /// know a pid is still the same process (R2.3, R2.7).
    fn started(&self, app: Pid) -> Option<f64>;
    /// The boot that [`Driver::started`] counts from (Linux's `boot_id`); empty where it doesn't
    /// count from one (macOS).
    fn boot(&self) -> String;

    /// What covers `display` (R6.4): an app's window in full screen filling it, the front-most if
    /// there are several (on X11, a window the window manager has in full screen,
    /// `_NET_WM_STATE_FULLSCREEN`, on the desktop the user is on, not minimized; on macOS, a window
    /// Accessibility says is in full screen, `AXFullScreen`, front-most on the display); or, on macOS,
    /// a window above HudKata's own level covering it, or the display captured. Not one of
    /// HudKata's own. None, nothing covers it.
    fn cover(&self, display: &Display) -> Option<Cover>;
    /// Where a HUD shows when an app in full screen fills its display (R6.4).
    fn over_full_screen(&self) -> OverFullScreen;
    /// Takes the user to the Space `w` is on, away from an app in full screen, `w` staying where it
    /// is (R6.4, macOS): whether the user is there now. Where there are no such Spaces, true.
    fn to_space_of(&mut self, w: WindowRef) -> bool;

    /// `app`'s focused window, or else its main window.
    fn focused_window(&self, app: Pid) -> Option<WindowRef>;
    /// `app`'s windows that the platform lists on the Space the user is on.
    fn windows(&self, app: Pid) -> Vec<WindowRef>;
    /// `app`'s windows that are the app `bundle`'s (R2.3, R2.4): on macOS all its windows; on
    /// Linux, when `bundle` is a desktop entry that names its windows' `WM_CLASS`
    /// (`StartupWMClass`), only those it names.
    fn windows_of(&self, app: Pid, bundle: &str) -> Vec<WindowRef>;
    /// A window as it is now; none, it has gone.
    fn window(&self, w: WindowRef) -> Option<Window>;
    /// The window server's number for `w` while it is on the screen here; none, it isn't.
    fn number(&self, w: WindowRef) -> Option<u32>;
    /// The window of `app` with `number`, if it lives, on any Space (R2.3).
    fn window_numbered(&self, app: Pid, number: u32) -> Option<WindowRef>;
    /// The frames of `app`'s windows on the screen, front to back.
    fn front_to_back(&self, app: Pid) -> Vec<Rect>;
    /// Moves `w`'s top left to (x, y).
    fn set_position(&mut self, w: WindowRef, x: f64, y: f64);
    /// Sizes `w`.
    fn set_size(&mut self, w: WindowRef, width: f64, height: f64);
    /// Minimizes `w` or not.
    fn set_minimized(&mut self, w: WindowRef, minimized: bool);
    /// Brings `w` to the front of its app's windows.
    fn raise(&mut self, w: WindowRef);
    /// Starts telling HudKata of `w` moving, resizing and closing, and of its app's focus moving.
    fn watch(&mut self, w: WindowRef);
    /// Stops.
    fn unwatch(&mut self, w: WindowRef);
    /// Whether a mouse button is down.
    fn mouse_down(&self) -> bool;
    /// Where the mouse is.
    fn mouse_at(&self) -> (f64, f64);
    /// What a press at `at` lands on, for the HUD of `w`, a window of `app`.
    fn press_target(&self, at: (f64, f64), app: Pid, w: WindowRef) -> PressTarget;
    /// Waits up to `seconds` for `w` to be on the screen, or off it; how long it took, in ms.
    fn wait_on_screen(&mut self, w: WindowRef, on: bool, seconds: f64) -> f64;
    /// Waits up to a second for `w` to be away from `from`, or at `to`; how long, in ms.
    fn wait_moved(&mut self, w: WindowRef, from: Option<(f64, f64)>, to: Option<(f64, f64)>)
    -> f64;

    /// The ways this platform slides a HUD (R5.1), best first: those a HUD can be set to (R5.5).
    fn ways(&self) -> &'static [Way];
    /// A picture of `w`, at `frame`, with its own shadow, at `scale`, and where the window is in it
    /// (R4.8, A2.4), taken `way` (R5.1): live, kept up to date as the window draws, or a still of it
    /// now (R5.4); none if it can't be had.
    fn picture(
        &mut self,
        w: WindowRef,
        frame: Rect,
        scale: f64,
        way: Way,
    ) -> Option<(PictureRef, Rect)>;
    /// A still of `w` alone, for a window on another Space (R6.3.2).
    fn picture_alone(&mut self, w: WindowRef, scale: f64) -> Option<PictureRef>;
    /// Lets a picture go (R8.4).
    fn drop_picture(&mut self, p: PictureRef);
    /// Shows `p` as `layer`, a HUD's own picture, in the overlay of `display`, the window in it
    /// (`window_in`) at `at`: over it, past one of its edges, or over it but clear (`start`); with its
    /// shadow or not; just above window `above`, or above every window. Each layer shows on its own,
    /// so several HUDs' pictures move at once (R4.10).
    #[allow(clippy::too_many_arguments)]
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
    );
    /// `layer`'s picture with its shadow, or without, the window staying where it is.
    fn overlay_shadow(&mut self, layer: LayerRef, on: bool);
    /// Starts `layer`'s picture sliding from where it shows now to the window at `to`, or past
    /// `beyond`, over `duration`, easing as `direction` does (R4.3), and returns at once: the driver
    /// runs it, never waiting on it. Started while one runs, it takes over from where the picture
    /// is: a HUD flipped (R4.6).
    fn overlay_slide(
        &mut self,
        layer: LayerRef,
        to: Rect,
        beyond: Option<Edge>,
        direction: Direction,
        duration: Duration,
    );
    /// Starts `layer`'s picture fading where it is, in toward whole or out toward clear, over
    /// `duration`, easing as `direction` does (R9.1), and returns at once, as a slide does. Started
    /// while one runs, it takes over from the alpha the picture has: a fade flipped (R4.6).
    fn overlay_fade(&mut self, layer: LayerRef, direction: Direction, duration: Duration);
    /// Takes `layer`'s picture away, stopping what it did.
    fn overlay_hide(&mut self, layer: LayerRef);

    /// Places the HUD window (R10.1), flush with its corner or not.
    fn place_hud_window(&mut self, spot: Rect, flush: bool);
    /// Opens HUD mode: the quarter-disc, the sectors, the keyboard (R10.2).
    fn open_mode(&mut self, sectors: Vec<SectorView>);
    /// Closes HUD mode (R10.5).
    fn close_mode(&mut self);
    /// Whether HudKata's HUD window has the keyboard: HUD mode, or the HUD window pressed.
    fn hud_window_has_keyboard(&self) -> bool;
    /// Opens the id picker (R10.6).
    fn open_picker(&mut self, view: PickerView);
    /// Closes it.
    fn close_picker(&mut self);
    /// Opens the rolodex (R10.7): the backdrop, the cards, the keyboard.
    fn open_rolodex(&mut self, view: RolodexView);
    /// Rolls it `by` cards, forward positive: the card selected is that many on, round the deck;
    /// `animated`, turning over [`crate::rolodex::ROLL`], else, under reduced motion, the cards in
    /// their new places at once (R9.1).
    fn roll_rolodex(&mut self, by: i32, animated: bool);
    /// Closes it.
    fn close_rolodex(&mut self);
    /// Shows a HUD's frame (R4.9), or moves it.
    fn show_frame(&mut self, view: FrameView);
    /// Hides a HUD's frame.
    fn hide_frame(&mut self, id: HudId);
    /// Shows a short notice (R2.4).
    fn notice(&mut self, text: &str, at: Rect);
    /// Pops up a menu where the mouse is.
    fn menu(&mut self, entries: Vec<MenuEntry>);
    /// Sets the menu bar item's menu (R7.1).
    fn status_menu(&mut self, entries: Vec<MenuEntry>);

    /// Writes the settings file (R1.4).
    fn save(&mut self, text: &str);
    /// Reads it.
    fn load(&self) -> Option<String>;
    /// Writes the file of the windows out of sight (R2.7), beside the settings file, whole and to the
    /// disk before it returns: a window goes out of sight only once it is written down. An error,
    /// why it couldn't be: the file is as it was.
    fn save_out_of_sight(&mut self, text: &str) -> Result<(), String>;
    /// Reads it.
    fn load_out_of_sight(&self) -> Option<String>;
    /// Opens the Settings window (R7.2): a program of its own, which writes the settings and tells
    /// HudKata to read them again, on `focused`'s HUD, the one whose window had the focus, if any.
    /// One at a time: while the one it opened runs, its window is brought to the front instead.
    fn open_settings(&mut self, focused: Option<HudId>);
    /// Takes `key` from the apps as the single-tap prefix (R3.6), reporting its presses as
    /// [`Event::Solo`]; none, giving back any it took.
    fn set_solo(&mut self, key: Option<crate::prefix::Solo>);
    /// Ends HudKata, once the manager has brought every window back.
    fn quit(&mut self);
}
