// The overlay (A2.5): a panel over the main display below the menu bar, that takes no clicks or focus,
// holding the window's picture in a layer that Core Animation slides.
import AppKit
import QuartzCore

enum Edge: String, CaseIterable { case top, bottom, left, right }

@MainActor
final class Overlay {
    let panel: NSPanel
    let picture = CALayer()
    /// The display's size and the menu bar's height, to turn Accessibility's frames (top-left origin)
    /// into the panel's (bottom-left origin).
    let displayWidth: CGFloat
    let displayHeight: CGFloat
    let panelHeight: CGFloat
    /// Where the window is in the picture, in points from the picture's top left: the picture may
    /// hold the window's shadow around it.
    private var windowInPicture = CGRect.zero

    init(display d: Display) {
        displayWidth = d.width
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
        view.layer?.addSublayer(picture)
    }

    /// The picture's origin in the panel when the window it holds is at `axFrame`.
    func position(of axFrame: CGRect) -> CGPoint {
        let size = picture.bounds.size
        return CGPoint(x: axFrame.minX - windowInPicture.minX,
                       y: displayHeight - axFrame.maxY - (size.height - windowInPicture.maxY))
    }

    /// Where the picture rests fully beyond `edge`, shadow and all, moving straight from `axFrame`.
    func beyond(_ edge: Edge, of axFrame: CGRect) -> CGPoint {
        let at = position(of: axFrame), size = picture.bounds.size
        switch edge {
        case .top: return CGPoint(x: at.x, y: panelHeight)
        case .bottom: return CGPoint(x: at.x, y: -size.height)
        case .left: return CGPoint(x: -size.width, y: at.y)
        case .right: return CGPoint(x: displayWidth, y: at.y)
        }
    }

    /// Shows `image` with the window at `axFrame`, at once, or, given `beyond`, with the picture fully
    /// past that edge. `window` is where the window is in the picture (all of it, if not given).
    func show(_ image: CGImage, window: CGRect? = nil, at axFrame: CGRect, scale: CGFloat, beyond edge: Edge? = nil) {
        let size = CGSize(width: CGFloat(image.width) / scale, height: CGFloat(image.height) / scale)
        windowInPicture = window ?? CGRect(origin: .zero, size: size)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        picture.contents = image
        picture.contentsScale = scale
        picture.bounds = CGRect(origin: .zero, size: size)
        picture.position = edge.map { beyond($0, of: axFrame) } ?? position(of: axFrame)
        picture.isHidden = false
        CATransaction.commit()
        panel.orderFrontRegardless()
        CATransaction.flush()
    }

    /// Where the picture slides out of the top edge (round 3's spikes).
    func aboveTop(of axFrame: CGRect) -> CGPoint { beyond(.top, of: axFrame) }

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
