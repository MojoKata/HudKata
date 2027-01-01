//! Withdrawing a window (A4.1, R5.2): where the window manager keeps a parked window in view, more
//! of it than the HUD window covers (Muffin, Marco, Openbox), HudKata takes it out of sight as its
//! own app would (ICCCM 4.1.4): unmapped, with a synthetic `UnmapNotify` to the root, so the window
//! manager lets it go. Every window manager measured did within about 50 ms.
//!
//! What the window manager forgets, and what bringing the window back needs, is written on the
//! window as it's withdrawn, so a HudKata that dies leaves it right:
//!
//! - its states and workspace (`_NET_WM_STATE`, `_NET_WM_DESKTOP`), which every window manager
//!   takes off a window it lets go, and reads again as it maps one (EWMH);
//! - its place, in its size hints (`WM_NORMAL_HINTS`), as the user's (`USPosition`), which ICCCM
//!   has a window manager keep, in the terms of the window's own gravity (ICCCM 4.1.2.3), so its
//!   frame lands where it showed: Qt's windows (static gravity) put their client at the point, GTK's
//!   and the browsers' (north-west) their frame's corner;
//! - a mark (`_HUDKATA_WITHDRAWN`, [`Mark`]): its frame's extents as it showed, and its app's own
//!   size hints, which are put back once it's mapped again ([`put_back`]).
//!
//! The window is also put in HudKata's save-set (`ChangeSaveSet`): should HudKata's connection
//! close, even by SIGKILL, the X server maps the window again by itself, and its window manager
//! puts it where HudKata set; a later start finds it by its mark (R2.7).
//!
//! Each step is a call of its own ([`Withdrawing`], [`start_map_back`]), so the driver reads X's
//! events while it waits on one; [`withdraw`] and [`map_back`] do them all, for the tests.

use std::time::{Duration, Instant};

use hudkata_core::geometry::Rect;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ConfigureWindowAux, ConnectionExt as _, EventMask, MapState, PropMode, SetMode,
    UNMAP_NOTIFY_EVENT, UnmapNotifyEvent, Window,
};
use x11rb::wrapper::ConnectionExt as _;

use crate::x::{Error, X};

/// How long the window manager is given to let a window go, and to manage one mapped again: far
/// past the 50 ms each took in CI.
pub const LET_GO: Duration = Duration::from_secs(2);

/// `WM_SIZE_HINTS`' flags (ICCCM 4.1.2.3): the user set its place; its gravity is given.
const US_POSITION: u32 = 1;
const P_WIN_GRAVITY: u32 = 1 << 9;
/// `WM_SIZE_HINTS`' length, in 32-bit values, and where its gravity is.
const HINTS: usize = 18;
const GRAVITY_AT: usize = 17;

/// The window gravities (X's `WINGRAVITY`): north-west, ICCCM's default, and static.
pub const NORTH_WEST: u32 = 1;
/// The static gravity: the client stays where it is, its frame round it.
pub const STATIC: u32 = 10;

/// A window's gravity, from its size hints (`win_gravity`, when `PWinGravity` says it's given): any
/// of north-west (1) to south-east (9), or static (10); none given, or one that isn't, north-west.
pub fn gravity(hints: Option<&[u32]>) -> u32 {
    hints
        .filter(|h| h.first().is_some_and(|f| f & P_WIN_GRAVITY != 0))
        .and_then(|h| h.get(GRAVITY_AT).copied())
        .filter(|g| (1..=STATIC).contains(g))
        .unwrap_or(NORTH_WEST)
}

/// Where a gravity's reference point is along each side, in halves of the side (0, 1 or 2): across,
/// then down. None, static, which has none.
fn halves(gravity: u32) -> Option<(i32, i32)> {
    let g = gravity.clamp(1, STATIC) as i32;
    (g != STATIC as i32).then(|| ((g - 1) % 3, (g - 1) / 3))
}

/// Where a withdrawn window's client goes (its outer border's top left, as X places a window), for
/// its window manager to put its frame's top left at `frame`, by ICCCM 4.1.2.3: the frame's
/// reference point, by `gravity`, where the client's is; static, the client's inside where the
/// frame holds it. `extents` are the frame's decorations round the client (left, right, top,
/// bottom), and `border` the client's own border's width, in pixels. A center's half is rounded
/// as integers are, toward zero, as in [`frame_at`].
pub fn client_at(frame: (i32, i32), extents: [u32; 4], border: u32, gravity: u32) -> (i32, i32) {
    let [l, r, t, b] = extents.map(|e| e as i32);
    let bw = border as i32;
    match halves(gravity) {
        None => (frame.0 + l - bw, frame.1 + t - bw),
        Some((ax, ay)) => {
            let (dw, dh) = (l + r - 2 * bw, t + b - 2 * bw);
            (frame.0 + ax * dw / 2, frame.1 + ay * dh / 2)
        }
    }
}

/// Where a window manager puts the frame of a client at `client` (ICCCM 4.1.2.3), its top left: the
/// other way from [`client_at`], as the tests check it.
pub fn frame_at(client: (i32, i32), extents: [u32; 4], border: u32, gravity: u32) -> (i32, i32) {
    let [l, r, t, b] = extents.map(|e| e as i32);
    let bw = border as i32;
    match halves(gravity) {
        None => (client.0 - l + bw, client.1 - t + bw),
        Some((ax, ay)) => {
            let (dw, dh) = (l + r - 2 * bw, t + b - 2 * bw);
            (client.0 - ax * dw / 2, client.1 - ay * dh / 2)
        }
    }
}

