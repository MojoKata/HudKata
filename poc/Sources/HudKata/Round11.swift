// Round 11: HUD mode (#12), driven by synthetic keys: Cmd, Cmd opens it; H binds the focused window
// (TextEdit's note, with another window beside it) and later gives it back; 1 slides it out and in;
// its frame's tab resizes it, and its own edges don't; the focus moving away slides it out; and a
// Finder window, parked and back, keeps its size (the owner's Mac: a parked window came back shorter).
import AppKit
import Carbon
import QuartzCore

/// The order of the picture's panel and another app's window, as the window server has it.
@MainActor
enum StackLook {
    static var looks: [String: Int] = [:]
    static func look(over pid: pid_t) {
        let list = (CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]]) ?? []
        func place(_ owner: pid_t, wide: CGFloat) -> (at: Int, level: Int)? {
            for (i, w) in list.enumerated() where (w[kCGWindowOwnerPID as String] as? Int32) == owner {
                guard let b = w[kCGWindowBounds as String] as? NSDictionary, let r = CGRect(dictionaryRepresentation: b),
                      r.width >= wide, r.height > 200 else { continue }
                return (i, (w[kCGWindowLayer as String] as? Int) ?? -1)
            }
            return nil
        }
        // HudKata's only window as wide as the display is the picture's panel.
        guard let picture = place(getpid(), wide: NSScreen.screens[0].frame.width), let other = place(pid, wide: 100) else { return }
        looks["picture \(picture.at < other.at ? "over" : "under") it, at level \(picture.level)", default: 0] += 1
    }

    /// Whether the HUD's frame is on the screen, by its thin strips, and whether another app's window
    /// `w` is in front of the HUD's.
    static func frameLook(hud: Hud, other pid: pid_t, _ w: AXUIElement) {
        let list = (CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]]) ?? []
        func bounds(_ i: [String: Any]) -> CGRect {
            (i[kCGWindowBounds as String] as? NSDictionary).flatMap { CGRect(dictionaryRepresentation: $0) } ?? .zero
        }
        func at(_ owner: pid_t, _ f: CGRect?) -> Int? {
            guard let f else { return nil }
            for (n, i) in list.enumerated() where (i[kCGWindowOwnerPID as String] as? Int32) == owner {
                let b = bounds(i)
                if abs(b.minX - f.minX) < 2, abs(b.minY - f.minY) < 2, abs(b.width - f.width) < 2 { return n }
            }
            return nil
        }
        let strips = list.contains { i in
            let b = bounds(i)
            return (i[kCGWindowOwnerPID as String] as? Int32) == getpid() && min(b.width, b.height) <= 13 && max(b.width, b.height) > 100
        }
        guard let o = at(pid, AX.frame(w)), let h = at(hud.pid, hud.window.flatMap(AX.frame)) else { return }
        looks["frame \(strips ? "up" : "gone"), the other window \(o < h ? "in front" : "behind")", default: 0] += 1
    }
}

