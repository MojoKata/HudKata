//! The keys anywhere, for the prefix (R3.6, A4.1): XInput 2's raw key events, which the X server
//! sends to any client that asks, whichever window has the focus, and which take nothing from the
//! app in front. The modifiers held are followed from the keys' presses and releases, each key on its
//! own, as the core's prefix wants them: Super as Cmd, Alt as Option, and which side's keys hold
//! them (R3.6); Scroll Lock and Pause, the single-tap prefix's
//! keys, are reported as themselves. Each change is stamped with the time the X server gave the key
//! ([`ServerClock`]), so the prefix's taps are timed by when the keys moved, not by when HudKata, busy
//! drawing, got to them.

use std::time::Duration;

use hudkata_core::prefix::{Modifiers, Solo};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xinput::{ConnectionExt as _, Device, EventMask, XIEventMask};
use x11rb::protocol::xproto::ConnectionExt as _;

use crate::x::{Error, X};

/// What a raw key event says, as the core takes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Raw {
    /// The modifiers held changed, at the key's time.
    Flags(Modifiers, Duration),
    /// Another key went down.
    KeyDown,
    /// Scroll Lock or Pause went down (true) or up, at the key's time.
    Solo(Solo, bool, Duration),
    /// A mouse button went down, anywhere.
    Press,
}

/// The keysyms of the modifiers the prefix can use, and Shift.
mod sym {
    pub const SHIFT_L: u32 = 0xffe1;
    pub const SHIFT_R: u32 = 0xffe2;
    pub const CONTROL_L: u32 = 0xffe3;
    pub const CONTROL_R: u32 = 0xffe4;
    pub const META_L: u32 = 0xffe7;
    pub const META_R: u32 = 0xffe8;
    pub const ALT_L: u32 = 0xffe9;
    pub const ALT_R: u32 = 0xffea;
    pub const SUPER_L: u32 = 0xffeb;
    pub const SUPER_R: u32 = 0xffec;
    pub const PAUSE: u32 = 0xff13;
    pub const SCROLL_LOCK: u32 = 0xff14;
}

/// The keysym of a single-tap prefix key.
pub fn solo_sym(key: Solo) -> u32 {
    match key {
        Solo::ScrollLock => sym::SCROLL_LOCK,
        Solo::Pause => sym::PAUSE,
    }
}

/// The X server's time, its events' milliseconds, which wrap every 49.7 days, as a clock that
/// doesn't: each time a step from the one before, forward or back (an event stamped a moment before
/// the last one read), never a wrap.
#[derive(Clone, Copy, Debug, Default)]
pub struct ServerClock {
    last: Option<u32>,
    ms: i64,
}

impl ServerClock {
    /// The X server's `time` (an event's), on this clock.
    pub fn at(&mut self, time: u32) -> Duration {
        self.ms = match self.last {
            Some(last) => self.ms + i64::from(time.wrapping_sub(last) as i32),
            None => i64::from(time),
        };
        self.last = Some(time);
        Duration::from_millis(self.ms.max(0) as u64)
    }
}

/// Follows the keys: which modifiers are held, from the raw events.
pub struct Keys {
    /// Each keycode's first keysym.
    syms: Vec<u32>,
    /// Every keycode's keysyms, `per` each.
    all: Vec<u32>,
    per: usize,
    min: u8,
    /// The modifiers' keys held, by their keysyms.
    down: Vec<u32>,
    clock: ServerClock,
}

/// The modifiers `down` (the keysyms of the modifiers' keys held) hold, as the core takes them: a
/// modifier is held while either of its keys is, and each side is said (R3.6).
pub fn modifiers_of(down: &[u32]) -> Modifiers {
    let any = |syms: &[u32]| syms.iter().any(|k| down.contains(k));
    Modifiers {
        ctrl: any(&[sym::CONTROL_L, sym::CONTROL_R]),
        cmd: any(&[sym::SUPER_L, sym::SUPER_R]),
        option: any(&[sym::ALT_L, sym::ALT_R, sym::META_L, sym::META_R]),
        shift: any(&[sym::SHIFT_L, sym::SHIFT_R]),
        function: false,
        left: any(&[
            sym::CONTROL_L,
            sym::SUPER_L,
            sym::ALT_L,
            sym::META_L,
            sym::SHIFT_L,
        ]),
        right: any(&[
            sym::CONTROL_R,
            sym::SUPER_R,
            sym::ALT_R,
            sym::META_R,
            sym::SHIFT_R,
        ]),
    }
}

