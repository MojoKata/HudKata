// A HUD, as small as it can be: one global hotkey; the first press binds the focused window and docks
// it to its edge, the top by default (R4.4); each press after slides it out of that edge or back in
// (R3.2), as a picture of it, shadow and all, in the overlay, with the window out of sight while it is
// out (its app hidden, or, with the app's other windows, minimized while the app is hidden); and the
// window stays docked when the user drags it (R2.6).
import AppKit
import Carbon
import QuartzCore
import ScreenCaptureKit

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
    var edge: Edge = .top
    private(set) var window: AXUIElement?
    private(set) var pid: pid_t = 0
    private(set) var frame: CGRect = .zero
    private(set) var shown = true
    private var busy = false
    private var picture: CGImage?
    /// Where the window is in its picture, which holds its shadow around it.
    private var pictureWindow = CGRect.zero
    /// The window's number in the window server, to see it leave the screen and come back.
    private var windowNumber: CGWindowID = 0
    private lazy var overlay = Overlay(display: display)
    /// How the window went out of sight: its app hidden, or (an app with other windows) minimized
    /// while its app was hidden.
    private var away = "appHidden"
    /// What each press did, for the round's log.
    var events: [[String: Any]] = []
    /// Awaited after the picture is taken and before it shows (the round starts its recording here:
    /// a capture while its own recording runs never answers, round 5).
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
        if window == nil { what = bindFocused() } else if shown { what = await slideOut() } else { what = await slideIn() }
        let event: [String: Any] = ["did": what, "ms": round2(ms(since: t0)), "frame": rect(window.flatMap(AX.frame))]
        events.append(event)
        log("hud: \(event)")
    }

    // MARK: Binding and docking (R2.2, R4.4)

    private func bindFocused() -> String {
        let system = AXUIElementCreateSystemWide()
        guard let app = AX.attribute(system, kAXFocusedApplicationAttribute).map({ $0 as! AXUIElement }),
              let w = AX.attribute(app, kAXFocusedWindowAttribute).map({ $0 as! AXUIElement }) else {
            return "bind: no focused window"
        }
        var p: pid_t = 0
        AXUIElementGetPid(app, &p)
        return bind(window: w, pid: p)
    }

    /// Binds `w` of the app `p` and docks it to the HUD's edge.
    @discardableResult
    func bind(window w: AXUIElement, pid p: pid_t) -> String {
        window = w
        pid = p
        shown = true
        dock()
        observe(w)
        return "bind \(AX.title(w)) of pid \(p) to the \(edge.rawValue)"
    }

    /// Flush with the edge, centered along it, at the window's own size, unless it doesn't fit the
    /// display (R4.4, R6.1).
    func dock() {
        guard let w = window, var size = AX.size(w) else { return }
        let room = CGSize(width: display.visibleRight - display.visibleLeft, height: display.visibleBottom - display.menuBar)
        if size.width > room.width || size.height > room.height {
            size = CGSize(width: min(size.width, room.width), height: min(size.height, room.height))
            AX.setSize(w, size)
        }
        AX.setPosition(w, dockedOrigin(for: size))
        frame = AX.frame(w) ?? .zero
    }

    private func dockedOrigin(for size: CGSize) -> CGPoint {
        let d = display
        let centerX = ((d.visibleLeft + d.visibleRight - size.width) / 2).rounded()
        let centerY = ((d.menuBar + d.visibleBottom - size.height) / 2).rounded()
        switch edge {
        case .top: return CGPoint(x: centerX, y: d.menuBar)
        case .bottom: return CGPoint(x: centerX, y: d.visibleBottom - size.height)
        case .left: return CGPoint(x: d.visibleLeft, y: centerY)
        case .right: return CGPoint(x: d.visibleRight - size.width, y: centerY)
        }
    }

    // MARK: Staying docked (R2.6, A2.8)

    private var observer: AXObserver?
    private var redockPending = false
    private var lastChange: UInt64 = 0
    /// What a drag started with, and the window's size before it.
    private var changeStartedWith = ""
    private var sizeBefore = CGSize.zero

    /// Hears the window being moved or resized, through Accessibility.
    private func observe(_ w: AXUIElement) {
        if let observer { CFRunLoopRemoveSource(CFRunLoopGetMain(), AXObserverGetRunLoopSource(observer), .defaultMode) }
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

    private static func mouseDown() -> Bool {
        NSEvent.pressedMouseButtons != 0 || CGEventSource.buttonState(.combinedSessionState, button: .left)
    }

    /// A move or resize the HUD didn't make: once the mouse is up and the window has been still for
    /// 400 ms (round 6: a synthetic drag doesn't always show as a pressed button; round 7: macOS's
    /// tiling sets its size after 150 ms), the window goes back to its edge, keeping a new size. macOS
    /// can't stop another app's window from moving (A2.8).
    private func changed(_ notification: String) {
        lastChange = now()
        guard !busy, shown, !redockPending, window != nil else { return }
        redockPending = true
        changeStartedWith = notification
        sizeBefore = frame.size
        Task { @MainActor in
            while Hud.mouseDown() || ms(since: lastChange) < 400 { try? await Task.sleep(nanoseconds: 8_000_000) }
            let settled = now()
            defer { redockPending = false }
            guard !busy, shown, let w = window, let current = AX.frame(w) else { return }
            // A drag that began as a move and changed the size is macOS tiling the window (round 7: a
            // drag from near the top edge snapped it to half the display): the size from before stays.
            var size = current.size
            let tiled = changeStartedWith == (kAXMovedNotification as String) && size != sizeBefore && sizeBefore != .zero
            if tiled {
                size = sizeBefore
                AX.setSize(w, size)
            }
            let target = dockedOrigin(for: size)
            guard tiled || abs(current.minX - target.x) > 0.5 || abs(current.minY - target.y) > 0.5 else { return }
            AX.setPosition(w, target)
            frame = AX.frame(w) ?? frame
            let event: [String: Any] = ["did": "redock after \(changeStartedWith)\(tiled ? ", untiled" : "")", "from": rect(current), "to": rect(frame),
                                        "msAfterSettled": round2(ms(since: settled))]
            events.append(event)
            log("hud: \(event)")
        }
    }

    // MARK: The slides (R4, R5)

    private var axApp: AXUIElement { AXUIElementCreateApplication(pid) }

    /// The picture over the window, the window out of sight under it, then the picture out past the edge.
    private func slideOut() async -> String {
        guard let w = window, let current = AX.frame(w) else { return "out: no window" }
        frame = current
        do {
            let t0 = now()
            guard let sc = try await Capture.scWindow(pid: pid, near: frame) else { return "out: no picture" }
            windowNumber = sc.windowID
            let listed = ms(since: t0)
            let still: (image: CGImage, window: CGRect)
            do { still = try await Capture.stillWithShadow(sc, frame: frame, scale: display.scale) } catch {
                return "out: listed in \(round2(listed)) ms, then the still: \(error)"
            }
            picture = still.image
            pictureWindow = still.window
        } catch {
            return "out: \(error)"
        }
        guard let picture else { return "out: no picture" }
        let others = AX.windows(pid: pid).filter { AX.frame($0) != nil && AX.minimized($0) != true }.count - 1
        // The app's other windows blink while it is hidden: a frozen picture of the display over them
        // covers it, taken now, before the round's recording starts (a capture waits behind a stream).
        let cover = others > 0 ? await coverOthers(excluding: windowNumber) : nil
        await beforeSlide?()
        overlay.show(picture, window: pictureWindow, at: frame, scale: display.scale, shadow: false)
        pump(0.03)
        if others > 0 {
            // Only this window goes: minimized while its app is hidden, so the Dock's animation can't be
            // seen; the app's other windows are gone for a moment (round 4: 50–70 ms), under the cover.
            away = "minimizedWhileHidden"
            if let cover { overlay.showCover(cover.image, at: cover.rect, scale: display.scale) }
            pump(0.02)
            setHidden(true)
            // The window went with its app: the picture's shadow now, not after the minimize (round 7:
            // 170 ms with no shadow at all).
            _ = waitOnScreen(false)
            overlay.setShadow(true)
            AX.setMinimized(w, true)
            wait { AX.minimized(w) == true }
            setHidden(false)
            if let cover {
                _ = waitOthers(cover.numbers)
                overlay.hideCover()
            }
        } else {
            away = "appHidden"
            setHidden(true)
        }
        // The app says it's hidden before its window has gone from the screen (round 7: Electron's
        // stayed for a few frames), so wait for the window itself.
        let goneMs = waitOnScreen(false)
        overlay.setShadow(true)
        pump(0.02)
        overlay.slide(to: overlay.beyond(edge, of: frame), seconds: 0.2, timing: .easeIn)
        overlay.hide()
        shown = false
        log("hud slide out: \(overlay.lastSlide)")
        return "out of the \(edge.rawValue) (\(away), \(others) other windows; off the screen after \(goneMs) ms)"
    }

    /// The picture in from past the edge, the window back under it, then the picture gone.
    private func slideIn() async -> String {
        guard let w = window, let picture else { return "in: no window" }
        let cover = away == "minimizedWhileHidden" ? await coverOthers(excluding: nil) : nil
        await beforeSlide?()
        overlay.show(picture, window: pictureWindow, at: frame, scale: display.scale, beyond: edge)
        pump(0.02)
        overlay.slide(to: overlay.position(of: frame), seconds: 0.2, timing: .easeOut)
        log("hud slide in: \(overlay.lastSlide)")
        if away == "minimizedWhileHidden" {
            // Restored while its app is hidden; it plays its grow-in within its own frame once the app
            // shows (round 4: about 440 ms later), under the picture, which waits for it; the app's other
            // windows blink under the cover.
            if let cover { overlay.showCover(cover.image, at: cover.rect, scale: display.scale) }
            pump(0.02)
            setHidden(true)
            AX.setMinimized(w, false)
            wait { AX.minimized(w) == false }
            setHidden(false)
            if let cover {
                _ = waitOthers(cover.numbers)
                overlay.hideCover()
            }
            AX.raise(w)
            NSRunningApplication(processIdentifier: pid)?.activate()
            _ = waitOnScreen(true)
            pump(0.6)
        } else {
            setHidden(false)
            AX.raise(w)
            NSRunningApplication(processIdentifier: pid)?.activate()
            _ = waitOnScreen(true)
        }
        // The window's own shadow is back: the picture's goes, then the picture.
        overlay.setShadow(false)
        pump(0.1)
        overlay.hide()
        shown = true
        return "in from the \(edge.rawValue) (\(away))"
    }

    /// Waits up to 1 s for the HUD's window to be on the screen (`on`) or off it, by its number in the
    /// window server, and says how long. (Round 7 looked for any of the app's windows over the HUD's
    /// frame, and TextEdit's other window, overlapping it, kept every wait at its full second.)
    private func waitOnScreen(_ on: Bool) -> Double {
        let t0 = now()
        while ms(since: t0) < 1000 {
            let list = (CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]]) ?? []
            let shown = list.contains { ($0[kCGWindowNumber as String] as? Int) == Int(windowNumber) }
            if shown == on { break }
            pump(0.004)
        }
        return round2(ms(since: t0))
    }

    /// The display as it is over the app's other windows on screen (and their shadows), less the
    /// HUD's window, and those windows' numbers.
    private func coverOthers(excluding hudWindow: CGWindowID?) async -> (image: CGImage, rect: CGRect, numbers: [CGWindowID])? {
        do {
            let content = try await withTimeout(5) {
                try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
            }
            let mine = content.windows.filter { $0.owningApplication?.processID == pid && $0.windowLayer == 0 && $0.isOnScreen }
            let others = mine.filter { $0.windowID != hudWindow && $0.windowID != windowNumber }
            guard var area = others.first?.frame else { return nil }
            for o in others.dropFirst() { area = area.union(o.frame) }
            area = area.insetBy(dx: -60, dy: -60)
                .intersection(CGRect(x: 0, y: display.menuBar, width: display.width, height: display.height - display.menuBar))
                .integral
            let hud = mine.filter { $0.windowID == hudWindow }
            let image = try await Capture.region(area, excluding: hud, scale: display.scale)
            return (image, area, others.map { $0.windowID })
        } catch {
            log("hud: no cover: \(error)")
            return nil
        }
    }

    /// Waits up to 1 s for all of `numbers` to be back on the screen.
    private func waitOthers(_ numbers: [CGWindowID]) -> Double {
        let t0 = now()
        while ms(since: t0) < 1000 {
            let list = (CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]]) ?? []
            let shown = Set(list.compactMap { ($0[kCGWindowNumber as String] as? Int).map { CGWindowID($0) } })
            if numbers.allSatisfy(shown.contains) { break }
            pump(0.004)
        }
        return round2(ms(since: t0))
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
