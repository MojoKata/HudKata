//! HudKata's core (A1.2): what every platform shares, with no platform code. A driver per platform
//! does the rest; the core's tests run without a display.
//!
//! - [`geometry`]: frames, and choosing among them (which window, which display).
//! - [`id`]: a HUD's id and its color (R2.2).
//! - [`slide`]: the edges, a slide's path, its clock and easing, and reversing it (R4).
//! - [`toggle`]: what a HUD's id does in HUD mode, by the HUD's state (R3.2).

pub mod geometry;
pub mod id;
pub mod slide;
pub mod toggle;

#[cfg(test)]
mod props;