/// The size hints a withdrawn window carries: its app's own (none, all zero), saying the user put it
/// at `at` (`USPosition`, and the place in the old fields that some window managers read), its
/// gravity and the rest as its app had them.
pub fn placed(hints: Option<&[u32]>, at: (i32, i32)) -> Vec<u32> {
    let mut h = hints.map(<[u32]>::to_vec).unwrap_or_default();
    h.resize(HINTS.max(h.len()), 0);
    h[0] |= US_POSITION;
    h[1] = at.0 as u32;
    h[2] = at.1 as u32;
    h
}

/// What a withdrawn window carries for HudKata (`_HUDKATA_WITHDRAWN`), so that any HudKata, this one
/// or a later one, can map it back as it showed and put back what it changed: its frame's extents as
/// it showed, and its app's own size hints (none, it had none).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    /// The frame's decorations round the client as it showed: left, right, top, bottom, in pixels.
    pub extents: [u32; 4],
    /// Its app's own `WM_NORMAL_HINTS`; none, it had none.
    pub hints: Option<Vec<u32>>,
}

impl Mark {
    /// Its version, first in the property, so a later HudKata knows what it reads.
    const VERSION: u32 = 1;

    /// As the property holds it: its version, the four extents, whether the app had size hints,
    /// then those.
    pub fn encode(&self) -> Vec<u32> {
        let mut v = vec![Self::VERSION];
        v.extend(self.extents);
        v.push(u32::from(self.hints.is_some()));
        v.extend(self.hints.iter().flatten());
        v
    }

    /// The mark a property holds; none, it holds none this HudKata reads.
    pub fn decode(v: &[u32]) -> Option<Self> {
        let (&version, rest) = v.split_first()?;
        if version != Self::VERSION || rest.len() < 5 {
            return None;
        }
        let extents = [rest[0], rest[1], rest[2], rest[3]];
        let hints = match rest[4] {
            0 => None,
            1 => Some(rest[5..].to_vec()),
            _ => return None,
        };
        Some(Self { extents, hints })
    }
}

/// `w`'s property `prop`, of 32-bit values, whatever its type; none, it has none.
fn values32(x: &X, w: Window, prop: u32) -> Option<Vec<u32>> {
    x.conn
        .get_property(false, w, prop, AtomEnum::ANY, 0, 1024)
        .ok()?
        .reply()
        .ok()
        .filter(|r| r.type_ != x11rb::NONE && r.format == 32)
        .and_then(|r| r.value32().map(Iterator::collect))
}

/// `w`'s size hints (`WM_NORMAL_HINTS`), as its app set them; none, it set none.
pub fn size_hints(x: &X, w: Window) -> Option<Vec<u32>> {
    values32(x, w, AtomEnum::WM_NORMAL_HINTS.into())
}

/// `w`'s size hints set to `hints`; none, taken off.
fn set_hints(x: &X, w: Window, hints: Option<&[u32]>) -> Result<(), Error> {
    match hints {
        Some(h) => x.conn.change_property32(
            PropMode::REPLACE,
            w,
            AtomEnum::WM_NORMAL_HINTS,
            AtomEnum::WM_SIZE_HINTS,
            h,
        )?,
        None => x
            .conn
            .delete_property(w, AtomEnum::WM_NORMAL_HINTS.into())?,
    };
    Ok(())
}

/// The mark on `w`, if HudKata withdrew it and hasn't put it back yet.
pub fn mark_of(x: &X, w: Window) -> Option<Mark> {
    values32(x, w, x.atoms._HUDKATA_WITHDRAWN).and_then(|v| Mark::decode(&v))
}

/// `w`'s map state; none, it has gone.
pub fn map_state(x: &X, w: Window) -> Option<MapState> {
    Some(
        x.conn
            .get_window_attributes(w)
            .ok()?
            .reply()
            .ok()?
            .map_state,
    )
}

/// Whether `w` is withdrawn by a HudKata, this one or one before it: unmapped, let go by the window
/// manager, and marked.
pub fn is_withdrawn(x: &X, w: Window) -> bool {
    !x.clients().contains(&w)
        && map_state(x, w) == Some(MapState::UNMAPPED)
        && mark_of(x, w).is_some()
}

/// Whether the window manager manages `w`: in its client list, and showing.
pub fn managed(x: &X, w: Window) -> bool {
    x.clients().contains(&w) && x.viewable(w)
}

/// Waits until every request so far has reached the X server.
fn sync(x: &X) -> Result<(), Error> {
    x.conn.get_input_focus()?.reply()?;
    Ok(())
}

/// Places withdrawn `c` for its frame to land at `frame` (pixels) as it's mapped: its client where
/// its gravity puts it ([`client_at`]), its size the frame's less its decorations, and its size
/// hints saying the user put it there.
fn place(x: &X, c: Window, frame: Rect, mark: &Mark) -> Result<(), Error> {
    let g = x.conn.get_geometry(c)?.reply()?;
    let border = u32::from(g.border_width);
    let corner = (frame.x.round() as i32, frame.y.round() as i32);
    let at = client_at(corner, mark.extents, border, gravity(mark.hints.as_deref()));
    let [l, r, t, b] = mark.extents.map(f64::from);
    let width = (frame.w.round() - l - r).max(1.0) as u32;
    let height = (frame.h.round() - t - b).max(1.0) as u32;
    x.conn.configure_window(
        c,
        &ConfigureWindowAux::new()
            .x(at.0)
            .y(at.1)
            .width(width)
            .height(height),
    )?;
    set_hints(x, c, Some(&placed(mark.hints.as_deref(), at)))?;
    Ok(())
}

