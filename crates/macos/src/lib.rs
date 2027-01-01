//! HudKata's macOS driver (A2): the core's [`hudkata_core::driver::Driver`] on AppKit,
//! Accessibility, ScreenCaptureKit and Core Animation.
#![cfg(target_os = "macos")]

pub mod ax;
pub mod cg;
mod convert;
pub mod cursor;
pub mod dispatch;
pub mod displays;
mod driver;
pub use driver::{MacDriver, WAYS};
mod draw;
mod framing;
mod hotkey;
mod hudwindow;
pub mod keywatch;
mod log;
pub mod menus;
pub mod missioncontrol;
pub mod monitors;
mod notice;
mod overlay;
pub mod panels;
mod pickerui;
mod private;
mod rolodexui;
pub mod still;
pub mod synth;
pub mod timers;
pub mod virtualdisplay;
pub mod windows;
