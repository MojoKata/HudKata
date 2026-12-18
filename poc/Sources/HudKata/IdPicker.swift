// The id picker (R10.6; the owner, Dec 17; docs/mockups/hud-mode, 7): a disc in LCARS's style on a
// HUD's window, the digits in its navy core in four rows (0 1, 2 3 4, 5 6 7, 8 9), the letters on two
// rings of 13 round it, A at 12 o'clock, clockwise. The HUD's id pulses; the other HUDs' are dimmed and
// can't be picked. A key or a click picks an id and closes it; Enter or Esc closes it as it is. And the
// short notice that a HUD's window has gone (R2.4).
import AppKit
import Carbon
import QuartzCore

/// The picker's content: its keys, its clicks (the first one too), and the mouse coming in.
final class PickerView: NSView {
    var onKey: ((NSEvent) -> Void)?
    var onClick: ((CGPoint) -> Void)?
    var onEnter: (() -> Void)?
    /// The disc's radius: clicks outside it pass through.
    var radius: CGFloat = 0
    private var tracking: NSTrackingArea?
    override var acceptsFirstResponder: Bool { true }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func hitTest(_ point: NSPoint) -> NSView? {
        let p = convert(point, from: superview)
        return hypot(p.x - bounds.midX, p.y - bounds.midY) <= radius ? self : nil
    }
    override func keyDown(with event: NSEvent) { onKey?(event) }
    override func mouseDown(with event: NSEvent) {}
    override func mouseUp(with event: NSEvent) { onClick?(convert(event.locationInWindow, from: nil)) }
    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let tracking { removeTrackingArea(tracking) }
        let t = NSTrackingArea(rect: bounds, options: [.mouseEnteredAndExited, .mouseMoved, .activeAlways, .inVisibleRect],
                               owner: self, userInfo: nil)
        addTrackingArea(t)
        tracking = t
    }
    override func mouseEntered(with event: NSEvent) { onEnter?() }
    override func mouseMoved(with event: NSEvent) { onEnter?() }
}

@MainActor
final class IdPicker {
    /// The core's radius, a ring's depth, the navy between pieces; a digit's width and height, and from
    /// one digit's middle to the next's (the owner, Dec 17: a bit more room between the digits, the core
    /// no larger).
    static let core: CGFloat = 84, depth: CGFloat = 46, gap: CGFloat = 4
    static let pill: CGFloat = 30, pillHeight: CGFloat = 30, pitch: CGFloat = 40
    static var radius: CGFloat { core + 2 * depth + gap }
    private static let rows = ["01", "234", "567", "89"]

    private let panel: KeyPanel
    private let view = PickerView()
    private var timer: Timer?
    /// The HUD's id's number, and the other HUDs'.
    private(set) var current = 0
    private var used: Set<Int> = []
    /// Each id's piece, in the view's coordinates (y up), for clicks.
    private var pieces: [(number: Int, path: CGPath)] = []
    var onPick: ((Int) -> Void)?
    var onClose: (() -> Void)?
    /// How it last closed, and whether the mouse came in, for the round.
    private(set) var closedBy = ""
    private(set) var mouseCameIn = false

    var isOpen: Bool { panel.isVisible }
    var isKey: Bool { panel.isKeyWindow }
    /// Where it is on the display (Accessibility's coordinates), for the round.
    var frameOnDisplay: CGRect {
        let f = panel.frame
        return CGRect(x: f.minX, y: Hud.mainHeight - f.maxY, width: f.width, height: f.height)
    }