impl Keys {
    /// Asks the X server for every keyboard's raw key events, on `x`'s root.
    pub fn listen(x: &X) -> Result<Self, Error> {
        x.conn.xinput_xi_query_version(2, 2)?.reply()?;
        let mask = XIEventMask::RAW_KEY_PRESS
            | XIEventMask::RAW_KEY_RELEASE
            | XIEventMask::RAW_BUTTON_PRESS;
        x.conn.xinput_xi_select_events(
            x.root,
            &[EventMask {
                deviceid: Device::ALL_MASTER.into(),
                mask: vec![mask],
            }],
        )?;
        let setup = x.conn.setup();
        let (min, max) = (setup.min_keycode, setup.max_keycode);
        let map = x.conn.get_keyboard_mapping(min, max - min + 1)?.reply()?;
        let per = map.keysyms_per_keycode.max(1) as usize;
        let syms = map.keysyms.chunks(per).map(|c| c[0]).collect();
        x.conn.flush()?;
        Ok(Self {
            syms,
            all: map.keysyms.clone(),
            per,
            min,
            down: Vec::new(),
            clock: ServerClock::default(),
        })
    }

    fn sym(&self, code: u32) -> u32 {
        code.checked_sub(self.min as u32)
            .and_then(|i| self.syms.get(i as usize))
            .copied()
            .unwrap_or(0)
    }

    /// The X server's `time`, an event's, as the prefix takes it: every key's on one clock.
    pub fn at(&mut self, time: u32) -> Duration {
        self.clock.at(time)
    }

    /// What `e` says, if it is a raw key event.
    pub fn read(&mut self, e: &Event) -> Option<Raw> {
        let (code, down, time) = match e {
            Event::XinputRawKeyPress(k) => (k.detail, true, k.time),
            Event::XinputRawKeyRelease(k) => (k.detail, false, k.time),
            Event::XinputRawButtonPress(_) => return Some(Raw::Press),
            _ => return None,
        };
        let sym = self.sym(code);
        let at = self.clock.at(time);
        match sym {
            sym::CONTROL_L
            | sym::CONTROL_R
            | sym::SUPER_L
            | sym::SUPER_R
            | sym::ALT_L
            | sym::ALT_R
            | sym::META_L
            | sym::META_R
            | sym::SHIFT_L
            | sym::SHIFT_R => {}
            sym::SCROLL_LOCK => return Some(Raw::Solo(Solo::ScrollLock, down, at)),
            sym::PAUSE => return Some(Raw::Solo(Solo::Pause, down, at)),
            _ => return down.then_some(Raw::KeyDown),
        }
        self.down.retain(|&k| k != sym);
        if down {
            self.down.push(sym);
        }
        Some(Raw::Flags(modifiers_of(&self.down), at))
    }
}

impl Keys {
    /// Whether `code` is a modifier's key (Shift, Ctrl, Alt, Super and the like): its presses are
    /// the prefix's, never a key of HUD mode's, as a modifier alone sends no key on the Mac.
    pub fn is_modifier(&self, code: u8) -> bool {
        matches!(self.sym(code as u32), 0xffe1..=0xffee | 0xfe03)
    }

    /// Whether `code` is a key the prefix uses, a modifier's or a single-tap key's: never a key of
    /// HUD mode's, the id picker's or a menu's.
    pub fn is_prefix_key(&self, code: u8) -> bool {
        self.is_modifier(code) || matches!(self.sym(code as u32), sym::SCROLL_LOCK | sym::PAUSE)
    }

    /// A key pressed in a window of HudKata's that has the keyboard (HUD mode, the id picker), as the
    /// core takes it: `code` its keycode, `state` the modifiers held.
    pub fn press(&self, code: u8, state: u16) -> hudkata_core::driver::KeyPress {
        use hudkata_core::driver::{Key, KeyPress};
        let shift = state & 1 != 0;
        let i = (code as u32).saturating_sub(self.min as u32) as usize;
        let per = self.per.max(1);
        let sym = |k: usize| self.all.get(i * per + k).copied().unwrap_or(0);
        let s = if shift && sym(1) != 0 { sym(1) } else { sym(0) };
        let key = match s {
            0xff1b => Key::Escape,
            0xff0d | 0xff8d => Key::Return,
            0xff08 => Key::Delete,
            0xffff => Key::ForwardDelete,
            0xff52 => Key::Up,
            0xff54 => Key::Down,
            0xff51 => Key::Left,
            0xff53 => Key::Right,
            // Tab, and Shift+Tab's own keysym (ISO_Left_Tab).
            0xff09 | 0xfe20 => Key::Tab,
            0x20..=0x7e => Key::Char(char::from(s as u8)),
            _ => Key::Other,
        };
        let mods = Modifiers {
            shift,
            ctrl: state & 4 != 0,
            option: state & 8 != 0,
            cmd: state & 64 != 0,
            ..Modifiers::NONE
        };
        KeyPress { key, mods }
    }
}

