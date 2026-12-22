//! HudKata's Linux driver, X11 first (A4.1, #54). For now the calls the X11 proof of concept answers
//! A4.1's questions with, run by `tests/x11_calls.rs` under KWin: the windows and their frames
//! ([`windows`]), moving, hiding and the focus through EWMH, the prefix's taps from XInput 2's raw key
//! events ([`keys`]), and a window's picture from the Composite extension ([`picture`]).
#![cfg(target_os = "linux")]

pub mod keys;
pub mod picture;
pub mod windows;
pub mod x;
