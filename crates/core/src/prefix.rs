//! The prefix (R3.6): two taps of one modifier, each pressed and let go alone within 250 ms, the
//! second let go within half a second of the first; or, chosen in Settings (R7.2), one tap of Scroll
//! Lock or Pause (F14 or F15 on a Mac), pressed and let go within 250 ms with nothing else held or
//! pressed. A modifier's taps drop no key: they are watched in the modifiers' changes and the keys
//! pressed, as the system's event monitors report them (A2.1). A single-tap key is HudKata's alone:
//! the driver takes it from the apps ([`crate::driver::Driver::set_solo`]) and reports its press and
//! release.

use std::time::Duration;

/// The modifiers held, as one change of them reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    /// Command.
    pub cmd: bool,
    /// Control.
    pub ctrl: bool,
    /// Option.
    pub option: bool,
    /// Shift.
    pub shift: bool,
    /// Fn (Globe).
    pub function: bool,
}

impl Modifiers {
    /// None held.
    pub const NONE: Self = Self {
        cmd: false,
        ctrl: false,
        option: false,
        shift: false,
        function: false,
    };
    /// Command alone.
    pub const CMD: Self = Self {
        cmd: true,
        ..Self::NONE
    };
    /// Control alone.
    pub const CTRL: Self = Self {
        ctrl: true,
        ..Self::NONE
    };
    /// Option alone.
    pub const OPTION: Self = Self {
        option: true,
        ..Self::NONE
    };

    /// Whether none is held.
    pub fn is_empty(self) -> bool {
        self == Self::NONE
    }
}

/// The modifier whose double tap is the prefix: Cmd by default; Settings (R7.2) picks another.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Modifier {
    /// Command, the default.
    #[default]
    Cmd,
    /// Control.
    Ctrl,
    /// Option.
    Option,
}

impl Modifier {
    fn alone(self) -> Modifiers {
        match self {
            Modifier::Cmd => Modifiers::CMD,
            Modifier::Ctrl => Modifiers::CTRL,
            Modifier::Option => Modifiers::OPTION,
        }
    }
}

/// A key whose single tap is the prefix (R3.6): one few apps use, on every platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Solo {
    /// Scroll Lock; F14 on a Mac, which a PC keyboard's Scroll Lock sends there.
    ScrollLock,
    /// Pause; F15 on a Mac, which a PC keyboard's Pause sends there.
    Pause,
}

/// What the prefix is: a modifier tapped twice, or a key tapped once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrefixKey {
    /// Two taps of a modifier.
    Twice(Modifier),
    /// One tap of a key.
    Once(Solo),
}

impl Default for PrefixKey {
    fn default() -> Self {
        PrefixKey::Twice(Modifier::default())
    }
}

/// The longest a tap is held.
pub const TAP: Duration = Duration::from_millis(250);
/// The longest from the first tap's release to the second's.
pub const BETWEEN: Duration = Duration::from_millis(500);

/// Watches for the prefix.
#[derive(Clone, Debug, Default)]
pub struct Prefix {
    key: PrefixKey,
    down_at: Option<Duration>,
    key_between: bool,
    last_tap: Option<Duration>,
    held: Modifiers,
}

impl Prefix {
    /// Watches for a double tap of `modifier`.
    pub fn new(modifier: Modifier) -> Self {
        Self::of(PrefixKey::Twice(modifier))
    }

    /// Watches for `key`.
    pub fn of(key: PrefixKey) -> Self {
        Self {
            key,
            ..Self::default()
        }
    }

    /// What it watches for.
    pub fn key_of(&self) -> PrefixKey {
        self.key
    }

    /// The single-tap key it watches for, if it is one: the one the driver takes from the apps.
    pub fn solo(&self) -> Option<Solo> {
        match self.key {
            PrefixKey::Once(k) => Some(k),
            PrefixKey::Twice(_) => None,
        }
    }

    /// The modifiers changed to `held` at `at`. True when this completes the prefix.
    pub fn flags(&mut self, held: Modifiers, at: Duration) -> bool {
        self.held = held;
        let modifier = match self.key {
            PrefixKey::Twice(m) => m,
            PrefixKey::Once(_) => {
                // A modifier pressed while the key is down: a shortcut, not a tap.
                if !held.is_empty() {
                    self.key_between = true;
                }
                return false;
            }
        };
        if held == modifier.alone() {
            self.down_at = Some(at);
            self.key_between = false;
            return false;
        }
        let Some(down_at) = self.down_at.take().filter(|_| held.is_empty()) else {
            self.down_at = None;
            self.last_tap = None;
            return false;
        };
        let tap = !self.key_between && at.saturating_sub(down_at) < TAP;
        if !tap {
            self.last_tap = None;
            return false;
        }
        match self.last_tap {
            Some(last) if at.saturating_sub(last) < BETWEEN => {
                self.last_tap = None;
                true
            }
            _ => {
                self.last_tap = Some(at);
                false
            }
        }
    }

