//! Drawing HudKata's own windows: paths, colors, shape and text layers, HudKata's mark, and keys as
//! the core has them.

use hudkata_core::driver::{Key, KeyPress};
use hudkata_core::id::HudId;
use hudkata_core::prefix::Modifiers;
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSFont};
use objc2_core_foundation::{CFRetained, CFType, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGColor, CGMutablePath, CGPath};
use objc2_foundation::{NSNumber, NSString};
use objc2_quartz_core::{
    CALayer, CAShapeLayer, CATextLayer, kCAAlignmentCenter, kCALineCapRound, kCALineJoinRound,
};

/// HUD mode's navy (R10.2).
pub const NAVY: u32 = 0x192137;

/// A color from its hex, with `alpha`.
pub fn color(rgb: u32, alpha: f64) -> CFRetained<CGColor> {
    let c = |shift: u32| ((rgb >> shift) & 0xFF) as f64 / 255.0;
    CGColor::new_srgb(c(16), c(8), c(0), alpha)
}

/// A color from its parts.
pub fn rgba(r: f64, g: f64, b: f64, a: f64) -> CFRetained<CGColor> {
    CGColor::new_srgb(r, g, b, a)
}

fn parts(rgb: u32) -> (f64, f64, f64) {
    let c = |shift: u32| ((rgb >> shift) & 0xFF) as f64 / 255.0;
    (c(16), c(8), c(0))
}

/// A HUD's color (R2.2).
pub fn hud_color(id: HudId) -> u32 {
    let c = id.color();
    (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b)
}

/// A color darkened toward the night: a tab's fill, a taken id (R4.9, R10.6).
pub fn muted(rgb: u32) -> CFRetained<CGColor> {
    let (r, g, b) = parts(rgb);
    let dark = (0.086, 0.094, 0.157);
    rgba(
        r * 0.38 + dark.0 * 0.62,
        g * 0.38 + dark.1 * 0.62,
        b * 0.38 + dark.2 * 0.62,
        0.94,
    )
}

/// A color blended toward black by `f`.
pub fn darker(rgb: u32, f: f64) -> CFRetained<CGColor> {
    let (r, g, b) = parts(rgb);
    rgba(r * (1.0 - f), g * (1.0 - f), b * (1.0 - f), 1.0)
}

/// How much a button under the mouse brightens, toward white (R10.3, R10.6).
pub const HOVER: f64 = 0.35;

/// A layer's color at `key_path` pulsing from `from` to `to` and back, `seconds` each way, from
/// `begin` (Core Animation's time), for as long as it shows.
pub fn pulse(
    layer: &CALayer,
    key_path: &str,
    from: &CGColor,
    to: &CGColor,
    seconds: f64,
    begin: f64,
) {
    use objc2_quartz_core::{
        CABasicAnimation, CAMediaTiming, CAMediaTimingFunction, kCAMediaTimingFunctionEaseInEaseOut,
    };
    let a = CABasicAnimation::animationWithKeyPath(Some(&NSString::from_str(key_path)));
    // SAFETY: colors, as a color's values are.
    unsafe {
        a.setFromValue(Some(&*(from as *const CGColor as *const AnyObject)));
        a.setToValue(Some(&*(to as *const CGColor as *const AnyObject)));
    }
    a.setDuration(seconds);
    a.setAutoreverses(true);
    a.setRepeatCount(f32::INFINITY);
    a.setBeginTime(begin);
    // SAFETY: a constant Core Animation defines.
    a.setTimingFunction(Some(&CAMediaTimingFunction::functionWithName(unsafe {
        kCAMediaTimingFunctionEaseInEaseOut
    })));
    layer.addAnimation_forKey(&a, Some(&NSString::from_str(key_path)));
}

/// A color blended toward white by `f`.
pub fn lighter(rgb: u32, f: f64) -> CFRetained<CGColor> {
    let (r, g, b) = parts(rgb);
    rgba(r + (1.0 - r) * f, g + (1.0 - g) * f, b + (1.0 - b) * f, 1.0)
}

/// A path being drawn, in a layer's coordinates (y up).
pub struct Path(pub CFRetained<CGMutablePath>);

impl Default for Path {
    fn default() -> Self {
        Self(CGMutablePath::new())
    }
}