/// A window being withdrawn: unmapped, its mark on it and in HudKata's save-set, the window
/// manager yet to let it go ([`Withdrawing::let_go`]) and what it forgets yet to be written back
/// ([`Withdrawing::finish`]).
pub struct Withdrawing {
    client: Window,
    mark: Mark,
    states: Vec<u32>,
    desktop: Option<u32>,
    /// Whether the X server took it into HudKata's save-set.
    pub saved: bool,
    since: Instant,
}

/// Starts withdrawing client `c`: what the window manager forgets read, the mark written, the
/// window put in HudKata's save-set, then unmapped, as its app would (ICCCM 4.1.4).
pub fn start(x: &X, c: Window) -> Result<Withdrawing, Error> {
    let a = &x.atoms;
    // Marked already (its app mapped it again while it was withdrawn, R5.2), the hints it has are
    // HudKata's: its app's are the mark's.
    let mark = Mark {
        extents: x.extents(c),
        hints: match mark_of(x, c) {
            Some(m) => m.hints,
            None => size_hints(x, c),
        },
    };
    // Hidden is the window manager's to say, never a client's (EWMH).
    let states: Vec<u32> = x
        .states(c)
        .into_iter()
        .filter(|s| *s != a._NET_WM_STATE_HIDDEN)
        .collect();
    let desktop = values32(x, c, a._NET_WM_DESKTOP).and_then(|v| v.first().copied());
    x.conn.change_property32(
        PropMode::REPLACE,
        c,
        a._HUDKATA_WITHDRAWN,
        AtomEnum::CARDINAL,
        &mark.encode(),
    )?;
    let saved = x.conn.change_save_set(SetMode::INSERT, c)?.check().is_ok();
    let since = Instant::now();
    x.conn.unmap_window(c)?;
    let event = UnmapNotifyEvent {
        response_type: UNMAP_NOTIFY_EVENT,
        sequence: 0,
        event: x.root,
        window: c,
        from_configure: false,
    };
    x.conn.send_event(
        false,
        x.root,
        EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
        event,
    )?;
    x.conn.flush()?;
    Ok(Withdrawing {
        client: c,
        mark,
        states,
        desktop,
        saved,
        since,
    })
}

impl Withdrawing {
    /// Whether the window manager has let it go: it's left the client list.
    pub fn let_go(&self, x: &X) -> bool {
        !x.clients().contains(&self.client)
    }

    /// How long since it was unmapped.
    pub fn elapsed(&self) -> Duration {
        self.since.elapsed()
    }

    /// Done: what the window manager forgot written back on it, its states and workspace, and its
    /// place set for its frame to land at `shown` (pixels) as it's mapped again, by HudKata or by
    /// the X server.
    pub fn finish(self, x: &X, shown: Rect) -> Result<Mark, Error> {
        let a = &x.atoms;
        let c = self.client;
        x.conn.change_property32(
            PropMode::REPLACE,
            c,
            a._NET_WM_STATE,
            AtomEnum::ATOM,
            &self.states,
        )?;
        if let Some(d) = self.desktop {
            x.conn.change_property32(
                PropMode::REPLACE,
                c,
                a._NET_WM_DESKTOP,
                AtomEnum::CARDINAL,
                &[d],
            )?;
        }
        place(x, c, shown, &self.mark)?;
        // The window manager reparents a window it lets go to the root, which puts it on top of
        // every window there, HudKata's own too: unmapped, it's put back at the bottom, below them
        // as it was inside its frame, so a window manager stacking a window above the topmost it
        // knows (Marco) never puts one over HudKata's for it.
        x.conn.configure_window(
            c,
            &ConfigureWindowAux::new().stack_mode(x11rb::protocol::xproto::StackMode::BELOW),
        )?;
        sync(x)?;
        Ok(self.mark)
    }
}

/// What withdrawing `c` changed, put back once it's mapped again: its app's own size hints, the mark
/// taken off, and the window out of HudKata's save-set.
pub fn put_back(x: &X, c: Window, mark: &Mark) -> Result<(), Error> {
    set_hints(x, c, mark.hints.as_deref())?;
    x.conn.delete_property(c, x.atoms._HUDKATA_WITHDRAWN)?;
    // Not in this HudKata's save-set (a HudKata before it withdrew it), the X server says so as an
    // error event, which nothing waits on.
    x.conn.change_save_set(SetMode::DELETE, c)?;
    x.conn.flush()?;
    Ok(())
}

/// `c`'s user time (`_NET_WM_USER_TIME`) stamped `time`, the X server's now ([`Clock`]), on its
/// user-time window if it names one (`_NET_WM_USER_TIME_WINDOW`, as Qt's do), per EWMH: a window
/// manager of Mutter's family (Muffin) denies the focus to a window mapped with a user time older
/// than the last input it saw, and places one so denied out of the focused window's way, over its
/// `USPosition`; now, it's never older.
pub fn stamp_user_time(x: &X, c: Window, time: u32) -> Result<(), Error> {
    let a = &x.atoms;
    let on = values32(x, c, a._NET_WM_USER_TIME_WINDOW)
        .and_then(|v| v.first().copied())
        .filter(|w| *w != 0)
        .unwrap_or(c);
    x.conn.change_property32(
        PropMode::REPLACE,
        on,
        a._NET_WM_USER_TIME,
        AtomEnum::CARDINAL,
        &[time],
    )?;
    Ok(())
}

