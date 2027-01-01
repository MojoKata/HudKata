//! The core's driver on Linux, X11 (A4.1): the [`Driver`] trait over the pieces of this crate, and
//! the events X tells HudKata, translated for the core ([`LinuxDriver::translate`]). Events and timers
//! wait in a queue of their own ([`post`], [`due`]): what's posted while the core handles one waits its
//! turn, but a watched window's moves and resizes, HudKata's own doing then, aren't posted as they
//! come: once the core is done, one whose frame isn't as HudKata left it is reported moved
//! ([`LinuxDriver::after_busy`]), so a move the window manager made meanwhile is never lost.
//! Each HUD's picture moves in an overlay of its own, a frame at a time as the event loop runs
//! ([`LinuxDriver::step_slides`]), so several move at once and nothing waits on one (R4.10).
//!
//! The core is handed points, as the macOS driver hands it (R6.6): every measure X gives in pixels
//! (the displays, the windows' frames, the pointer, a click's place) is made points by the desktop's
//! scale ([`Scale`]) as it is read, and every measure the core gives is made pixels as it goes to X,
//! here at the [`Driver`] calls and in [`LinuxDriver::translate`]. Within the driver, what is kept for
//! X (an overlay's slide, a panel's place) is pixels; what is kept for the core (a menu's rows, the
//! HUD window's spot) is points.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use hudkata_core::driver::{
    Cover, DockSeen, Driver, Event, FrameView, FullScreen, LayerRef, MenuEntry, OverFullScreen,
    PickerView, PictureRef, Pid, PressTarget, RolodexView, SectorView, Start, Timer, Window,
    WindowRef,
};
use hudkata_core::frame as framing;
use hudkata_core::geometry::Rect;
use hudkata_core::id::HudId;
use hudkata_core::picker::{self, RADIUS};
use hudkata_core::places::Display;
use hudkata_core::rings::QUARTER;
use hudkata_core::rolodex::Frames;
use hudkata_core::slide::{Direction, Edge, Slide, SlideDuration, Way};
use x11rb::connection::Connection;
use x11rb::protocol::Event as XEvent;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::{
    ChangeWindowAttributesAux, ConnectionExt as _, EventMask, GrabMode, Window as XWindow,
};

use crate::draw::Fonts;
use crate::hudwindow::{self, DROPS, HudWindow};
use crate::keys::{Keys, Raw};
use crate::overlay::{self, Held, Overlay};
use crate::panel::Panel;
use crate::rolodex::{self, Card, RolodexUi};
use crate::scale::Scale;
use crate::slide::FRAME;
use crate::views;
use crate::x::X;

/// A time the driver set: the core's, or its own.
#[derive(Clone, Debug)]
enum Due {
    Core(Timer),
    HideNotice,
    /// A sector's label, if the mouse still rests on it (R10.3): its id and the hover it was set for.
    Label(HudId, u64),
    /// The next frame of the picker's pulse (R10.6).
    Pulse,
    /// The next frame of the rolodex's roll (R10.7).
    Roll,
}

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

/// The displays (R6.1), by RandR's monitors, the main one first: each its name as its key, and its
/// part of the work area (`_NET_WORKAREA`) as what's usable. None at all, the whole screen. In
/// points, at `scale`, which each has as its own (R6.6).
pub fn displays(x: &X, scale: Scale) -> Vec<Display> {
    displays_in_pixels(x)
        .into_iter()
        .map(|d| scale.display(d))
        .collect()
}

/// The displays, as X measures them: in pixels.
fn displays_in_pixels(x: &X) -> Vec<Display> {
    let usable = x.workarea().unwrap_or_else(|| screen(x));
    let monitors = x
        .conn
        .randr_get_monitors(x.root, true)
        .ok()
        .and_then(|c| c.reply().ok())
        .map(|r| r.monitors)
        .unwrap_or_default();
    let mut found: Vec<(Display, bool)> = monitors
        .iter()
        .map(|m| {
            let frame = Rect::new(m.x as f64, m.y as f64, m.width as f64, m.height as f64);
            let name = x
                .conn
                .get_atom_name(m.name)
                .ok()
                .and_then(|c| c.reply().ok())
                .map(|r| String::from_utf8_lossy(&r.name).into_owned())
                .unwrap_or_else(|| "display".into());
            let display = Display {
                key: name.clone(),
                name,
                frame,
                usable: overlap(frame, usable).unwrap_or(frame),
                scale: 1.0,
            };
            (display, m.primary)
        })
        .collect();
    // The main display first, as the core takes them.
    found.sort_by_key(|(_, primary)| !primary);
    let mut out: Vec<Display> = found.into_iter().map(|(d, _)| d).collect();
    if out.is_empty() {
        let frame = screen(x);
        out.push(Display {
            key: "screen".into(),
            name: "screen".into(),
            frame,
            usable,
            scale: 1.0,
        });
    }
    out
}

/// The whole screen, every display in it, in pixels.
fn screen(x: &X) -> Rect {
    Rect::new(0.0, 0.0, x.size.0 as f64, x.size.1 as f64)
}

/// The ways a HUD slides on X11 (R5.1, A4.1), best first: the window's own pixmap through the
/// Composite extension, which follows what it draws while it is parked, mapped, past every display,
/// so the picture is the window as it is when each slide starts; or a still, that pixmap copied as
/// the HUD slides out, the window as it was then (R5.4). Moving the window itself isn't one: on X11
/// the slide is a picture, as on the Mac (the owner, Dec 21).
pub const WAYS: &[Way] = &[Way::Live, Way::Still];

/// The longest a move or a resize is waited for: KWin makes it a moment after it's asked, and an app
/// may refuse a size.
const APPLIED: Duration = Duration::from_millis(150);

/// How far the mouse moves, with the press that opened a menu held, before its release chooses.
const MENU_SLOP: f64 = 4.0;

/// How many times, `GRAB_WAIT` apart, a menu tries for the pointer and keyboard another client holds.
const GRAB_TRIES: usize = 10;
const GRAB_WAIT: Duration = Duration::from_millis(20);

/// Where a menu opened at `at` may go: the usable part of the display under it, if one is.
fn menu_area(displays: &[Display], at: (f64, f64)) -> Option<Rect> {
    displays
        .iter()
        .find(|d| {
            let f = d.frame;
            at.0 >= f.x && at.0 < f.x + f.w && at.1 >= f.y && at.1 < f.y + f.h
        })
        .map(|d| d.usable)
}

/// How long the mouse rests on a sector before its label shows (R10.3).
const LABEL_DELAY: Duration = Duration::from_millis(500);
/// The picker's pulse: a frame this often, a cycle this long (0.6 s each way, R10.6).
const PULSE_FRAME: Duration = Duration::from_millis(50);
const PULSE_CYCLE: f64 = 1.2;

thread_local! {
    static QUEUE: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
    static TIMERS: RefCell<Vec<(Instant, Due)>> = const { RefCell::new(Vec::new()) };
    static BUSY: Cell<bool> = const { Cell::new(false) };
}

/// Posts `event`, to be handed to the core in its turn.
pub fn post(event: Event) {
    QUEUE.with(|q| q.borrow_mut().push_back(event));
}

/// The next event waiting, if one is.
pub fn next() -> Option<Event> {
    QUEUE.with(|q| q.borrow_mut().pop_front())
}

/// Marks the core as handling an event, or not: while it does, watched windows' moves are its own.
pub fn set_busy(busy: bool) {
    BUSY.with(|b| b.set(busy));
}

fn after(delay: Duration, due: Due) {
    TIMERS.with(|t| t.borrow_mut().push((Instant::now() + delay, due)));
}

/// How long until the next timer is due, if one is set.
pub fn until_due() -> Option<Duration> {
    TIMERS.with(|t| {
        t.borrow()
            .iter()
            .map(|(at, _)| at.saturating_duration_since(Instant::now()))
            .min()
    })
}

fn take_due() -> Vec<Due> {
    TIMERS.with(|t| {
        let now = Instant::now();
        let mut t = t.borrow_mut();
        let (due, later): (Vec<_>, Vec<_>) = t.drain(..).partition(|(at, _)| *at <= now);
        *t = later;
        due.into_iter().map(|(_, d)| d).collect()
    })
}

/// A popup menu showing: its panel, its entries, each row's place (points) and entry, the row lit,
/// and whether the press that opened it is yet to be let go.
struct Menu {
    panel: Panel,
    /// Where it is, in points.
    frame: Rect,
    entries: Vec<MenuEntry>,
    rows: Vec<(Rect, usize)>,
    lit: Option<usize>,
    /// Where the mouse was as it opened (root, points).
    opened_at: (f64, f64),
    /// Whether a press has come since it opened: until one has, a release is the opening press's.
    pressed: bool,
}

/// A press on one of HudKata's windows that may become a drag: the frame's tab.
#[derive(Clone, Copy, Debug)]
struct Grab {
    id: HudId,
    /// Where the press was (root, points).
    from: (f64, f64),
    dragging: bool,
}

/// A HUD's picture's slide while it runs (R4.5): a frame at a time, as the event loop runs, from
/// where the picture was as it started, so a slide started over one running flips it (R4.6); or its
/// fade, under reduced motion (R9.1), from the alpha it had.
struct Sliding {
    slide: Slide,
    start: Instant,
    motion: Motion,
    next: Instant,
}

/// What a slide moves: the picture's place (pixels), between past its edge and shown; or its alpha,
/// from the one it had as the fade started, toward whole (in) or clear (out).
#[derive(Clone, Copy)]
enum Motion {
    Move { beyond: Rect, shown: Rect },
    Fade(f64),
}

/// A picture the driver holds for the core: what shows it, the top-level window it is of, and
/// whether it's live, the window's own pixmap, which a still is a copy of (R5.1).
#[derive(Clone, Copy, Debug)]
struct Pic {
    held: Held,
    top: XWindow,
    live: bool,
}

/// The driver.
pub struct LinuxDriver {
    x: X,
    /// The desktop's scale (R6.6): how many pixels each of the core's points is.
    scale: Scale,
    keys: Keys,
    start: Instant,
    store: PathBuf,
    /// The windows out of sight, written down (R2.7).
    out_of_sight: PathBuf,
    /// Watched windows, by their top-level (frame) window.
    watched: HashMap<XWindow, WindowRef>,
    /// The client windows HudKata has withdrawn (A4.1), until mapped back: whether the core watches
    /// each, for its frame to be watched again once it has one. Its frame gone, its closing is heard
    /// from the client itself.
    withdrawn: HashMap<XWindow, bool>,
    /// The withdrawn window HudKata is mapping back itself, while it does: its map isn't its app's.
    mapping_back: Option<XWindow>,
    /// The X time of the latest event that carries one, the user's input among them: a window
    /// mapped back takes it as its user time (A4.1).
    latest_time: u32,
    /// The X server's clock, on a connection of its own, for a window mapped back's user time.
    clock: Option<crate::withdraw::Clock>,
    /// Each window's frame as HudKata last left it (pixels): after its own move or resize, and as
    /// it's mapped back. A move of a watched window that differs from it isn't HudKata's.
    known: HashMap<XWindow, Rect>,
    /// The watched windows that moved while the core was busy, or were mapped back then (whose new
    /// frame's first moves may come before it's watched): looked at once it isn't.
    moved_while_busy: std::collections::HashSet<WindowRef>,
    /// Whether the window manager keeps a parked window in view (R5.2), found with a window of
    /// HudKata's own as it started ([`crate::withdraw::parked_in_view`]), and the window manager's
    /// check window it was found under, to find it again when that changes.
    parked_in_view: Option<bool>,
    wm_check: Option<XWindow>,
    pictures: HashMap<u64, Pic>,
    next_picture: u64,
    /// Each HUD's overlay, by its layer, kept while it lasts: so several move at once (R4.10).
    overlays: HashMap<LayerRef, Overlay>,
    /// Each HUD's picture's slide or fade, while it runs.
    sliding: HashMap<LayerRef, Sliding>,
    hud_window: Option<HudWindow>,
    mode: Vec<hudwindow::SectorView>,
    hints: HashMap<HudId, String>,
    mode_open: bool,
    hovered: Option<Option<HudId>>,
    hover_gen: u64,
    pointer: (f64, f64),
    label: Option<Panel>,
    picker: Option<(Panel, (f64, f64))>,
    picker_view: Option<PickerView>,
    picker_hovered: Option<HudId>,
    picker_since: Instant,
    frames: HashMap<HudId, Panel>,
    rolodex: Option<RolodexUi>,
    /// The rolodex's frame timer: one chain of frames, however many rolls (R10.7).
    roll_frames: Frames,
    /// Apps' icons as last seen, by their class: for a HUD whose window has gone (R10.7).
    icons: HashMap<String, hudwindow::Icon>,
    notice: Option<Panel>,
    menu: Option<Menu>,
    grab: Option<Grab>,
    fonts: Fonts,
    active: Option<XWindow>,
    /// The Settings window's process, while it runs (R7.2): one at a time.
    settings: Option<std::process::Child>,
    /// The tray icon (R7.1), when there is a session bus.
    tray: Option<crate::tray::Tray>,
    /// The system's reduce-motion setting, watched (R9.1).
    motion: crate::motion::Watch,
    /// The single-tap prefix's key, taken from the apps, and its keycode.
    solo: Option<(hudkata_core::prefix::Solo, u8)>,
    /// The user's apps, by their desktop entries (R2.4).
    apps: crate::apps::Apps,
    /// The desktop entries looked up, by id.
    entries: std::cell::RefCell<HashMap<String, Option<crate::apps::Entry>>>,
    /// The apps HudKata started (R2.4): the app each was started as, and its process.
    launched: Vec<(String, u32)>,
    quit: bool,
}

