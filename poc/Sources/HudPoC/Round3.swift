// Round 3's spikes: hiding an app through Accessibility, and the first slide: a still picture of the
// window, in the overlay, out of the top edge and back, with the real window out of sight, recorded
// frame by frame.
import AppKit
import QuartzCore

@MainActor
enum Round3 {
    /// Hides and shows the app through Accessibility's `kAXHiddenAttribute`, which `NSRunningApplication`
    /// refused in round 2.
    static func axHide(_ t: TestApp, display d: Display, results: URL) async -> [String: Any] {
        let app = AXUIElementCreateApplication(t.app.processIdentifier)
        let windowID: CGWindowID?
        do { windowID = try await Capture.scWindow(pid: t.app.processIdentifier, near: AX.frame(t.window))?.windowID } catch { windowID = nil }
        var t0 = now()
        let err = AXUIElementSetAttributeValue(app, kAXHiddenAttribute as CFString, kCFBooleanTrue)
        while (AX.attribute(app, kAXHiddenAttribute) as? Bool) != true && ms(since: t0) < 2000 { pump(0.005) }
        let hideMs = ms(since: t0)
        let hidden = (AX.attribute(app, kAXHiddenAttribute) as? Bool) ?? false
        pump(0.3)
        var capture: Any = "no window id"
        if let windowID {
            do {
                if let sc = try await Capture.scWindow(id: windowID) {
                    let image = try await Capture.still(sc, scale: d.scale, shadow: false)
                    capture = ["ink": Capture.inkShare(image), "onScreen": sc.isOnScreen] as [String: Any]
                } else {
                    capture = "not listed"
                }
            } catch {
                capture = "error: \(error)"
            }
        }
        t0 = now()
        AXUIElementSetAttributeValue(app, kAXHiddenAttribute as CFString, kCFBooleanFalse)
        while (AX.attribute(app, kAXHiddenAttribute) as? Bool) != false && ms(since: t0) < 2000 { pump(0.005) }
        let showMs = ms(since: t0)
        pump(0.3)
        let out: [String: Any] = ["error": err.rawValue, "hidden": hidden, "hideMs": round2(hideMs),
                                  "showMs": round2(showMs), "capture": capture, "frameAfter": rect(AX.frame(t.window))]
        log("axHide: \(out)")
        return out
    }

    enum Away: String { case appHidden, parkedBottom }

    /// One slide out of the top edge and back in, with the window put out of sight by `away`; the
    /// frames recorded around it are saved, and a contact sheet of each half.
    static func slide(_ t: TestApp, display d: Display, away: Away, results: URL) async -> [String: Any] {
        let w = t.window
        let app = AXUIElementCreateApplication(t.app.processIdentifier)
        guard let frame = AX.frame(w) else { return ["error": "no frame"] }
        var out: [String: Any] = ["away": away.rawValue, "frame": rect(frame)]
        let image: CGImage
        do {
            guard let sc = try await Capture.scWindow(pid: t.app.processIdentifier, near: frame) else { return ["error": "no window"] }
            image = try await Capture.still(sc, scale: d.scale, shadow: false)
        } catch {
            return ["error": "\(error)"]
        }
        let overlay = Overlay(display: d)
        let recorder = Recorder()
        do { try await recorder.start(width: 512) } catch { out["recorder"] = "\(error)" }
        pump(0.3)
        var marks: [String: Double] = [:]
        func mark(_ name: String) { marks[name] = CACurrentMediaTime() }

        // Out: the picture over the window, then the window away, then the picture slides up.
        mark("pictureShown")
        overlay.show(image, at: frame, scale: d.scale)
        pump(0.05)
        mark("windowAway")
        switch away {
        case .appHidden: AXUIElementSetAttributeValue(app, kAXHiddenAttribute as CFString, kCFBooleanTrue)
        case .parkedBottom: AX.setPosition(w, CGPoint(x: frame.minX, y: d.height + 50))
        }
        pump(0.1)
        mark("slideOut")
        overlay.slide(to: overlay.aboveTop(of: frame), seconds: 0.2, timing: .easeIn)
        mark("outDone")
        pump(0.5)

        // In: the picture slides down, the window comes back under it, then the picture goes.
        mark("slideIn")
        overlay.slide(to: overlay.position(of: frame), seconds: 0.2, timing: .easeOut)
        mark("windowBack")
        switch away {
        case .appHidden: AXUIElementSetAttributeValue(app, kAXHiddenAttribute as CFString, kCFBooleanFalse)
        case .parkedBottom: AX.setPosition(w, frame.origin)
        }
        AX.raise(w)
        pump(0.1)
        mark("pictureGone")
        overlay.hide()
        pump(0.4)
        let frames = await recorder.stop()
        out["frameAfter"] = rect(AX.frame(w))

        // The frames, timed from the picture's showing, and a sheet of each half.
        guard let start = marks["pictureShown"], let first = frames.first?.time else {
            out["frames"] = frames.count
            return out
        }
        out["marksMs"] = marks.mapValues { round2(($0 - start) * 1000) }
        out["frames"] = frames.count
        out["framesMs"] = frames.map { round2(($0.time - start) * 1000) }
        out["firstFrameMs"] = round2((first - start) * 1000)
        let dir = results.appendingPathComponent("\(t.name)-\(away.rawValue)", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        for f in frames {
            let msFromStart = Int(((f.time - start) * 1000).rounded())
            Capture.savePNG(f.image, to: dir.appendingPathComponent(String(format: "%+05d.png", msFromStart)))
        }
        func half(_ from: String, _ to: String, _ name: String) {
            guard let a = marks[from], let b = marks[to] else { return }
            let images = frames.filter { $0.time >= a - 0.05 && $0.time <= b + 0.15 }.map(\.image)
            if let sheet = Sheet.make(images, columns: 6, cellWidth: 256) {
                Capture.savePNG(sheet, to: results.appendingPathComponent("\(t.name)-\(away.rawValue)-\(name).png"))
            }
        }
        half("pictureShown", "outDone", "out")
        half("slideIn", "pictureGone", "in")
        log("slide \(away.rawValue): \(out.filter { $0.key != "framesMs" })")
        return out
    }
}
