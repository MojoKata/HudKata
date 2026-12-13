// Round 4's spikes: one window of an app with several put out of sight by minimizing it while its app
// is hidden, so the Dock's animation can't be seen; and the HUD driven by its hotkey, pressed with
// synthetic key events and recorded.
import AppKit
import QuartzCore

@MainActor
enum Round4 {
    /// TextEdit with two windows: `target` goes out of sight and back, the other stays. Each way is
    /// hide the app, minimize or restore the target while hidden, show the app. Recorded, to see how
    /// long the other window is gone, and whether any animation shows.
    static func oneWindow(app: NSRunningApplication, target: AXUIElement, other: AXUIElement,
                          display d: Display, results: URL) async -> [String: Any] {
        let axApp = AXUIElementCreateApplication(app.processIdentifier)
        var out: [String: Any] = ["target": AX.title(target), "other": AX.title(other)]
        let recorder = Recorder()
        do { try await recorder.start(width: 512) } catch { out["recorder"] = "\(error)" }
        pump(0.3)
        var marks: [String: Double] = [:]
        func mark(_ name: String) { marks[name] = CACurrentMediaTime() }
        func wait(_ what: () -> Bool) -> Double {
            let t0 = now()
            while !what() && ms(since: t0) < 2000 { pump(0.005) }
            return round2(ms(since: t0))
        }
        func hidden() -> Bool { (AX.attribute(axApp, kAXHiddenAttribute) as? Bool) ?? false }

        mark("start")
        AXUIElementSetAttributeValue(axApp, kAXHiddenAttribute as CFString, kCFBooleanTrue)
        out["hideMs"] = wait { hidden() }
        mark("minimize")
        let minErr = AX.setMinimized(target, true)
        out["minimizeError"] = minErr.rawValue
        out["minimizeMs"] = wait { AX.minimized(target) == true }
        mark("show")
        AXUIElementSetAttributeValue(axApp, kAXHiddenAttribute as CFString, kCFBooleanFalse)
        out["showMs"] = wait { !hidden() }
        pump(1.0)
        out["targetMinimizedAfter"] = AX.minimized(target) ?? NSNull()
        out["otherMinimizedAfter"] = AX.minimized(other) ?? NSNull()

        mark("back")
        AXUIElementSetAttributeValue(axApp, kAXHiddenAttribute as CFString, kCFBooleanTrue)
        out["hide2Ms"] = wait { hidden() }
        mark("restore")
        AX.setMinimized(target, false)
        out["restoreMs"] = wait { AX.minimized(target) == false }
        mark("show2")
        AXUIElementSetAttributeValue(axApp, kAXHiddenAttribute as CFString, kCFBooleanFalse)
        out["show2Ms"] = wait { !hidden() }
        pump(0.3)
        out["targetMinimizedAfterRestore"] = AX.minimized(target) ?? NSNull()
        out["appHiddenAfterRestore"] = hidden()
        // Round 4: the target didn't come back into view; raised, to see whether that's what it lacks.
        AX.raise(target)
        pump(0.7)
        out["targetMinimizedAfterRaise"] = AX.minimized(target) ?? NSNull()
        mark("end")
        let frames = await recorder.stop()
        out["targetFrameAfter"] = rect(AX.frame(target))
        if let start = marks["start"] {
            out["marksMs"] = marks.mapValues { round2(($0 - start) * 1000) }
            save(frames, start: start, name: "TextEdit-one-window", results: results)
            if let sheet = Sheet.make(frames.map(\.image), columns: 6, cellWidth: 256) {
                Capture.savePNG(sheet, to: results.appendingPathComponent("TextEdit-one-window.png"))
            }
        }
        out["frames"] = frames.count
        log("oneWindow: \(out)")
        return out
    }

    static func save(_ frames: [(time: Double, image: CGImage)], start: Double, name: String, results: URL) {
        let dir = results.appendingPathComponent(name, isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        for f in frames {
            let msFromStart = Int(((f.time - start) * 1000).rounded())
            Capture.savePNG(f.image, to: dir.appendingPathComponent(String(format: "%+05d.png", msFromStart)))
        }
    }

    /// Presses the hotkey `presses` times, 1.5 s apart, recording around each press: the first binds
    /// and docks the focused window, then out, in, out, in. Ends the process when done.
    static func driveHud(_ hud: Hud, presses: Int, results: URL, finish: @escaping @MainActor ([String: Any]) -> Void) async {
        var out: [String: Any] = [:]
        var pressMarks: [Double] = []
        for i in 0..<presses {
            let recorder = Recorder()
            try? await recorder.start(width: 512)
            try? await Task.sleep(nanoseconds: 300_000_000)
            let start = CACurrentMediaTime()
            pressMarks.append(start)
            HotKey.press()
            try? await Task.sleep(nanoseconds: 1_500_000_000)
            let frames = await recorder.stop()
            save(frames, start: start, name: "hud-\(i)", results: results)
            if let sheet = Sheet.make(frames.map(\.image), columns: 6, cellWidth: 256) {
                Capture.savePNG(sheet, to: results.appendingPathComponent("hud-\(i).png"))
            }
            log("hud press \(i): \(frames.count) frames")
        }
        out["events"] = hud.events
        out["presses"] = presses
        hud.restore()
        finish(out)
    }
}
