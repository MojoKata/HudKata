//! HudKata's Linux driver, X11 first (A4.1, #54). For now the calls the X11 proof of concept answers
//! A4.1's questions with, run by `tests/x11_calls.rs` under KWin: the windows and their frames
//! ([`windows`]), moving, hiding and the focus through EWMH, the prefix's taps from XInput 2's raw key
//! events ([`keys`]), a window's picture from the Composite extension ([`picture`]), the slide in
//! HudKata's overlay ([`overlay`], [`slide`]), staying docked ([`docked`]), and HudKata's own windows,
//! drawn in Rust ([`draw`], [`panel`]): the HUD window ([`hudwindow`]), a HUD's frame, the id picker
//! and a sector's label ([`views`]); the rolodex ([`rolodex`]); the user's apps, by their desktop
//! entries, for launchers ([`apps`]); an app's icon when its window carries none ([`icons`]),
//! both found in the XDG data folders ([`xdg`]); the system's reduce-motion setting
//! ([`motion`]); the desktop's display scale, which the driver measures everything it hands the
//! core in points by ([`scale`], R6.6); and withdrawing a window where the window manager keeps a
//! parked one in view ([`withdraw`], R5.2).
#![cfg(target_os = "linux")]

pub mod apps;
pub mod docked;
pub mod draw;
pub mod driver;
pub mod hudwindow;
pub mod icons;
pub mod keys;
pub mod known_gaps;
pub mod motion;
pub mod overlay;
pub mod panel;
pub mod picture;
pub mod rolodex;
pub mod scale;
pub mod slide;
pub mod tray;
pub mod views;
pub mod windows;
pub mod withdraw;
pub mod x;
pub mod xdg;