impl LinuxDriver {
    /// The driver, connected to `$DISPLAY`, its HUDs kept in `store`, the windows it has out of sight
    /// written down in `out_of_sight` (R2.7).
    pub fn new(store: PathBuf, out_of_sight: PathBuf) -> Result<Self, crate::x::Error> {
        let x = X::connect()?;
        let keys = Keys::listen(&x)?;
        // A key held repeats as presses alone, then one release, not as press and release pairs that
        // would each look like a tap of the single-tap prefix's key.
        {
            use x11rb::protocol::xkb::{self, ConnectionExt as _};
            if x.conn
                .xkb_use_extension(1, 0)
                .ok()
                .and_then(|c| c.reply().ok())
                .is_some()
            {
                let detect = xkb::PerClientFlag::DETECTABLE_AUTO_REPEAT;
                let _ = x.conn.xkb_per_client_flags(
                    xkb::ID::USE_CORE_KBD.into(),
                    detect,
                    detect,
                    xkb::BoolCtrl::from(0u32),
                    xkb::BoolCtrl::from(0u32),
                    xkb::BoolCtrl::from(0u32),
                );
            }
        }
        // The root's changes: the focus, the desktop, the client list; and the displays.
        x.conn.change_window_attributes(
            x.root,
            // and the windows mapped and stacked on it, to keep the HUD window over them
            &ChangeWindowAttributesAux::new()
                .event_mask(EventMask::PROPERTY_CHANGE | EventMask::SUBSTRUCTURE_NOTIFY),
        )?;
        let _ = x
            .conn
            .randr_select_input(x.root, x11rb::protocol::randr::NotifyMask::SCREEN_CHANGE);
        x.conn.flush()?;
        let active = x.active();
        let scale = Scale::read(&x);
        println!("HudKata: the desktop's scale is {}", scale.factor());
        let mut driver = Self {
            x,
            scale,
            keys,
            start: Instant::now(),
            store,
            out_of_sight,
            watched: HashMap::new(),
            withdrawn: HashMap::new(),
            mapping_back: None,
            latest_time: 0,
            clock: None,
            known: HashMap::new(),
            moved_while_busy: Default::default(),
            parked_in_view: None,
            wm_check: None,
            pictures: HashMap::new(),
            next_picture: 0,
            overlays: HashMap::new(),
            sliding: HashMap::new(),
            hud_window: None,
            mode: Vec::new(),
            hints: HashMap::new(),
            mode_open: false,
            hovered: None,
            hover_gen: 0,
            pointer: (0.0, 0.0),
            label: None,
            picker: None,
            picker_view: None,
            picker_hovered: None,
            picker_since: Instant::now(),
            frames: HashMap::new(),
            rolodex: None,
            roll_frames: Frames::default(),
            icons: HashMap::new(),
            notice: None,
            menu: None,
            grab: None,
            fonts: Fonts::new(),
            active,
            settings: None,
            tray: crate::tray::Tray::start(
                [22, 44].into_iter().filter_map(views::tray_icon).collect(),
            )
            .ok(),
            motion: crate::motion::Watch::of_session(),
            solo: None,
            apps: crate::apps::Apps::of_session(),
            entries: Default::default(),
            launched: Vec::new(),
            quit: false,
        };
        driver.find_parking();
        Ok(driver)
    }

    /// Whether the window manager keeps a parked window in view, found with a window of HudKata's own
    /// (R5.2, [`crate::withdraw::parked_in_view`]): as HudKata starts, and again whenever the window
    /// manager is replaced (its `_NET_SUPPORTING_WM_CHECK` another window), so no app's window ever
    /// shows at the corner. Not found, the core looks at the first window it parks instead.
    fn find_parking(&mut self) {
        let check = self.x.wm_check();
        if check.is_none() || (check == self.wm_check && self.parked_in_view.is_some()) {
            return;
        }
        self.wm_check = check;
        let t0 = Instant::now();
        let found = crate::withdraw::parked_in_view(&self.x, self.scale);
        self.parked_in_view = found.answer;
        let ms = t0.elapsed().as_millis();
        let how = format!(
            "its test window {}x{}, kept at {:?}, {ms} ms to find",
            found.size.0,
            found.size.1,
            found.kept.map(|f| [f.x, f.y, f.w, f.h])
        );
        match self.parked_in_view {
            Some(true) => println!(
                "HudKata: the window manager keeps a parked window in view: HUDs' windows are withdrawn ({how})"
            ),
            Some(false) => println!(
                "HudKata: the window manager lets a parked window go: HUDs' windows are moved, each looked at ({how})"
            ),
            None => println!(
                "HudKata: the window manager's way with a parked window not found ({how}): each window parked is looked at"
            ),
        }
    }

    /// The X session.
    pub fn x(&self) -> &X {
        &self.x
    }

    /// Whether the core asked to quit.
    pub fn quitting(&self) -> bool {
        self.quit
    }

    /// The timers that are due, as events for the core (and the driver's own, done here), and each
    /// moving picture's next frame, if it is due.
    pub fn fire_due(&mut self) {
        self.step_slides();
        for d in take_due() {
            match d {
                Due::Core(t) => post(Event::Timer(t)),
                Due::HideNotice => {
                    if let Some(n) = self.notice.take() {
                        n.destroy(&self.x);
                    }
                }
                Due::Label(id, set_for) => {
                    if set_for == self.hover_gen && self.hovered == Some(Some(id)) {
                        self.show_label(id);
                    }
                }
                Due::Pulse => {
                    if self.picker.is_some() {
                        self.draw_picker();
                        after(PULSE_FRAME, Due::Pulse);
                    }
                }
                Due::Roll => {
                    let rolling = self.rolodex.as_mut().is_some_and(|r| {
                        let _ = r.show(&self.x, &mut self.fonts);
                        r.rolling()
                    });
                    if self.roll_frames.next(rolling) {
                        after(FRAME, Due::Roll);
                    }
                }
            }
        }
    }

    /// The core knows a window by its client window's X id, which lasts as long as the window does.
    fn reference(w: XWindow) -> WindowRef {
        WindowRef(u64::from(w))
    }

    fn client(&self, w: WindowRef) -> Option<XWindow> {
        u32::try_from(w.0).ok()
    }

    fn clients_of(&self, app: Pid) -> Vec<XWindow> {
        self.x
            .clients()
            .into_iter()
            .filter(|w| self.x.pid(*w) == Some(app as u32))
            .collect()
    }

    fn stacking(&self) -> Vec<XWindow> {
        self.x.stacking()
    }

    /// `w`'s `WM_CLASS`'s class, its app as a HUD keeps it.
    fn class(&self, w: XWindow) -> Option<String> {
        self.x.wm_class(w).map(|(_, class)| class)
    }

    /// Whether `w` is the app `bundle` names (R2.3, R2.4): a `WM_CLASS`'s class, or a desktop
    /// entry's id, matched against its instance and its class.
    fn is_of(&self, w: XWindow, bundle: &str, entry: Option<&crate::apps::Entry>) -> bool {
        self.x.wm_class(w).is_some_and(|(instance, class)| {
            class == bundle || entry.is_some_and(|e| crate::apps::matches(e, &[&instance, &class]))
        })
    }

    /// The desktop entry `key` names, if it is one's id (`….desktop`), looked up once.
    fn entry(&self, key: &str) -> Option<crate::apps::Entry> {
        if !key.ends_with(".desktop") {
            return None;
        }
        self.entries
            .borrow_mut()
            .entry(key.to_owned())
            .or_insert_with(|| self.apps.by_id(key))
            .clone()
    }

    /// Starts the app `key` names, as its desktop entry's `Exec` (R2.4), and notes its process.
    fn start_entry(&mut self, key: &str) -> bool {
        let Some(e) = self.entry(key).or_else(|| self.apps.find(key)) else {
            println!("HudKata: no desktop entry for {key}");
            return false;
        };
        match crate::apps::start(&e) {
            Ok(pid) => {
                println!("HudKata: started {} ({}), process {pid}", e.id, e.exec);
                self.launched.push((key.to_owned(), pid));
                true
            }
            Err(err) => {
                println!("HudKata: {} couldn't be started: {err}", e.id);
                false
            }
        }
    }

    /// The whole screen, in points.
    fn area(&self) -> Rect {
        self.scale.rect_points(screen(&self.x))
    }

    /// A place X gives (root, pixels) in points.
    fn at(&self, x: i16, y: i16) -> (f64, f64) {
        self.scale.point((f64::from(x), f64::from(y)))
    }

    fn mode_input(&self, panel: XWindow) {
        // Only the quarter-disc and the rings take clicks: their circle, in rows, in its pixels.
        use x11rb::protocol::shape::{self, ConnectionExt as _};
        use x11rb::protocol::xproto::{ClipOrdering, Rectangle};
        let outer = self
            .mode
            .iter()
            .map(|v| v.sector.r1)
            .fold(QUARTER, f64::max);
        let px = |pt: f64| self.scale.pixels(pt);
        let mut rows = Vec::new();
        let step = 4.0;
        let mut dy = 0.0;
        while dy < outer {
            let half = (outer * outer - dy * dy).max(0.0).sqrt();
            rows.push(Rectangle {
                x: px(DROPS - half).floor() as i16,
                y: px(DROPS - dy - step).floor() as i16,
                width: px(half).ceil() as u16,
                height: px(step).ceil() as u16,
            });
            dy += step;
        }
        let _ = self.x.conn.shape_rectangles(
            shape::SO::SET,
            shape::SK::INPUT,
            ClipOrdering::UNSORTED,
            panel,
            0,
            0,
            &rows,
        );
    }

    fn grab_keyboard(&self, w: XWindow) {
        let _ = self.x.conn.grab_keyboard(
            false,
            w,
            x11rb::CURRENT_TIME,
            GrabMode::ASYNC,
            GrabMode::ASYNC,
        );
        let _ = self.x.conn.flush();
    }

