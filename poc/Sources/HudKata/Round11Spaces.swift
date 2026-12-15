// Round 11, Spaces (R6.3, A2.6): a second Space made and gone to through Mission Control, whose buttons
// the Dock shows to Accessibility; then a HUD in view on the first Space, the user on the second, and
// its sector clicked there. Left on the first Space, it is put away (R6.3.2); its sector slides it in and
// takes the user to it (R6.3.1).
import AppKit
import Carbon

/// Mission Control, through the Dock's Accessibility tree ("mc", "mc.display", "mc.spaces", its
/// "mc.spaces.list" and "mc.spaces.add").
@MainActor
enum Spaces {
    private static func find(_ id: String, in e: AXUIElement, depth: Int = 0) -> AXUIElement? {
        if (AX.attribute(e, kAXIdentifierAttribute) as? String) == id { return e }
        guard depth < 6 else { return nil }
        for c in (AX.attribute(e, kAXChildrenAttribute) as? [AXUIElement]) ?? [] {
            if let f = find(id, in: c, depth: depth + 1) { return f }
        }
        return nil
    }
    private static func control(_ id: String) -> AXUIElement? {
        guard let dock = NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.dock").first else { return nil }
        return find(id, in: AXUIElementCreateApplication(dock.processIdentifier))
    }
    private static func toggleMissionControl() async {
        NSWorkspace.shared.open(URL(fileURLWithPath: "/System/Applications/Mission Control.app"))
        try? await Task.sleep(nanoseconds: 1_500_000_000)
    }
    private static func list() -> [AXUIElement] {
        control("mc.spaces.list").flatMap { AX.attribute($0, kAXChildrenAttribute) as? [AXUIElement] } ?? []
    }

    /// One more Space; how many there are then, or nil when Mission Control couldn't be driven.
    static func add() async -> Int? {
        await toggleMissionControl()
        guard let plus = control("mc.spaces.add") else {
            log("spaces: no add button; mission control \(control("mc") == nil ? "isn't open" : "is open")")
            return nil
        }
        let pressed = AXUIElementPerformAction(plus, kAXPressAction as CFString)
        try? await Task.sleep(nanoseconds: 1_000_000_000)
        let n = list().count
        log("spaces: add pressed (\(pressed.rawValue)), \(n) now")
        await toggleMissionControl()
        return n
    }

    /// To Space `i` (from 0), as a click on it in Mission Control.
    static func go(_ i: Int) async -> Bool {
        await toggleMissionControl()
        let all = list()
        guard i < all.count else {
            log("spaces: \(all.count) listed, no \(i)")
            return false
        }
        let pressed = AXUIElementPerformAction(all[i], kAXPressAction as CFString)
        try? await Task.sleep(nanoseconds: 2_000_000_000)
        log("spaces: to \(i) (\(pressed.rawValue)), mission control \(control("mc") == nil ? "closed" : "still open")")
        return pressed == .success
    }
}

extension Round11 {
    static func spaces(_ manager: HudManager, finder: TestApp, note: AXUIElement, text: NSRunningApplication, results: URL) async -> [String: Any] {
        func pause(_ s: Double) async { try? await Task.sleep(nanoseconds: UInt64(s * 1e9)) }
        func onScreen(_ w: AXUIElement) -> Bool {
            guard let f = AX.frame(w) else { return false }
            let list = (CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]]) ?? []
            return list.contains { i in
                guard (i[kCGWindowOwnerPID as String] as? Int32) == text.processIdentifier, (i[kCGWindowLayer as String] as? Int) == 0,
                      let b = i[kCGWindowBounds as String] as? NSDictionary, let r = CGRect(dictionaryRepresentation: b) else { return false }
                return abs(r.minX - f.minX) < 1 && abs(r.minY - f.minY) < 1 && abs(r.width - f.width) < 1
            }
        }
        var out: [String: Any] = [:]
        func step(_ what: String, _ hud: Hud) {
            let f: [String: Any] = ["shown": hud.shown, "framed": hud.framed, "onThisSpace": onScreen(note), "frame": rect(AX.frame(note)),
                                    "keyboard": Int(Hud.keyboardApp() ?? -1), "hudPid": Int(hud.pid),
                                    "frontmost": NSWorkspace.shared.frontmostApplication?.localizedName ?? "none", "did": (hud.events.last?["did"] as? String) ?? ""]
            out[what] = f
            log("spaces, \(what): \(f)")
        }
        guard let n = await Spaces.add(), n >= 2 else { return ["error": "no second Space"] }
        text.activate()
        AX.raise(note)
        _ = Round6.waitFocused(text.processIdentifier)
        await pause(1.0)
        var found = manager.huds.first { $0.window.map { CFEqual($0, note) } ?? false }
        if found == nil {
            manager.open()
            await pause(0.5)
            PrefixTaps.key(kVK_UpArrow)
            await pause(1.5)
            found = manager.huds.first { $0.window.map { CFEqual($0, note) } ?? false }
        }
        guard let hud = found else { return ["error": "didn't bind"] }
        if !hud.shown {
            manager.toggle(hud.number)
            await pause(2.5)
        }
        step("1 in, on Space 1", hud)
        func sector() async {
            await Mouse.click(at: manager.window.center)
            await pause(1.0)
            if let p = manager.window.dropOnScreen(hud.number) { await Mouse.click(at: p) }
            await pause(3.5)
        }
        guard await Spaces.go(1) else { return out.merging(["error": "couldn't go to Space 2"]) { a, _ in a } }
        await pause(1.5)
        step("2 on Space 2", hud)
        // HUD mode opened and closed there leaves the user there.
        await Mouse.click(at: manager.window.center)
        await pause(1.0)
        await Mouse.click(at: manager.window.center)
        await pause(2.0)
        step("2b HUD mode opened and closed there", hud)
        await sector()
        step("3 sector clicked there", hud)
        await sector()
        step("4 sector clicked again", hud)
        await sector()
        step("5 and again", hud)
        // Out on Space 1, then its sector clicked on Space 2: in, on Space 1.
        await sector()
        step("6 out, on Space 1", hud)
        _ = await Spaces.go(1)
        await pause(1.5)
        step("7 out, the user on Space 2", hud)
        await sector()
        step("8 sector clicked there", hud)
        let want: [(String, Bool, Bool)] = [  // the step, whether it's shown, whether it's on this Space
            ("1 in, on Space 1", true, true), ("2 on Space 2", false, false), ("2b HUD mode opened and closed there", false, false),
            ("3 sector clicked there", true, true), ("4 sector clicked again", false, true), ("5 and again", true, true),
            ("6 out, on Space 1", false, true), ("7 out, the user on Space 2", false, false), ("8 sector clicked there", true, true)]
        let wrong = want.filter { w in
            let f = out[w.0] as? [String: Any]
            return f?["shown"] as? Bool != w.1 || f?["onThisSpace"] as? Bool != w.2
        }.map(\.0)
        out["wrong"] = wrong
        log("spaces: \(wrong.isEmpty ? "all as wanted" : "WRONG at \(wrong)")")
        _ = await Spaces.go(0)
        out["hudEvents"] = hud.events.suffix(8).map { $0 }
        manager.giveBack(hud.number)
        await pause(1.0)
        return out
    }
}