@MainActor
enum Round11 {
    static func run(display d: Display, results: URL) async -> [String: Any] {
        var out: [String: Any] = [:]
        func pause(_ s: Double) async { try? await Task.sleep(nanoseconds: UInt64(s * 1e9)) }
        func cmdCmd(_ modifier: String = "Cmd") async {
            PrefixTaps.tap(modifier)
            try? await Task.sleep(nanoseconds: 90_000_000)
            PrefixTaps.tap(modifier)
            await pause(0.5)
        }
        func record(_ name: String, seconds: Double, _ body: () async -> Void) async {
            let recorder = Recorder()
            try? await recorder.start(width: 640)
            await pause(0.2)
            let start = CACurrentMediaTime()
            await body()
            await pause(seconds)
            let frames = await recorder.stop()
            Round4.save(frames, start: start, name: name, results: results)
            if let sheet = Sheet.make(frames.map(\.image), columns: 6, cellWidth: 320) {
                Capture.savePNG(sheet, to: results.appendingPathComponent("\(name).png"))
            }
            if let last = frames.last?.image { Capture.savePNG(last, to: results.appendingPathComponent("\(name)-last.png")) }
        }

        // The apps: TextEdit with two windows, Finder with two.
        let note = results.appendingPathComponent("note.txt"), note2 = results.appendingPathComponent("note2.txt")
        try? "A HudKata proof-of-concept window.\n".write(to: note, atomically: true, encoding: .utf8)
        try? "The other window.\n".write(to: note2, atomically: true, encoding: .utf8)
        guard let text = Apps.open(name: "TextEdit", bundleID: "com.apple.TextEdit", argument: note.path) else { return ["error": "no TextEdit"] }
        _ = Apps.open(name: "TextEdit", bundleID: "com.apple.TextEdit", argument: note2.path)
        let finder = Apps.open(name: "Finder", bundleID: "com.apple.finder", argument: NSHomeDirectory())
        _ = Apps.open(name: "Finder", bundleID: "com.apple.finder", argument: "/Applications")
        pump(1.5)

        let manager = HudManager(display: d)
        manager.pickerOnBind = false
        keep.append(manager)
        pump(0.5)
        await record("idle", seconds: 0.3) {}

        // The HUD window and the Dock: its fixed size, where it sits by the Dock, and following the Dock
        // to the right and back (System Events sets the Dock's side, as Settings does).
        func dockSide(_ side: String) -> String {
            let task = Process()
            task.executableURL = URL(fileURLWithPath: "/usr/bin/osascript")
            task.arguments = ["-e", "tell application \"System Events\" to tell dock preferences to set screen edge to \(side)"]
            let pipe = Pipe()
            task.standardError = pipe
            task.standardOutput = pipe
            do { try task.run() } catch { return "\(error)" }
            task.waitUntilExit()
            return String(data: pipe.fileHandleForReading.readDataToEndOfFile(), encoding: .utf8) ?? ""
        }
        var dock: [String: Any] = ["bottom": ["dock": rect(HudWindow.dockRect()), "hudWindow": rect(manager.window.spot),
                                              "dockWindows": HudWindow.dockWindows().map { rect($0) }] as [String: Any]]
        let toRight = dockSide("right")
        await pause(4.5)
        dock["right"] = ["osascript": toRight, "dock": rect(HudWindow.dockRect()), "hudWindow": rect(manager.window.spot),
                         "dockWindows": HudWindow.dockWindows().map { rect($0) }] as [String: Any]
        await record("dock-right", seconds: 0.3) {}
        let back = dockSide("bottom")
        await pause(4.5)
        dock["back"] = ["osascript": back, "dock": rect(HudWindow.dockRect()), "hudWindow": rect(manager.window.spot)] as [String: Any]
        out["dock"] = dock
        log("dock: \(dock)")

        // TextEdit's note in front, then Cmd, Cmd and H.
        let target = AX.windows(pid: text.app.processIdentifier).first { AX.title($0).hasPrefix("note.txt") } ?? text.window
        let original = AX.frame(target)
        text.app.activate()
        AX.raise(target)
        _ = Round6.waitFocused(text.app.processIdentifier)
        pump(0.5)
        await record("open-empty", seconds: 0.6) { await cmdCmd() }
        out["openEmpty"] = ["open": manager.modeOpen, "drops": manager.dropCount] as [String: Any]
        PrefixTaps.key(kVK_UpArrow)
        await pause(1.0)
        out["afterH"] = ["huds": manager.huds.count, "open": manager.modeOpen,
                         "frame": rect(manager.huds.first?.window.flatMap(AX.frame)), "original": rect(original)] as [String: Any]
        guard let hud = manager.huds.first else {
            out["events"] = manager.events
            return out
        }
        pump(0.5)
        out["framedAfterBind"] = hud.framed

        // Cmd, Cmd with a HUD: its teardrop; 1 slides it out, then in.
        await record("open-1", seconds: 0.8) { await cmdCmd() }
        out["openOne"] = ["open": manager.modeOpen, "drops": manager.dropCount] as [String: Any]
        await record("out-1", seconds: 1.5) { PrefixTaps.key(kVK_ANSI_1) }
        out["afterOut"] = ["shown": hud.shown, "framed": hud.framed] as [String: Any]
        await cmdCmd()
        await record("in-1", seconds: 2.0) { PrefixTaps.key(kVK_ANSI_1) }
        out["afterIn"] = ["shown": hud.shown, "framed": hud.framed, "frame": rect(hud.window.flatMap(AX.frame))] as [String: Any]

        // The frame: its tab resizes the window; the window's own right edge doesn't.
        if let w = hud.window, let before = AX.frame(w) {
            let tab = hud.resizeTab
            await record("resize-tab", seconds: 1.0) { await Mouse.drag(from: CGPoint(x: tab.midX, y: tab.midY), by: CGVector(dx: 40, dy: 30)) }
            let afterTab = AX.frame(w)
            await record("resize-edge", seconds: 1.0) {
                if let f = afterTab { await Mouse.drag(from: CGPoint(x: f.maxX - 1, y: f.midY), by: CGVector(dx: -80, dy: 0)) }
            }
            out["resize"] = ["before": rect(before), "afterTab": rect(afterTab), "afterEdgeDrag": rect(AX.frame(w)),
                             "tab": rect(tab)] as [String: Any]
            // A slow drag, half a point at a time, as a hand's is (#31): the whole of it, both ways.
            if let from = AX.frame(w) {
                let t = hud.resizeTab
                await Mouse.drag(from: CGPoint(x: t.midX, y: t.midY), by: CGVector(dx: 20, dy: 40), steps: 80)
                await pause(1.0)
                out["resizeSlow"] = ["before": rect(from), "dragged": [20, 40], "after": rect(AX.frame(w))] as [String: Any]
                log("slow drag: \(out["resizeSlow"]!)")
            }
        }

        // The focus moving to Finder slides it out.
        if let finder {
            // The frame goes at once (R4.9), before the slide out.
            let framedBefore = hud.framed
            var soon: [String: Any] = [:]
            // Finder's window over the HUD's left half: its slide out goes under it (R4.2.3). Looked at
            // as it slides: which is in front, the picture's panel or Finder's window, and their levels.
            let finderFrame = AX.frame(finder.window)
            if let f = hud.window.flatMap(AX.frame) {
                AX.setPosition(finder.window, CGPoint(x: f.minX - 40, y: f.minY + 20))
                AX.setSize(finder.window, CGSize(width: f.width / 2 + 40, height: f.height))
                await pause(0.5)
            }
            StackLook.looks = [:]
            let finderPid = finder.app.processIdentifier
            let look = Timer(timeInterval: 0.01, repeats: true) { _ in MainActor.assumeIsolated { StackLook.look(over: finderPid) } }
            RunLoop.main.add(look, forMode: .common)
            await record("focus-away", seconds: 1.8) {
                finder.app.activate()
                AX.raise(finder.window)
                await pause(0.12)
                soon = ["framed": hud.framed, "shown": hud.shown]
            }
            look.invalidate()
            out["focusAway"] = ["shown": hud.shown, "framedBefore": framedBefore, "after120ms": soon,
                                "stack": StackLook.looks] as [String: Any]
            log("slide out under Finder: \(StackLook.looks)")
            if let finderFrame {
                AX.setPosition(finder.window, finderFrame.origin)
                AX.setSize(finder.window, finderFrame.size)
                await pause(0.3)
            }
        }

        // A click on another window (R4.9): Finder's, 40 points of it out from under the HUD's left side.
        // The frame is gone by the time that window is in front; without hiding it on the press, first,
        // to compare. Then a click in the HUD's own window, and on the menu bar, which leave it.
        if let finder, let w = hud.window {
            let finderFrame = AX.frame(finder.window), finderPid = finder.app.processIdentifier
            var clickAway: [String: Any] = [:]
            for hides in [false, true] {
                Hud.hidesFrameOnPress = hides
                finder.app.activate()
                AX.raise(finder.window)
                await pause(1.0)
                AX.setPosition(finder.window, CGPoint(x: hud.frame.minX - 40, y: hud.frame.minY + 20))
                AX.setSize(finder.window, CGSize(width: hud.frame.width / 2 + 40, height: hud.frame.height))
                await pause(0.5)
                if !hud.shown { manager.toggle(hud.number) }
                await pause(2.5)
                let before = hud.framed
                var stays: [String: Bool] = [:]
                if hides, let f = AX.frame(w) {
                    await Mouse.click(at: CGPoint(x: f.midX, y: f.midY))
                    await pause(0.02)
                    stays["clicked in the HUD"] = hud.framed
                    await pause(0.6)
                    await Mouse.click(at: CGPoint(x: 600, y: 8))
                    await pause(0.02)
                    stays["clicked on the menu bar"] = hud.framed
                    await pause(0.6)
                }
                StackLook.looks = [:]
                let look = Timer(timeInterval: 0.004, repeats: true) { _ in
                    MainActor.assumeIsolated { StackLook.frameLook(hud: hud, other: finderPid, finder.window) }
                }
                RunLoop.main.add(look, forMode: .common)
                await record("click-away-\(hides ? "press" : "before")", seconds: 1.5) {
                    if let f = AX.frame(w) { await Mouse.click(at: CGPoint(x: f.minX - 20, y: f.midY)) }
                }
                look.invalidate()
                clickAway[hides ? "hidden on the press" : "not hidden on the press"] =
                    ["framedBefore": before, "stays": stays, "looks": StackLook.looks, "shownAfter": hud.shown] as [String: Any]
            }
            Hud.hidesFrameOnPress = true
            out["clickAway"] = clickAway
            log("click away: \(clickAway)")
            if let finderFrame {
                AX.setPosition(finder.window, finderFrame.origin)
                AX.setSize(finder.window, finderFrame.size)
                await pause(0.3)
            }
        }

        // A Finder window as HUD 2: parked (Finder has another window) and back, at its size.
        if let finder {
            let fw = AX.windows(pid: finder.app.processIdentifier).first { AX.frame($0) != nil } ?? finder.window
            finder.app.activate()
            AX.raise(fw)
            _ = Round6.waitFocused(finder.app.processIdentifier)
            pump(0.5)
            await cmdCmd()
            PrefixTaps.key(kVK_UpArrow)
            await pause(1.0)
            if let two = manager.huds.first(where: { $0.number == 2 }) {
                let docked = two.window.flatMap(AX.frame)
                await record("open-2", seconds: 0.8) { await cmdCmd() }
                await record("out-2", seconds: 1.5) { PrefixTaps.key(kVK_ANSI_2) }
                await cmdCmd()
                PrefixTaps.key(kVK_ANSI_2)
                await pause(2.0)
                out["finder"] = ["docked": rect(docked), "back": rect(two.window.flatMap(AX.frame)), "sizes": two.parkedSize,
                                 "shown": two.shown] as [String: Any]
            } else {
                out["finder"] = ["error": "didn't bind"]
            }
        }

        // Option, Option opens HUD mode too; Esc closes it. (Not Ctrl, Ctrl: on a keyboard without a
        // Globe key, the runners', it is macOS's default Dictation shortcut, whose prompt takes the focus.)
        var prefixes: [String: Any] = [:]
        for m in ["Option"] {
            PrefixTaps.seen = []
            await cmdCmd(m)
            log("prefix \(m): seen \(PrefixTaps.seen)")
            let opened = manager.modeOpen
            PrefixTaps.key(kVK_Escape)
            await pause(0.6)
            prefixes[m] = ["opened": opened, "closedByEsc": !manager.modeOpen] as [String: Any]
        }
        // Cmd tapped, then Option tapped: two different modifiers aren't the prefix.
        PrefixTaps.tap("Cmd")
        try? await Task.sleep(nanoseconds: 90_000_000)
        PrefixTaps.tap("Option")
        await pause(0.5)
        prefixes["mixed"] = ["opened": manager.modeOpen] as [String: Any]
        if manager.modeOpen {
            PrefixTaps.key(kVK_Escape)
            await pause(0.5)
        }
        out["prefixes"] = prefixes

        // HUD 1 in, then: a click on its teardrop slides it out, and again in.
        if !hud.shown {
            await cmdCmd()
            PrefixTaps.key(kVK_ANSI_1)
            await pause(2.0)
        }
        var clicks: [String: Any] = ["shownBefore": hud.shown]
        await cmdCmd()
        if let p = manager.window.dropOnScreen(1) {
            await Mouse.click(at: p)
            await pause(2.0)
            clicks["afterFirst"] = hud.shown
            await cmdCmd()
            if let q = manager.window.dropOnScreen(1) { await Mouse.click(at: q) }
            await pause(2.0)
            clicks["afterSecond"] = hud.shown
        } else {
            clicks["error"] = "no teardrop"
        }
        out["teardropClicks"] = clicks

        // Its edge: each of the four, the window first made larger than 90% of the display, so the cap
        // shows (one display here: the left-most and right-most are the main one).
        var edges: [String: Any] = [:]
        // On each, its frame (R4.9): open on that edge, the tab at that edge's corner, and a drag of the
        // tab toward the window shrinking it (along the edge both ways, as the window stays centered).
        if let w = hud.window {
            AX.setSize(w, CGSize(width: 600, height: 400))
            pump(0.5)
            edges["before"] = rect(AX.frame(w))
            for e in [Edge.left, .bottom, .right, .top] {
                manager.moveHud(1, to: e)
                await pause(2.5)
                let framed = AX.frame(w)
                let tab = hud.resizeTab
                let c = Decoration.tabCorner(e)
                let inward = CGVector(dx: c.right ? -40 : 40, dy: c.below ? -30 : 30)
                await record("frame-\(e.rawValue)", seconds: 1.0) {
                    await Mouse.drag(from: CGPoint(x: tab.midX, y: tab.midY), by: inward)
                }
                edges[e.rawValue] = ["frame": rect(framed), "edge": hud.edge.rawValue, "shown": hud.shown, "framed": hud.framed,
                                     "tab": rect(tab), "afterTabDrag": rect(AX.frame(w))] as [String: Any]
            }
        }
        // The cap itself: macOS kept TextEdit inside the display's visible part, under the cap, so the
        // moves above didn't reach it.
        edges["cap"] = [
            "display": ["w": d.width, "h": d.height],
            "2000x1500": rect(CGRect(origin: .zero, size: Hud.capped(CGSize(width: 2000, height: 1500), to: d))),
            "1000x500": rect(CGRect(origin: .zero, size: Hud.capped(CGSize(width: 1000, height: 500), to: d))),
            "500x400": rect(CGRect(origin: .zero, size: Hud.capped(CGSize(width: 500, height: 400), to: d))),
        ] as [String: Any]
        out["edges"] = edges

        // The frame's tab has the HUD's menu, its teardrop's (popping it up here would hold the round).
        out["tabMenu"] = ["wired": hud.onTabMenu != nil,
                          "items": manager.edgeMenu(for: 1)?.items.map { "\($0.title)\($0.state == .on ? " *" : "")" } ?? []] as [String: Any]

        // A click on the frame's tab pins the HUD; the focus away, its frame stays just above its window,
        // under a window in front of it; a click unpins it and slides it out; and the menu's Pin (#37).
        if let finder { out["pin"] = await Round11.pin(manager, hud: hud, finder: finder, text: text.app, results: results) }

        // Out, parked (TextEdit has another window); then moved, as macOS sometimes does: put back.
        await cmdCmd()
        PrefixTaps.key(kVK_ANSI_1)
        await pause(2.0)
        if let w = hud.window, !hud.shown {
            let parked = AX.frame(w)
            AX.setPosition(w, CGPoint(x: 300, y: 300))
            AX.setSize(w, CGSize(width: 400, height: 300))
            await pause(0.2)
            let moved = AX.frame(w)
            await pause(1.5)
            out["repark"] = ["parked": rect(parked), "moved": rect(moved), "after": rect(AX.frame(w))] as [String: Any]
        } else {
            out["repark"] = ["error": "not out", "shown": hud.shown] as [String: Any]
        }

        // Quitting from HUD mode: Cmd+Q there quits (counted here, not done); its menu has Quit HudKata.
        var quitting: [String: Any] = ["menu": manager.hudWindowMenu().items.map(\.title)]
        await cmdCmd()
        if manager.modeOpen {
            PrefixTaps.key(kVK_ANSI_Q, flags: .maskCommand)
            await pause(0.5)
            quitting["cmdQ"] = ["quitsAsked": manager.quitsAsked, "modeOpen": manager.modeOpen] as [String: Any]
        } else {
            quitting["error"] = "HUD mode didn't open"
        }
        out["quit"] = quitting

        // Closed, HudKata holds nothing on screen past the tab (the owner's Mac: hover stopped beside
        // it): the teardrops' panel off the screen, the HUD window the tab alone, and none of HudKata's
        // windows at points 30, 100 and 300 points left of the tab.
        await pause(1.0)
        let spot = manager.window.spot
        let mine = ((CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]]) ?? []).compactMap { w -> CGRect? in
            guard (w[kCGWindowOwnerPID as String] as? Int32) == ProcessInfo.processInfo.processIdentifier,
                  let b = w[kCGWindowBounds as String] as? NSDictionary else { return nil }
            return CGRect(dictionaryRepresentation: b)
        }
        let probes = [30.0, 100, 300].map { CGPoint(x: spot.minX - $0, y: spot.midY) }
        out["idle"] = ["modeOpen": manager.modeOpen, "dropsOnScreen": manager.window.dropsOnScreen,
                       "spot": rect(spot), "panel": rect(manager.window.panelFrame),
                       "windowsAtProbes": probes.map { p in mine.filter { $0.contains(p) }.map { rect($0) } }] as [String: Any]

        // H again on TextEdit's note: given back as it was.
        await cmdCmd()
        PrefixTaps.key(kVK_ANSI_1)
        await pause(1.5)
        text.app.activate()
        if let w = hud.window { AX.raise(w) }
        _ = Round6.waitFocused(text.app.processIdentifier)
        pump(0.5)

        // Another app's panel takes the keyboard without making its app active, as iTerm2's hotkey
        // window does: HUD 1 slides out, though TextEdit stays the frontmost app.
        if hud.shown, let exe = Bundle.main.executablePath {
            let helper = Process()
            helper.executableURL = URL(fileURLWithPath: exe)
            helper.arguments = ["--key-panel", "5"]
            helper.standardOutput = FileHandle.nullDevice
            helper.standardError = FileHandle.nullDevice
            var keyPanel: [String: Any] = ["shownBefore": hud.shown]
            do {
                try helper.run()
                await pause(2.0)
                keyPanel["helper"] = Int(helper.processIdentifier)
                keyPanel["keyboard"] = Int(Hud.keyboardApp() ?? -1)
                keyPanel["frontmostIsTextEdit"] = NSWorkspace.shared.frontmostApplication?.processIdentifier == text.app.processIdentifier
                keyPanel["shownAfter"] = hud.shown
            } catch {
                keyPanel["error"] = "\(error)"
            }
            if helper.isRunning { helper.terminate() }
            await pause(0.8)
            out["keyPanel"] = keyPanel
            // HUD 1 back in, with the focus, for H.
            if !hud.shown {
                await cmdCmd()
                PrefixTaps.key(kVK_ANSI_1)
                await pause(1.5)
            }
            text.app.activate()
            if let w = hud.window { AX.raise(w) }
            _ = Round6.waitFocused(text.app.processIdentifier)
            pump(0.5)
        }

        await cmdCmd()
        PrefixTaps.key(kVK_Delete)
        await pause(1.0)
        out["givenBack"] = ["huds": manager.huds.map(\.number), "frame": rect(AX.frame(target)), "original": rect(original)] as [String: Any]
        // The prefix, then an arrow (R10.4): the note, given back, a HUD again, on the bottom; then the
        // up arrow on it moves it to the top. Its frame's tab, 60 x 26, and the hand over it.
        var arrows: [String: Any] = [:]
        text.app.activate()
        AX.raise(target)
        _ = Round6.waitFocused(text.app.processIdentifier)
        pump(0.5)
        await cmdCmd()
        PrefixTaps.key(kVK_DownArrow)
        await pause(1.5)
        if let made = manager.huds.first(where: { $0.window.map { CFEqual($0, target) } ?? false }) {
            arrows["down"] = ["number": made.number, "edge": made.edge.rawValue, "shown": made.shown, "framed": made.framed,
                              "frame": rect(AX.frame(target)), "tab": rect(made.resizeTab)] as [String: Any]
            let tab = made.resizeTab
            Mouse.move(to: CGPoint(x: tab.midX - 20, y: tab.midY - 40))
            await pause(0.3)
            let away = NSCursor.currentSystem
            Mouse.move(to: CGPoint(x: tab.midX, y: tab.midY))
            await pause(0.3)
            Mouse.move(to: CGPoint(x: tab.midX + 3, y: tab.midY))
            await pause(0.3)
            let over = NSCursor.currentSystem
            let hand = NSCursor.openHand
            func same(_ c: NSCursor?) -> Bool { c.map { $0.hotSpot == hand.hotSpot && $0.image.size == hand.image.size } ?? false }
            arrows["cursor"] = ["awayIsHand": same(away), "overIsHand": same(over),
                                "backgroundCursor": BackgroundCursor.result,
                                "heard": ["entered": StripView.heard.entered, "moved": StripView.heard.moved],
                                "over": over.map { "\($0.hotSpot) \($0.image.size)" } ?? "none",
                                "hand": "\(hand.hotSpot) \(hand.image.size)"] as [String: Any]
            await record("arrow-bottom", seconds: 0.3) {}
            await cmdCmd()
            PrefixTaps.key(kVK_UpArrow)
            await pause(2.5)
            arrows["up"] = ["number": made.number, "edge": made.edge.rawValue, "shown": made.shown,
                            "frame": rect(AX.frame(target))] as [String: Any]
        } else {
            arrows["error"] = "no HUD for the note"
        }
        out["arrows"] = arrows

        // An only window (Calculator's) as a HUD, in view, when another app's panel takes the keyboard
        // (as iTerm2's hotkey window does): it slides out parked, its app not hidden, so the panel keeps
        // the keyboard; once the panel goes, its app is hidden. Then in again, at its frame.
        var only: [String: Any] = [:]
        if let calc = Apps.open(name: "Calculator", bundleID: "com.apple.calculator", argument: ""),
           let exe = Bundle.main.executablePath {
            let cw = calc.window
            calc.app.activate()
            AX.raise(cw)
            _ = Round6.waitFocused(calc.app.processIdentifier)
            pump(0.5)
            let original = AX.frame(cw)
            await cmdCmd()
            PrefixTaps.key(kVK_UpArrow)
            await pause(1.5)
            calc.app.activate()
            AX.raise(cw)
            _ = Round6.waitFocused(calc.app.processIdentifier)
            await pause(1.0)
            if let ch = manager.huds.first(where: { $0.window.map { CFEqual($0, cw) } ?? false }) {
                only["bound"] = ["number": ch.number, "shown": ch.shown, "frame": rect(AX.frame(cw))] as [String: Any]
                let helper = Process()
                helper.executableURL = URL(fileURLWithPath: exe)
                helper.arguments = ["--key-panel", "8"]
                helper.standardOutput = FileHandle.nullDevice
                helper.standardError = FileHandle.nullDevice
                if (try? helper.run()) != nil {
                    await pause(2.5)
                    only["panelUp"] = ["shown": ch.shown, "keyboardIsPanel": Hud.keyboardApp() == helper.processIdentifier,
                                       "calcHidden": calc.app.isHidden, "frame": rect(AX.frame(cw)),
                                       "hideWhenFree": ch.hideWhenFree.map { Int($0) } ?? -1] as [String: Any]
                    await record("only-window-panel", seconds: 0.3) {}
                    helper.terminate()
                    await pause(1.5)
                    only["panelGone"] = ["calcHidden": calc.app.isHidden, "hiddenWhileParked": ch.hiddenWhileParked] as [String: Any]
                    // In again with its number: shown, at its frame; then given back.
                    let digits = [kVK_ANSI_1, kVK_ANSI_2, kVK_ANSI_3, kVK_ANSI_4, kVK_ANSI_5, kVK_ANSI_6, kVK_ANSI_7, kVK_ANSI_8, kVK_ANSI_9]
                    await cmdCmd()
                    PrefixTaps.key(digits[ch.number - 1])
                    await pause(2.0)
                    only["back"] = ["shown": ch.shown, "calcHidden": calc.app.isHidden, "frame": rect(AX.frame(cw)),
                                    "original": rect(original)] as [String: Any]
                    calc.app.activate()
                    AX.raise(cw)
                    _ = Round6.waitFocused(calc.app.processIdentifier)
                    pump(0.3)
                    await cmdCmd()
                    PrefixTaps.key(kVK_Delete)
                    await pause(1.0)
                }
                if helper.isRunning { helper.terminate() }
                calc.app.terminate()
                // Gone before the click checks open it again: macOS refuses to (-600) while it is quitting.
                for _ in 0..<50 where !calc.app.isTerminated { await pause(0.1) }
                await pause(1.0)
            } else {
                only["error"] = "no HUD for Calculator"
            }
        } else {
            only["error"] = "no Calculator"
        }
        out["onlyWindow"] = only

        // HUD mode by the mouse alone: the HUD window clicked, then a sector.
        if let finder { out["clicks"] = await Round11.clicks(manager, finder: finder, note: target, text: text.app) }
        // A second Space: a HUD left in view on the first, its sector clicked on the second.
        if let finder { out["spaces"] = await Round11.spaces(manager, finder: finder, note: target, text: text.app, results: results) }

        // HUD mode's rings with 1 to 9 HUDs, and 12, 20 and 36 (0, then A to Z past 9), pictures for the pull
        // request; how many each ring held.
        var rings: [[String: Any]] = []
        // Calculator, quit just before, may still be moving the focus: let it settle first.
        await pause(1.5)
        for n in [1, 2, 3, 4, 5, 6, 7, 8, 9, 12, 20, 36] {
            // Apps still running, so every sector has an icon.
            let apps = NSWorkspace.shared.runningApplications.filter { $0.activationPolicy == .regular && !$0.isTerminated && $0.icon != nil }
            let previews = (1...n).map { k in
                Hud.preview(number: k, color: Hud.color(k),
                            pid: apps.isEmpty ? 0 : apps[(k - 1) % apps.count].processIdentifier)
            }
            manager.window.activate(huds: previews)
            await pause(1.2)
            if !manager.window.active {  // closed by a focus change: open it again
                manager.window.activate(huds: previews)
                await pause(1.2)
            }
            let r = manager.window.dropsOnDisplay
            let shot = Process()
            shot.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
            shot.arguments = ["-x", "-R", "\(Int(r.minX)),\(Int(r.minY)),\(Int(r.width)),\(Int(r.height))",
                              results.appendingPathComponent("rings-\(n).png").path]
            try? shot.run()
            shot.waitUntilExit()
            rings.append(["n": n, "rings": manager.window.ringCounts, "shot": shot.terminationStatus])
            manager.window.deactivate()
            await pause(0.6)
        }
        out["rings"] = rings
        out["labels"] = ["1": Hud.label(1), "9": Hud.label(9), "10": Hud.label(10), "11": Hud.label(11), "36": Hud.label(36),
                         "a": Hud.number(ofLabel: "a") ?? -1, "A": Hud.number(ofLabel: "A") ?? -1,
                         "z": Hud.number(ofLabel: "z") ?? -1, "0": Hud.number(ofLabel: "0") ?? -1] as [String: Any]
        out["events"] = manager.events
        out["hudEvents"] = hud.events
        manager.restoreAll()
        if let finder {
            manager.huds.map(\.number).forEach { manager.giveBack($0) }
            await pause(0.5)
            out["displays"] = await Round11.displays(finder: finder, results: results)
        }
        // Gone, so round 12's HudKata is the only one that hears the prefix.
        manager.shutdown()
        return out
    }
}
