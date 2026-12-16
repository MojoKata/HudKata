// Round 11, two displays: a HUD as tall as the main display, parked in the corner of a second, shorter
// one on its right, and back (#34). The second is made in software (CVirtualDisplay). Last in the round:
// the main display changes its size as the second comes.
import AppKit
import CVirtualDisplay

extension Round11 {
    static func displays(finder: TestApp, results: URL) async -> [String: Any] {
        func pause(_ s: Double) async { try? await Task.sleep(nanoseconds: UInt64(s * 1e9)) }
        let id = HKMakeVirtualDisplay(1600, 1000)
        await pause(3)
        guard id != 0, NSScreen.screens.count > 1 else { return ["error": "no second display", "id": Int(id)] }
        var out: [String: Any] = [:]
        let main = NSScreen.screens[0].frame
        for (name, x, y) in [("right", main.width, 0), ("right, higher", main.width, -500), ("left", -1600, 0)] as [(String, CGFloat, CGFloat)] {
            let placed = HKPlaceDisplay(id, Int32(x), Int32(y))
            await pause(2.5)
            let w = finder.window
            finder.app.activate()
            AX.raise(w)
            AX.setPosition(w, CGPoint(x: 100, y: Display.main.visibleTop))
            AX.setSize(w, CGSize(width: 700, height: 3000))
            await pause(0.5)
            let hud = Hud(display: .main)
            hud.collapseOnFocusLoss = false
            hud.bind(window: w, pid: finder.app.processIdentifier)
            await pause(0.8)
            let docked = AX.frame(w)
            await hud.toggle()
            await pause(1)
            let parked = AX.frame(w), corner = Hud.parkingCorner()
            Capture.saveScreens(results.appendingPathComponent("displays-\(name.replacingOccurrences(of: ", ", with: "-"))"))
            let tries = hud.parkTries
            await hud.toggle()
            await pause(1)
            out[name] = ["placed": Int(placed), "screens": NSScreen.screens.map { rect(Display.of($0).frameAX) }, "corner": point(corner),
                         "docked": rect(docked), "parked": rect(parked), "tries": tries, "back": rect(AX.frame(w)),
                         "shown": hud.shown] as [String: Any]
            log("displays, \(name): \(out[name]!)")
            _ = hud.unbind()
            await pause(0.5)
        }
        return out
    }
}

extension Capture {
    /// Each display's picture: BASE-1.png for the main one, BASE-2.png for the second.
    static func saveScreens(_ base: URL) {
        let shot = Process()
        shot.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
        shot.arguments = ["-x", base.path + "-1.png", base.path + "-2.png"]
        try? shot.run()
        shot.waitUntilExit()
    }
}
