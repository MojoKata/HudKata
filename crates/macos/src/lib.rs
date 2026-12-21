//! HudKata's macOS driver (A2). So far, the three calls that show it can be written in Rust (A1.1):
//! the still of a window, whose answer comes later on another thread ([`still`]); an Accessibility
//! observer's notifications on the main run loop ([`ax`]); and the cursor's private property
//! ([`cursor`]).
#![cfg(target_os = "macos")]

pub mod ax;
mod convert;
pub mod cursor;
pub mod still;
