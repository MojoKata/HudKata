// A HUD, as small as it can be: one global hotkey; the first press binds the focused window and docks
// it to the top edge (R4.4); each press after slides it out of the top edge or back in (R3.2), as a
// picture in the overlay, with its app hidden while it is out (rounds 2 and 3).
import AppKit
import Carbon
import QuartzCore

/// A global hotkey through Carbon's `RegisterEventHotKey` (A2.1), which needs no permission.
@MainActor
final class HotKey {
    static var pressed: (() -> Void)?
    private var ref: EventHotKeyRef?

    /// Ctrl+Option+Cmd+H by default.
    init?(keyCode: UInt32 = UInt32(kVK_ANSI_H), modifiers: UInt32 = UInt32(cmdKey | optionKey | controlKey)) {
        var spec = EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
        InstallEventHandler(GetApplicationEventTarget(), { _, _, _ in
            DispatchQueue.main.async { MainActor.assumeIsolated { HotKey.pressed?() } }
            return noErr
        }, 1, &spec, nil, nil)
        let id = EventHotKeyID(signature: OSType(0x4855_4450), id: 1) // "HUDP"
        let status = RegisterEventHotKey(keyCode, modifiers, id, GetApplicationEventTarget(), 0, &ref)
        guard status == noErr else {
            log("hotkey: RegisterEventHotKey failed: \(status)")
            return nil
        }
    }

    /// Presses Ctrl+Option+Cmd+H as a person would, through the HID event tap.
    static func press(keyCode: CGKeyCode = CGKeyCode(kVK_ANSI_H)) {
        let source = CGEventSource(stateID: .hidSystemState)
        let flags: CGEventFlags = [.maskCommand, .maskAlternate, .maskControl]
        for down in [true, false] {
            let event = CGEvent(keyboardEventSource: source, virtualKey: keyCode, keyDown: down)
            event?.flags = flags
            event?.post(tap: .cghidEventTap)
        }
    }
}

@MainActor
final class Hud {
    let display: Display
    private(set) var window: AXUIElement?
    private(set) var pid: pid_t = 0
    private(set) var frame: CGRect = .zero
    private(set) var shown = true
    private var busy = false
    private var picture: CGImage?
    private lazy var overlay = Overlay(display: display)
    /// What each press did, for the round's log.
    var events: [[String: Any]] = []

    init(display: Display) { self.display = display }

    func toggle() async {
        guard !busy else {
            log("hud: press ignored, busy")
            return
        }
        busy = true
        defer { busy = false }
        let t0 = now()
        let what: String
        if window == nil { what = bind() } else if shown { what = await slideOut() } else { what = await slideIn() }
        let event: [String: Any] = ["did": what, "ms": round2(ms(since: t0)), "frame": rect(window.flatMap(AX.frame))]
        events.append(event)
        log("hud: \(event)")
    }

    /// Binds the focused window and docks it: flush with the top edge, centered along it, at its own
    /// size, unless it is taller than the display below the menu bar (R4.4, R6.1).
    private func bind() -> String {
        let system = AXUIElementCreateSystemWide()
        guard let app = AX.attribute(system, kAXFocusedApplicationAttribute).map({ $0 as! AXUIElement }),
              let w = AX.attribute(app, kAXFocusedWindowAttribute).map({ $0 as! AXUIElement }),
              let size = AX.size(w) else { return "bind: no focused window" }
        var p: pid_t = 0
        AXUIElementGetPid(app, &p)
        var docked = size
        let room = display.height - display.menuBar
        if docked.height > room {
            docked.height = room
            AX.setSize(w, docked)
        }
        AX.setPosition(w, CGPoint(x: ((display.width - docked.width) / 2).rounded(), y: display.menuBar))
        window = w
        pid = p
        frame = AX.frame(w) ?? .zero
        shown = true
        return "bind \(AX.title(w)) of pid \(p)"
    }

    private var axApp: AXUIElement { AXUIElementCreateApplication(pid) }

    /// The picture over the window, the app hidden under it, then the picture up and out.
    private func slideOut() async -> String {
        guard let w = window, let current = AX.frame(w) else { return "out: no window" }
        frame = current
        do {
            guard let sc = try await Capture.scWindow(pid: pid, near: frame) else { return "out: no picture" }
            picture = try await Capture.still(sc, scale: display.scale, shadow: false)
        } catch {
            return "out: \(error)"
        }
        guard let picture else { return "out: no picture" }
        overlay.show(picture, at: frame, scale: display.scale)
        pump(0.03)
        AXUIElementSetAttributeValue(axApp, kAXHiddenAttribute as CFString, kCFBooleanTrue)
        pump(0.05)
        overlay.slide(to: overlay.aboveTop(of: frame), seconds: 0.2, timing: .easeIn)
        overlay.hide()
        shown = false
        return "out"
    }

    /// The picture down from above the edge, the app shown under it, then the picture gone.
    private func slideIn() async -> String {
        guard let w = window, let picture else { return "in: no window" }
        overlay.show(picture, at: frame, scale: display.scale, from: overlay.aboveTop(of: frame))
        pump(0.02)
        overlay.slide(to: overlay.position(of: frame), seconds: 0.2, timing: .easeOut)
        AXUIElementSetAttributeValue(axApp, kAXHiddenAttribute as CFString, kCFBooleanFalse)
        AX.raise(w)
        NSRunningApplication(processIdentifier: pid)?.activate()
        pump(0.1)
        overlay.hide()
        shown = true
        return "in"
    }

    /// Brings the window back into view, as quitting must (R7.3).
    func restore() {
        guard window != nil, !shown else { return }
        AXUIElementSetAttributeValue(axApp, kAXHiddenAttribute as CFString, kCFBooleanFalse)
        shown = true
    }
}
