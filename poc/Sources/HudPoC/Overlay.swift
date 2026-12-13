// The overlay (A2.5): a panel over the main display below the menu bar, that takes no clicks or focus,
// holding the window's picture in a layer that Core Animation slides.
import AppKit
import QuartzCore

@MainActor
final class Overlay {
    let panel: NSPanel
    let picture = CALayer()
    /// The display's height and the menu bar's, to turn Accessibility's frames (top-left origin)
    /// into the panel's (bottom-left origin).
    let displayHeight: CGFloat
    let panelHeight: CGFloat

    init(display d: Display) {
        displayHeight = d.height
        panelHeight = d.height - d.menuBar
        // Below the menu bar, so a picture slides out from under it (R4.2.2), and its top edge clips;
        // and below the Dock, as the real windows are (round 3: a picture over the Dock's edge showed).
        let frame = NSRect(x: 0, y: 0, width: d.width, height: panelHeight)
        panel = NSPanel(contentRect: frame, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        panel.level = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.dockWindow)) - 1)
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = false
        panel.ignoresMouseEvents = true
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary]
        let view = NSView(frame: NSRect(origin: .zero, size: frame.size))
        view.wantsLayer = true
        view.layer?.masksToBounds = true
        panel.contentView = view
        picture.anchorPoint = .zero
        picture.contentsGravity = .resize
        picture.shadowColor = CGColor(gray: 0, alpha: 1)
        picture.shadowOpacity = 0.35
        picture.shadowRadius = 18
        picture.shadowOffset = CGSize(width: 0, height: -8)
        view.layer?.addSublayer(picture)
    }

    /// The panel's position for a window at `axFrame` (Accessibility's coordinates).
    func position(of axFrame: CGRect) -> CGPoint {
        CGPoint(x: axFrame.minX, y: displayHeight - axFrame.maxY)
    }

    /// Where the picture rests fully beyond the top edge: its bottom at the panel's top.
    func aboveTop(of axFrame: CGRect) -> CGPoint {
        CGPoint(x: axFrame.minX, y: panelHeight)
    }

    /// Shows `image` at `axFrame`, at once, or, given `at`, at that point of the panel.
    func show(_ image: CGImage, at axFrame: CGRect, scale: CGFloat, from point: CGPoint? = nil) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        picture.contents = image
        picture.contentsScale = scale
        picture.bounds = CGRect(origin: .zero, size: axFrame.size)
        picture.position = point ?? position(of: axFrame)
        picture.isHidden = false
        CATransaction.commit()
        panel.orderFrontRegardless()
        CATransaction.flush()
    }

    /// Slides the picture to `to` over `seconds`, easing as given, and pumps the run loop until it ends.
    func slide(to: CGPoint, seconds: Double, timing: CAMediaTimingFunctionName) {
        CATransaction.begin()
        CATransaction.setAnimationDuration(seconds)
        CATransaction.setAnimationTimingFunction(CAMediaTimingFunction(name: timing))
        picture.position = to
        CATransaction.commit()
        CATransaction.flush()
        pump(seconds + 0.05)
    }

    func hide() {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        picture.isHidden = true
        CATransaction.commit()
        panel.orderOut(nil)
        CATransaction.flush()
    }
}