    /// Waits, no longer than `APPLIED`, until client `c`'s frame (pixels) is as `done` wants: the
    /// window manager makes a move or resize after it's asked, and the core reads the frame back at
    /// once, as the Mac's calls let it.
    fn applied(&self, c: XWindow, done: impl Fn(Rect) -> bool) {
        let _ = self.x.conn.flush();
        let t0 = Instant::now();
        while t0.elapsed() < APPLIED {
            if self.x.frame(c).is_some_and(&done) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Takes the pointer and the keyboard for `w` (a menu), trying for a while (`GRAB_TRIES`) while
    /// another client holds them; false if it couldn't, with neither held.
    fn take_input(&self, w: XWindow) -> bool {
        use x11rb::protocol::xproto::GrabStatus;
        for _ in 0..GRAB_TRIES {
            let pointer = self
                .x
                .conn
                .grab_pointer(
                    false,
                    w,
                    EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION,
                    GrabMode::ASYNC,
                    GrabMode::ASYNC,
                    x11rb::NONE,
                    x11rb::NONE,
                    x11rb::CURRENT_TIME,
                )
                .ok()
                .and_then(|c| c.reply().ok())
                .is_some_and(|r| r.status == GrabStatus::SUCCESS);
            let keyboard = pointer
                && self
                    .x
                    .conn
                    .grab_keyboard(
                        false,
                        w,
                        x11rb::CURRENT_TIME,
                        GrabMode::ASYNC,
                        GrabMode::ASYNC,
                    )
                    .ok()
                    .and_then(|c| c.reply().ok())
                    .is_some_and(|r| r.status == GrabStatus::SUCCESS);
            if keyboard {
                return true;
            }
            if pointer {
                let _ = self.x.conn.ungrab_pointer(x11rb::CURRENT_TIME);
            }
            let _ = self.x.conn.flush();
            std::thread::sleep(GRAB_WAIT);
        }
        false
    }

    fn ungrab_keyboard(&self) {
        let _ = self.x.conn.ungrab_keyboard(x11rb::CURRENT_TIME);
        let _ = self.x.conn.flush();
    }

    /// The keyboard back to what of HudKata's is still open, as one of its windows that had it goes:
    /// a menu keeps it (it holds the pointer too); then the rolodex, the id picker, HUD mode; else the
    /// apps. Every close comes here, so none leaves another without the keyboard.
    fn keyboard_back(&self) {
        if self.menu.is_some() {
            return;
        }
        if let Some(r) = self.rolodex.as_ref() {
            self.grab_keyboard(r.windows().0);
        } else if let Some((p, _)) = self.picker.as_ref() {
            self.grab_keyboard(p.window);
        } else if self.mode_open
            && let Some(h) = self.hud_window.as_ref()
        {
            self.grab_keyboard(h.window());
        } else {
            self.ungrab_keyboard();
        }
    }

    /// Whether `e` is one the root tells of its children (the root's own selection), not one of a
    /// window's own.
    fn root_event(&self, e: &XEvent) -> bool {
        match e {
            XEvent::UnmapNotify(u) => u.event == self.x.root,
            XEvent::DestroyNotify(d) => d.event == self.x.root,
            XEvent::CreateNotify(c) => c.parent == self.x.root,
            XEvent::ReparentNotify(r) => r.event == self.x.root,
            _ => false,
        }
    }

    /// HudKata's own windows over everything, the HUD window lowest of them and the rolodex, over the
    /// whole display while it's open, highest: the order they are raised in to stay on top. Frames
    /// aren't here: each stays just above its own window.
    fn ours_on_top(&self) -> Vec<XWindow> {
        let mut out = Vec::new();
        out.extend(self.hud_window.as_ref().map(|h| h.window()));
        out.extend(self.label.as_ref().map(|p| p.window));
        out.extend(self.picker.as_ref().map(|(p, _)| p.window));
        out.extend(self.notice.as_ref().map(|p| p.window));
        out.extend(self.menu.as_ref().map(|m| m.panel.window));
        out.extend(self.overlays.values().map(|o| o.window()));
        if let Some((panel, backdrop)) = self.rolodex.as_ref().map(|r| r.windows()) {
            out.extend([backdrop, panel]);
        }
        out
    }

    /// `w` mapped or stacked anew: if it is a desktop's panel and now lies over the HUD window, as one
    /// started after HudKata does (R10.1), or an app's window filling a display, in full screen, as
    /// Marco leaves the only window it manages where X made it, over every other (R6.4), HudKata's
    /// windows are raised over it again, in their order. Only those: a notification or another
    /// app's window over the corner stays over it.
    fn keep_on_top(&self, w: XWindow) {
        use x11rb::protocol::xproto::{ConfigureWindowAux, StackMode};
        let ours = self.ours_on_top();
        let Some(&hud) = ours.first() else { return };
        if ours.contains(&w) || self.frames.values().any(|p| p.window == w) {
            return;
        }
        let Some(tree) = self
            .x
            .conn
            .query_tree(self.x.root)
            .ok()
            .and_then(|c| c.reply().ok())
        else {
            return;
        };
        let at = |x: XWindow| tree.children.iter().position(|c| *c == x);
        if !at(w).zip(at(hud)).is_some_and(|(w, hud)| w > hud)
            || !(self.x.is_dock(w) || self.fills_a_display(w))
        {
            return;
        }
        for o in ours {
            let _ = self
                .x
                .conn
                .configure_window(o, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE));
        }
        let _ = self.x.conn.flush();
    }

    /// Whether the top-level window `top` fills a display, as an app's window in full screen does
    /// (R6.4): by its own geometry, as it's stacked, whatever its state says yet.
    fn fills_a_display(&self, top: XWindow) -> bool {
        let Some(g) = self
            .x
            .conn
            .get_geometry(top)
            .ok()
            .and_then(|c| c.reply().ok())
        else {
            return false;
        };
        let f = Rect::new(
            f64::from(g.x),
            f64::from(g.y),
            f64::from(g.width),
            f64::from(g.height),
        );
        displays_in_pixels(&self.x)
            .iter()
            .any(|d| hudkata_core::places::fills(d, f))
    }

    /// The desktop's scale read again, as its X resources change (R6.6). Changed, the menu and a
    /// sector's label, drawn at the one before, close, and the core hears that the displays changed,
    /// which it reads again in points and places the HUD window by, drawn at the new scale.
    fn rescale(&mut self) -> Vec<Event> {
        let now = Scale::read(&self.x);
        if now == self.scale {
            return vec![];
        }
        println!(
            "HudKata: the desktop's scale is {}, was {}",
            now.factor(),
            self.scale.factor()
        );
        self.close_menu();
        self.hide_label();
        self.scale = now;
        vec![Event::DisplaysChanged]
    }

    /// The system's reduce-motion setting (R9.1): as it is first, then each time it changes.
    pub fn motion_event(&mut self) -> Option<Event> {
        self.motion.changed().map(Event::ReduceMotion)
    }

    /// The rows chosen in the tray icon's menu since last asked, as the core takes them.
    pub fn tray_events(&mut self) -> Vec<Event> {
        self.tray
            .as_ref()
            .map(|t| t.chosen().into_iter().map(Event::Chose).collect())
            .unwrap_or_default()
    }

    /// What `e` means to the core, if anything: the events to post.
    pub fn translate(&mut self, e: &XEvent) -> Vec<Event> {
        if let Some(t) = time_of(e) {
            self.latest_time = t;
        }
        // The screen's size as a display plugged in or unplugged leaves it (R6.5), whatever else
        // the event does: the whole screen, and what's measured against it, follow.
        if self.x.follow(e) {
            println!(
                "HudKata: the screen is {} x {} pixels",
                self.x.size.0, self.x.size.1
            );
        }
        // The single-tap prefix's key, taken: its presses and release come as the grab's own events,
        // as its raw release doesn't while it is grabbed.
        if let Some((key, code)) = self.solo {
            match e {
                XEvent::XinputRawKeyPress(k) | XEvent::XinputRawKeyRelease(k)
                    if k.detail == code as u32 =>
                {
                    return vec![];
                }
                XEvent::KeyPress(k) if k.detail == code => {
                    return vec![Event::Solo(key, true, self.keys.at(k.time))];
                }
                XEvent::KeyRelease(k) if k.detail == code => {
                    return vec![Event::Solo(key, false, self.keys.at(k.time))];
                }
                _ => {}
            }
        }
        if let Some(raw) = self.keys.read(e) {
            return match raw {
                Raw::Flags(m, at) => vec![Event::Flags(m, at)],
                Raw::KeyDown => vec![Event::KeyDown],
                Raw::Solo(k, down, at) => vec![Event::Solo(k, down, at)],
                Raw::Press => {
                    let p = self
                        .x
                        .conn
                        .query_pointer(self.x.root)
                        .ok()
                        .and_then(|c| c.reply().ok());
                    p.map(|p| {
                        let (x, y) = self.at(p.root_x, p.root_y);
                        vec![Event::MouseDown(x, y)]
                    })
                    .unwrap_or_default()
                }
            };
        }
        // A window mapped or stacked anew, as the root tells: the HUD window kept over it.
        match e {
            XEvent::MapNotify(m) if m.event == self.x.root => {
                self.keep_on_top(m.window);
                return vec![];
            }
            XEvent::ConfigureNotify(c) if c.event == self.x.root => {
                self.keep_on_top(c.window);
                return vec![];
            }
            XEvent::UnmapNotify(_)
            | XEvent::DestroyNotify(_)
            | XEvent::CreateNotify(_)
            | XEvent::ReparentNotify(_)
                if self.root_event(e) =>
            {
                return vec![];
            }
            // A window withdrawn, closed by its app: its own, as its frame has gone (A4.1).
            XEvent::DestroyNotify(d) if self.withdrawn.contains_key(&d.window) => {
                self.withdrawn.remove(&d.window);
                return vec![Event::Closed(Self::reference(d.window))];
            }
            // The window manager replaced: its way with a parked window found again (R5.2).
            XEvent::PropertyNotify(p)
                if p.window == self.x.root && p.atom == self.x.atoms._NET_SUPPORTING_WM_CHECK =>
            {
                self.find_parking();
                return vec![];
            }
            // A window withdrawn, mapped again by its app, not by HudKata: moved, as the core takes a
            // parked window the system moves, to withdraw it again once still (R5.2). One mapped
            // and withdrawn again since is unmapped now: its map is an old one.
            XEvent::MapNotify(m)
                if m.event == m.window
                    && self.withdrawn.contains_key(&m.window)
                    && self.mapping_back != Some(m.window)
                    && crate::withdraw::map_state(&self.x, m.window)
                        != Some(x11rb::protocol::xproto::MapState::UNMAPPED) =>
            {
                println!("HudKata: {} mapped again by its app", m.window);
                return vec![Event::Moved(Self::reference(m.window))];
            }
            _ => {}
        }
        if self.menu.is_some() {
            return self.in_menu(e);
        }
        let hud = self.hud_window.as_ref().map(|h| h.window());
        let picker = self.picker.as_ref().map(|(p, _)| p.window);
        let rolo = self.rolodex.as_ref().map(|r| r.windows());
        let on_rolo = |w: XWindow| rolo.is_some_and(|(a, b)| w == a || w == b);
        match e {
            XEvent::KeyPress(k) if self.keys.is_prefix_key(k.detail) => vec![],
            XEvent::KeyPress(k) => {
                let press = self.keys.press(k.detail, u16::from(k.state));
                if rolo.is_some() {
                    vec![Event::RolodexKey(press)]
                } else if picker.is_some() {
                    vec![Event::PickerKey(press)]
                } else if self.mode_open {
                    vec![Event::ModeKey(press)]
                } else {
                    vec![]
                }
            }
            // The wheel rolls: away from the viewer back, toward forward (R10.7).
            XEvent::ButtonPress(b) if on_rolo(b.event) => match b.detail {
                4 => vec![Event::RolodexScroll(-1)],
                5 => vec![Event::RolodexScroll(1)],
                _ => vec![],
            },
            XEvent::ButtonRelease(b) if on_rolo(b.event) && b.detail == 1 => {
                let at = self.at(b.root_x, b.root_y);
                let card = self.rolodex.as_ref().and_then(|r| r.hit(at));
                vec![Event::RolodexClick(card)]
            }
            XEvent::ButtonRelease(b) if on_rolo(b.event) => vec![],
            XEvent::ButtonPress(b) if Some(b.event) == hud => {
                if b.detail == 3 {
                    let at = self.at(b.event_x, b.event_y);
                    match self
                        .mode_open
                        .then(|| hudwindow::sector_at(&self.mode, at.0, at.1))
                        .flatten()
                    {
                        Some(id) => vec![Event::SectorMenu(id)],
                        None => vec![Event::HudWindowMenu],
                    }
                } else {
                    vec![]
                }
            }
            XEvent::ButtonRelease(b) if Some(b.event) == hud && b.detail == 1 => {
                let at = self.at(b.event_x, b.event_y);
                match self
                    .mode_open
                    .then(|| hudwindow::sector_at(&self.mode, at.0, at.1))
                    .flatten()
                {
                    Some(id) => vec![Event::SectorClick(id)],
                    None => vec![Event::HudWindowClick],
                }
            }
            XEvent::MotionNotify(m) if Some(m.event) == hud && self.mode_open => {
                self.pointer = self.at(m.root_x, m.root_y);
                let (ex, ey) = self.at(m.event_x, m.event_y);
                let at = hudwindow::sector_at(&self.mode, ex, ey);
                if self.hovered == Some(at) {
                    return vec![];
                }
                self.hover(at);
                vec![Event::ModePointer(at)]
            }
            XEvent::ButtonRelease(b) if Some(b.event) == picker && b.detail == 1 => {
                let side = (RADIUS + 2.0) * 2.0;
                let (ex, ey) = self.at(b.event_x, b.event_y);
                let (cx, cy) = (ex - side / 2.0, side / 2.0 - ey);
                picker::hit(&picker::layout(), cx, cy)
                    .map(|id| vec![Event::PickerClick(id)])
                    .unwrap_or_default()
            }
            XEvent::MotionNotify(m) if Some(m.event) == picker => {
                let side = (RADIUS + 2.0) * 2.0;
                let (ex, ey) = self.at(m.event_x, m.event_y);
                let (cx, cy) = (ex - side / 2.0, side / 2.0 - ey);
                let at = picker::hit(&picker::layout(), cx, cy);
                if at != self.picker_hovered {
                    self.picker_hovered = at;
                    self.draw_picker();
                }
                vec![Event::PickerNear]
            }
            XEvent::ButtonPress(b) => {
                let Some(id) = self.frame_of(b.event) else {
                    return vec![];
                };
                if b.detail == 3 {
                    return vec![Event::TabMenu(id)];
                }
                self.grab = Some(Grab {
                    id,
                    from: self.at(b.root_x, b.root_y),
                    dragging: false,
                });
                vec![Event::TabGrab(id, true)]
            }
            XEvent::MotionNotify(m) => {
                let now = self.at(m.root_x, m.root_y);
                let Some(g) = self.grab.as_mut() else {
                    return vec![];
                };
                let (dx, dy) = (now.0 - g.from.0, now.1 - g.from.1);
                if !g.dragging && dx.hypot(dy) < framing::CLICK_SLOP {
                    return vec![];
                }
                g.dragging = true;
                vec![Event::TabDrag(g.id, dx, dy)]
            }
            XEvent::ButtonRelease(_) => {
                let Some(g) = self.grab.take() else {
                    return vec![];
                };
                let mut out = vec![Event::TabGrab(g.id, false)];
                if !g.dragging {
                    out.push(Event::TabClick(g.id));
                }
                out
            }
            XEvent::ConfigureNotify(c) => {
                let Some(w) = self.watched.get(&c.window).copied() else {
                    return vec![];
                };
                // While the core is busy, likely HudKata's own doing: looked at once it isn't
                // ([`Self::after_busy`]), never lost.
                if BUSY.with(|b| b.get()) {
                    self.moved_while_busy.insert(w);
                    return vec![];
                }
                vec![Event::Moved(w), Event::Resized(w)]
            }
            XEvent::DestroyNotify(d) => {
                let gone = self.watched.remove(&d.window);
                gone.map(|w| vec![Event::Closed(w)]).unwrap_or_default()
            }
            XEvent::UnmapNotify(u) => {
                // A client window unmapped and gone from the list: closed.
                let Some(w) = self.watched.get(&u.window).copied() else {
                    return vec![];
                };
                let client = self.client(w);
                if client.is_some_and(|c| !self.x.clients().contains(&c)) {
                    self.watched.remove(&u.window);
                    return vec![Event::Closed(w)];
                }
                vec![]
            }
            XEvent::PropertyNotify(p) if p.window == self.x.root => {
                if p.atom == u32::from(x11rb::protocol::xproto::AtomEnum::RESOURCE_MANAGER) {
                    return self.rescale();
                }
                if p.atom == self.x.atoms._NET_ACTIVE_WINDOW {
                    let now = self.x.active();
                    let before = std::mem::replace(&mut self.active, now);
                    let mut out = Vec::new();
                    for w in [before, now].into_iter().flatten() {
                        if let Some(pid) = self.x.pid(w) {
                            let e = Event::FocusMoved(pid as Pid);
                            if !out.contains(&e) {
                                out.push(e);
                            }
                        }
                    }
                    if (self.mode_open || picker.is_some()) && now != before {
                        // A click elsewhere gave another window the focus: as the Mac's HUD window
                        // resigning the keyboard (R10.5).
                        out.push(Event::HudWindowResigned);
                    }
                    if rolo.is_some() && now != before {
                        out.push(Event::RolodexResigned);
                    }
                    return out;
                }
                let name = self
                    .x
                    .conn
                    .get_atom_name(p.atom)
                    .ok()
                    .and_then(|c| c.reply().ok())
                    .map(|r| String::from_utf8_lossy(&r.name).into_owned())
                    .unwrap_or_default();
                if name == "_NET_CURRENT_DESKTOP" {
                    return vec![Event::SpaceChanged];
                }
                if name == "_NET_WORKAREA" {
                    return vec![Event::DisplaysChanged];
                }
                vec![]
            }
            XEvent::RandrScreenChangeNotify(_) => vec![Event::DisplaysChanged],
            _ => vec![],
        }
    }

    /// What `e` does while a menu shows: the mouse lights a row, a click or Return picks it (posting
    /// its choice), the arrows move the light, and Esc or a press outside closes it.
    fn in_menu(&mut self, e: &XEvent) -> Vec<Event> {
        let Some(m) = self.menu.as_mut() else {
            return vec![];
        };
        let row_at = |m: &Menu, x: f64, y: f64| {
            m.rows
                .iter()
                .find(|(r, _)| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h)
                .map(|(_, i)| *i)
        };
        let inside =
            |m: &Menu, x: f64, y: f64| x >= 0.0 && y >= 0.0 && x < m.frame.w && y < m.frame.h;
        // Where the mouse is on the menu (points), from where it is on the screen: a press or release
        // may come to another window of HudKata's, the one clicked to open it, before the menu has
        // the pointer.
        let scale = self.scale;
        let root = |rx: i16, ry: i16| scale.point((f64::from(rx), f64::from(ry)));
        let local = |m: &Menu, rx: i16, ry: i16| {
            let (x, y) = root(rx, ry);
            (x - m.frame.x, y - m.frame.y)
        };
        let mut chose = None;
        let mut close = false;
        let mut lit = m.lit;
        match e {
            XEvent::MotionNotify(v) => {
                let (x, y) = local(m, v.root_x, v.root_y);
                lit = row_at(m, x, y);
            }
            XEvent::ButtonPress(b) => {
                let (x, y) = local(m, b.root_x, b.root_y);
                m.pressed = true;
                if !inside(m, x, y) {
                    close = true;
                }
            }
            XEvent::ButtonRelease(b) => {
                let (x, y) = local(m, b.root_x, b.root_y);
                // The release of the press that opened it, however soon it comes, the mouse not
                // moved to a row: it stays open, though a menu kept on the screen may have opened
                // under the mouse. Moved, it is a press dragged to a row, which chooses it.
                let (ox, oy) = m.opened_at;
                let (rx, ry) = root(b.root_x, b.root_y);
                let unmoved = (rx - ox).abs() < MENU_SLOP && (ry - oy).abs() < MENU_SLOP;
                let opening = !m.pressed;
                match row_at(m, x, y) {
                    _ if opening && unmoved => {}
                    Some(i) => chose = Some(i),
                    None if opening => {}
                    None => close = !inside(m, x, y),
                }
                m.pressed = true;
            }
            XEvent::KeyPress(k) if !self.keys.is_prefix_key(k.detail) => {
                use hudkata_core::driver::Key;
                let rows: Vec<usize> = m.rows.iter().map(|(_, i)| *i).collect();
                let at = lit.and_then(|l| rows.iter().position(|r| *r == l));
                match self.keys.press(k.detail, u16::from(k.state)).key {
                    Key::Escape => close = true,
                    Key::Return => chose = lit,
                    Key::Down => {
                        lit = rows
                            .get(at.map_or(0, |a| (a + 1).min(rows.len() - 1)))
                            .copied()
                    }
                    Key::Up => lit = rows.get(at.map_or(0, |a| a.saturating_sub(1))).copied(),
                    _ => {}
                }
            }
            _ => {}
        }
        if let Some(i) = chose {
            let choice = match m.entries.get(i) {
                Some(MenuEntry::Item { choice, .. }) => Some(choice.clone()),
                _ => None,
            };
            self.close_menu();
            return choice.map(|c| vec![Event::Chose(c)]).unwrap_or_default();
        }
        if close {
            self.close_menu();
            return vec![];
        }
        if lit != m.lit {
            m.lit = lit;
            let entries = m.entries.clone();
            if let Some((canvas, _)) = views::menu(&mut self.fonts, &entries, lit, self.scale)
                && let Some(m) = self.menu.as_ref()
            {
                let _ = m.panel.show(&self.x, &canvas);
            }
        }
        vec![]
    }

    fn close_menu(&mut self) {
        let Some(m) = self.menu.take() else { return };
        m.panel.destroy(&self.x);
        let _ = self.x.conn.ungrab_pointer(x11rb::CURRENT_TIME);
        self.keyboard_back();
        let _ = self.x.conn.flush();
    }

    /// The mouse onto sector `at`, or off the sectors: HUD mode redrawn with it brightened, and its
    /// label shown, at once if one showed already, else once the mouse rests (R10.3).
    fn hover(&mut self, at: Option<HudId>) {
        self.hovered = Some(at);
        self.hover_gen += 1;
        if let Some(h) = self.hud_window.as_mut() {
            let _ = h.open(&self.x, &self.mode, at);
        }
        let showing = self.label.is_some();
        self.hide_label();
        match at {
            Some(id) if showing => self.show_label(id),
            Some(id) => after(LABEL_DELAY, Due::Label(id, self.hover_gen)),
            None => {}
        }
    }

    fn show_label(&mut self, id: HudId) {
        let Some(text) = self.hints.get(&id).cloned() else {
            return;
        };
        let Some(canvas) = views::label(&mut self.fonts, &text, id, self.scale) else {
            return;
        };
        let (w, h) = canvas.size();
        // Above and left of the mouse, toward the display's middle, on the screen.
        let area = self.area();
        let x = (self.pointer.0 - w - 6.0).clamp(area.x + 4.0, area.x + area.w - w - 4.0);
        let y = (self.pointer.1 - h - 14.0).clamp(area.y + 4.0, area.y + area.h - h - 4.0);
        // One label at a time: one showing goes with its panel, never left behind by the new one.
        self.hide_label();
        if let Ok(p) = Panel::new(&self.x, canvas.frame_at((x, y)), false) {
            let _ = p.show(&self.x, &canvas);
            self.label = Some(p);
        }
    }

    fn hide_label(&mut self) {
        if let Some(p) = self.label.take() {
            p.destroy(&self.x);
        }
    }

    /// The picker drawn as it is now: the id under the mouse, the pulse's phase (R10.6).
    fn draw_picker(&mut self) {
        let (Some((panel, _)), Some(view)) = (self.picker.as_ref(), self.picker_view.as_ref())
        else {
            return;
        };
        let t = self.picker_since.elapsed().as_secs_f64() / PULSE_CYCLE;
        let pulse = (1.0 - (t * std::f64::consts::TAU).cos()) / 2.0;
        let hovered = self.picker_hovered.filter(|h| !view.used.contains(h));
        if let Some(canvas) = views::picker(
            &mut self.fonts,
            view.current,
            &view.used,
            hovered,
            pulse,
            self.scale,
        ) {
            let _ = panel.show(&self.x, &canvas);
        }
    }

    /// An app's icon: from its window while it has one, kept by its class; its window gone, the one
    /// kept for its class (R10.7); none kept (a launcher's app, not started yet, or HudKata just
    /// started), the one its desktop file names, `class` taken as a desktop entry's id or a
    /// `WM_CLASS` (R2.4, `crate::icons`).
    fn icon_for(&mut self, app: Option<Pid>, class: Option<&str>) -> Option<hudwindow::Icon> {
        let live = app
            .and_then(|a| self.clients_of(a).first().copied())
            .and_then(|w| Some((self.x.icon(w)?, self.class(w))));
        match live {
            Some((icon, class)) => {
                if let Some(c) = class {
                    self.icons.insert(c, icon.clone());
                }
                Some(icon)
            }
            None => class.and_then(|c| {
                self.icons.get(c).cloned().or_else(|| {
                    self.x
                        .icon_named(crate::icons::names(Some(c), None, Some((c, c))))
                })
            }),
        }
    }

    fn frame_of(&self, w: XWindow) -> Option<HudId> {
        self.frames
            .iter()
            .find(|(_, p)| p.window == w)
            .map(|(id, _)| *id)
    }

    /// The core no longer busy ([`set_busy`]): each watched window that moved meanwhile, or was
    /// mapped back, and whose frame isn't now as HudKata last left it, reported moved, as the system
    /// moved it (R2.6, R5.2): the core puts it back. So no move is lost, though the core was busy
    /// when it came (Muffin moves a window it has mapped back a moment after), and HudKata's own
    /// aren't taken for another's.
    pub fn after_busy(&mut self) {
        for w in std::mem::take(&mut self.moved_while_busy) {
            let Some(c) = self.client(w) else { continue };
            let Some(now) = self.x.frame(c) else { continue };
            let known = self.known.get(&c).copied();
            if known.is_some_and(|k| crate::withdraw::near(k, now)) {
                continue;
            }
            println!(
                "HudKata: {c} moved while HudKata was busy, to {:?}, from {:?}: reported",
                [now.x, now.y, now.w, now.h],
                known.map(|k| [k.x, k.y, k.w, k.h])
            );
            self.known.insert(c, now);
            post(Event::Moved(w));
            post(Event::Resized(w));
        }
    }

    /// The frame `c` has now, as HudKata leaves it ([`Self::known`]).
    fn left_at(&mut self, c: XWindow) {
        if let Some(f) = self.x.frame(c) {
            self.known.insert(c, f);
        }
    }

    /// Whether client `c`, not in the window manager's list, is withdrawn (A4.1): by this HudKata,
    /// or, unmapped and marked, by one before it.
    fn is_withdrawn(&self, c: XWindow) -> bool {
        self.withdrawn.contains_key(&c) || crate::withdraw::is_withdrawn(&self.x, c)
    }

    /// Client `c`, withdrawn, as the core knows it (A4.1): out of sight where a parked window would
    /// be, at the parking corner, past every display, its size as it showed; none, it isn't one.
    fn withdrawn_window(&self, c: XWindow) -> Option<Window> {
        if !self.is_withdrawn(c) {
            return None;
        }
        let g = self.x.conn.get_geometry(c).ok()?.reply().ok()?;
        let [l, r, t, b] = crate::withdraw::mark_of(&self.x, c)
            .map(|m| m.extents.map(f64::from))
            .unwrap_or_default();
        let size = Rect::new(
            0.0,
            0.0,
            f64::from(g.width) + l + r,
            f64::from(g.height) + t + b,
        );
        let size = self.scale.rect_points(size);
        let corner = hudkata_core::places::parking_corner(&self.displays());
        Some(Window {
            app: self.x.pid(c)? as Pid,
            frame: Rect::new(corner.0, corner.1, size.w, size.h),
            title: self.x.title(c),
            document: None,
            minimized: false,
            secondary: self.x.secondary(c),
        })
    }

    /// HudKata's own windows raised over every other again, in their order: over a window just
    /// mapped, which its window manager stacks on top (A4.1).
    fn raise_ours(&self) {
        use x11rb::protocol::xproto::{ConfigureWindowAux, StackMode};
        for o in self.ours_on_top() {
            let _ = self
                .x
                .conn
                .configure_window(o, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE));
        }
        let _ = self.x.conn.flush();
    }

