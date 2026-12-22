//! The keys anywhere, for the prefix (R3.6, A4.1): XInput 2's raw key events, which the X server
//! sends to any client that asks, whichever window has the focus, and which take nothing from the
//! app in front. The modifiers held are followed from the keys' presses and releases, as the core's
//! prefix wants them: Super as Cmd, Alt as Option.

use hudkata_core::prefix::Modifiers;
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
}

/// Follows the keys: which modifiers are held, from the raw events.
pub struct Keys {
    /// Each keycode's first keysym.
    syms: Vec<u32>,
    min: u8,
    held: Modifiers,
}

impl Keys {
    /// Asks the X server for every keyboard's raw key events, on `x`'s root.
    pub fn listen(x: &X) -> Result<Self, Error> {
        x.conn.xinput_xi_query_version(2, 0)?.reply()?;
        let mask = XIEventMask::RAW_KEY_PRESS | XIEventMask::RAW_KEY_RELEASE;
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
            _ => return None,
        };
        let sym = self.sym(code);
        let h = &mut self.held;
        let which = match sym {
            sym::CONTROL_L | sym::CONTROL_R => &mut h.ctrl,
            sym::SUPER_L | sym::SUPER_R => &mut h.cmd,
            sym::ALT_L | sym::ALT_R | sym::META_L | sym::META_R => &mut h.option,
            sym::SHIFT_L | sym::SHIFT_R => &mut h.shift,
            _ => return down.then_some(Raw::KeyDown),
        };
        *which = down;
        Some(Raw::Flags(self.held))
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
