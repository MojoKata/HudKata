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
    /// How the window went out of sight: its app hidden, or (an app with other windows) minimized
    /// while its app was hidden.
    private var away = "appHidden"
    /// What each press did, for the round's log.
    var events: [[String: Any]] = []
    /// Awaited after the picture is taken and before it shows (the round starts its recording here:
    /// a capture while its own recording runs never answers, round 4).
    var beforeSlide: (() async -> Void)?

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
        observe(w)
        return "bind \(AX.title(w)) of pid \(p)"
    }

    // MARK: Staying docked (R2.6, A2.8)

    private var observer: AXObserver?
    private var redockPending = false

    /// Hears the window being moved or resized, through Accessibility.
    private func observe(_ w: AXUIElement) {
        var created: AXObserver?
        let callback: AXObserverCallback = { _, _, notification, refcon in
            guard let refcon else { return }
            let hud = Unmanaged<Hud>.fromOpaque(refcon).takeUnretainedValue()
            let name = notification as String
            MainActor.assumeIsolated { hud.changed(name) }
        }
        guard AXObserverCreate(pid, callback, &created) == .success, let created else {
            log("hud: no observer")
            return
        }
        let refcon = Unmanaged.passUnretained(self).toOpaque()
        AXObserverAddNotification(created, w, kAXMovedNotification as CFString, refcon)
        AXObserverAddNotification(created, w, kAXResizedNotification as CFString, refcon)
        CFRunLoopAddSource(CFRunLoopGetMain(), AXObserverGetRunLoopSource(created), .defaultMode)
        observer = created
    }

    /// Where the window belongs: flush with the top edge, centered along it, at its own size.
    private func dockedOrigin(for size: CGSize) -> CGPoint {
        CGPoint(x: ((display.width - size.width) / 2).rounded(), y: display.menuBar)
    }

    /// A move or resize the HUD didn't make: once the mouse is let go, the window goes back to its
    /// edge, keeping a new size. macOS can't stop another app's window from moving (A2.8).
    private func changed(_ notification: String) {
        guard !busy, shown, !redockPending, window != nil else { return }
        redockPending = true
        Task { @MainActor in
            while NSEvent.pressedMouseButtons != 0 { try? await Task.sleep(nanoseconds: 8_000_000) }
            let released = now()
            defer { redockPending = false }
            guard let w = window, let current = AX.frame(w) else { return }
            let target = dockedOrigin(for: current.size)
            guard abs(current.minX - target.x) > 0.5 || abs(current.minY - target.y) > 0.5 else { return }
            AX.setPosition(w, target)
            frame = AX.frame(w) ?? frame
            let event: [String: Any] = ["did": "redock after \(notification)", "from": rect(current), "to": rect(frame),
                                        "msAfterRelease": round2(ms(since: released))]
            events.append(event)
            log("hud: \(event)")
        }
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
        await beforeSlide?()
        overlay.show(picture, at: frame, scale: display.scale)
        pump(0.03)
        let others = AX.windows(pid: pid).filter { AX.frame($0) != nil && AX.minimized($0) != true }.count - 1
        if others > 0 {
            // Only this window goes: minimized while its app is hidden, so the Dock's animation can't be
            // seen; the app's other windows are gone for a moment (round 4: 50–70 ms).
            away = "minimizedWhileHidden"
            setHidden(true)
            AX.setMinimized(w, true)
            wait { AX.minimized(w) == true }
            setHidden(false)
        } else {
            away = "appHidden"
            setHidden(true)
        }
        pump(0.05)
        overlay.slide(to: overlay.aboveTop(of: frame), seconds: 0.2, timing: .easeIn)
        overlay.hide()
        shown = false
        return "out (\(away), \(others) other windows)"
    }

    /// The picture down from above the edge, the app shown under it, then the picture gone.
    private func slideIn() async -> String {
        guard let w = window, let picture else { return "in: no window" }
        await beforeSlide?()
        overlay.show(picture, at: frame, scale: display.scale, from: overlay.aboveTop(of: frame))
        pump(0.02)
        overlay.slide(to: overlay.position(of: frame), seconds: 0.2, timing: .easeOut)
        if away == "minimizedWhileHidden" {
            // Restored while its app is hidden; it plays its grow-in within its own frame once the app
            // shows (round 4: about 440 ms later), under the picture, which waits for it.
            setHidden(true)
            AX.setMinimized(w, false)
            wait { AX.minimized(w) == false }
            setHidden(false)
            AX.raise(w)
            NSRunningApplication(processIdentifier: pid)?.activate()
            pump(0.8)
        } else {
            setHidden(false)
            AX.raise(w)
            NSRunningApplication(processIdentifier: pid)?.activate()
            pump(0.1)
        }
        overlay.hide()
        shown = true
        return "in (\(away))"
    }

    private func setHidden(_ on: Bool) {
        AXUIElementSetAttributeValue(axApp, kAXHiddenAttribute as CFString, on ? kCFBooleanTrue : kCFBooleanFalse)
        wait { (AX.attribute(axApp, kAXHiddenAttribute) as? Bool) == on }
    }

    private func wait(_ done: () -> Bool) {
        let t0 = now()
        while !done() && ms(since: t0) < 2000 { pump(0.005) }
    }

    /// Brings the window back into view, as quitting must (R7.3).
    func restore() {
        guard let w = window, !shown else { return }
        if away == "minimizedWhileHidden" { AX.setMinimized(w, false) }
        AXUIElementSetAttributeValue(axApp, kAXHiddenAttribute as CFString, kCFBooleanFalse)
        shown = true
    }
}
