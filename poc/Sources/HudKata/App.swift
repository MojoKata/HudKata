// HudKata as an app (HudKata.app, from the `dev` draft release): its menu bar item, and asking for the
// two permissions it needs when it doesn't have them.
import AppKit

/// The menu bar item: how to use the HUD, and Quit, which brings the window back first (R7.3).
@MainActor
final class StatusMenu: NSObject {
    private let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
    private let onQuit: () -> Void

    init(quit: @escaping () -> Void) {
        onQuit = quit
        super.init()
        // HudKata's mark, as a template image the menu bar tints.
        let mark = NSImage(size: NSSize(width: 18, height: 18), flipped: false) { _ in
            var at = CGAffineTransform(translationX: 9, y: 9.5)
            guard let path = Shapes.mark(7.2).copy(using: &at) else { return false }
            let b = NSBezierPath(cgPath: path)
            b.lineWidth = 1.6
            b.lineCapStyle = .round
            b.lineJoinStyle = .round
            NSColor.black.setStroke()
            b.stroke()
            return true
        }
        mark.isTemplate = true
        item.button?.image = mark
        let menu = NSMenu()
        for line in ["Cmd, Cmd (or Ctrl, Ctrl, or Option, Option), or a click on", "the HUD window: HUD mode. Then an arrow makes the focused",
                     "window a HUD on that edge, ⌫ gives it back, 1–9, 0 and A–Z", "slide one in or out, Esc slides the focused one out."] {
            let entry = NSMenuItem(title: line, action: nil, keyEquivalent: "")
            entry.isEnabled = false
            menu.addItem(entry)
        }
        menu.addItem(.separator())
        let quit = NSMenuItem(title: "Quit HudKata-POC", action: #selector(quitChosen), keyEquivalent: "q")
        quit.target = self
        menu.addItem(quit)
        item.menu = menu
    }

    @objc private func quitChosen() { onQuit() }
}

@MainActor
enum Permissions {
    /// Asks macOS for whichever of the two is missing (each adds HudKata to its list in System
    /// Settings), and says what to do: turn HudKata on in both, then open it again.
    static func ask(accessibility: Bool) {
        if !accessibility {
            _ = AXIsProcessTrustedWithOptions([kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String: true] as CFDictionary)
        }
        if !CGPreflightScreenCaptureAccess() { _ = CGRequestScreenCaptureAccess() }
        NSApp.activate()
        let alert = NSAlert()
        alert.messageText = "HudKata-POC needs two permissions"
        alert.informativeText = """
            In System Settings › Privacy & Security, turn on HudKata-POC under Accessibility and under \
            Screen & System Audio Recording, then open HudKata-POC again.

            If HudKata-POC is listed and turned on but still asks, an older build's permissions are \
            in the way: remove HudKata-POC from both lists (the − button), then open it again.
            """
        alert.addButton(withTitle: "Open Accessibility")
        alert.addButton(withTitle: "Open Screen Recording")
        alert.addButton(withTitle: "Quit")
        switch alert.runModal() {
        case .alertFirstButtonReturn:
            NSWorkspace.shared.open(URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")!)
        case .alertSecondButtonReturn:
            NSWorkspace.shared.open(URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture")!)
        default:
            break
        }
    }
}