/// How a window starts back from being withdrawn ([`start_map_back`]).
#[derive(Debug, PartialEq, Eq)]
pub enum Back {
    /// Mapped now, by HudKata: to wait for, then [`put_back`].
    Mapped(Mark),
    /// Mapped already, by the X server as a HudKata died, or by its app: [`put_back`] once it's
    /// managed.
    Already(Mark),
    /// Not withdrawn: it carries no mark.
    NotWithdrawn,
}

/// Starts mapping `c` back, its frame to land at `frame` (pixels), if it's withdrawn and unmapped.
/// Its user time stamped `time` first ([`stamp_user_time`]), the X server's now ([`Clock`]), so a
/// window manager of Mutter's family doesn't deny it the focus and place it out of the focused
/// window's way, over its `USPosition`.
pub fn start_map_back(x: &X, c: Window, frame: Rect, time: Option<u32>) -> Result<Back, Error> {
    let Some(mark) = mark_of(x, c) else {
        return Ok(Back::NotWithdrawn);
    };
    if x.clients().contains(&c) || map_state(x, c) != Some(MapState::UNMAPPED) {
        return Ok(Back::Already(mark));
    }
    if let Some(t) = time {
        stamp_user_time(x, c, t)?;
    }
    place(x, c, frame, &mark)?;
    x.conn.map_window(c)?;
    x.conn.flush()?;
    Ok(Back::Mapped(mark))
}

/// How long a window mapped back is held at its frame at most ([`Holding`]), and how many times it's
/// asked there again; how many polls alike, [`HOLD_POLL`] apart, make it still there.
pub const HOLD: Duration = Duration::from_secs(3);
/// How often a window held at its frame is looked at.
pub const HOLD_POLL: Duration = Duration::from_millis(20);
const HOLD_ASKS: u32 = 4;
const HOLD_STILL: u32 = 6;

/// What one look at a window being held at its frame found ([`Holding::poll`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hold {
    /// Still there, six looks alike: held.
    Held,
    /// Not yet: moving, or just asked there again (where it was, if it was).
    Going(Option<Rect>),
    /// Asked there again as often as it may be, and elsewhere still: given up.
    GaveUp,
}

/// What holding a window at its frame does on one look ([`hold_step`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// There, and still there long enough: held.
    Held,
    /// Not yet: there but not long, or elsewhere but still moving.
    Wait,
    /// Elsewhere, stopped there: asked to its frame again.
    Ask,
    /// Elsewhere, asked again as often as it may be.
    GiveUp,
}

/// One look at a window held at `frame`, at `now`, the same `alike` looks in a row before this one,
/// asked back from `asked_from` so far: held once there [`HOLD_STILL`] looks alike; asked back once
/// elsewhere and stopped (three looks alike), [`HOLD_ASKS`] times at most; given up at once where
/// the window manager has put it back to the same place after the last two asks, a constraint of
/// its own (a work area a panel shrank, a window maximized), not a placement to undo.
pub fn hold_step(frame: Rect, now: Rect, alike: u32, asked_from: &[Rect]) -> Step {
    if near(now, frame) {
        return if alike + 1 >= HOLD_STILL {
            Step::Held
        } else {
            Step::Wait
        };
    }
    let kept_there = asked_from.len() >= 2
        && asked_from[asked_from.len() - 2..]
            .iter()
            .all(|r| near(*r, now));
    if alike < 2 {
        Step::Wait
    } else if kept_there || asked_from.len() as u32 >= HOLD_ASKS {
        Step::GiveUp
    } else {
        Step::Ask
    }
}

/// A window mapped back, held at the frame it showed (A4.1): whatever the window manager does as it
/// maps it (Muffin places one its own way, over its `USPosition`), it ends there. Looked at every
/// [`HOLD_POLL`]; where it has stopped somewhere else, asked there again, by its frame's top left as
/// a pager asks, and its size, at most [`HOLD_ASKS`] times; held once it has been there six looks
/// alike. Only within mapping back, before its HUD counts as shown, so it never fights a user.
#[derive(Debug)]
pub struct Holding {
    frame: Rect,
    last: Option<Rect>,
    alike: u32,
    /// Where it was each time it was asked there again.
    pub asked_from: Vec<Rect>,
}

impl Holding {
    /// Holding a window at `frame` (pixels).
    pub fn new(frame: Rect) -> Self {
        Self {
            frame,
            last: None,
            alike: 0,
            asked_from: Vec::new(),
        }
    }

    /// One look at client `c`.
    pub fn poll(&mut self, x: &X, c: Window) -> Hold {
        let now = x.frame(c);
        self.alike = if now.is_some() && now == self.last {
            self.alike + 1
        } else {
            0
        };
        self.last = now;
        let Some(f) = now else {
            return Hold::Going(None);
        };
        match hold_step(self.frame, f, self.alike, &self.asked_from) {
            Step::Held => return Hold::Held,
            Step::Wait => return Hold::Going(None),
            Step::GiveUp => return Hold::GaveUp,
            Step::Ask => {}
        }
        self.asked_from.push(f);
        self.alike = 0;
        let (px, py) = (self.frame.x.round() as i32, self.frame.y.round() as i32);
        let _ = x.move_to(c, px, py);
        if (f.w - self.frame.w).abs() > 1.0 || (f.h - self.frame.h).abs() > 1.0 {
            let _ = x.resize(c, self.frame.w.round() as u32, self.frame.h.round() as u32);
        }
        Hold::Going(Some(f))
    }
}