impl Path {
    /// A new, empty path.
    pub fn new() -> Self {
        Self::default()
    }
    /// Moves to (x, y).
    pub fn move_to(self, x: f64, y: f64) -> Self {
        // SAFETY: no transform.
        unsafe { CGMutablePath::move_to_point(Some(&self.0), std::ptr::null(), x, y) };
        self
    }
    /// A line to (x, y).
    pub fn line_to(self, x: f64, y: f64) -> Self {
        // SAFETY: no transform.
        unsafe { CGMutablePath::add_line_to_point(Some(&self.0), std::ptr::null(), x, y) };
        self
    }
    /// An arc round (cx, cy).
    pub fn arc(self, cx: f64, cy: f64, r: f64, a0: f64, a1: f64, clockwise: bool) -> Self {
        // SAFETY: no transform.
        unsafe {
            CGMutablePath::add_arc(
                Some(&self.0),
                std::ptr::null(),
                cx,
                cy,
                r,
                a0,
                a1,
                clockwise,
            )
        };
        self
    }
    /// A corner rounded by `r`, from (x1, y1) toward (x2, y2).
    pub fn arc_to(self, x1: f64, y1: f64, x2: f64, y2: f64, r: f64) -> Self {
        // SAFETY: no transform.
        unsafe {
            CGMutablePath::add_arc_to_point(Some(&self.0), std::ptr::null(), x1, y1, x2, y2, r)
        };
        self
    }
    /// A rectangle rounded by `r`.
    pub fn rounded(self, x: f64, y: f64, w: f64, h: f64, r: f64) -> Self {
        let rect = CGRect::new(CGPoint::new(x, y), CGSize::new(w, h));
        let r = r.min(w / 2.0).min(h / 2.0);
        // SAFETY: no transform.
        unsafe { CGMutablePath::add_rounded_rect(Some(&self.0), std::ptr::null(), rect, r, r) };
        self
    }
    /// A rectangle.
    pub fn rect(self, x: f64, y: f64, w: f64, h: f64) -> Self {
        // SAFETY: no transform.
        unsafe {
            CGMutablePath::add_rect(
                Some(&self.0),
                std::ptr::null(),
                CGRect::new(CGPoint::new(x, y), CGSize::new(w, h)),
            )
        };
        self
    }
    /// An ellipse in a rectangle.
    pub fn ellipse(self, x: f64, y: f64, w: f64, h: f64) -> Self {
        let e = ellipse(x, y, w, h);
        // SAFETY: no transform.
        unsafe { CGMutablePath::add_path(Some(&self.0), std::ptr::null(), Some(&e)) };
        self
    }
    /// Closes the shape.
    pub fn close(self) -> Self {
        CGMutablePath::close_subpath(Some(&self.0));
        self
    }
    /// The path.
    pub fn path(&self) -> &CGPath {
        &self.0
    }
    /// Whether (x, y) is in it.
    pub fn contains(&self, x: f64, y: f64, even_odd: bool) -> bool {
        // SAFETY: no transform.
        unsafe {
            CGPath::contains_point(
                Some(&self.0),
                std::ptr::null(),
                CGPoint::new(x, y),
                even_odd,
            )
        }
    }
}

/// An ellipse.
pub fn ellipse(x: f64, y: f64, w: f64, h: f64) -> CFRetained<CGPath> {
    // SAFETY: no transform.
    unsafe {
        CGPath::with_ellipse_in_rect(
            CGRect::new(CGPoint::new(x, y), CGSize::new(w, h)),
            std::ptr::null(),
        )
    }
}

/// HudKata's mark, about `r` round, centered on (cx, cy), y up: a visor's arc over a window docked to
/// its edge, and a chevron.
pub fn mark(cx: f64, cy: f64, r: f64) -> Path {
    use std::f64::consts::PI;
    let a0 = PI * 20.0 / 180.0;
    let (x0, y0) = (cx + r * a0.cos(), cy - r * 0.1 + r * a0.sin());
    Path::new()
        .move_to(x0, y0)
        .arc(cx, cy - r * 0.1, r, a0, PI * 160.0 / 180.0, false)
        .rounded(cx - r * 0.62, cy - r * 0.38, r * 1.24, r * 0.8, r * 0.12)
        .move_to(cx - r * 0.62, cy + r * 0.16)
        .line_to(cx + r * 0.62, cy + r * 0.16)
        .move_to(cx - r * 0.3, cy - r * 0.78)
        .line_to(cx, cy - r * 0.55)
        .line_to(cx + r * 0.3, cy - r * 0.78)
}

