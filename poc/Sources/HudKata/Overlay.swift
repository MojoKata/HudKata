// The overlay (A2.5): a panel over the main display below the menu bar, that takes no clicks or focus,
// holding the window's picture in a layer that Core Animation slides.
import AppKit
import QuartzCore

enum Edge: String, CaseIterable { case top, bottom, left, right }

@MainActor
final class Overlay {
    let panel: NSPanel
    let picture = CALayer()
    /// A frozen picture of the display over the app's other windows, under `picture`, while they blink
    /// with their hidden app (R5.2).
    let cover = CALayer()
    /// The display's size and the menu bar's height, to turn Accessibility's frames (top-left origin)
    /// into the panel's (bottom-left origin).
    let displayWidth: CGFloat
    let displayHeight: CGFloat
    let panelHeight: CGFloat
    /// The display's top left and bottom, in Accessibility's coordinates: any display, not only the main.
    let originX: CGFloat
    let bottomY: CGFloat
    let display: Display
    /// Where the window is in the picture, in points from the picture's top left: the picture may
    /// hold the window's shadow around it.
    private var windowInPicture = CGRect.zero
    /// The picture with its shadow, and the window alone, cut from it; and which one shows. Over the
    /// real window, the picture shows without its shadow, or the two shadows darken each other
    /// (round 7: 330–1,450 pixels changed at each handover).
    private var withShadow: CGImage?
    private var windowAlone: CGImage?
    private var full = CGRect.zero
    private var scale: CGFloat = 1
    private(set) var shadowShown = true
    /// Above every app's windows, below the Dock and the menu bar.
    static let top = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.dockWindow)) - 1)

    init(display d: Display) {
        display = d
        displayWidth = d.width
        displayHeight = d.height
        panelHeight = d.height - d.menuBar
        originX = d.originX
        bottomY = d.originY + d.height
        // Below the menu bar, so a picture slides out from under it (R4.2.2), and its top edge clips;
        // and below the Dock, as the real windows are (round 3: a picture over the Dock's edge showed).
        let frame = NSRect(x: d.originX, y: NSScreen.screens[0].frame.height - (d.originY + d.height), width: d.width, height: panelHeight)
        panel = NSPanel(contentRect: frame, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        panel.level = Self.top
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = false
        panel.ignoresMouseEvents = true
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary]
        panel.setFrame(frame, display: false)
        let view = NSView(frame: NSRect(origin: .zero, size: frame.size))
        view.wantsLayer = true
        view.layer?.masksToBounds = true
        panel.contentView = view
        cover.anchorPoint = .zero
        cover.contentsGravity = .resize
        cover.isHidden = true
        view.layer?.addSublayer(cover)
        picture.anchorPoint = .zero
        picture.contentsGravity = .resize
        view.layer?.addSublayer(picture)
    }

    /// The picture's origin in the panel when the window it holds is at `axFrame`.
    func position(of axFrame: CGRect) -> CGPoint {
        let size = picture.bounds.size
        return CGPoint(x: axFrame.minX - originX - windowInPicture.minX,
                       y: bottomY - axFrame.maxY - (size.height - windowInPicture.maxY))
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
    /// past that edge. `window` is where the window is in the picture (all of it, if not given). Given
    /// `above`, a window's number, the picture goes just above that window, under whatever covers it;
    /// otherwise above every app's windows.
    func show(_ image: CGImage, window: CGRect? = nil, at axFrame: CGRect, scale: CGFloat, beyond edge: Edge? = nil,
              shadow: Bool = true, above: CGWindowID? = nil) {
        self.scale = scale
        let size = CGSize(width: CGFloat(image.width) / scale, height: CGFloat(image.height) / scale)
        full = window ?? CGRect(origin: .zero, size: size)
        withShadow = image
        let cut = CGRect(x: full.minX * scale, y: full.minY * scale, width: full.width * scale, height: full.height * scale)
        windowAlone = window == nil ? image : image.cropping(to: cut.integral)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        picture.contentsScale = scale
        apply(shadow: shadow)
        picture.position = edge.map { beyond($0, of: axFrame) } ?? position(of: axFrame)
        picture.isHidden = false
        CATransaction.commit()
        if let above {
            panel.level = .normal
            panel.order(.above, relativeTo: Int(above))
        } else {
            panel.level = Self.top
            panel.orderFrontRegardless()
        }
        CATransaction.flush()
    }

    /// Shows the picture with its shadow or without, keeping the window where it is.
    func setShadow(_ on: Bool) {
        guard on != shadowShown else { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        swapShadow(on)
        CATransaction.commit()
        CATransaction.flush()
    }

    private func swapShadow(_ on: Bool) {
        guard on != shadowShown else { return }
        let windowOrigin = CGPoint(x: picture.position.x + windowInPicture.minX,
                                   y: picture.position.y + picture.bounds.height - windowInPicture.maxY)
        apply(shadow: on)
        picture.position = CGPoint(x: windowOrigin.x - windowInPicture.minX,
                                   y: windowOrigin.y - (picture.bounds.height - windowInPicture.maxY))
    }

    private func apply(shadow: Bool) {
        shadowShown = shadow
        if shadow, let withShadow {
            picture.contents = withShadow
            picture.bounds = CGRect(x: 0, y: 0, width: CGFloat(withShadow.width) / scale, height: CGFloat(withShadow.height) / scale)
            windowInPicture = full
        } else if let windowAlone {
            picture.contents = windowAlone
            picture.bounds = CGRect(origin: .zero, size: full.size)
            windowInPicture = CGRect(origin: .zero, size: full.size)
        }
    }

    /// Where the picture slides out of the top edge (round 3's spikes).
    func aboveTop(of axFrame: CGRect) -> CGPoint { beyond(.top, of: axFrame) }

    /// Where the picture was on screen, sampled through the last slide, and whether it was shown.
    private(set) var lastSlide: [String: Any] = [:]

    /// Slides the picture to `to` over `seconds`, easing as given, and pumps the run loop until it ends,
    /// sampling where the picture is on screen (its presentation layer) as it goes.
    func slide(to: CGPoint, seconds: Double, timing: CAMediaTimingFunctionName) {
        let from = picture.position
        CATransaction.begin()
        CATransaction.setAnimationDuration(seconds)
        CATransaction.setAnimationTimingFunction(CAMediaTimingFunction(name: timing))
        picture.position = to
        CATransaction.commit()
        CATransaction.flush()
        var samples: [[Double]] = []
        let t0 = now()
        while ms(since: t0) < (seconds + 0.05) * 1000 {
            pump(0.016)
            let p = picture.presentation()?.position ?? picture.position
            samples.append([round2(ms(since: t0)), round2(p.x), round2(p.y)])
        }
        lastSlide = ["from": point(from), "to": point(to), "samples": samples.count,
                     "distinctPositions": Set(samples.map { "\($0[1]),\($0[2])" }).count,
                     "hidden": picture.isHidden, "panelVisible": panel.isVisible, "hasContents": picture.contents != nil]
    }

    /// Shows `image`, the display as it is over `axRect`, at once, under the picture; with the picture's
    /// shadow on in the same frame, since the cover, taken without the HUD's window, holds none of the
    /// shadow the window casts on the others (round 9: 1,535 pixels went and came back).
    func showCover(_ image: CGImage, at axRect: CGRect, scale: CGFloat) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        swapShadow(true)
        cover.contents = image
        cover.contentsScale = scale
        cover.bounds = CGRect(origin: .zero, size: axRect.size)
        cover.position = CGPoint(x: axRect.minX - originX, y: bottomY - axRect.maxY)
        cover.isHidden = false
        CATransaction.commit()
        panel.orderFrontRegardless()
        CATransaction.flush()
    }

    func hideCover() {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        cover.isHidden = true
        cover.contents = nil
        CATransaction.commit()
        CATransaction.flush()
    }

    func hide() {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        cover.isHidden = true
        picture.isHidden = true
        CATransaction.commit()
        panel.orderOut(nil)
        CATransaction.flush()
    }
}
