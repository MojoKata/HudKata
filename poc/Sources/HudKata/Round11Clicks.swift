// Round 11, HUD mode by the mouse alone: a HUD in view, then clicks on the HUD window and on the HUD's
// sector, with no prefix. Opening HUD mode slides no HUD out (R4.7), closing it leaves the HUD in view
// (R10.5), and the sector slides it out, then in (R10.3). With apps that tell their focused window in
// their own ways: AppKit's TextEdit and Calculator (an only window), and Safari.
import AppKit
import Carbon

extension Round11 {
    /// What a HUD's app and the system say has the focus, for the log.
    private static func focus(_ hud: Hud) -> [String: Any] {
        let app = AXUIElementCreateApplication(hud.pid)
        func isHud(_ name: String) -> String {
            guard let w = AX.attribute(app, name).map({ $0 as! AXUIElement }) else { return "none" }
            return hud.window.map { CFEqual($0, w) } ?? false ? "the HUD" : "another: \(AX.title(w))"
        }
        let k = Hud.keyboardApp()
        let keyboard = k == hud.pid ? "its app" : k == getpid() ? "HudKata" : "\(k ?? -1)"
        return ["shown": hud.shown, "framed": hud.framed, "focusedWindow": isHud(kAXFocusedWindowAttribute),
                "mainWindow": isHud(kAXMainWindowAttribute), "keyboard": keyboard,
                "frontmost": NSWorkspace.shared.frontmostApplication?.processIdentifier == hud.pid]
    }

    static func clicks(_ manager: HudManager, finder: TestApp, note: AXUIElement, text: NSRunningApplication) async -> [String: Any] {
        func pause(_ s: Double) async { try? await Task.sleep(nanoseconds: UInt64(s * 1e9)) }
        func front(_ pid: pid_t, _ w: AXUIElement) async {
            NSRunningApplication(processIdentifier: pid)?.activate()
            AX.raise(w)
            _ = Round6.waitFocused(pid)
            await pause(1.0)
        }
        var out: [String: Any] = [:]
        var windows: [(String, pid_t, AXUIElement)] = [("TextEdit", text.processIdentifier, note)]
        if let t = Apps.open(name: "Calculator", bundleID: "com.apple.calculator", argument: "") {
            windows.append(("Calculator", t.app.processIdentifier, t.window))
        }
        if let t = Apps.open(name: "Safari", bundleID: "com.apple.Safari", argument: "https://example.com") {
            await pause(3)
            windows.append(("Safari", t.app.processIdentifier, t.window))
        }
        for (name, pid, w) in windows {
            var r: [String: Any] = [:]
            func step(_ what: String, _ hud: Hud) {
                let f = focus(hud)
                r[what] = f
                log("clicks \(name), \(what): \(f)")
            }
            func findHud() -> Hud? { manager.huds.first { $0.window.map { CFEqual($0, w) } ?? false } }
            await front(pid, w)
            if findHud() == nil {
                manager.open()
                await pause(0.5)
                PrefixTaps.key(kVK_UpArrow)
                await pause(1.5)
            }
            guard let hud = findHud() else {
                out[name] = ["error": "didn't bind"]
                log("clicks \(name): didn't bind")
                continue
            }
            // Out as the focus goes to Finder, then in from there, so the window HUD mode last
            // remembered is Finder's, not the HUD's.
            await front(finder.app.processIdentifier, finder.window)
            await pause(1.0)
            step("0 Finder in front", hud)
            if !hud.shown {
                manager.open()
                await pause(0.5)
                manager.close(giveFocusBack: false)
                manager.toggle(hud.number)
                await pause(2.5)
            }
            step("1 in", hud)
            let tab = manager.window.center
            await Mouse.click(at: tab)
            await pause(0.1)
            step("2 HUD window clicked", hud)
            await pause(1.5)
            step("3 HUD mode open 1.5 s", hud)
            r["open"] = manager.modeOpen
            await Mouse.click(at: tab)
            await pause(1.5)
            step("4 clicked again, closed", hud)
            r["closed"] = !manager.modeOpen
            if !hud.shown {
                manager.toggle(hud.number)
                await pause(2.5)
            }
            for what in ["5 sector clicked", "6 sector clicked again"] {
                await Mouse.click(at: tab)
                await pause(1.0)
                if let p = manager.window.dropOnScreen(hud.number) { await Mouse.click(at: p) }
                await pause(2.5)
                step(what, hud)
            }
            if !hud.shown {
                manager.toggle(hud.number)
                await pause(2.5)
            }
            // A slow click: the HUD window has the keyboard from the press, HUD mode opens at the release.
            let source = CGEventSource(stateID: .hidSystemState)
            func post(_ type: CGEventType) {
                CGEvent(mouseEventSource: source, mouseType: type, mouseCursorPosition: tab, mouseButton: .left)?.post(tap: .cghidEventTap)
            }
            post(.leftMouseDown)
            await pause(0.8)
            step("7 pressed 0.8 s", hud)
            post(.leftMouseUp)
            await pause(0.6)
            // Esc slides out the HUD that had the focus, however HUD mode was opened (R10.4).
            PrefixTaps.key(kVK_Escape)
            await pause(1.5)
            step("8 released, then Esc", hud)
            // The focus leaving keeps it out (R4.7).
            await front(finder.app.processIdentifier, finder.window)
            await pause(1.0)
            step("9 Finder in front", hud)
            func shown(_ k: String) -> Bool? { (r[k] as? [String: Any])?["shown"] as? Bool }
            let want: [(String, Bool)] = [("1 in", true), ("2 HUD window clicked", true), ("3 HUD mode open 1.5 s", true),
                                          ("4 clicked again, closed", true), ("5 sector clicked", false), ("6 sector clicked again", true),
                                          ("7 pressed 0.8 s", true), ("8 released, then Esc", false), ("9 Finder in front", false)]
            let wrong = want.filter { shown($0.0) != $0.1 }.map(\.0)
            r["wrong"] = wrong
            log("clicks \(name): \(wrong.isEmpty ? "all as wanted" : "WRONG at \(wrong)")")
            out[name] = r
            manager.giveBack(hud.number)
            await pause(1.0)
        }
        for id in ["com.apple.calculator", "com.apple.Safari"] {
            NSRunningApplication.runningApplications(withBundleIdentifier: id).forEach { $0.terminate() }
        }
        return out
    }
}