/// The X server's time now, read on a connection of its own, so no other's events are taken: a
/// zero-length change of a property of a window of its own, whose `PropertyNotify` carries the
/// server's time. Never older than any input the window manager has seen, as the latest event
/// HudKata saw may be.
pub struct Clock {
    conn: x11rb::rust_connection::RustConnection,
    window: Window,
    atom: u32,
}

impl Clock {
    /// A clock: its connection, and an unmapped input-only window of its own.
    pub fn new() -> Result<Self, Error> {
        use x11rb::protocol::xproto::{CreateWindowAux, WindowClass};
        let (conn, screen) = x11rb::connect(None)?;
        let root = conn.setup().roots[screen].root;
        let window = conn.generate_id()?;
        conn.create_window(
            0,
            window,
            root,
            -1,
            -1,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE),
        )?;
        let atom = conn.intern_atom(false, b"_HUDKATA_CLOCK")?.reply()?.atom;
        conn.flush()?;
        Ok(Self { conn, window, atom })
    }

    /// The X server's time now; none, not heard within a second.
    pub fn now(&self) -> Option<u32> {
        use x11rb::protocol::Event;
        self.conn
            .change_property(
                PropMode::APPEND,
                self.window,
                self.atom,
                AtomEnum::STRING,
                8,
                0,
                &[],
            )
            .ok()?;
        self.conn.flush().ok()?;
        let end = Instant::now() + Duration::from_secs(1);
        while Instant::now() < end {
            match self.conn.poll_for_event() {
                Ok(Some(Event::PropertyNotify(p))) if p.window == self.window => {
                    return Some(p.time);
                }
                Ok(Some(_)) => {}
                Ok(None) => std::thread::sleep(Duration::from_millis(1)),
                Err(_) => return None,
            }
        }
        None
    }
}

