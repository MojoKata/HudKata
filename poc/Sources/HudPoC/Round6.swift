// Round 6's spikes: the HUD keeps its window docked when the user drags or resizes it (R2.6, A2.8),
// and the done test of DEVELOP.md: ten toggles of each of three apps (a native one, Safari, an Electron
// app), each slide recorded and every frame's change counted, to show no jump, flash or double.
import AppKit
import QuartzCore

@MainActor
enum Round6 {
    /// Waits until the app with `pid` has the focus.
    static func waitFocused(_ pid: pid_t, seconds: Double = 5) -> Bool {
        let system = AXUIElementCreateSystemWide()
        let t0 = now()
        while ms(since: t0) < seconds * 1000 {
            if let app = AX.attribute(system, kAXFocusedApplicationAttribute) {
                var p: pid_t = 0
                AXUIElementGetPid(app as! AXUIElement, &p)
                if p == pid { return true }
            }
            pump(0.05)
        }
        return false
    }

    /// Binds the focused window with one press of the hotkey, and waits for it to dock.
    static func bind(_ hud: Hud) async -> Bool {
        HotKey.press()
        for _ in 0..<40 where hud.window == nil { try? await Task.sleep(nanoseconds: 50_000_000) }
        return hud.window != nil
    }

    /// Drags the docked window three ways (by its title bar; by its top edge, the docked side; by its
    /// right edge) and records where it was let go and where the HUD put it.
    static func stayDocked(_ hud: Hud, display d: Display, results: URL) async -> [String: Any] {
        var out: [String: Any] = [:]
        guard let w = hud.window else { return ["error": "not bound"] }
        let cases: [(String, (CGRect) -> (CGPoint, CGVector))] = [
            ("titleBar", { f in (CGPoint(x: f.midX, y: f.minY + 10), CGVector(dx: 150, dy: 120)) }),
            ("topEdge", { f in (CGPoint(x: f.midX, y: f.minY + 1), CGVector(dx: 0, dy: 60)) }),
            ("rightEdge", { f in (CGPoint(x: f.maxX - 1, y: f.midY), CGVector(dx: -120, dy: 0)) }),
        ]
        for (name, gesture) in cases {
            guard let before = AX.frame(w) else { continue }
            let (from, by) = gesture(before)
            let recorder = Recorder()
            try? await recorder.start(width: 512)
            try? await Task.sleep(nanoseconds: 200_000_000)
            let start = CACurrentMediaTime()
            await Mouse.drag(from: from, by: by)
            pump(0.03)
            let released = AX.frame(w)
            try? await Task.sleep(nanoseconds: 1_200_000_000)
            let frames = await recorder.stop()
            let after = AX.frame(w)
            Round4.save(frames, start: start, name: "docked-\(name)", results: results)
            if let sheet = Sheet.make(frames.map(\.image), columns: 6, cellWidth: 256) {
                Capture.savePNG(sheet, to: results.appendingPathComponent("docked-\(name).png"))
            }
            let r: [String: Any] = ["before": rect(before), "atRelease": rect(released), "after": rect(after),
                                    "docked": after.map { abs($0.minY - d.menuBar) < 0.5 && abs($0.midX - d.width / 2) < 1 } ?? false]
            out[name] = r
            log("stayDocked.\(name): \(r)")
        }
        out["events"] = hud.events
        return out
    }

    /// Presses the hotkey `2 * toggles` times, 2.5 s apart (out, in, ...), recording each slide from
    /// just after its picture is taken, and counting each frame's change. Frames are kept for the first
    /// `keep` presses.
    static func toggles(_ hud: Hud, name: String, toggles: Int, keep: Int, display d: Display, results: URL) async -> [String: Any] {
        var presses: [[String: Any]] = []
        let skipTop = Double(d.menuBar) / Double(d.height)
        for i in 0..<(2 * toggles) {
            let recorder = Recorder()
            var started: Double?
            hud.beforeSlide = {
                do { try await recorder.start(width: 512) } catch { log("recorder: \(error)") }
                pump(0.2)
                started = CACurrentMediaTime()
            }
            let eventsBefore = hud.events.count
            let press = CACurrentMediaTime()
            HotKey.press()
            try? await Task.sleep(nanoseconds: 2_500_000_000)
            let frames = await recorder.stop()
            hud.beforeSlide = nil
            let start = started ?? press
            log("\(name) press \(i): stream statuses \(recorder.statuses)")
            if i < keep {
                Round4.save(frames, start: start, name: "\(name)-\(i)", results: results)
                if let sheet = Sheet.make(frames.map(\.image), columns: 6, cellWidth: 256) {
                    Capture.savePNG(sheet, to: results.appendingPathComponent("\(name)-\(i).png"))
                }
            }
            let did = hud.events.count > eventsBefore ? (hud.events.last?["did"] ?? "?") : "nothing"
            let changes = Changes.between(frames, start: start, skipTop: skipTop)
            presses.append(["press": i, "did": did, "frames": frames.count, "changes": changes])
            log("\(name) press \(i): \(did), \(frames.count) frames")
        }
        return ["presses": presses]
    }
}
