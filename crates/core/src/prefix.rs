//! The prefix (R3.6): two taps of one modifier, each pressed and let go alone within 250 ms, the
//! second let go within half a second of the first. It drops no key: it only watches the modifiers'
//! changes and the keys pressed, as the system's event monitors report them (A2.1).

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

/// The longest a tap is held.
pub const TAP: Duration = Duration::from_millis(250);
/// The longest from the first tap's release to the second's.
pub const BETWEEN: Duration = Duration::from_millis(500);

/// Watches for the prefix.
#[derive(Clone, Debug, Default)]
pub struct Prefix {
    modifier: Modifier,
    down_at: Option<Duration>,
    key_between: bool,
    last_tap: Option<Duration>,
}

impl Prefix {
    /// Watches for a double tap of `modifier`.
    pub fn new(modifier: Modifier) -> Self {
        Self {
            modifier,
            ..Self::default()
        }
    }

    /// The modifiers changed to `held` at `at`. True when this completes the prefix.
    pub fn flags(&mut self, held: Modifiers, at: Duration) -> bool {
        if held == self.modifier.alone() {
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

    #[test]
    fn a_third_tap_starts_anew() {
        let mut p = Prefix::default();
        assert!(!tap(&mut p, Modifiers::CMD, 0, 50));
        assert!(tap(&mut p, Modifiers::CMD, 100, 50));
        assert!(!tap(&mut p, Modifiers::CMD, 200, 50));
        assert!(tap(&mut p, Modifiers::CMD, 300, 50));
    }
}
