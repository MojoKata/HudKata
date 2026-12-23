//! The keys anywhere, for the prefix (R3.6, A4.1): XInput 2's raw key events, which the X server
//! sends to any client that asks, whichever window has the focus, and which take nothing from the
//! app in front. The modifiers held are followed from the keys' presses and releases, as the core's
//! prefix wants them: Super as Cmd, Alt as Option; Scroll Lock and Pause, the single-tap prefix's
//! keys, are reported as themselves.

use hudkata_core::prefix::{Modifiers, Solo};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xinput::{ConnectionExt as _, Device, EventMask, XIEventMask};
use x11rb::protocol::xproto::ConnectionExt as _;

use crate::x::{Error, X};

/// What a raw key event says, as the core takes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Raw {
    /// The modifiers held changed.
    Flags(Modifiers),
    /// Another key went down.
    KeyDown,
    /// Scroll Lock or Pause went down (true) or up.
    Solo(Solo, bool),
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

/// Follows the keys: which modifiers are held, from the raw events.
pub struct Keys {
    /// Each keycode's first keysym.
    syms: Vec<u32>,
    /// Every keycode's keysyms, `per` each.
    all: Vec<u32>,
    per: usize,
    min: u8,
    held: Modifiers,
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
            held: Modifiers::NONE,
        })
    }

    fn sym(&self, code: u32) -> u32 {
        code.checked_sub(self.min as u32)
            .and_then(|i| self.syms.get(i as usize))
            .copied()
            .unwrap_or(0)
    }

    /// What `e` says, if it is a raw key event.
    pub fn read(&mut self, e: &Event) -> Option<Raw> {
        let (code, down) = match e {
            Event::XinputRawKeyPress(k) => (k.detail, true),
            Event::XinputRawKeyRelease(k) => (k.detail, false),
            Event::XinputRawButtonPress(_) => return Some(Raw::Press),
            _ => return None,
        };
        let sym = self.sym(code);
        let h = &mut self.held;
        let which = match sym {
            sym::CONTROL_L | sym::CONTROL_R => &mut h.ctrl,
            sym::SUPER_L | sym::SUPER_R => &mut h.cmd,
            sym::ALT_L | sym::ALT_R | sym::META_L | sym::META_R => &mut h.option,
            sym::SHIFT_L | sym::SHIFT_R => &mut h.shift,
            sym::SCROLL_LOCK => return Some(Raw::Solo(Solo::ScrollLock, down)),
            sym::PAUSE => return Some(Raw::Solo(Solo::Pause, down)),
            _ => return down.then_some(Raw::KeyDown),
        };
        *which = down;
        Some(Raw::Flags(self.held))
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

/// Presses and lets go `code` (a keycode) as a keyboard would, through the XTEST extension (the
/// end-to-end tests).
pub fn tap(x: &X, code: u8) -> Result<(), Error> {
    use x11rb::protocol::xtest::ConnectionExt as _;
    const PRESS: u8 = 2;
    const RELEASE: u8 = 3;
    for kind in [PRESS, RELEASE] {
        x.conn.xtest_fake_input(kind, code, 0, x.root, 0, 0, 0)?;
        x.conn.flush()?;
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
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