fn until(within: Duration, mut done: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + within;
    loop {
        if done() {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Withdraws client `c`, shown at `shown` (pixels), every step in turn, waiting on each: whether
/// the window manager let it go within [`LET_GO`], and whether it's in HudKata's save-set.
pub fn withdraw(x: &X, c: Window, shown: Rect) -> Result<(bool, bool), Error> {
    let w = start(x, c)?;
    let gone = until(LET_GO, || w.let_go(x));
    let saved = w.saved;
    w.finish(x, shown)?;
    Ok((gone, saved))
}

/// Whether frame `f` is at `want`, to the pixel.
pub fn near(f: Rect, want: Rect) -> bool {
    (f.x - want.x).abs() <= 1.0
        && (f.y - want.y).abs() <= 1.0
        && (f.w - want.w).abs() <= 1.0
        && (f.h - want.h).abs() <= 1.0
}

/// Maps withdrawn `c` back, its frame at `frame` (pixels), every step in turn, waiting on each:
/// whether it's managed now. Not withdrawn, it is left as it is.
pub fn map_back(x: &X, c: Window, frame: Rect) -> Result<bool, Error> {
    map_back_stamped(x, c, frame).map(|m| m.managed)
}

/// What mapping a window back did ([`map_back_stamped`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MappedBack {
    /// Whether it's managed now.
    pub managed: bool,
    /// The user time it was stamped, if it was mapped now.
    pub time: Option<u32>,
    /// Whether it was held at its frame ([`Holding`]); mapped already, true.
    pub held: bool,
    /// Where it was each time it was asked to its frame again.
    pub asked_from: Vec<Rect>,
    /// Its size hints' flags as it was managed: `USPosition` (1) among them, unless its app wrote
    /// its own over HudKata's.
    pub flags_managed: Option<u32>,
}

/// `c`'s size hints' flags now, as a window manager reads them.
pub fn hint_flags(x: &X, c: Window) -> Option<u32> {
    size_hints(x, c).and_then(|h| h.first().copied())
}

/// [`map_back`], its user time stamped the X server's now ([`Clock`]) and, mapped now, held at its
/// frame ([`Holding`]): what it did.
pub fn map_back_stamped(x: &X, c: Window, frame: Rect) -> Result<MappedBack, Error> {
    let time = Clock::new().ok().and_then(|k| k.now());
    let mark = match start_map_back(x, c, frame, time)? {
        Back::NotWithdrawn => {
            return Ok(MappedBack {
                managed: managed(x, c),
                held: true,
                ..MappedBack::default()
            });
        }
        Back::Mapped(mark) => {
            let managed = until(LET_GO, || managed(x, c));
            let flags_managed = hint_flags(x, c);
            let mut holding = Holding::new(frame);
            let end = Instant::now() + HOLD;
            let mut held = false;
            while Instant::now() < end {
                match holding.poll(x, c) {
                    Hold::Held => {
                        held = true;
                        break;
                    }
                    Hold::GaveUp => break,
                    Hold::Going(_) => std::thread::sleep(HOLD_POLL),
                }
            }
            put_back(x, c, &mark)?;
            return Ok(MappedBack {
                managed,
                time,
                held,
                asked_from: holding.asked_from,
                flags_managed,
            });
        }
        Back::Already(mark) => mark,
    };
    let managed = until(LET_GO, || managed(x, c));
    put_back(x, c, &mark)?;
    Ok(MappedBack {
        managed,
        held: true,
        ..MappedBack::default()
    })
}

/// Where `w`'s frame is kept once moved to `to` (pixels): there; or, the window manager keeping it
/// elsewhere, once it has moved and been still a while (KWin moves a window a moment after it's
/// asked); or, kept where it was (Marco keeps a window already on the display there), once it has
/// stayed half a second; waited for 2 s at most.
pub fn kept_at(x: &X, w: Window, to: (i32, i32)) -> Option<Rect> {
    let from = x.frame(w);
    let end = Instant::now() + Duration::from_secs(2);
    let (mut last, mut still) = (None, 0);
    while Instant::now() < end {
        let now = x.frame(w);
        still = if now == last { still + 1 } else { 0 };
        last = now;
        let there = now.is_some_and(|f| {
            (f.x - f64::from(to.0)).abs() <= 1.0 && (f.y - f64::from(to.1)).abs() <= 1.0
        });
        if there || (now != from && still >= 6) || still >= 25 {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    last
}

/// How long the window manager is given to manage HudKata's test window ([`parked_in_view`]).
pub const MANAGE: Duration = Duration::from_secs(5);

/// The test window's share of the usable area, each way: large, but not filling the display (KWin
/// kept an undecorated window the display's size at (0, 0), as a window in full screen, CI Dec 31),
/// and under the four fifths at which Mutter's family maximizes a window as it's mapped.
pub const TEST_SHARE: f64 = 0.75;

/// What HudKata's test window found ([`parked_in_view`]): the answer, and, for the log, the window's
/// size and the frame the window manager kept it at once parked (pixels).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Found {
    /// Whether the window manager keeps a parked window in view, more of it than the HUD window
    /// covers; none, not found.
    pub answer: Option<bool>,
    /// The test window's size.
    pub size: (u16, u16),
    /// Where its frame settled, parked; none, it was never managed, or couldn't be read.
    pub kept: Option<Rect>,
}

/// Whether the window manager keeps a parked window in view, more of it than the HUD window covers
/// (R5.2, the core's `places::shows_past_hud_window`), found with a window of HudKata's own, so no
/// app's window ever shows at the corner. It's three quarters of the usable area of the display the
/// parking corner is on, each way ([`TEST_SHARE`]): large, as a window manager that keeps a share of
/// a window on the display (Openbox, a tenth of each side) keeps the most of the largest; but not
/// filling the display, which KWin takes for a window in full screen and won't park. A normal
/// window, undecorated (`_MOTIF_WM_HINTS`), out of the taskbar and the pager, taking no input or
/// focus, and clear where a compositor runs (a 32-bit visual cleared to nothing, and
/// `_NET_WM_WINDOW_OPACITY` 0; under Openbox, which has none, what it keeps shows a moment, at the
/// corner). It's mapped straight at the parking spot, past the corner, its size hints saying the
/// user put it there (`USPosition`, in its gravity's terms), never in view first; waited for until
/// managed ([`MANAGE`]); moved there again as a HUD's window is parked; waited for until its frame
/// settles there or where the window manager keeps it; measured; and destroyed.
pub fn parked_in_view(x: &X, scale: crate::scale::Scale) -> Found {
    use x11rb::protocol::shape::{self, ConnectionExt as _};
    use x11rb::protocol::xproto::{ClipOrdering, ColormapAlloc, CreateWindowAux, WindowClass};
    let displays = crate::driver::displays(x, scale);
    let corner = hudkata_core::places::parking_corner(&displays);
    let at = (
        scale.pixels(corner.0).round() as i32,
        scale.pixels(corner.1).round() as i32,
    );
    // The corner's display's usable area, in pixels.
    let usable = displays
        .iter()
        .find(|d| {
            (d.frame.x + d.frame.w - corner.0).abs() < 1.0
                && (d.frame.y + d.frame.h - corner.1).abs() < 1.0
        })
        .map(|d| scale.rect_pixels(d.usable));
    let size = usable.map_or((800, 600), |u| {
        (
            (u.w * TEST_SHARE).round().max(1.0) as u16,
            (u.h * TEST_SHARE).round().max(1.0) as u16,
        )
    });
    let mut found = Found {
        size,
        ..Found::default()
    };
    // Its client where its frame lands at the spot, by its gravity (north-west, undecorated).
    let start = client_at(at, [0; 4], 0, NORTH_WEST);
    let Ok(w) = x.conn.generate_id() else {
        return found;
    };
    // Clear where a compositor runs: a 32-bit visual, its colormap freed with it.
    let argb = x.argb_visual();
    let colormap = argb.and_then(|v| {
        let c = x.conn.generate_id().ok()?;
        x.conn
            .create_colormap(ColormapAlloc::NONE, c, x.root, v)
            .ok()?;
        Some(c)
    });
    let argb = argb.filter(|_| colormap.is_some());
    let mut aux = CreateWindowAux::new().background_pixel(0).border_pixel(0);
    if let Some(c) = colormap {
        aux = aux.colormap(c);
    }
    let made = x.conn.create_window(
        if argb.is_some() { 32 } else { 0 },
        w,
        x.root,
        start.0 as i16,
        start.1 as i16,
        size.0,
        size.1,
        0,
        WindowClass::INPUT_OUTPUT,
        argb.unwrap_or(0),
        &aux,
    );
    let kept = made.ok().and_then(|_| {
        let a = &x.atoms;
        let set = |prop: u32, kind: u32, v: &[u32]| {
            let _ = x
                .conn
                .change_property32(PropMode::REPLACE, w, prop, kind, v);
        };
        // Undecorated; a normal window; out of the taskbar, the pager and the switcher; clear; not
        // to be given the focus (no input, no user time); placed where it's asked.
        set(a._MOTIF_WM_HINTS, a._MOTIF_WM_HINTS, &[2, 0, 0, 0, 0]);
        set(
            a._NET_WM_WINDOW_TYPE,
            AtomEnum::ATOM.into(),
            &[a._NET_WM_WINDOW_TYPE_NORMAL],
        );
        set(
            a._NET_WM_STATE,
            AtomEnum::ATOM.into(),
            &[
                a._NET_WM_STATE_SKIP_TASKBAR,
                a._NET_WM_STATE_SKIP_PAGER,
                a._KDE_NET_WM_STATE_SKIP_SWITCHER,
            ],
        );
        set(a._NET_WM_WINDOW_OPACITY, AtomEnum::CARDINAL.into(), &[0]);
        set(a._NET_WM_USER_TIME, AtomEnum::CARDINAL.into(), &[0]);
        set(
            AtomEnum::WM_HINTS.into(),
            AtomEnum::WM_HINTS.into(),
            &[1, 0, 0, 0, 0, 0, 0, 0, 0],
        );
        set(
            AtomEnum::WM_NORMAL_HINTS.into(),
            AtomEnum::WM_SIZE_HINTS.into(),
            &placed(None, start),
        );
        let _ = x.conn.change_property8(
            PropMode::REPLACE,
            w,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            b"HudKata",
        );
        let _ = x.conn.change_property8(
            PropMode::REPLACE,
            w,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            b"hudkata\0HudKata\0",
        );
        let _ = x.conn.shape_rectangles(
            shape::SO::SET,
            shape::SK::INPUT,
            ClipOrdering::UNSORTED,
            w,
            0,
            0,
            &[],
        );
        x.conn.map_window(w).ok()?;
        x.conn.flush().ok()?;
        if !until(MANAGE, || managed(x, w)) {
            return None;
        }
        // Where the window manager put it, once it's still there; then parked as a HUD's window is.
        let _ = kept_at(x, w, at);
        x.move_to(w, at.0, at.1).ok()?;
        kept_at(x, w, at)
    });
    found.kept = kept;
    found.answer =
        kept.map(|f| hudkata_core::places::shows_past_hud_window(&displays, scale.rect_points(f)));
    let _ = x.conn.destroy_window(w);
    if let Some(c) = colormap {
        let _ = x.conn.free_colormap(c);
    }
    let _ = x.conn.flush();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every gravity, static last.
    const GRAVITIES: [u32; 10] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10];

    /// R5.2: by ICCCM 4.1.2.3, for every gravity, the client placed so its window manager puts
    /// the frame back exactly where it was asked, whatever its decorations and border: the other
    /// way gives the frame asked for.
    #[test]
    fn the_client_is_placed_for_its_frame_to_land_where_it_showed() {
        let frames = [(300, 200), (0, 0), (-40, 1050), (1891, 1051)];
        let extents = [
            [4, 4, 31, 4],
            [0, 0, 36, 0],
            [1, 1, 20, 5],
            [5, 5, 29, 5],
            [0; 4],
        ];
        for g in GRAVITIES {
            for f in frames {
                for e in extents {
                    for border in [0, 1, 2] {
                        let at = client_at(f, e, border, g);
                        assert_eq!(
                            frame_at(at, e, border, g),
                            f,
                            "gravity {g}, extents {e:?}, border {border}: client at {at:?}"
                        );
                    }
                }
            }
        }
    }

    /// R5.2: each gravity's reference point (ICCCM 4.1.2.3), for a frame at (400, 300) with KWin
    /// 5.24's decoration (4, 4, 31, 4): north-west, the corners line up; static, the client sits
    /// inside the frame, as KWrite's did in CI (its client at (400, 300), its frame at (396, 269));
    /// the others by halves of what the decorations add.
    #[test]
    fn each_gravitys_reference_point() {
        let e = [4, 4, 31, 4];
        let want = [
            (1, (400, 300)),
            (2, (404, 300)),
            (3, (408, 300)),
            (4, (400, 317)),
            (5, (404, 317)),
            (6, (408, 317)),
            (7, (400, 335)),
            (8, (404, 335)),
            (9, (408, 335)),
            (10, (404, 331)),
        ];
        for (g, at) in want {
            assert_eq!(client_at((400, 300), e, 0, g), at, "gravity {g}");
        }
        assert_eq!(
            frame_at((400, 300), e, 0, STATIC),
            (396, 269),
            "KWrite under KWin"
        );
        // A border of the client's own: static keeps its inside where the frame holds it.
        assert_eq!(client_at((400, 300), e, 2, STATIC), (402, 329));
        assert_eq!(client_at((400, 300), e, 2, 9), (404, 331));
        // No decorations (GNOME Text Editor draws its own): the client is the frame, any gravity.
        for g in GRAVITIES {
            assert_eq!(client_at((400, 300), [0; 4], 0, g), (400, 300));
        }
    }

    /// R5.2: by ICCCM 4.1.2.3, a window's gravity is its hints' when they say it's given; else
    /// north-west, as for none, an unknown one, or Unmap's 0.
    #[test]
    fn a_windows_gravity_is_its_hints_or_north_west() {
        let with = |flags: u32, g: u32| {
            let mut h = vec![0; HINTS];
            h[0] = flags;
            h[GRAVITY_AT] = g;
            h
        };
        assert_eq!(gravity(Some(&with(P_WIN_GRAVITY, STATIC))), STATIC);
        assert_eq!(gravity(Some(&with(P_WIN_GRAVITY | 8, 9))), 9);
        assert_eq!(
            gravity(Some(&with(0, STATIC))),
            NORTH_WEST,
            "not said given"
        );
        assert_eq!(gravity(Some(&with(P_WIN_GRAVITY, 0))), NORTH_WEST, "Unmap");
        assert_eq!(gravity(Some(&with(P_WIN_GRAVITY, 11))), NORTH_WEST);
        assert_eq!(gravity(Some(&[P_WIN_GRAVITY; 15])), NORTH_WEST, "too short");
        assert_eq!(gravity(None), NORTH_WEST);
    }

    /// R5.2: by ICCCM 4.1.2.3, the hints a withdrawn window carries are its app's, saying the user
    /// put it at its place; its gravity and the rest kept; none of its app's, all else zero.
    #[test]
    fn the_hints_say_the_user_put_it_there_and_keep_the_apps() {
        let mut app = vec![0; HINTS];
        app[0] = P_WIN_GRAVITY | 16;
        app[5] = 200;
        app[GRAVITY_AT] = STATIC;
        let h = placed(Some(&app), (404, 331));
        assert_eq!(h[0], P_WIN_GRAVITY | 16 | US_POSITION);
        assert_eq!((h[1], h[2]), (404, 331));
        assert_eq!((h[5], h[GRAVITY_AT]), (200, STATIC));
        assert_eq!(gravity(Some(&h)), STATIC);
        let none = placed(None, (-10, 5));
        assert_eq!(none.len(), HINTS);
        assert_eq!((none[0], none[1] as i32, none[2]), (US_POSITION, -10, 5));
        assert_eq!(gravity(Some(&none)), NORTH_WEST);
        // An old app's 15 values are made whole.
        assert_eq!(placed(Some(&[0; 15]), (1, 2)).len(), HINTS);
    }

    /// R5.3: a window mapped back is held at its frame: held once there six looks alike; elsewhere
    /// and still moving, waited for; elsewhere and stopped there three looks, asked back, four times
    /// at most, then given up; to the pixel, as frames are.
    #[test]
    fn a_window_mapped_back_is_held_at_its_frame() {
        let shown = Rect::new(384.0, 0.0, 1152.0, 685.0);
        let centered = Rect::new(384.0, 197.0, 1152.0, 685.0);
        let other = Rect::new(148.0, 395.0, 1152.0, 685.0);
        assert_eq!(hold_step(shown, shown, 0, &[]), Step::Wait);
        assert_eq!(hold_step(shown, shown, 4, &[]), Step::Wait);
        assert_eq!(hold_step(shown, shown, 5, &[]), Step::Held);
        assert_eq!(
            hold_step(
                shown,
                Rect::new(384.5, 0.5, 1152.0, 685.0),
                5,
                &[centered, other]
            ),
            Step::Held,
            "to the pixel"
        );
        assert_eq!(hold_step(shown, centered, 0, &[]), Step::Wait, "moving");
        assert_eq!(hold_step(shown, centered, 1, &[]), Step::Wait);
        assert_eq!(hold_step(shown, centered, 2, &[]), Step::Ask);
        assert_eq!(
            hold_step(shown, centered, 2, &[centered]),
            Step::Ask,
            "once more"
        );
        // Put back to the same place after the last two asks: the window manager's own constraint
        // (run 53071559700: a work area a panel shrank, a window maximized).
        assert_eq!(
            hold_step(shown, centered, 2, &[centered, centered]),
            Step::GiveUp
        );
        assert_eq!(
            hold_step(shown, centered, 2, &[other, centered]),
            Step::Ask,
            "moved elsewhere each time"
        );
        assert_eq!(
            hold_step(shown, centered, 2, &[other, centered, other, centered]),
            Step::GiveUp,
            "asked as often as it may be"
        );
        let smaller = Rect::new(384.0, 0.0, 576.0, 342.0);
        assert_eq!(hold_step(shown, smaller, 2, &[]), Step::Ask, "its size too");
    }

    /// R2.7: the mark reads back as written, the app's hints or none; anything else isn't a
    /// mark this HudKata reads.
    #[test]
    fn the_mark_reads_back_as_written() {
        let with = Mark {
            extents: [4, 4, 31, 4],
            hints: Some((1..=18).collect()),
        };
        let none = Mark {
            extents: [0, 0, 36, 0],
            hints: None,
        };
        for m in [&with, &none] {
            assert_eq!(Mark::decode(&m.encode()).as_ref(), Some(m));
        }
        assert_eq!(none.encode(), vec![1, 0, 0, 36, 0, 0]);
        assert_eq!(Mark::decode(&[]), None);
        assert_eq!(Mark::decode(&[2, 0, 0, 0, 0, 0]), None, "another version");
        assert_eq!(Mark::decode(&[1, 0, 0, 0]), None, "too short");
        assert_eq!(
            Mark::decode(&[1, 0, 0, 0, 0, 7]),
            None,
            "neither had nor not"
        );
        // The probe's mark (a frame's four values) isn't one.
        assert_eq!(Mark::decode(&[300, 200, 648, 515]), None);
    }
}
