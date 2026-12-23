//! HudKata's core (A1.2): what every platform shares, with no platform code. A driver per platform
//! does the rest; the core's tests run without a display.
//!
//! - [`geometry`]: frames, and choosing among them (which window, which display).
//! - [`id`]: a HUD's id and its color (R2.2).
//! - [`slide`]: the edges, a slide's path, its clock and easing, and reversing it (R4).
//! - [`toggle`]: what a HUD's id does in HUD mode, by the HUD's state (R3.2).
//! - [`prefix`]: the double tap that opens HUD mode (R3.6).
//! - [`rings`]: HUD mode's rings (R10.3).
//! - [`picker`]: the id picker's pieces (R10.6).
//! - [`rolodex`]: the HUDs as cards, turned in 3D and stacked in depth (R10.7).
//! - [`frame`]: the frame round a shown HUD, and resizing by its tab (R2.6, R4.9).
//! - [`places`]: displays, the parking corner, the HUD window's spot, notices (R4.1, R5.2, R10.1).
//! - [`fingerprint`]: knowing a window again (R2.3).
//! - [`pattern`]: a HUD's title pattern, matched and learned (R2.3).
//! - [`store`]: what is kept across a restart (R1.4).
//! - [`driver`]: the one way to a platform (A1.2), and what it tells HudKata.
//! - [`manager`]: the HUDs and HUD mode, through the driver.

pub mod driver;
pub mod fingerprint;
pub mod frame;
pub mod geometry;
pub mod id;
pub mod manager;
pub mod pattern;
pub mod picker;
pub mod places;
pub mod prefix;
pub mod rings;
pub mod rolodex;
pub mod settings;
pub mod slide;
pub mod store;
pub mod toggle;

#[cfg(test)]
pub mod fake;
#[cfg(test)]
mod manager_tests;
#[cfg(test)]
mod props;