/// A shape layer.
pub fn shape(
    path: &Path,
    fill: Option<&CGColor>,
    stroke: Option<&CGColor>,
    line: f64,
) -> Retained<CAShapeLayer> {
    let s = CAShapeLayer::new();
    s.setPath(Some(path.path()));
    s.setFillColor(fill);
    s.setStrokeColor(stroke);
    s.setLineWidth(line);
    // SAFETY: constants Core Animation defines.
    unsafe {
        s.setLineCap(kCALineCapRound);
        s.setLineJoin(kCALineJoinRound);
    }
    s
}

/// A text layer: `text`, centered in `frame` (y up), `size` points, bold or of `weight`.
pub fn text(
    text: &str,
    frame: CGRect,
    size: f64,
    weight: Option<f64>,
    fg: &CGColor,
    scale: f64,
) -> Retained<CATextLayer> {
    let t = CATextLayer::new();
    let s = NSString::from_str(text);
    let font: Retained<NSFont> = match weight {
        Some(w) => NSFont::systemFontOfSize_weight(size, w),
        None => NSFont::boldSystemFontOfSize(size),
    };
    // SAFETY: a string and an NSFont are what a text layer takes.
    unsafe {
        t.setString(Some(&*(Retained::as_ptr(&s) as *const AnyObject)));
        t.setFont(Some(&*(Retained::as_ptr(&font) as *const CFType)));
        t.setAlignmentMode(kCAAlignmentCenter);
    }
    t.setFontSize(size);
    t.setForegroundColor(Some(fg));
    t.setContentsScale(scale);
    t.setFrame(frame);
    t
}

/// Sets a layer's value at `key_path` (a scale, say), as Key-Value Coding does.
pub fn set_value(layer: &CALayer, key_path: &str, value: f64) {
    let n = NSNumber::new_f64(value);
    let k = NSString::from_str(key_path);
    // SAFETY: CALayer takes any key path through Key-Value Coding.
    let _: () = unsafe { msg_send![layer, setValue: &*n, forKeyPath: &*k] };
}

/// The device-dependent bits of an event's modifier flags (IOKit's `IOLLEvent.h`): which side's key
/// holds each modifier (R3.6).
mod side {
    pub const LEFT_CTRL: usize = 0x0000_0001;
    pub const LEFT_SHIFT: usize = 0x0000_0002;
    pub const RIGHT_SHIFT: usize = 0x0000_0004;
    pub const LEFT_CMD: usize = 0x0000_0008;
    pub const RIGHT_CMD: usize = 0x0000_0010;
    pub const LEFT_OPTION: usize = 0x0000_0020;
    pub const RIGHT_OPTION: usize = 0x0000_0040;
    pub const RIGHT_CTRL: usize = 0x0000_2000;
    pub const LEFT: usize = LEFT_CTRL | LEFT_SHIFT | LEFT_CMD | LEFT_OPTION;
    pub const RIGHT: usize = RIGHT_CTRL | RIGHT_SHIFT | RIGHT_CMD | RIGHT_OPTION;
}

/// The modifiers an event holds, and which side's keys hold them (R3.6).
pub fn modifiers(f: NSEventModifierFlags) -> Modifiers {
    Modifiers {
        cmd: f.contains(NSEventModifierFlags::Command),
        ctrl: f.contains(NSEventModifierFlags::Control),
        option: f.contains(NSEventModifierFlags::Option),
        shift: f.contains(NSEventModifierFlags::Shift),
        function: f.contains(NSEventModifierFlags::Function),
        left: f.0 & side::LEFT != 0,
        right: f.0 & side::RIGHT != 0,
    }
}

/// A key event as the core has it.
pub fn key(e: &NSEvent) -> KeyPress {
    let key = match e.keyCode() {
        53 => Key::Escape,
        36 | 76 => Key::Return,
        51 => Key::Delete,
        117 => Key::ForwardDelete,
        126 => Key::Up,
        125 => Key::Down,
        123 => Key::Left,
        124 => Key::Right,
        48 => Key::Tab,
        _ => e
            .charactersIgnoringModifiers()
            .and_then(|s| s.to_string().chars().next())
            .filter(|c| c.is_ascii_alphanumeric())
            .map(Key::Char)
            .unwrap_or(Key::Other),
    };
    let mut mods = modifiers(e.modifierFlags());
    // Arrows carry Fn; it means nothing here.
    mods.function = false;
    KeyPress { key, mods }
}