    /// Waits, reading X's events meanwhile so the pictures move on (R4.10), until `done`, for no
    /// longer than `within`: whether it was.
    fn wait_for(&mut self, within: Duration, done: impl Fn(&X) -> bool) -> bool {
        let end = Instant::now() + within;
        loop {
            if done(&self.x) {
                return true;
            }
            if Instant::now() >= end {
                return false;
            }
            self.read_for(0.004);
        }
    }

    /// Reads X's events for `seconds`, posting what they mean (a wait for a window to move), the
    /// pictures moving on meanwhile.
    fn read_for(&mut self, seconds: f64) {
        let end = Instant::now() + Duration::from_secs_f64(seconds);
        loop {
            while let Ok(Some(e)) = self.x.conn.poll_for_event() {
                for ev in self.translate(&e) {
                    post(ev);
                }
            }
            self.step_slides();
            let now = Instant::now();
            if now >= end {
                break;
            }
            let frame = self.until_frame().unwrap_or(Duration::MAX);
            std::thread::sleep(Duration::from_millis(2).min(end - now).min(frame));
        }
    }

    /// How long until a moving picture's next frame, while one moves: the event loop wakes for it.
    pub fn until_frame(&self) -> Option<Duration> {
        let now = Instant::now();
        self.sliding
            .values()
            .map(|s| s.next.saturating_duration_since(now))
            .min()
    }

