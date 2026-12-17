// Round 11, a HUD pinned (#37; R4.9, R10.3): a click on its frame's tab pins it, its tab's colors flip
// and its menu's Pin is checked; with the focus on Finder's window, over the HUD's left half, it stays
// in view, its frame just above its window and under Finder's; a click on the tab then takes the pin
// away and slides it out. The menu's Pin pins it too, and unchecked only takes the pin away: with the
// focus, the HUD stays; the focus gone, it slides out (R4.7).
import AppKit

extension Round11 {
    static func pin(_ manager: HudManager, hud: Hud, finder: TestApp, text: NSRunningApplication, results: URL) async -> [String: Any] {
        func pause(_ s: Double) async { try? await Task.sleep(nanoseconds: UInt64(s * 1e9)) }
        var out: [String: Any] = [:]
        guard let w = hud.window else { return ["error": "no window"] }
        // A Finder window that isn't a HUD's: one that is, parked, goes back to its corner when moved.
        let bound = manager.huds.compactMap(\.window)
        guard let cover = AX.windows(pid: finder.app.processIdentifier).first(where: { o in
            AX.frame(o) != nil && AX.minimized(o) != true && !bound.contains { CFEqual($0, o) }
        }) else { return ["error": "no Finder window that isn't a HUD's"] }
        func front(_ pid: pid_t, _ window: AXUIElement) async {
            NSRunningApplication(processIdentifier: pid)?.activate()
            AX.raise(window)
            _ = Round6.waitFocused(pid)
            await pause(1.0)
        }
        func inWithFocus() async {
            if !hud.shown {
                manager.toggle(hud.number)
                await pause(2.5)
            }
            await front(text.processIdentifier, w)
            await pause(0.5)
        }
        func pinItem() -> NSMenuItem? { manager.edgeMenu(for: hud.number)?.items.first { $0.title == "Pin" } }
        func state(_ extra: [String: Any] = [:]) -> [String: Any] {
            let now: [String: Any] = ["shown": hud.shown, "pinned": hud.pinned, "framed": hud.framed, "lowered": hud.frameLowered,
                                      "tabLooksPinned": hud.tabLooksPinned, "menuChecked": pinItem()?.state == .on]
            return now.merging(extra) { $1 }
        }
        /// Front to back, where Finder's window, the frame's panels and the HUD's window are.
        func stack() -> [String: Any] {
            let list = (CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]]) ?? []
            let numbers = list.map { ($0[kCGWindowNumber as String] as? Int) ?? 0 }
            let ff = AX.frame(cover), hf = AX.frame(w)
            let finderAt = list.firstIndex { i in
                guard (i[kCGWindowOwnerPID as String] as? Int32) == finder.app.processIdentifier, let ff,
                      let b = i[kCGWindowBounds as String] as? NSDictionary, let r = CGRect(dictionaryRepresentation: b) else { return false }
                return abs(r.minX - ff.minX) < 2 && abs(r.minY - ff.minY) < 2 && abs(r.width - ff.width) < 2
            } ?? -1
            let f = hud.frameWindows
            let tab = numbers.firstIndex(of: f.tab) ?? -1, window = numbers.firstIndex(of: f.window) ?? -1
            let strips = f.strips.map { numbers.firstIndex(of: $0) ?? -1 }
            let panels = strips + [tab]
            // The frame straight above the window, the tab in front of the strips, Finder in front of all.
            let justAbove = window > 0 && Set(panels) == Set((window - panels.count)..<window) && tab == window - panels.count
            return ["finder": finderAt, "tab": tab, "strips": strips, "window": window, "finderFrame": rect(ff), "hudFrame": rect(hf),
                    "finderOverHud": ff.flatMap { a in hf.map { a.intersects($0) } } ?? false,
                    "frameJustAboveWindow": justAbove, "finderInFront": finderAt >= 0 && panels.allSatisfy { $0 > finderAt }]
        }

        // In, with the focus; a click on the tab pins it and leaves its size.
        await inWithFocus()
        out["0 before"] = state()
        let before = AX.frame(w)
        let tab = hud.resizeTab
        await Mouse.click(at: CGPoint(x: tab.midX, y: tab.midY))
        await pause(0.8)
        out["1 tab clicked"] = state(["sizeKept": AX.frame(w)?.size == before?.size])

        // Finder's window over the HUD's left half, and the focus on it: the HUD stays, its frame just
        // above its window, under Finder's.
        let finderFrame = AX.frame(cover)
        if let f = AX.frame(w) {
            // Its right side at the HUD's middle, whatever width Finder allows it, clear of the tab.
            AX.setSize(cover, CGSize(width: f.width / 2 + 40, height: f.height))
            let width = AX.size(cover)?.width ?? f.width / 2 + 40
            AX.setPosition(cover, CGPoint(x: f.midX - width, y: f.minY + 20))
        }
        await front(finder.app.processIdentifier, cover)
        await pause(1.5)
        out["2 Finder in front"] = state(["stack": stack()])
        Capture.saveScreens(results.appendingPathComponent("pin-covered"))

        // A click on the tab, with the focus still on Finder: unpinned, and out.
        let low = hud.resizeTab
        await Mouse.click(at: CGPoint(x: low.midX, y: low.midY))
        await pause(2.0)
        out["3 tab clicked again"] = state()

        // The menu's Pin, with the focus: checked, it pins; unchecked, the HUD stays while it has the focus.
        await inWithFocus()
        (pinItem()?.target as? MenuAction)?.go()
        await pause(0.5)
        out["4 menu checked"] = state()
        (pinItem()?.target as? MenuAction)?.go()
        await pause(1.5)
        out["5 menu unchecked, with the focus"] = state()
        // Pinned by the menu again, Finder in front: it stays; unchecked then, the focus is elsewhere: out.
        (pinItem()?.target as? MenuAction)?.go()
        await pause(0.3)
        await front(finder.app.processIdentifier, cover)
        await pause(1.0)
        out["6 menu checked, Finder in front"] = state()
        (pinItem()?.target as? MenuAction)?.go()
        await pause(1.5)
        out["7 menu unchecked, Finder in front"] = state()

        if let finderFrame {
            AX.setPosition(cover, finderFrame.origin)
            AX.setSize(cover, finderFrame.size)
            await pause(0.3)
        }
        // As the round goes on: HUD 1 in, unpinned, with the focus.
        hud.pinned = false
        await inWithFocus()

        func shown(_ k: String) -> Bool? { (out[k] as? [String: Any])?["shown"] as? Bool }
        func pinned(_ k: String) -> Bool? { (out[k] as? [String: Any])?["pinned"] as? Bool }
        let want: [(String, Bool, Bool)] = [("0 before", true, false), ("1 tab clicked", true, true), ("2 Finder in front", true, true),
                                             ("3 tab clicked again", false, false), ("4 menu checked", true, true),
                                             ("5 menu unchecked, with the focus", true, false), ("6 menu checked, Finder in front", true, true),
                                             ("7 menu unchecked, Finder in front", false, false)]
        var wrong = want.filter { shown($0.0) != $0.1 || pinned($0.0) != $0.2 }.map(\.0)
        let one = out["1 tab clicked"] as? [String: Any], two = out["2 Finder in front"] as? [String: Any]
        if one?["tabLooksPinned"] as? Bool != true || one?["menuChecked"] as? Bool != true || one?["sizeKept"] as? Bool != true {
            wrong.append("1: look, check or size")
        }
        let s = two?["stack"] as? [String: Any]
        if two?["lowered"] as? Bool != true || s?["frameJustAboveWindow"] as? Bool != true || s?["finderInFront"] as? Bool != true
            || s?["finderOverHud"] as? Bool != true {
            wrong.append("2: the frame's place")
        }
        out["wrong"] = wrong
        log("pin: \(wrong.isEmpty ? "all as wanted" : "WRONG at \(wrong)"); \(out)")
        return out
    }
}
