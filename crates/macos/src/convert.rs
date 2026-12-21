//! Frames between macOS's types and the core's ([`hudkata_core::geometry::Rect`]): both in points,
//! from the main display's top left, y growing downwards, as Accessibility and ScreenCaptureKit give
//! them.

use hudkata_core::geometry::Rect;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};

/// The core's frame of a macOS one.
pub fn rect(r: CGRect) -> Rect {
    Rect::new(r.origin.x, r.origin.y, r.size.width, r.size.height)
}

/// The macOS frame of a core one.
pub fn cg(r: Rect) -> CGRect {
    CGRect::new(CGPoint::new(r.x, r.y), CGSize::new(r.w, r.h))
}
