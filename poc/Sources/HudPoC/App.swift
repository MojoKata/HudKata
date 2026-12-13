// HudPoC as an app (HudPoC.app, from the `dev` draft release): its menu bar item, and asking for the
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
        item.button?.title = "HUD"
        let menu = NSMenu()
        for line in ["Cmd, Cmd (or Ctrl, Ctrl, or Option, Option), or a click on", "the HUD window: HUD mode. Then H makes the focused window",
                     "a HUD (or gives it back), 1–9 slide one in or out, Esc closes."] {
            let entry = NSMenuItem(title: line, action: nil, keyEquivalent: "")
            entry.isEnabled = false
            menu.addItem(entry)
        }
        menu.addItem(.separator())
        let quit = NSMenuItem(title: "Quit HudPoC", action: #selector(quitChosen), keyEquivalent: "q")
        quit.target = self
        menu.addItem(quit)
        item.menu = menu
    }

    @objc private func quitChosen() { onQuit() }
}

@MainActor
enum Permissions {
    /// Asks macOS for whichever of the two is missing (each adds HudPoC to its list in System
    /// Settings), and says what to do: turn HudPoC on in both, then open it again.
    static func ask(accessibility: Bool) {
        if !accessibility {
            _ = AXIsProcessTrustedWithOptions([kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String: true] as CFDictionary)
        }
        if !CGPreflightScreenCaptureAccess() { _ = CGRequestScreenCaptureAccess() }
        NSApp.activate()
        let alert = NSAlert()
        alert.messageText = "HudPoC needs two permissions"
        alert.informativeText = """
            In System Settings › Privacy & Security, turn on HudPoC under Accessibility and under \
            Screen & System Audio Recording, then open HudPoC again.

            If HudPoC is listed and turned on but still asks, an older build's permissions are \
            in the way: remove HudPoC from both lists (the − button), then open it again.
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