    init() {
        panel = KeyPanel(contentRect: NSRect(x: 0, y: 0, width: 100, height: 100), styleMask: [.borderless, .nonactivatingPanel],
                         backing: .buffered, defer: false)
        // Above other windows and the frames, below the Dock and the menu bar, as the HUD window is.
        panel.level = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.dockWindow)) - 1)
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        panel.becomesKeyOnlyIfNeeded = false
        view.wantsLayer = true
        panel.contentView = view
        view.onKey = { [weak self] e in self?.key(e) }
        view.onClick = { [weak self] p in self?.click(p) }
        view.onEnter = { [weak self] in self?.mouseIn() }
    }

    /// Opens on `center` (Accessibility's coordinates), moved to stay on its display, for the HUD whose
    /// id is `current`, `used` the other HUDs'. `autoClose`: gone after 5 seconds, unless the mouse
    /// comes in.
    func open(current: Int, used: Set<Int>, center: CGPoint, autoClose: Bool) {
        self.current = current
        self.used = used
        closedBy = ""
        mouseCameIn = false
        let r = Self.radius + 2
        func ax(_ f: NSRect) -> CGRect { CGRect(x: f.minX, y: Hud.mainHeight - f.maxY, width: f.width, height: f.height) }
        let screen = NSScreen.screens.first { ax($0.frame).contains(center) } ?? NSScreen.screens[0]
        let room = ax(screen.visibleFrame)
        let c = CGPoint(x: min(max(center.x, room.minX + r), room.maxX - r), y: min(max(center.y, room.minY + r), room.maxY - r))
        panel.setFrame(NSRect(x: c.x - r, y: Hud.mainHeight - c.y - r, width: 2 * r, height: 2 * r), display: false)
        view.frame = NSRect(x: 0, y: 0, width: 2 * r, height: 2 * r)
        view.radius = Self.radius
        draw()
        panel.makeKeyAndOrderFront(nil)
        panel.makeFirstResponder(view)
        timer?.invalidate()
        timer = nil
        guard autoClose else { return }
        timer = Timer.scheduledTimer(withTimeInterval: 5, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated { self?.close(by: "5 seconds") }
        }
    }

    func close(by: String) {
        guard isOpen else { return }
        timer?.invalidate()
        timer = nil
        closedBy = by
        panel.orderOut(nil)
        onClose?()
    }

    private func mouseIn() {
        guard isOpen else { return }
        mouseCameIn = true
        timer?.invalidate()
        timer = nil
    }

    private func key(_ e: NSEvent) {
        switch Int(e.keyCode) {
        case kVK_Escape: return close(by: "Esc")
        case kVK_Return, kVK_ANSI_KeypadEnter: return close(by: "Enter")
        default: break
        }
        guard e.modifierFlags.intersection([.command, .control, .option]).isEmpty,
              let n = Hud.number(ofLabel: e.charactersIgnoringModifiers ?? "") else { return }
        pick(n)
    }

    private func click(_ p: CGPoint) {
        guard let n = pieces.first(where: { $0.path.contains(p) })?.number else { return }
        pick(n)
    }

    /// Id `n`, unless another HUD has it: the HUD's, and the picker closes.
    private func pick(_ n: Int) {
        guard !used.contains(n) else { return }
        if n != current { onPick?(n) }
        close(by: "picked \(Hud.label(n))")
    }

    /// The middle of id `n`'s piece on the display (Accessibility's coordinates), for the round's clicks.
    func pieceOnScreen(_ n: Int) -> CGPoint? {
        guard let path = pieces.first(where: { $0.number == n })?.path else { return nil }
        let b = path.boundingBox
        let f = panel.frame
        return CGPoint(x: f.minX + b.midX, y: Hud.mainHeight - (f.minY + b.midY))
    }

    // MARK: Drawing

    private func draw() {
        guard let root = view.layer else { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        root.sublayers?.forEach { $0.removeFromSuperlayer() }
        pieces = []
        let c = CGPoint(x: view.bounds.midX, y: view.bounds.midY)
        let disc = CAShapeLayer()
        disc.path = CGPath(ellipseIn: CGRect(x: c.x - Self.radius, y: c.y - Self.radius, width: Self.radius * 2, height: Self.radius * 2),
                           transform: nil)
        disc.fillColor = Palette.navy.withAlphaComponent(0.98).cgColor
        root.addSublayer(disc)
        // The letters: two rings of 13, A's middle at 12 o'clock, then clockwise, the inner ring first.
        let span = 2 * CGFloat.pi / 13
        for k in 0..<2 {
            let r0 = Self.core + CGFloat(k) * Self.depth + Self.gap, r1 = Self.core + CGFloat(k + 1) * Self.depth
            let rm = (r0 + r1) / 2
            let trim = Self.gap / 2 / rm
            for j in 0..<13 {
                let n = 11 + k * 13 + j
                let am = .pi / 2 - CGFloat(j) * span
                let a0 = am - span / 2 + trim, a1 = am + span / 2 - trim
                let path = CGMutablePath()
                path.addArc(center: c, radius: r1, startAngle: a0, endAngle: a1, clockwise: false)
                path.addArc(center: c, radius: r0, startAngle: a1, endAngle: a0, clockwise: true)
                path.closeSubpath()
                add(n, path: path, at: CGPoint(x: c.x + rm * cos(am), y: c.y + rm * sin(am)), size: 20, to: root)
            }
        }
        // The digits in the core, in rows of 2, 3, 3 and 2, the top row first.
        for (r, row) in Self.rows.enumerated() {
            let y = c.y + (1.5 - CGFloat(r)) * (Self.pillHeight + 4)
            for (i, ch) in row.enumerated() {
                guard let n = Hud.number(ofLabel: String(ch)) else { continue }
                let x = c.x + (CGFloat(i) - CGFloat(row.count - 1) / 2) * Self.pitch
                let box = CGRect(x: x - Self.pill / 2, y: y - Self.pillHeight / 2, width: Self.pill, height: Self.pillHeight)
                let path = CGPath(roundedRect: box, cornerWidth: Self.pillHeight / 2, cornerHeight: Self.pillHeight / 2, transform: nil)
                add(n, path: path, at: CGPoint(x: x, y: y), size: 19, to: root)
            }
        }
        CATransaction.commit()
    }

    /// Id `n`'s piece and its id: in its color, dimmed if another HUD has it, pulsing if it's the HUD's.
    private func add(_ n: Int, path: CGPath, at p: CGPoint, size: CGFloat, to root: CALayer) {
        pieces.append((n, path))
        let color = Hud.color(n)
        let shape = CAShapeLayer()
        shape.path = path
        let taken = used.contains(n)
        shape.fillColor = (taken ? Palette.muted(color) : color).cgColor
        root.addSublayer(shape)
        if n == current {
            let pulse = CABasicAnimation(keyPath: "fillColor")
            pulse.fromValue = color.cgColor
            pulse.toValue = (color.blended(withFraction: 0.45, of: .white) ?? color).cgColor
            pulse.duration = 0.7
            pulse.autoreverses = true
            pulse.repeatCount = .infinity
            pulse.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
            shape.add(pulse, forKey: "pulse")
        }
        let text = CATextLayer()
        text.string = Hud.label(n)
        text.font = NSFont.systemFont(ofSize: size, weight: .heavy)
        text.fontSize = size
        text.foregroundColor = (taken ? NSColor(srgbRed: 0.59, green: 0.61, blue: 0.71, alpha: 1) : Palette.navy).cgColor
        text.alignmentMode = .center
        text.contentsScale = NSScreen.main?.backingScaleFactor ?? 2
        text.frame = CGRect(x: p.x - 16, y: p.y - size * 0.68, width: 32, height: size * 1.3)
        root.addSublayer(text)
    }
}

