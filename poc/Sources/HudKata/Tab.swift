// The HUD tab (R5.2, A2.3): where a parked window's corner stays on screen (macOS keeps 40 points of a
// window on screen at the left and right, 87 at the bottom), a small tab covers it: the HUD app's icon
// and a chevron to the edge it slides from, on the system's HUD material. It takes the clicks there,
// so the parked window can't be clicked, and a click on it slides the HUD back in.
import AppKit

/// The tab's content: every click inside it is the tab's (its image views would take them), and the
/// first one counts, though HudKata is never the active app (by default a first click only activates).
final class TabView: NSView {
    var onClick: (() -> Void)?
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func hitTest(_ point: NSPoint) -> NSView? { frame.contains(point) ? self : nil }
    override func mouseDown(with event: NSEvent) {}
    override func mouseUp(with event: NSEvent) { onClick?() }
}

@MainActor
final class Tab {
    private let panel: NSPanel
    private let effect = NSVisualEffectView()
    private let icon = NSImageView()
    private let chevron = NSImageView()
    var clicked: (() -> Void)?

    init() {
        panel = NSPanel(contentRect: NSRect(x: 0, y: 0, width: 56, height: 100),
                        styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        // The overlay's level: above other windows (the parked one too), below the Dock.
        panel.level = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.dockWindow)) - 1)
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary]
        effect.material = .hudWindow
        effect.blendingMode = .behindWindow
        effect.state = .active
        effect.wantsLayer = true
        effect.layer?.cornerRadius = 12
        // Rounded on its left: its right and bottom are the display's edges.
        effect.layer?.maskedCorners = [.layerMinXMinYCorner, .layerMinXMaxYCorner]
        effect.layer?.borderWidth = 1
        effect.layer?.borderColor = NSColor(white: 1, alpha: 0.18).cgColor
        icon.imageScaling = .scaleProportionallyUpOrDown
        chevron.contentTintColor = NSColor(white: 1, alpha: 0.85)
        chevron.imageScaling = .scaleProportionallyUpOrDown
        effect.addSubview(icon)
        effect.addSubview(chevron)
        let content = TabView()
        content.onClick = { [weak self] in self?.clicked?() }
        effect.autoresizingMask = [.width, .height]
        content.addSubview(effect)
        panel.contentView = content
        panel.becomesKeyOnlyIfNeeded = true
    }

    /// Shows the tab over `axRect` (Accessibility's coordinates), for `app`, whose HUD slides from
    /// `edge`, with its icon and chevron above `contentBottom`, the Dock's top where the Dock lies over
    /// the corner (it is above the tab, as it is above windows).
    func show(over axRect: CGRect, contentBottom: CGFloat, mainHeight: CGFloat, app: NSRunningApplication?, edge: Edge, hint: String) {
        let frame = NSRect(x: axRect.minX, y: mainHeight - axRect.maxY, width: axRect.width, height: axRect.height)
        let below = max(0, axRect.maxY - contentBottom)  // the tab's points under the Dock
        panel.setFrame(frame, display: false)
        effect.frame = NSRect(origin: .zero, size: frame.size)
        icon.image = app?.icon
        let symbol: String
        switch edge {
        case .top: symbol = "chevron.compact.up"
        case .bottom: symbol = "chevron.compact.down"
        case .left: symbol = "chevron.compact.left"
        case .right: symbol = "chevron.compact.right"
        }
        chevron.image = NSImage(systemSymbolName: symbol, accessibilityDescription: "slides from the \(edge.rawValue)")
        let side = min(28, frame.width - 12)
        icon.frame = NSRect(x: (frame.width - side) / 2, y: frame.height - side - 10, width: side, height: side)
        chevron.frame = NSRect(x: (frame.width - 18) / 2, y: frame.height - side - 30, width: 18, height: 14)
        chevron.isHidden = chevron.frame.minY < below + 4
        effect.toolTip = hint
        panel.orderFrontRegardless()
    }

    func hide() { panel.orderOut(nil) }
}