    /// Starts `layer`'s picture sliding from `from` to `to`, `direction` saying which end is shown: a
    /// frame now, the rest as the event loop runs ([`Self::step_slides`]).
    fn slide_overlay(
        &mut self,
        layer: LayerRef,
        from: Rect,
        to: Rect,
        direction: Direction,
        duration: Duration,
    ) {
        let Some(overlay) = self.overlays.get(&layer) else {
            return;
        };
        let Some(d) = SlideDuration::new(duration) else {
            let _ = overlay.move_to(&self.x, to);
            self.sliding.remove(&layer);
            return;
        };
        let (beyond, shown) = match direction {
            Direction::In => (from, to),
            Direction::Out => (to, from),
        };
        let start = Instant::now();
        self.sliding.insert(
            layer,
            Sliding {
                slide: Slide::new(direction, Duration::ZERO, d),
                start,
                motion: Motion::Move { beyond, shown },
                next: start,
            },
        );
        self.step_slides();
    }

    /// Each moving picture moved to where its slide is now, or faded to the alpha its fade has now
    /// (R9.1), once a frame; a move over once it has arrived, its picture left at its end for the
    /// core to take away.
    pub fn step_slides(&mut self) {
        let now = Instant::now();
        let mut done = Vec::new();
        let mut frames = Vec::new();
        for (layer, s) in &mut self.sliding {
            if now < s.next {
                continue;
            }
            let t = now - s.start;
            frames.push((*layer, s.motion, s.slide.progress(t), s.slide.direction()));
            if s.slide.finished(t) {
                done.push(*layer);
            }
            while s.next <= now {
                s.next += FRAME;
            }
        }
        for layer in done {
            self.sliding.remove(&layer);
        }
        for (layer, motion, progress, direction) in frames {
            let Some(o) = self.overlays.get(&layer) else {
                continue;
            };
            let _ = match motion {
                Motion::Move { beyond, shown } => {
                    o.move_to(&self.x, beyond.toward(shown, progress))
                }
                Motion::Fade(from) => o.set_alpha(&self.x, faded(from, direction, progress)),
            };
        }
    }
}

/// The X time `e` carries, if it carries one: the user's keys and buttons, the pointer, a property
/// changed. None, none (0 is X's "now", never a time).
fn time_of(e: &XEvent) -> Option<u32> {
    let t = match e {
        XEvent::XinputRawKeyPress(k) | XEvent::XinputRawKeyRelease(k) => k.time,
        XEvent::XinputRawButtonPress(b) | XEvent::XinputRawButtonRelease(b) => b.time,
        XEvent::KeyPress(k) | XEvent::KeyRelease(k) => k.time,
        XEvent::ButtonPress(b) | XEvent::ButtonRelease(b) => b.time,
        XEvent::MotionNotify(m) => m.time,
        XEvent::PropertyNotify(p) => p.time,
        _ => return None,
    };
    (t != 0).then_some(t)
}

/// A fade's alpha (R9.1) from `from`, at `progress` of a slide `direction` (0 to 1 in, 1 to 0 out):
/// toward whole in, toward clear out, eased as the slide is.
fn faded(from: f64, direction: Direction, progress: f64) -> f64 {
    match direction {
        Direction::In => from + (1.0 - from) * progress,
        Direction::Out => from * progress,
    }
}

/// What asking an app for a window does on Linux (R2.4).
#[derive(Debug, PartialEq, Eq)]
enum Ask {
    /// Its minimized window shown, as a click on its taskbar entry would.
    Show(XWindow),
    /// Nothing: a copy HudKata started that hasn't shown a window yet, which run again would be
    /// started twice. Its window is waited for.
    Wait,
    /// Its desktop entry's `Exec` run again, which opens a window.
    Run,
}

/// What asking an app for a window does (R2.4), given its windows (each, whether it is minimized),
/// the HUDs' windows, which it never shows, and whether it is a copy HudKata started.
fn ask(windows: &[(XWindow, bool)], taken: &[XWindow], launched: bool) -> Ask {
    if let Some((w, _)) = windows
        .iter()
        .find(|(w, hidden)| *hidden && !taken.contains(w))
    {
        return Ask::Show(*w);
    }
    if launched && windows.is_empty() {
        return Ask::Wait;
    }
    Ask::Run
}

/// Whether process `pid` runs: there, and not ended waiting to be reaped.
fn running(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|s| {
            s.rsplit_once(')')
                .map(|(_, rest)| rest.trim_start().starts_with('Z'))
        })
        .is_some_and(|zombie| !zombie)
}

/// When `pid` started, in seconds since the boot: its start in clock ticks, `/proc/PID/stat`'s 22nd
/// field, at 100 a second (`USER_HZ`). Not added to the boot's time of day (`/proc/stat`'s `btime`),
/// which the kernel works out from the clock as it is now, so that NTP stepping the clock moves it.
fn read_proc_start(pid: Pid) -> Option<f64> {
    start_of(&std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)
}

/// The start in a process's `stat` line, in seconds since the boot. Its name, in parentheses, may
/// hold spaces and parentheses itself, so the fields are counted from the last `)`.
fn start_of(stat: &str) -> Option<f64> {
    let after = stat.rsplit_once(')')?.1;
    let ticks: u64 = after.split_whitespace().nth(19)?.parse().ok()?;
    Some(ticks as f64 / 100.0)
}