/// A short notice near a HUD's edge (R2.4): what it says, for 2.5 seconds, then it fades.
@MainActor
final class Notice {
    private let panel: NSPanel
    private let text = CATextLayer()
    private var hideAt: DispatchWorkItem?
    /// What it last said, for the round.
    private(set) var lastShown: String?

    init() {
        panel = NSPanel(contentRect: NSRect(x: 0, y: 0, width: 360, height: 44), styleMask: [.borderless, .nonactivatingPanel],
                        backing: .buffered, defer: false)
        panel.level = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.dockWindow)) - 1)
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.ignoresMouseEvents = true
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        let v = NSView()
        v.wantsLayer = true
        v.layer?.backgroundColor = Palette.navy.withAlphaComponent(0.94).cgColor
        v.layer?.cornerRadius = 22
        text.fontSize = 15
        text.font = NSFont.systemFont(ofSize: 15, weight: .semibold)
        text.foregroundColor = Palette.orange.cgColor
        text.alignmentMode = .center
        text.contentsScale = NSScreen.main?.backingScaleFactor ?? 2
        v.layer?.addSublayer(text)
        panel.contentView = v
    }

    func show(_ s: String, edge: Edge, on d: Display) {
        lastShown = s
        let w: CGFloat = 360, h: CGFloat = 44, inset: CGFloat = 24
        let midX = (d.visibleLeft + d.visibleRight) / 2, midY = (d.visibleTop + d.visibleBottom) / 2
        let center: CGPoint
        switch edge {
        case .top: center = CGPoint(x: midX, y: d.visibleTop + inset + h / 2)
        case .bottom: center = CGPoint(x: midX, y: d.visibleBottom - inset - h / 2)
        case .left: center = CGPoint(x: d.visibleLeft + inset + w / 2, y: midY)
        case .right: center = CGPoint(x: d.visibleRight - inset - w / 2, y: midY)
        }
        panel.setFrame(NSRect(x: center.x - w / 2, y: Hud.mainHeight - center.y - h / 2, width: w, height: h), display: false)
        panel.contentView?.frame = NSRect(x: 0, y: 0, width: w, height: h)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        text.string = s
        text.frame = CGRect(x: 12, y: (h - 20) / 2, width: w - 24, height: 20)
        CATransaction.commit()
        panel.alphaValue = 1
        panel.orderFrontRegardless()
        hideAt?.cancel()
        let item = DispatchWorkItem { [weak self] in
            MainActor.assumeIsolated {
                guard let self else { return }
                NSAnimationContext.runAnimationGroup({ ctx in
                    ctx.duration = 0.3
                    self.panel.animator().alphaValue = 0
                }, completionHandler: {
                    MainActor.assumeIsolated { self.panel.orderOut(nil) }
                })
            }
        }
        hideAt = item
        DispatchQueue.main.asyncAfter(deadline: .now() + 2.5, execute: item)
    }

    var isShown: Bool { panel.isVisible }
}
