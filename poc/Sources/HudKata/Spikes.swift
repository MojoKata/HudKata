// Round 1's spikes (DEVELOP.md, "The macOS proof of concept"): permissions, Accessibility timing,
// the walls, pictures, and out of sight. Each returns what it measured, for results.json.
import AppKit
import ScreenCaptureKit

func log(_ s: String) {
    print(s)
    fflush(stdout)
}

/// The primary display, in Accessibility's coordinates (top-left origin).
struct Display {
    let width: CGFloat
    let height: CGFloat
    let menuBar: CGFloat
    let scale: CGFloat
    /// The display less the menu bar and the Dock, in Accessibility's coordinates: its top is
    /// `visibleTop` (`menuBar` on the main display).
    var visibleLeft: CGFloat = 0
    var visibleRight: CGFloat = 0
    var visibleBottom: CGFloat = 0
    /// Where the display's top left is, in Accessibility's coordinates (the main display's is 0, 0).
    var originX: CGFloat = 0
    var originY: CGFloat = 0
    var visibleTop: CGFloat { originY + menuBar }
    var frameAX: CGRect { CGRect(x: originX, y: originY, width: width, height: height) }

    static var main: Display { of(NSScreen.screens[0]) }

    static func of(_ s: NSScreen) -> Display {
        let mainHeight = NSScreen.screens[0].frame.height
        var d = Display(width: s.frame.width, height: s.frame.height,
                        menuBar: s.frame.maxY - s.visibleFrame.maxY, scale: s.backingScaleFactor)
        d.originX = s.frame.minX
        d.originY = mainHeight - s.frame.maxY
        d.visibleLeft = s.visibleFrame.minX
        d.visibleRight = s.visibleFrame.maxX
        d.visibleBottom = mainHeight - s.visibleFrame.minY
        return d
    }

    /// The display a HUD on `edge` slides on: the main display for the top and the bottom; the
    /// left-most display for the left, the right-most for the right, the edges of the whole desktop.
    static func forEdge(_ edge: Edge) -> Display {
        let screens = NSScreen.screens
        switch edge {
        case .top, .bottom: return .main
        case .left: return of(screens.min { $0.frame.minX < $1.frame.minX } ?? screens[0])
        case .right: return of(screens.max { $0.frame.maxX < $1.frame.maxX } ?? screens[0])
        }
    }
}

@MainActor
enum Spikes {
    static func environment() -> [String: Any] {
        let v = ProcessInfo.processInfo.operatingSystemVersion
        return [
            "macOS": "\(v.majorVersion).\(v.minorVersion).\(v.patchVersion)",
            "screens": NSScreen.screens.map { s in
                [
                    "frame": rect(s.frame), "visible": rect(s.visibleFrame), "scale": s.backingScaleFactor,
                    "maxFPS": s.maximumFramesPerSecond, "name": s.localizedName,
                ] as [String: Any]
            },
        ]
    }

    static func permissions() async -> [String: Any] {
        var out: [String: Any] = [
            "accessibility": AXIsProcessTrusted(),
            "screenRecordingPreflight": CGPreflightScreenCaptureAccess(),
        ]
        do {
            let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
            out["screenCaptureKit"] = true
            out["onScreenWindows"] = content.windows.count
        } catch {
            out["screenCaptureKit"] = false
            out["screenCaptureKitError"] = "\(error)"
        }
        return out
    }

    /// How long one position set takes, and whether moving once a frame keeps up.
    static func axTiming(_ t: TestApp) -> [String: Any] {
        let w = t.window
        guard let start = AX.position(w) else { return ["error": "no position"] }
        var sets: [Double] = []
        var mismatches = 0
        for i in 0..<40 {
            let target = CGPoint(x: start.x + (i % 2 == 0 ? 40 : 0), y: start.y)
            let t0 = now()
            AX.setPosition(w, target)
            sets.append(ms(since: t0))
            if let p = AX.position(w), abs(p.x - target.x) > 0.5 || abs(p.y - target.y) > 0.5 { mismatches += 1 }
        }
        // A 200 ms slide of 300 points, one set a frame at 60 Hz: the frame times actually kept.
        var frames: [Double] = []
        let begin = now()
        var last = begin
        for f in 0...12 {
            let due = begin + UInt64(Double(f) * 16_666_667)
            while now() < due { usleep(200) }
            AX.setPosition(w, CGPoint(x: start.x, y: start.y + CGFloat(f) * 25))
            let t = now()
            if f > 0 { frames.append(Double(t - last) / 1_000_000) }
            last = t
        }
        let slide = ms(since: begin)
        AX.setPosition(w, start)
        return ["set": summary(sets), "readBackMismatches": mismatches, "slideFrames": summary(frames),
                "slideTotalMs": round2(slide)]
    }