/// How long a tap made through XTEST holds its key, and how long from its release to the next tap's
/// press, in ms by the X server's clock (the end-to-end tests).
const HOLD: u32 = 40;
const APART: u32 = 120;

/// Presses and lets go `code` (a keycode) as a keyboard would, through the XTEST extension (the
/// end-to-end tests).
pub fn tap(x: &X, code: u8) -> Result<(), Error> {
    taps(x, code, 1)
}

/// Taps `code` (a keycode) `times` times as a keyboard would, through the XTEST extension (the
/// end-to-end tests): each held 40 ms, 120 ms apart. The X server times them, holding each event
/// back as XTEST asks it to, so a test slowed by a busy machine can't stretch a tap past the
/// prefix's 250 ms or its taps past its half second. Returns once the server has typed them all.
pub fn taps(x: &X, code: u8, times: usize) -> Result<(), Error> {
    use x11rb::protocol::xtest::ConnectionExt as _;
    const PRESS: u8 = 2;
    const RELEASE: u8 = 3;
    for i in 0..times {
        let apart = if i == 0 { 0 } else { APART };
        x.conn
            .xtest_fake_input(PRESS, code, apart, x.root, 0, 0, 0)?;
        x.conn
            .xtest_fake_input(RELEASE, code, HOLD, x.root, 0, 0, 0)?;
    }
    // A round trip: the server answers once it has typed them.
    x.conn.get_input_focus()?.reply()?;
    Ok(())
}

/// The keycode of `keysym`, if the keyboard has it.
pub fn code_of(x: &X, keysym: u32) -> Option<u8> {
    let setup = x.conn.setup();
    let (min, max) = (setup.min_keycode, setup.max_keycode);
    let map = x
        .conn
        .get_keyboard_mapping(min, max - min + 1)
        .ok()?
        .reply()
        .ok()?;
    let per = map.keysyms_per_keycode.max(1) as usize;
    map.keysyms
        .chunks(per)
        .position(|c| c.contains(&keysym))
        .map(|i| min + i as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// R3.6: each side's keys said; a modifier held while either of its keys is, so letting one go
    /// with the other held keeps it.
    #[test]
    fn the_modifiers_held_say_their_sides() {
        use hudkata_core::prefix::Side;
        assert_eq!(modifiers_of(&[]), Modifiers::NONE);
        assert_eq!(
            modifiers_of(&[sym::CONTROL_L]),
            Modifiers::CTRL.on(Side::Left)
        );
        assert_eq!(
            modifiers_of(&[sym::CONTROL_R]),
            Modifiers::CTRL.on(Side::Right)
        );
        assert_eq!(
            modifiers_of(&[sym::SUPER_R]),
            Modifiers::CMD.on(Side::Right)
        );
        assert_eq!(
            modifiers_of(&[sym::META_L]),
            Modifiers::OPTION.on(Side::Left)
        );
        let both = modifiers_of(&[sym::CONTROL_L, sym::CONTROL_R]);
        assert!(both.ctrl && both.left && both.right);
        let shifted = modifiers_of(&[sym::ALT_R, sym::SHIFT_L]);
        assert!(shifted.option && shifted.shift && shifted.left && shifted.right);
    }

    /// The X server's times read as one clock: a step forward or back from the last, and on across
    /// the wrap of its 32-bit milliseconds, never 49.7 days the wrong way.
    #[test]
    fn the_server_clock_steps_on_across_its_wrap() {
        let mut c = ServerClock::default();
        assert_eq!(c.at(1000), ms(1000));
        assert_eq!(c.at(1040), ms(1040));
        assert_eq!(c.at(1030), ms(1030), "a moment before the last");
        let mut c = ServerClock::default();
        let start = c.at(u32::MAX - 20);
        assert_eq!(c.at(19) - start, ms(40), "across the wrap");
        assert_eq!(c.at(u32::MAX - 10) - start, ms(10), "back across it");
    }
}