    /// A key was pressed: a tap with a key in it, or a key between the taps, isn't the prefix.
    pub fn key(&mut self) {
        self.key_between = true;
        self.last_tap = None;
    }

    /// The single-tap key `key` went down (`down`) or up at `at`. True when this completes the
    /// prefix: its own key, let go within a tap's time, with no modifier held and no other key
    /// pressed since it went down. A press while it is down (the key repeating) changes nothing.
    /// Not the prefix's key, its press is a key like any other.
    pub fn solo_key(&mut self, key: Solo, down: bool, at: Duration) -> bool {
        if self.key != PrefixKey::Once(key) {
            if down {
                self.key();
            }
            return false;
        }
        if down {
            if self.down_at.is_none() {
                self.down_at = Some(at);
                self.key_between = !self.held.is_empty();
            }
            return false;
        }
        let Some(down_at) = self.down_at.take() else {
            return false;
        };
        !self.key_between && at.saturating_sub(down_at) < TAP
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// Taps `held` at `at` for `hold` ms; true when it fires.
    fn tap(p: &mut Prefix, held: Modifiers, at: u64, hold: u64) -> bool {
        assert!(!p.flags(held, ms(at)));
        p.flags(Modifiers::NONE, ms(at + hold))
    }

    /// R3.6: two quick taps of Cmd, alone, are the prefix.
    #[test]
    fn two_quick_taps_of_cmd_are_the_prefix() {
        let mut p = Prefix::new(Modifier::Cmd);
        assert!(!tap(&mut p, Modifiers::CMD, 0, 80));
        assert!(tap(&mut p, Modifiers::CMD, 200, 80));
    }

    /// R3.6: the default is Cmd alone; another modifier's double tap isn't it.
    #[test]
    fn only_the_chosen_modifier_counts() {
        let mut p = Prefix::default();
        assert!(!tap(&mut p, Modifiers::OPTION, 0, 80));
        assert!(!tap(&mut p, Modifiers::OPTION, 200, 80));
        let mut p = Prefix::new(Modifier::Option);
        assert!(!tap(&mut p, Modifiers::OPTION, 0, 80));
        assert!(tap(&mut p, Modifiers::OPTION, 200, 80));
        let mut p = Prefix::new(Modifier::Ctrl);
        assert!(!tap(&mut p, Modifiers::CTRL, 0, 80));
        assert!(tap(&mut p, Modifiers::CTRL, 200, 80));
    }

    /// R3.6: a tap is let go within 250 ms.
    #[test]
    fn a_held_tap_isnt_one() {
        let mut p = Prefix::default();
        assert!(!tap(&mut p, Modifiers::CMD, 0, 300));
        assert!(!tap(&mut p, Modifiers::CMD, 400, 80));
    }

    /// R3.6: the second let go within half a second of the first.
    #[test]
    fn taps_too_far_apart_arent_the_prefix_but_start_it_again() {
        let mut p = Prefix::default();
        assert!(!tap(&mut p, Modifiers::CMD, 0, 50));
        assert!(!tap(&mut p, Modifiers::CMD, 600, 50));
        assert!(tap(&mut p, Modifiers::CMD, 800, 50));
    }

    /// R3.6: a key in or between the taps means the user is typing a shortcut.
    #[test]
    fn a_key_between_or_during_spoils_it() {
        let mut p = Prefix::default();
        assert!(!tap(&mut p, Modifiers::CMD, 0, 50));
        p.key();
        assert!(!tap(&mut p, Modifiers::CMD, 150, 50));
        let mut p = Prefix::default();
        assert!(!tap(&mut p, Modifiers::CMD, 0, 50));
        assert!(!p.flags(Modifiers::CMD, ms(150)));
        p.key();
        assert!(!p.flags(Modifiers::NONE, ms(200)));
    }

    /// R3.6: each pressed alone: Cmd with Shift isn't a tap, and two modifiers aren't the prefix.
    #[test]
    fn another_modifier_with_it_spoils_it() {
        let mut p = Prefix::default();
        assert!(!tap(&mut p, Modifiers::CMD, 0, 50));
        assert!(!p.flags(
            Modifiers {
                shift: true,
                ..Modifiers::CMD
            },
            ms(100)
        ));
        assert!(!p.flags(Modifiers::NONE, ms(150)));
        assert!(!tap(&mut p, Modifiers::CMD, 200, 50));
        assert!(tap(&mut p, Modifiers::CMD, 300, 50));
    }

    #[test]
    fn letting_go_of_nothing_does_nothing() {
        let mut p = Prefix::default();
        assert!(!p.flags(Modifiers::NONE, ms(0)));
        assert!(Modifiers::default().is_empty());
    }

    /// R3.6: one tap of Scroll Lock, chosen as the prefix, is it; Pause isn't then.
    #[test]
    fn one_tap_of_the_chosen_key_is_the_prefix() {
        let mut p = Prefix::of(PrefixKey::Once(Solo::ScrollLock));
        assert_eq!(p.solo(), Some(Solo::ScrollLock));
        assert!(!p.solo_key(Solo::ScrollLock, true, ms(0)));
        assert!(p.solo_key(Solo::ScrollLock, false, ms(90)));
        assert!(!p.solo_key(Solo::Pause, true, ms(200)));
        assert!(!p.solo_key(Solo::Pause, false, ms(260)));
        let mut p = Prefix::of(PrefixKey::Once(Solo::Pause));
        assert!(!p.solo_key(Solo::Pause, true, ms(0)));
        assert!(p.solo_key(Solo::Pause, false, ms(90)));
        assert_eq!(Prefix::new(Modifier::Ctrl).solo(), None);
        assert_eq!(p.key_of(), PrefixKey::Once(Solo::Pause));
    }

    /// R3.6: held past a tap's time, its repeats ignored, it isn't one.
    #[test]
    fn a_held_key_isnt_a_tap() {
        let mut p = Prefix::of(PrefixKey::Once(Solo::Pause));
        assert!(!p.solo_key(Solo::Pause, true, ms(0)));
        assert!(!p.solo_key(Solo::Pause, true, ms(200)));
        assert!(!p.solo_key(Solo::Pause, false, ms(300)));
        assert!(!p.solo_key(Solo::Pause, false, ms(310)));
    }

    /// R3.6: a key pressed, or a modifier held, with it: a shortcut, not the prefix.
    #[test]
    fn another_key_or_a_modifier_with_the_key_spoils_it() {
        let mut p = Prefix::of(PrefixKey::Once(Solo::ScrollLock));
        assert!(!p.solo_key(Solo::ScrollLock, true, ms(0)));
        p.key();
        assert!(!p.solo_key(Solo::ScrollLock, false, ms(50)));
        assert!(!p.flags(Modifiers::CTRL, ms(100)));
        assert!(!p.solo_key(Solo::ScrollLock, true, ms(110)));
        assert!(!p.solo_key(Solo::ScrollLock, false, ms(150)));
        assert!(!p.flags(Modifiers::NONE, ms(200)));
        assert!(!p.solo_key(Solo::ScrollLock, true, ms(210)));
        let shift = Modifiers {
            shift: true,
            ..Modifiers::NONE
        };
        assert!(!p.flags(shift, ms(220)));
        assert!(!p.solo_key(Solo::ScrollLock, false, ms(240)));
        assert!(!p.flags(Modifiers::NONE, ms(300)));
        assert!(!p.solo_key(Solo::ScrollLock, true, ms(400)));
        assert!(p.solo_key(Solo::ScrollLock, false, ms(450)));
    }

    /// R3.6: with a single-tap key chosen, a modifier's double tap isn't the prefix.
    #[test]
    fn a_modifiers_taps_arent_it_with_a_key_chosen() {
        let mut p = Prefix::of(PrefixKey::Once(Solo::ScrollLock));
        assert!(!tap(&mut p, Modifiers::CMD, 0, 50));
        assert!(!tap(&mut p, Modifiers::CMD, 100, 50));
        assert_eq!(PrefixKey::default(), PrefixKey::Twice(Modifier::Cmd));
        // Not the prefix's key, Scroll Lock between Ctrl's taps is a key like any other.
        let mut p = Prefix::new(Modifier::Ctrl);
        assert!(!tap(&mut p, Modifiers::CTRL, 0, 50));
        assert!(!p.solo_key(Solo::ScrollLock, true, ms(100)));
        assert!(!p.solo_key(Solo::ScrollLock, false, ms(120)));
        assert!(!tap(&mut p, Modifiers::CTRL, 150, 50));
    }

    #[test]
    fn a_third_tap_starts_anew() {
        let mut p = Prefix::default();
        assert!(!tap(&mut p, Modifiers::CMD, 0, 50));
        assert!(tap(&mut p, Modifiers::CMD, 100, 50));
        assert!(!tap(&mut p, Modifiers::CMD, 200, 50));
        assert!(tap(&mut p, Modifiers::CMD, 300, 50));
    }
}