    /// How far beyond each edge the system lets the window go: the target, and where it ended up.
    static func walls(_ t: TestApp, display d: Display) -> [String: Any] {
        let w = t.window
        guard let original = AX.frame(w) else { return ["error": "no frame"] }
        let ww = original.width, wh = original.height
        var out: [String: Any] = ["original": rect(original), "display": ["w": d.width, "h": d.height, "menuBar": d.menuBar] as [String: Any]]
        for edge in ["top", "bottom", "left", "right"] {
            var rows: [[String: Any]] = []
            for f in [0.25, 0.5, 0.9, 1.0, 1.2] as [CGFloat] {
                let target: CGPoint
                switch edge {
                case "top": target = CGPoint(x: original.minX, y: d.menuBar - f * wh)
                case "bottom": target = CGPoint(x: original.minX, y: d.height - wh + f * wh)
                case "left": target = CGPoint(x: -f * ww, y: original.minY)
                default: target = CGPoint(x: d.width - ww + f * ww, y: original.minY)
                }
                let err = AX.setPosition(w, target)
                Thread.sleep(forTimeInterval: 0.15)
                rows.append(["beyond": f, "target": point(target), "got": point(AX.position(w)), "error": err.rawValue])
            }
            AX.setPosition(w, original.origin)
            Thread.sleep(forTimeInterval: 0.15)
            out[edge] = rows
        }
        out["restored"] = rect(AX.frame(w))
        return out
    }

    /// Stills of the window: how long, with and without the shadow, and whether they're blank.
    static func pictures(_ t: TestApp, display d: Display, results: URL) async -> [String: Any] {
        do {
            guard let sc = try await Capture.scWindow(pid: t.app.processIdentifier, near: AX.frame(t.window)) else {
                return ["error": "no ScreenCaptureKit window"]
            }
            var times: [Double] = []
            var last: CGImage?
            for _ in 0..<10 {
                let t0 = now()
                last = try await Capture.still(sc, scale: d.scale)
                times.append(ms(since: t0))
            }
            let plain = try await Capture.still(sc, scale: d.scale, shadow: false)
            if let last { Capture.savePNG(last, to: results.appendingPathComponent("\(t.name)-still.png")) }
            Capture.savePNG(plain, to: results.appendingPathComponent("\(t.name)-still-no-shadow.png"))
            return [
                "scWindowFrame": rect(sc.frame), "axFrame": rect(AX.frame(t.window)), "still": summary(times),
                "size": last.map { ["w": $0.width, "h": $0.height] as Any } ?? NSNull(), "ink": last.map(Capture.inkShare) ?? -1,
            ]
        } catch {
            return ["error": "\(error)"]
        }
    }

    /// Each way of putting the window out of sight: what it costs, whether a picture can still be
    /// taken, and whether the window comes back exactly. Each step is logged as it ends.
    static func outOfSight(_ t: TestApp, display d: Display, results: URL) async -> [String: Any] {
        let w = t.window
        guard let original = AX.frame(w) else { return ["error": "no frame"] }
        var out: [String: Any] = ["original": rect(original)]
        // The window's own id, taken while it is in view, so each capture below is of this window.
        let id: CGWindowID?
        do { id = try await Capture.scWindow(pid: t.app.processIdentifier, near: original)?.windowID } catch { id = nil }
        out["windowID"] = id.map { Int($0) } ?? -1

        func capture(_ label: String) async -> Any {
            guard let id else { return "no window id" }
            do {
                guard let sc = try await Capture.scWindow(id: id) else { return "not listed" }
                let image = try await Capture.still(sc, scale: d.scale)
                Capture.savePNG(image, to: results.appendingPathComponent("\(t.name)-\(label).png"))
                return ["ink": Capture.inkShare(image), "onScreen": sc.isOnScreen, "frame": rect(sc.frame),
                        "size": ["w": image.width, "h": image.height]] as [String: Any]
            } catch {
                return "error: \(error)"
            }
        }
        func step(_ name: String, _ value: [String: Any]) {
            out[name] = value
            log("outOfSight.\(name): \(value)")
        }

        // Moved beyond the bottom edge, as far as the system lets it go.
        AX.setPosition(w, CGPoint(x: original.minX, y: d.height + 50))
        pump(0.3)
        let parked = AX.position(w)
        let parkedCapture = await capture("parked-bottom")
        step("parkedBottom", ["got": point(parked), "capture": parkedCapture])
        AX.setPosition(w, original.origin)
        pump(0.3)

        // Its app hidden.
        var t0 = now()
        let hid = t.app.hide()
        while !t.app.isHidden && ms(since: t0) < 2000 { pump(0.01) }
        let hideMs = ms(since: t0)
        let wasHidden = t.app.isHidden
        log("outOfSight: app hidden: \(wasHidden) after \(round2(hideMs)) ms")
        let hiddenCapture = await capture("app-hidden")
        t0 = now()
        t.app.unhide()
        while t.app.isHidden && ms(since: t0) < 2000 { pump(0.01) }
        let unhideMs = ms(since: t0)
        pump(0.3)
        step("appHidden", ["accepted": hid, "hidden": wasHidden, "hideMs": round2(hideMs), "unhideMs": round2(unhideMs),
                           "capture": hiddenCapture, "frameAfter": rect(AX.frame(w))])

        // Minimized.
        t0 = now()
        let minErr = AX.setMinimized(w, true)
        while AX.minimized(w) != true && ms(since: t0) < 3000 { pump(0.01) }
        let minMs = ms(since: t0)
        pump(0.6)
        log("outOfSight: minimized: \(AX.minimized(w) ?? false) after \(round2(minMs)) ms")
        let minCapture = await capture("minimized")
        t0 = now()
        AX.setMinimized(w, false)
        while AX.minimized(w) != false && ms(since: t0) < 3000 { pump(0.01) }
        let unminMs = ms(since: t0)
        pump(0.6)
        step("minimized", ["error": minErr.rawValue, "minimizeMs": round2(minMs), "restoreMs": round2(unminMs),
                           "capture": minCapture, "frameAfter": rect(AX.frame(w))])
        return out
    }
}
