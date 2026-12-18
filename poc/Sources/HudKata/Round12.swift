// Round 12: ids, the id picker, Esc, and the HUDs kept across a restart (#29, #30, #32), driven by
// synthetic keys and clicks. An arrow binds TextEdit's note as HUD 1 and opens the id picker, T makes
// it HUD T; Change id waits past 5 seconds, Enter keeps the id; Finder's window, bound, keeps id 1 as
// its picker closes by itself, a used id not taken; Esc slides out the HUD that has the focus, and on
// another window only closes HUD mode. Then a restart: the same windows taken back, T out of sight,
// pinned 1 shown. The note closed and opened again: T's id binds the new window by its document; a
// restart with it closed and opened while HudKata was away binds it as HudKata starts. TextEdit quit:
// T's id shows the notice.
import AppKit
import Carbon

@MainActor
enum Round12 {
    static func run(display d: Display, results: URL) async -> [String: Any] {
        var out: [String: Any] = [:]
        func pause(_ s: Double) async { try? await Task.sleep(nanoseconds: UInt64(s * 1e9)) }
        func prefix() async {
            PrefixTaps.tap()
            try? await Task.sleep(nanoseconds: 90_000_000)
            PrefixTaps.tap()
            await pause(0.5)
        }
        func front(_ app: NSRunningApplication, _ w: AXUIElement) async {
            app.activate()
            AX.raise(w)
            _ = Round6.waitFocused(app.processIdentifier)
            await pause(0.6)
        }
        func shot(_ name: String) {
            let task = Process()
            task.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
            task.arguments = ["-x", results.appendingPathComponent("\(name).png").path]
            try? task.run()
            task.waitUntilExit()
        }
        let t = Hud.number(ofLabel: "T")!
        func state(_ m: HudManager) -> [String: Any] {
            var s: [String: Any] = [:]
            for h in m.huds {
                s[Hud.label(h.number)] = ["bound": h.window != nil, "shown": h.shown, "pinned": h.pinned, "framed": h.framed,
                                          "edge": h.edge.rawValue, "title": h.window.map(AX.title) ?? "",
                                          "document": h.window.flatMap(Hud.document) ?? ""] as [String: Any]
            }
            return s
        }

        // The apps: TextEdit with two notes, Finder with two windows.
        let a = results.appendingPathComponent("ids-a.txt"), b = results.appendingPathComponent("ids-b.txt")
        try? "Round 12's note.\n".write(to: a, atomically: true, encoding: .utf8)
        try? "Round 12's other note.\n".write(to: b, atomically: true, encoding: .utf8)
        guard let text = Apps.open(name: "TextEdit", bundleID: "com.apple.TextEdit", argument: a.path) else { return ["error": "no TextEdit"] }
        _ = Apps.open(name: "TextEdit", bundleID: "com.apple.TextEdit", argument: b.path)
        guard let finder = Apps.open(name: "Finder", bundleID: "com.apple.finder", argument: "/Applications") else { return ["error": "no Finder"] }
        _ = Apps.open(name: "Finder", bundleID: "com.apple.finder", argument: NSHomeDirectory())
        pump(1.5)
        let tp = text.app.processIdentifier
        func noteWindow(_ prefix: String = "ids-a") -> AXUIElement? { AX.windows(pid: tp).first { AX.title($0).hasPrefix(prefix) } }

        let store = results.appendingPathComponent("settings/huds.json")
        try? FileManager.default.removeItem(at: store)
        var manager = HudManager(display: d, store: store)
        keep.append(manager)
        await pause(0.5)

        // An arrow binds the note as HUD 1, and the id picker opens on it; T makes it HUD T.
        guard let note = noteWindow() else { return ["error": "no note window"] }
        await front(text.app, note)
        await prefix()
        PrefixTaps.key(kVK_UpArrow)
        await pause(1.0)
        shot("ids-picker")
        out["bind"] = ["huds": manager.huds.map { Hud.label($0.number) }, "pickerOpen": manager.picker.isOpen,
                       "pickerKey": manager.picker.isKey, "current": Hud.label(manager.picker.current),
                       "picker": rect(manager.picker.frameOnDisplay)] as [String: Any]
        PrefixTaps.key(kVK_ANSI_T)
        await pause(1.0)
        let hudT = manager.huds.first(where: { $0.number == t })
        out["pickT"] = ["huds": manager.huds.map { Hud.label($0.number) }, "pickerOpen": manager.picker.isOpen,
                        "closedBy": manager.picker.closedBy, "state": state(manager)] as [String: Any]

        // Change id, from the HUD's menu: waits past 5 seconds; Enter keeps the id.
        if let hudT {
            let item = manager.edgeMenu(for: t)?.items.first { $0.title == "Change id" }
            manager.openPicker(for: hudT, autoClose: false)
            await pause(6.0)
            let waited = manager.picker.isOpen
            PrefixTaps.key(kVK_Return)
            await pause(0.8)
            out["changeId"] = ["menuItem": item != nil, "openAfter6s": waited, "openAfterEnter": manager.picker.isOpen,
                               "closedBy": manager.picker.closedBy, "id": Hud.label(hudT.number)] as [String: Any]
        }

        // Finder's window, bound: it takes id 1; T, used, isn't taken; the picker goes by itself after 5
        // seconds. Then a click on the picker: 2.
        await front(finder.app, finder.window)
        await prefix()
        PrefixTaps.key(kVK_LeftArrow)
        await pause(1.0)
        PrefixTaps.key(kVK_ANSI_T)
        await pause(0.5)
        let afterUsed = manager.picker.isOpen
        await pause(5.0)
        var autoClose: [String: Any] = ["openAfterUsedKey": afterUsed, "openAfter5s": manager.picker.isOpen,
                                        "closedBy": manager.picker.closedBy, "huds": manager.huds.map { Hud.label($0.number) }]
        if let one = manager.huds.first(where: { $0.number == 1 }) {
            manager.openPicker(for: one, autoClose: true)
            await pause(0.5)
            if let p = manager.picker.pieceOnScreen(2) {
                await Mouse.click(at: p)
                await pause(0.8)
            }
            autoClose["clicked2"] = ["huds": manager.huds.map { Hud.label($0.number) }, "closedBy": manager.picker.closedBy,
                                     "mouseCameIn": manager.picker.mouseCameIn] as [String: Any]
            if one.number == 2 {
                manager.openPicker(for: one, autoClose: false)
                await pause(0.3)
                PrefixTaps.key(kVK_ANSI_1)
                await pause(0.8)
            }
        }
        out["autoClose"] = autoClose

        // Esc: the note's HUD in, with the focus, then Esc slides it out; on the other note, Esc only
        // closes HUD mode.
        if let hudT {
            if !hudT.shown {
                await prefix()
                PrefixTaps.key(kVK_ANSI_T)
                await pause(2.5)
            }
            let before = hudT.shown
            await prefix()
            PrefixTaps.key(kVK_Escape)
            await pause(2.0)
            var esc: [String: Any] = ["shownBefore": before, "shownAfter": hudT.shown, "modeOpen": manager.modeOpen]
            if let other = noteWindow("ids-b") {
                await front(text.app, other)
                let hudOne = manager.huds.first(where: { $0.number == 1 })
                let oneBefore = hudOne?.shown ?? false
                await prefix()
                PrefixTaps.key(kVK_Escape)
                await pause(1.0)
                let oneAfter = hudOne?.shown ?? false
                esc["onAnother"] = ["modeOpen": manager.modeOpen, "tShown": hudT.shown, "oneShownBefore": oneBefore,
                                    "oneShownAfter": oneAfter] as [String: Any]
            }
            out["esc"] = esc
        }

        // HUD 1 (Finder) in and pinned; then a restart, as quitting and opening HudKata again: every HUD
        // back in view first, then the same windows taken back, T out of sight and 1 shown.
        if let one = manager.huds.first(where: { $0.number == 1 }) {
            if !one.shown {
                await prefix()
                PrefixTaps.key(kVK_ANSI_1)
                await pause(2.5)
            }
            one.pinned = true
        }
        manager.saveNow()
        out["kept"] = (try? String(contentsOf: store, encoding: .utf8)) ?? ""
        out["beforeRestart"] = state(manager)
        out["events1"] = manager.events
        manager.shutdown()
        await pause(1.0)
        manager = HudManager(display: d, store: store)
        keep.append(manager)
        await pause(4.0)
        shot("ids-restart")
        let tAgain = manager.huds.first(where: { $0.number == t })
        out["restart"] = ["state": state(manager), "sameNote": tAgain?.window.map { CFEqual($0, note) } ?? false,
                          "events": manager.events] as [String: Any]

        // The note closed and opened again: a new window, the same document. T's id binds it.
        if let tAgain {
            if !tAgain.shown, tAgain.window != nil {
                await prefix()
                PrefixTaps.key(kVK_ANSI_T)
                await pause(2.5)
            }
            if let w = tAgain.window, let close = AX.attribute(w, kAXCloseButtonAttribute) {
                AXUIElementPerformAction(close as! AXUIElement, kAXPressAction as CFString)
            }
            await pause(1.5)
            let lost = tAgain.window == nil
            _ = Apps.open(name: "TextEdit", bundleID: "com.apple.TextEdit", argument: a.path)
            await pause(1.5)
            if let other = noteWindow("ids-b") { await front(text.app, other) }
            await prefix()
            PrefixTaps.key(kVK_ANSI_T)
            await pause(2.0)
            out["byDocument"] = ["lostOnClose": lost, "state": state(manager), "events": Array(manager.events.suffix(6))] as [String: Any]
        }

        // Closed and opened again while HudKata was away: taken back as HudKata starts, by its document,
        // a strong match, then out of sight.
        manager.shutdown()
        await pause(1.0)
        if let w = noteWindow(), let close = AX.attribute(w, kAXCloseButtonAttribute) {
            AXUIElementPerformAction(close as! AXUIElement, kAXPressAction as CFString)
        }
        await pause(1.5)
        _ = Apps.open(name: "TextEdit", bundleID: "com.apple.TextEdit", argument: a.path)
        await pause(1.5)
        manager = HudManager(display: d, store: store)
        keep.append(manager)
        await pause(4.0)
        out["startByDocument"] = ["state": state(manager), "events": manager.events] as [String: Any]

        // TextEdit quit: T waits, and its id shows the notice.
        text.app.terminate()
        for _ in 0..<50 where !text.app.isTerminated { await pause(0.1) }
        await pause(1.0)
        let waiting = manager.huds.first(where: { $0.number == t }).map { $0.window == nil } ?? false
        await front(finder.app, finder.window)
        await prefix()
        PrefixTaps.key(kVK_ANSI_T)
        await pause(0.5)
        shot("ids-notice")
        out["gone"] = ["waiting": waiting, "notice": manager.notice.lastShown ?? "", "shown": manager.notice.isShown] as [String: Any]

        // Every HUD given back, and HudKata gone.
        manager.huds.map(\.number).forEach { manager.giveBack($0) }
        await pause(0.5)
        out["end"] = ["kept": (try? String(contentsOf: store, encoding: .utf8)) ?? ""] as [String: Any]
        manager.shutdown()
        log("round 12: \(out)")
        return out
    }
}