/// This boot's id, which the starts count from; empty, none to be read.
fn read_boot_id() -> String {
    std::fs::read_to_string("/proc/sys/kernel/random/boot_id")
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

impl Driver for LinuxDriver {
    fn now(&self) -> Duration {
        self.start.elapsed()
    }
    fn log(&mut self, text: &str) {
        println!("{text}");
    }
    fn after(&mut self, delay: Duration, timer: Timer) {
        after(delay, Due::Core(timer));
    }
    fn pump(&mut self, seconds: f64) {
        self.read_for(seconds);
    }

    fn displays(&self) -> Vec<Display> {
        displays(&self.x, self.scale)
    }
    fn dock(&self) -> DockSeen {
        DockSeen::Hidden
    }

    fn our_app(&self) -> Pid {
        std::process::id() as Pid
    }
    fn keyboard_app(&self) -> Option<Pid> {
        self.x
            .active()
            .and_then(|w| self.x.pid(w))
            .map(|p| p as Pid)
    }
    fn frontmost_app(&self) -> Option<Pid> {
        self.keyboard_app()
    }
    fn activate(&mut self, app: Pid) {
        if let Some(w) = self.focused_window(app).and_then(|w| self.client(w)) {
            let _ = self.x.activate(w);
        }
    }
    fn app_hidden(&self, _app: Pid) -> bool {
        false
    }
    fn set_app_hidden(&mut self, _app: Pid, _hidden: bool) {}
    fn hides_apps(&self) -> bool {
        false
    }
    /// The bottom-right corner of the right-most display, as on the Mac (R5.2): a window there is
    /// wholly past every display under KWin; xfwm4 keeps 29 pixels of it on the display, that
    /// corner's, which the HUD window covers (R5.6); where more of it stays in view (Openbox,
    /// Muffin, Marco), the core withdraws it instead ([`Driver::withdraw`], A4.1).
    fn parking_spot(&self, displays: &[Display]) -> (f64, f64) {
        hudkata_core::places::parking_corner(displays)
    }
    fn set_listed(&mut self, w: WindowRef, listed: bool) {
        // A window withdrawn is listed nowhere: no window manager holds it (A4.1).
        if let Some(c) = self.client(w).filter(|c| !self.withdrawn.contains_key(c)) {
            let _ = self.x.set_listed(c, listed);
        }
    }
    fn can_withdraw(&self) -> bool {
        true
    }
    fn parked_in_view(&self) -> Option<bool> {
        self.parked_in_view
    }
    /// ICCCM 4.1.4 (`crate::withdraw`): its live pictures made stills first, as it will draw no
    /// more; its frame, which the window manager destroys as it lets it go, no longer watched, nor
    /// redirected; the client itself watched for its closing; then unmapped, let go, what the
    /// window manager forgets written back, and its place set for its frame to land at `shown`.
    fn withdraw(&mut self, w: WindowRef, shown: Rect) -> bool {
        let Some(c) = self.client(w) else {
            return false;
        };
        // Withdrawn before, mapped again by its app (R5.2): managed first, as it soon is.
        let again = self.withdrawn.get(&c).copied();
        if again.is_some()
            && crate::withdraw::map_state(&self.x, c)
                != Some(x11rb::protocol::xproto::MapState::UNMAPPED)
        {
            self.wait_for(crate::withdraw::LET_GO, |x| crate::withdraw::managed(x, c));
        }
        if !self.x.clients().contains(&c) {
            return false;
        }
        let top = self.x.top_level(c).unwrap_or(c);
        for pic in self.pictures.values_mut() {
            if pic.top == top
                && pic.live
                && let Ok(still) = overlay::copy_of(&self.x, &pic.held)
            {
                let _ = overlay::release(&self.x, pic.held);
                pic.held.pixmap = still;
                pic.live = false;
            }
        }
        let started = match crate::withdraw::start(&self.x, c) {
            Ok(s) => s,
            Err(e) => {
                println!("HudKata: {c} couldn't be withdrawn: {e}");
                return false;
            }
        };
        let watched = self.watched.remove(&top).is_some() || again == Some(true);
        crate::picture::forget(&self.x, top);
        self.withdrawn.insert(c, watched);
        let _ = self.x.conn.change_window_attributes(
            c,
            &ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY),
        );
        let let_go = self.wait_for(crate::withdraw::LET_GO, |x| started.let_go(x));
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        if !started.saved {
            println!(
                "HudKata: {c} isn't in the save-set: should HudKata die, the next start brings it back"
            );
        }
        match started.finish(&self.x, self.scale.rect_pixels(shown)) {
            Ok(_) if let_go => println!("HudKata: {c} withdrawn, let go after {ms:.0} ms"),
            Ok(_) => println!("HudKata: {c} withdrawn, not let go after {ms:.0} ms"),
            Err(e) => println!("HudKata: {c} withdrawn, its place not set: {e}"),
        }
        // HudKata's own windows over every other again, as letting a window go restacks the root's
        // windows: as after a window is mapped back.
        self.raise_ours();
        true
    }
    /// Mapped back at `frame` if it's still unmapped (`crate::withdraw`), HudKata's own windows over
    /// it again, as its window manager stacks it on top, and waited for until it's managed there;
    /// what withdrawing it changed put back; its new frame watched, if the core watched it.
    fn map_back(&mut self, w: WindowRef, frame: Rect) -> bool {
        use crate::withdraw::{self, Back};
        let Some(c) = self.client(w) else {
            return false;
        };
        let px = self.scale.rect_pixels(frame);
        // Its map HudKata's own, not its app's, while it waits on it (R5.2).
        self.mapping_back = Some(c);
        // Its user time the X server's now, never older than the input the window manager last
        // saw, so it maps it where it's asked, with the focus, rather than out of the focused
        // window's way; the latest event HudKata saw, should the clock not answer.
        if self.clock.is_none() {
            self.clock = withdraw::Clock::new().ok();
        }
        let time = self
            .clock
            .as_ref()
            .and_then(withdraw::Clock::now)
            .or((self.latest_time != 0).then_some(self.latest_time));
        let back = withdraw::start_map_back(&self.x, c, px, time);
        let mark = match back {
            Ok(Back::Mapped(mark)) => {
                let managed = self.wait_for(withdraw::LET_GO, |x| withdraw::managed(x, c));
                self.raise_ours();
                if !managed {
                    println!("HudKata: {c} mapped back, not managed yet");
                }
                let flags = withdraw::hint_flags(&self.x, c);
                // Held at its frame, whatever the window manager does as it maps it: asked there
                // again where it stops elsewhere, until it has stayed there a while.
                let mut holding = withdraw::Holding::new(px);
                let end = Instant::now() + withdraw::HOLD;
                let mut held = false;
                while Instant::now() < end {
                    match holding.poll(&self.x, c) {
                        withdraw::Hold::Held => {
                            held = true;
                            break;
                        }
                        withdraw::Hold::GaveUp => break,
                        withdraw::Hold::Going(Some(f)) => println!(
                            "HudKata: {c} mapped back, at {:?}: asked to {:?} again",
                            [f.x, f.y, f.w, f.h],
                            [px.x, px.y, px.w, px.h]
                        ),
                        withdraw::Hold::Going(None) => {}
                    }
                    self.read_for(withdraw::HOLD_POLL.as_secs_f64());
                }
                println!(
                    "HudKata: {c} mapped back at {:?}, asked at {:?} (its user time {time:?}, its hints' flags as managed {flags:?}, asked again {} times): {}",
                    self.x.frame(c).map(|f| [f.x, f.y, f.w, f.h]),
                    [px.x, px.y, px.w, px.h],
                    holding.asked_from.len(),
                    if held { "held there" } else { "not held there" }
                );
                Some(mark)
            }
            Ok(Back::Already(mark)) => {
                self.wait_for(withdraw::LET_GO, |x| withdraw::managed(x, c));
                Some(mark)
            }
            Ok(Back::NotWithdrawn) => None,
            Err(e) => {
                println!("HudKata: {c} couldn't be mapped back: {e}");
                None
            }
        };
        if let Some(mark) = mark
            && let Err(e) = withdraw::put_back(&self.x, c, &mark)
        {
            println!("HudKata: {c} mapped back, its hints not put back: {e}");
        }
        self.mapping_back = None;
        if let Some(watched) = self.withdrawn.remove(&c) {
            let _ = self.x.conn.change_window_attributes(
                c,
                &ChangeWindowAttributesAux::new().event_mask(EventMask::NO_EVENT),
            );
            if watched {
                self.watch(w);
            }
        }
        // As HudKata leaves it, and looked at again once the core isn't busy: a window manager may
        // place it its own way a moment after (Muffin), before its new frame is watched, or after.
        self.left_at(c);
        self.moved_while_busy.insert(w);
        withdraw::managed(&self.x, c)
    }
    fn app_name(&self, app: Pid) -> Option<String> {
        if let Some(w) = self.clients_of(app).first()
            && let Some(c) = self.class(*w)
        {
            return Some(c);
        }
        std::fs::read_to_string(format!("/proc/{app}/comm"))
            .ok()
            .map(|s| s.trim().to_string())
    }
    fn bundle(&self, app: Pid) -> Option<String> {
        self.clients_of(app).first().and_then(|w| self.class(*w))
    }
    fn apps_with(&self, bundle: &str) -> Vec<Pid> {
        // A `WM_CLASS`, or a desktop entry's id, whose windows' `WM_CLASS` it names (R2.3, R2.4).
        let entry = self.entry(bundle);
        let mut out: Vec<Pid> = self
            .x
            .clients()
            .into_iter()
            .filter(|w| self.is_of(*w, bundle, entry.as_ref()))
            .filter_map(|w| self.x.pid(w).map(|p| p as Pid))
            .collect();
        // With the copies HudKata started that show no window yet, while they run.
        out.extend(
            self.launched
                .iter()
                .filter(|(key, pid)| key == bundle && running(*pid))
                .map(|(_, pid)| *pid as Pid),
        );
        out.sort();
        out.dedup();
        out
    }
    fn start_app(&mut self, bundle: &str) -> bool {
        self.launched.retain(|(_, pid)| running(*pid));
        self.start_entry(bundle)
    }
    fn reopen(&mut self, app: Pid, bundle: &str, taken: &[WindowRef]) {
        let windows: Vec<(XWindow, bool)> = self
            .clients_of(app)
            .into_iter()
            .map(|w| (w, self.x.hidden(w)))
            .collect();
        let taken: Vec<XWindow> = taken.iter().filter_map(|w| self.client(*w)).collect();
        let launched = self.launched.iter().any(|(_, p)| *p as Pid == app);
        match ask(&windows, &taken, launched) {
            Ask::Show(w) => {
                let _ = self.x.activate(w);
                let _ = self.x.conn.flush();
            }
            Ask::Wait => println!("HudKata: {bundle} ({app}), started, shows no window yet"),
            Ask::Run => {
                self.start_entry(bundle);
            }
        }
    }
    fn started(&self, app: Pid) -> Option<f64> {
        read_proc_start(app)
    }
    fn boot(&self) -> String {
        read_boot_id()
    }

    fn focused_window(&self, app: Pid) -> Option<WindowRef> {
        let active = self
            .x
            .active()
            .filter(|w| self.x.pid(*w) == Some(app as u32));
        let w = active.or_else(|| {
            self.stacking()
                .into_iter()
                .rev()
                .find(|w| self.x.pid(*w) == Some(app as u32))
        })?;
        Some(Self::reference(w))
    }
    fn windows(&self, app: Pid) -> Vec<WindowRef> {
        self.clients_of(app)
            .into_iter()
            .map(Self::reference)
            .collect()
    }
    fn windows_of(&self, app: Pid, bundle: &str) -> Vec<WindowRef> {
        // An entry that names its windows' `WM_CLASS` has only those: a process can show another
        // app's windows too (a browser, its web apps'), or its own of no class.
        let named = self.entry(bundle).filter(|e| e.wm_class.is_some());
        self.clients_of(app)
            .into_iter()
            .filter(|w| named.is_none() || self.is_of(*w, bundle, named.as_ref()))
            .map(Self::reference)
            .collect()
    }
    fn window(&self, w: WindowRef) -> Option<Window> {
        let c = self.client(w)?;
        if !self.x.clients().contains(&c) {
            return self.withdrawn_window(c);
        }
        Some(Window {
            app: self.x.pid(c)? as Pid,
            frame: self.scale.rect_points(self.x.frame(c)?),
            title: self.x.title(c),
            document: None,
            minimized: self.x.hidden(c),
            secondary: self.x.secondary(c),
        })
    }
    fn number(&self, w: WindowRef) -> Option<u32> {
        self.client(w)
    }
    fn cover(&self, display: &Display) -> Option<Cover> {
        // The front-most of the windows KWin has in full screen there, on this desktop (it unmaps
        // the others' frames), not minimized; never one of HudKata's. Nothing covers HudKata's own
        // windows on X11, override-redirect as they are, so that is all there is.
        let ours = std::process::id();
        self.stacking().into_iter().rev().find_map(|w| {
            let pid = self.x.pid(w).filter(|p| *p != ours)?;
            let fills = self.x.full_screen(w)
                && !self.x.hidden(w)
                && self.x.viewable(w)
                && self.x.frame(w).is_some_and(|f| {
                    hudkata_core::places::fills(display, self.scale.rect_points(f))
                });
            fills.then_some(Cover::FullScreen(FullScreen {
                app: pid as Pid,
                number: w,
            }))
        })
    }
    fn over_full_screen(&self) -> OverFullScreen {
        // HudKata's own windows are override-redirect, which KWin paints over every window it
        // manages; the HUD's window, given the focus, takes the app in full screen out of KWin's
        // layer for the active window in full screen, so it is stacked over it (A4.1).
        OverFullScreen::SlidesOver
    }
    fn to_space_of(&mut self, _w: WindowRef) -> bool {
        // A HUD slides over an app in full screen on the desktop the user is on (A4.1).
        true
    }
    fn window_numbered(&self, app: Pid, number: u32) -> Option<WindowRef> {
        // Or withdrawn, by this HudKata or one before it (A4.1, R2.7).
        self.clients_of(app)
            .into_iter()
            .find(|w| *w == number)
            .or_else(|| {
                (self.x.pid(number) == Some(app as u32) && self.is_withdrawn(number))
                    .then_some(number)
            })
            .map(Self::reference)
    }
    fn front_to_back(&self, app: Pid) -> Vec<Rect> {
        self.stacking()
            .into_iter()
            .rev()
            .filter(|w| self.x.pid(*w) == Some(app as u32) && !self.x.hidden(*w))
            .filter_map(|w| self.x.frame(w))
            .map(|f| self.scale.rect_points(f))
            .collect()
    }
    fn set_position(&mut self, w: WindowRef, x: f64, y: f64) {
        // A window withdrawn moves as it's mapped back (A4.1): no window manager holds it to ask.
        if let Some(c) = self.client(w).filter(|c| !self.withdrawn.contains_key(c)) {
            let (x, y) = (self.scale.pixels(x).round(), self.scale.pixels(y).round());
            let _ = self.x.move_to(c, x as i32, y as i32);
            self.applied(c, |f| (f.x - x).abs() <= 1.0 && (f.y - y).abs() <= 1.0);
            self.left_at(c);
        }
    }
    fn set_size(&mut self, w: WindowRef, width: f64, height: f64) {
        if let Some(c) = self.client(w).filter(|c| !self.withdrawn.contains_key(c)) {
            let (width, height) = (
                self.scale.pixels(width).round(),
                self.scale.pixels(height).round(),
            );
            let _ = self.x.resize(c, width as u32, height as u32);
            self.applied(c, |f| {
                (f.w - width).abs() <= 1.0 && (f.h - height).abs() <= 1.0
            });
            self.left_at(c);
        }
    }
    fn set_minimized(&mut self, w: WindowRef, minimized: bool) {
        if let Some(c) = self.client(w) {
            let _ = if minimized {
                self.x.minimize(c)
            } else {
                self.x.activate(c)
            };
        }
    }
    fn raise(&mut self, w: WindowRef) {
        if let Some(c) = self.client(w) {
            let _ = self.x.activate(c);
        }
    }
    fn watch(&mut self, w: WindowRef) {
        // Withdrawn, it has no frame: watched once it's mapped back (A4.1).
        if let Some(watched) = self.client(w).and_then(|c| self.withdrawn.get_mut(&c)) {
            *watched = true;
            return;
        }
        if let Some(c) = self.client(w)
            && let Some(top) = self.x.top_level(c)
        {
            let _ = self.x.conn.change_window_attributes(
                top,
                &ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY),
            );
            let _ = self.x.conn.flush();
            self.watched.insert(top, w);
        }
    }
    fn unwatch(&mut self, w: WindowRef) {
        self.watched.retain(|_, r| *r != w);
        if let Some(watched) = self.client(w).and_then(|c| self.withdrawn.get_mut(&c)) {
            *watched = false;
        }
    }
    fn mouse_at(&self) -> (f64, f64) {
        self.x
            .conn
            .query_pointer(self.x.root)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|p| self.at(p.root_x, p.root_y))
            .unwrap_or((0.0, 0.0))
    }
    fn mouse_down(&self) -> bool {
        self.x
            .conn
            .query_pointer(self.x.root)
            .ok()
            .and_then(|c| c.reply().ok())
            .is_some_and(|p| u16::from(p.mask) & (1 << 8) != 0)
    }
    /// What a press at `at` lands on (R4.9): `w` itself, or nothing, keeps its HUD; any other window
    /// doesn't.
    fn press_target(&self, at: (f64, f64), _app: Pid, w: WindowRef) -> PressTarget {
        let own = self.client(w);
        let point = Rect::new(at.0, at.1, 0.0, 0.0);
        for c in self.stacking().into_iter().rev() {
            let frame = self.x.frame(c).map(|f| self.scale.rect_points(f));
            if self.x.hidden(c) || !frame.is_some_and(|f| f.contains(point)) {
                continue;
            }
            return if Some(c) == own {
                PressTarget::Keeps
            } else {
                PressTarget::Other
            };
        }
        PressTarget::Keeps
    }
    fn wait_on_screen(&mut self, w: WindowRef, on: bool, seconds: f64) -> f64 {
        let t0 = Instant::now();
        let area = self.area();
        while t0.elapsed().as_secs_f64() < seconds {
            let shows = self
                .window(w)
                .is_some_and(|win| !win.minimized && win.frame.intersects(area));
            if shows == on {
                break;
            }
            self.read_for(0.004);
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
        // Half a pixel, in points.
        let half = self.scale.points(0.5);
        while t0.elapsed() < Duration::from_secs(1) {
            if let Some(f) = self.window(w).map(|w| w.frame) {
                if let Some(a) = from
                    && ((f.x - a.0).abs() > half || (f.y - a.1).abs() > half)
                {
                    break;
                }
                if let Some(b) = to
                    && (f.x - b.0).abs() < half
                    && (f.y - b.1).abs() < half
                {
                    break;
                }
            }
            self.read_for(0.004);
        }
        t0.elapsed().as_secs_f64() * 1000.0
    }

    fn ways(&self) -> &'static [Way] {
        WAYS
    }
    fn picture(
        &mut self,
        w: WindowRef,
        frame: Rect,
        _scale: f64,
        way: Way,
    ) -> Option<(PictureRef, Rect)> {
        let c = self.client(w)?;
        // A window withdrawn draws nothing to take (A4.1).
        if self.is_withdrawn(c) && !self.x.clients().contains(&c) {
            return None;
        }
        let top = self.x.top_level(c)?;
        let held = match way {
            Way::Live => overlay::hold(&self.x, top),
            Way::Still => overlay::hold_still(&self.x, top),
        }
        .ok()?;
        self.next_picture += 1;
        self.pictures.insert(
            self.next_picture,
            Pic {
                held,
                top,
                live: way == Way::Live,
            },
        );
        Some((
            PictureRef(self.next_picture),
            Rect::new(0.0, 0.0, frame.w, frame.h),
        ))
    }
    fn picture_alone(&mut self, w: WindowRef, scale: f64) -> Option<PictureRef> {
        let frame = self.window(w)?.frame;
        self.picture(w, frame, scale, Way::Live).map(|(p, _)| p)
    }
    fn drop_picture(&mut self, p: PictureRef) {
        if let Some(Pic { held: h, .. }) = self.pictures.remove(&p.0) {
            let _ = overlay::release(&self.x, h);
        }
    }
    fn overlay_show(
        &mut self,
        layer: LayerRef,
        display: &Display,
        p: PictureRef,
        _window_in: Rect,
        at: Rect,
        start: Start,
        _shadow: bool,
        _above: Option<WindowRef>,
    ) {
        let Some(held) = self.pictures.get(&p.0).map(|p| p.held) else {
            return;
        };
        self.sliding.remove(&layer);
        let px = |r: Rect| self.scale.rect_pixels(r);
        let area = px(display.frame);
        if !self.overlays.get(&layer).is_some_and(|o| o.area() == area) {
            // An overlay for another display: the one there was goes, with its colormap.
            if let Some(o) = self.overlays.remove(&layer) {
                o.destroy(&self.x);
            }
            if let Ok(o) = Overlay::new(&self.x, area) {
                self.overlays.insert(layer, o);
            }
        }
        let Some(o) = self.overlays.get_mut(&layer) else {
            return;
        };
        // Over the window or clear there, painted, so it can fade (R9.1); a slide in's, as it was.
        let _ = match start {
            Start::Beyond(edge) => o.show_held(&self.x, &held, px(edge.beyond(at, display.usable))),
            Start::Over => o
                .show_painted(&self.x, &held, px(at), 1.0)
                .or_else(|_| o.show_held(&self.x, &held, px(at))),
            Start::Clear => o.show_painted(&self.x, &held, px(at), 0.0),
        };
    }
    fn overlay_shadow(&mut self, _layer: LayerRef, _on: bool) {}
    fn overlay_slide(
        &mut self,
        layer: LayerRef,
        to: Rect,
        beyond: Option<Edge>,
        direction: Direction,
        duration: Duration,
    ) {
        let Some(from_px) = self
            .overlays
            .get(&layer)
            .and_then(|o| o.picture_at(&self.x))
        else {
            return;
        };
        // Where it goes, worked out in points as the core's are; slid in pixels.
        let from = self.scale.rect_points(from_px);
        let area = self
            .displays()
            .into_iter()
            .find(|d| d.frame.intersects(from))
            .map(|d| d.usable)
            .unwrap_or_else(|| self.area());
        let end = match (direction, beyond) {
            (Direction::Out, Some(edge)) => edge.beyond(from, area),
            _ => to,
        };
        let end = self.scale.rect_pixels(end);
        self.slide_overlay(layer, from_px, end, direction, duration);
    }
    fn overlay_fade(&mut self, layer: LayerRef, direction: Direction, duration: Duration) {
        let Some(overlay) = self.overlays.get(&layer) else {
            return;
        };
        // From the alpha it has: a fade started over one running flips it (R4.6).
        let from = overlay.alpha().unwrap_or(direction.reversed().target());
        let Some(d) = SlideDuration::new(duration) else {
            let _ = overlay.set_alpha(&self.x, direction.target());
            self.sliding.remove(&layer);
            return;
        };
        let start = Instant::now();
        self.sliding.insert(
            layer,
            Sliding {
                slide: Slide::new(direction, Duration::ZERO, d),
                start,
                motion: Motion::Fade(from),
                next: start,
            },
        );
        self.step_slides();
    }
    fn overlay_hide(&mut self, layer: LayerRef) {
        self.sliding.remove(&layer);
        if let Some(o) = self.overlays.get_mut(&layer) {
            let _ = o.hide(&self.x);
        }
    }

    fn place_hud_window(&mut self, spot: Rect, flush: bool) {
        if self.hud_window.is_none() {
            self.hud_window = HudWindow::new(&self.x, spot, flush, self.scale).ok();
        }
        if let Some(h) = self.hud_window.as_mut() {
            h.place(spot, flush, self.scale);
            if !self.mode_open {
                let _ = h.idle(&self.x);
            }
        }
    }
    fn open_mode(&mut self, sectors: Vec<SectorView>) {
        self.hints = sectors.iter().map(|s| (s.id, s.hint.clone())).collect();
        let mut views = Vec::with_capacity(sectors.len());
        for s in &sectors {
            // Kept by its app's class too, for the rolodex once its window has gone (R10.7); a
            // launcher's, or one whose window has gone, by its app as kept, as on macOS (R2.4).
            let icon = self.icon_for(s.app, s.bundle.as_deref());
            views.push(hudwindow::SectorView {
                id: s.id,
                sector: s.sector,
                icon,
            });
        }
        self.mode = views;
        self.mode_open = true;
        self.hovered = None;
        let Some(h) = self.hud_window.as_mut() else {
            return;
        };
        let _ = h.open(&self.x, &self.mode, None);
        let w = h.window();
        self.mode_input(w);
        self.grab_keyboard(w);
    }
    fn close_mode(&mut self) {
        self.mode_open = false;
        self.hovered = None;
        self.hide_label();
        self.keyboard_back();
        if let Some(h) = self.hud_window.as_mut() {
            let _ = h.idle(&self.x);
            let w = h.window();
            // The tab takes its clicks again, all of it.
            use x11rb::protocol::shape::{self, ConnectionExt as _};
            let _ = self
                .x
                .conn
                .shape_mask(shape::SO::SET, shape::SK::INPUT, w, 0, 0, x11rb::NONE);
            let _ = self.x.conn.flush();
        }
    }
    fn hud_window_has_keyboard(&self) -> bool {
        self.mode_open || self.picker.is_some()
    }
    fn open_picker(&mut self, view: PickerView) {
        self.close_picker();
        let Some(canvas) = views::picker(
            &mut self.fonts,
            view.current,
            &view.used,
            None,
            0.0,
            self.scale,
        ) else {
            return;
        };
        let side = canvas.size().0;
        let frame = canvas.frame_at((view.center.0 - side / 2.0, view.center.1 - side / 2.0));
        if let Ok(p) = Panel::new(&self.x, frame, true) {
            let _ = p.show(&self.x, &canvas);
            self.grab_keyboard(p.window);
            self.picker = Some((p, view.center));
            self.picker_view = Some(view);
            self.picker_hovered = None;
            self.picker_since = Instant::now();
            after(PULSE_FRAME, Due::Pulse);
        }
    }
    fn close_picker(&mut self) {
        self.picker_view = None;
        if let Some((p, _)) = self.picker.take() {
            p.destroy(&self.x);
            self.keyboard_back();
        }
    }
    fn open_rolodex(&mut self, view: RolodexView) {
        self.close_rolodex();
        let stage = hudkata_core::rolodex::Stage::on(view.display.frame);
        let scaler = crate::picture::Scaler::new(&self.x);
        if let Err(e) = &scaler {
            eprintln!("HudKata: the rolodex's pictures read whole: {e}");
        }
        let mut cards = Vec::with_capacity(view.cards.len());
        for c in &view.cards {
            let held = c
                .picture
                .and_then(|(p, _)| self.pictures.get(&p.0).map(|p| p.held));
            let look = held.and_then(|h| {
                let rect = stage.fitted(Some((h.size.0 as f64, h.size.1 as f64)));
                // In front, a pixel a point at the desktop's scale (R6.6).
                let px = self.scale.rect_pixels(rect);
                let to = (px.w.round().max(1.0) as u16, px.h.round().max(1.0) as u16);
                // Made the card's size on the X server, smoothed, so only that crosses; without
                // XRender, read whole and made smaller here.
                let small = scaler
                    .as_ref()
                    .ok()
                    .and_then(|s| s.scale(&self.x, h.pixmap, h.visual, h.size, to).ok());
                let (pixels, size) = match small {
                    Some(p) => (p.pixels, p.size),
                    None => {
                        let image = self
                            .x
                            .conn
                            .get_image(
                                x11rb::protocol::xproto::ImageFormat::Z_PIXMAP,
                                h.pixmap,
                                0,
                                0,
                                h.size.0,
                                h.size.1,
                                !0,
                            )
                            .ok()?
                            .reply()
                            .ok()?;
                        (image.data, h.size)
                    }
                };
                rolodex::picture_look(&pixels, size, h.depth != 32, px).map(|l| (l, rect))
            });
            let full = stage.fitted(None);
            let look = look.or_else(|| {
                let icon = self.icon_for(c.app, c.bundle.as_deref());
                rolodex::icon_look(c.id, icon.as_ref(), full, self.scale).map(|l| (l, full))
            });
            // A card for every one of the core's, in its order, a plain one if need be.
            cards.push(Card::new(c.id, look, full, c.pinned));
        }
        match RolodexUi::open(
            &self.x,
            &mut self.fonts,
            view.display.frame,
            cards,
            view.selected,
            self.scale,
        ) {
            Ok(r) => {
                self.grab_keyboard(r.windows().0);
                self.rolodex = Some(r);
            }
            Err(e) => {
                // The core's rolodex closes too: it never waits on one that isn't there.
                eprintln!("HudKata: no rolodex: {e}");
                post(Event::RolodexResigned);
            }
        }
    }
    fn roll_rolodex(&mut self, by: i32, animated: bool) {
        if let Some(r) = self.rolodex.as_mut() {
            r.roll(by, animated);
            let _ = r.show(&self.x, &mut self.fonts);
            if animated && self.roll_frames.start() {
                after(FRAME, Due::Roll);
            }
        }
    }
    fn close_rolodex(&mut self) {
        if let Some(r) = self.rolodex.take() {
            r.close(&self.x);
            self.keyboard_back();
        }
    }
    fn show_frame(&mut self, view: FrameView) {
        let Some((area, canvas)) = views::frame(
            &mut self.fonts,
            view.window,
            view.edge,
            view.id,
            view.pinned,
            self.scale,
        ) else {
            return;
        };
        let f = framing::frame(view.window, view.edge);
        // Its strips and tab from its own top left, in its pixels.
        let s = self.scale;
        let local = |r: Rect| {
            Rect::new(
                s.pixels(r.x - area.x),
                s.pixels(r.y - area.y),
                s.pixels(r.w),
                s.pixels(r.h),
            )
        };
        let area = canvas.frame_at((area.x, area.y));
        let mut takes: Vec<Rect> = f.strips.iter().map(|r| local(*r)).collect();
        takes.push(local(f.tab));
        // The panel it has, moved and drawn again: a tab being dragged keeps the pointer, which the
        // press gave to that window.
        if let Some(p) = self.frames.get_mut(&view.id) {
            let _ = p.place(&self.x, area);
            let _ = p.take_clicks_in(&self.x, &takes);
            let _ = p.show(&self.x, &canvas);
            return;
        }
        if let Ok(p) = Panel::new(&self.x, area, true) {
            let _ = p.take_clicks_in(&self.x, &takes);
            let _ = p.show(&self.x, &canvas);
            self.frames.insert(view.id, p);
        }
    }
    fn hide_frame(&mut self, id: HudId) {
        if let Some(p) = self.frames.remove(&id) {
            p.destroy(&self.x);
        }
    }
    fn notice(&mut self, text: &str, at: Rect) {
        if let Some(n) = self.notice.take() {
            n.destroy(&self.x);
        }
        let Some(canvas) = views::notice(&mut self.fonts, text, self.scale) else {
            return;
        };
        let (w, h) = canvas.size();
        let frame = canvas.frame_at((at.x + (at.w - w) / 2.0, at.y + (at.h - h) / 2.0));
        if let Ok(p) = Panel::new(&self.x, frame, false) {
            let _ = p.show(&self.x, &canvas);
            self.notice = Some(p);
            after(Duration::from_millis(2500), Due::HideNotice);
        }
    }
    fn menu(&mut self, entries: Vec<MenuEntry>) {
        self.close_menu();
        let Some((canvas, rows)) = views::menu(&mut self.fonts, &entries, None, self.scale) else {
            return;
        };
        let (w, h) = canvas.size();
        let at = self.mouse_at();
        // At the mouse, kept inside the usable part (the panels left out) of the display under it.
        let area = menu_area(&self.displays(), at).unwrap_or_else(|| self.area());
        let x = at.0.min(area.x + area.w - w - 2.0).max(area.x + 2.0);
        let y = at.1.min(area.y + area.h - h - 2.0).max(area.y + 2.0);
        let Ok(panel) = Panel::new(&self.x, canvas.frame_at((x, y)), true) else {
            return;
        };
        let _ = panel.show(&self.x, &canvas);
        // The pointer and the keyboard, for its clicks and keys; while another client holds either,
        // tried again a moment later, and if it still can't have them, no menu: one that can't be
        // closed by a click elsewhere or Esc would be stuck open.
        if !self.take_input(panel.window) {
            panel.destroy(&self.x);
            eprintln!("HudKata: no menu: the pointer or keyboard is held elsewhere");
            return;
        }
        self.menu = Some(Menu {
            panel,
            frame: Rect::new(x, y, w, h),
            entries,
            rows,
            lit: None,
            opened_at: at,
            pressed: false,
        });
    }
    fn status_menu(&mut self, entries: Vec<MenuEntry>) {
        if let Some(t) = &self.tray {
            t.set_menu(entries);
        }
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
        // The one it opened, still running: its window to the front, as a pager would ask.
        if let Some(child) = self.settings.as_mut()
            && matches!(child.try_wait(), Ok(None))
        {
            let pid = child.id();
            if let Some(w) = self
                .x
                .clients()
                .into_iter()
                .find(|w| self.x.pid(*w) == Some(pid))
            {
                let _ = self.x.activate(w);
                let _ = self.x.conn.flush();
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
        use x11rb::protocol::xproto::ModMask;
        // Taken with any modifiers held, so an app never gets it while it is the prefix.
        if let Some((_, code)) = self.solo.take() {
            let _ = self.x.conn.ungrab_key(code, self.x.root, ModMask::ANY);
        }
        let code =
            key.and_then(|k| Some((k, crate::keys::code_of(&self.x, crate::keys::solo_sym(k))?)));
        if let Some((key, code)) = code {
            let taken = self
                .x
                .conn
                .grab_key(
                    false,
                    self.x.root,
                    ModMask::ANY,
                    code,
                    GrabMode::ASYNC,
                    GrabMode::ASYNC,
                )
                .ok()
                .and_then(|c| c.check().ok());
            if taken.is_some() {
                self.solo = Some((key, code));
            }
        }
        let _ = self.x.conn.flush();
    }
    fn quit(&mut self) {
        self.quit = true;
    }
}

/// Where `a` and `b` overlap, if they do.
fn overlap(a: Rect, b: Rect) -> Option<Rect> {
    let (x0, y0) = (a.x.max(b.x), a.y.max(b.y));
    let (x1, y1) = ((a.x + a.w).min(b.x + b.w), (a.y + a.h).min(b.y + b.h));
    (x1 > x0 && y1 > y0).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R9.1, R4.6: a fade's alpha runs from the one it had toward whole in and clear out, so a fade
    /// reversed part way goes on from where it was, never jumping.
    #[test]
    fn a_fade_goes_on_from_the_alpha_it_had() {
        assert_eq!(faded(0.0, Direction::In, 0.0), 0.0);
        assert_eq!(faded(0.0, Direction::In, 1.0), 1.0);
        assert_eq!(faded(1.0, Direction::Out, 1.0), 1.0);
        assert_eq!(faded(1.0, Direction::Out, 0.0), 0.0);
        // Reversed at 0.4 on its way in: out from 0.4, to clear.
        assert_eq!(faded(0.4, Direction::Out, 1.0), 0.4);
        assert_eq!(faded(0.4, Direction::Out, 0.0), 0.0);
        // Reversed at 0.4 on its way out: in from 0.4, to whole.
        assert_eq!(faded(0.4, Direction::In, 0.0), 0.4);
        assert_eq!(faded(0.4, Direction::In, 1.0), 1.0);
    }

    /// R2.4: asked for a window, an app shows its minimized one; a copy HudKata started that shows
    /// none yet isn't started again; else its entry runs again.
    #[test]
    fn asking_for_a_window_never_starts_a_started_copy_again() {
        assert_eq!(ask(&[(7, false), (8, true)], &[], false), Ask::Show(8));
        assert_eq!(ask(&[(8, true)], &[], true), Ask::Show(8));
        assert_eq!(ask(&[], &[], true), Ask::Wait, "started, no window yet");
        assert_eq!(
            ask(&[(7, false)], &[], true),
            Ask::Run,
            "started, a window shown"
        );
        assert_eq!(ask(&[], &[], false), Ask::Run);
        assert_eq!(ask(&[(7, false)], &[], false), Ask::Run);
    }

    /// R2.4: asking for a window never shows another HUD's minimized window.
    #[test]
    fn asking_for_a_window_never_shows_a_huds() {
        assert_eq!(ask(&[(7, true)], &[7], false), Ask::Run);
        assert_eq!(ask(&[(7, true), (8, true)], &[7], false), Ask::Show(8));
        assert_eq!(ask(&[(7, true)], &[7], true), Ask::Run, "it has a window");
    }

    /// R2.3, R2.7: a process's start is counted from the boot, in its own ticks, never from the boot's
    /// time of day, which moves as the clock is stepped: this process started before now, since the
    /// boot, and this boot has an id.
    #[test]
    fn a_start_is_counted_from_the_boot() {
        let line = "4242 (a (b) c) S 1 4242 4242 0 -1 4194304 0 0 0 0 0 0 0 0 20 0 1 0 123456 0 0";
        assert_eq!(start_of(line), Some(1234.56));
        assert_eq!(start_of("4242 (short) S 1"), None);
        let up: f64 = std::fs::read_to_string("/proc/uptime")
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        let mine = read_proc_start(std::process::id() as Pid).unwrap();
        assert!(
            mine > 0.0 && mine <= up + 0.01,
            "{mine} since the boot, up {up}"
        );
        assert!(!read_boot_id().is_empty());
    }
}
