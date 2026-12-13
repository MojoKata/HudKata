// The test apps: started, and their first window found through Accessibility.
import AppKit

struct TestApp {
    let name: String
    let app: NSRunningApplication
    let window: AXUIElement
}

enum Apps {
    /// Opens `bundleID` with `argument` (a file or URL) and waits for its first window.
    static func open(name: String, bundleID: String, argument: String, timeout: Double = 30) -> TestApp? {
        let task = Process()
        task.executableURL = URL(fileURLWithPath: "/usr/bin/open")
        task.arguments = ["-b", bundleID, argument]
        do { try task.run() } catch {
            log("\(name): open failed: \(error)")
            return nil
        }
        task.waitUntilExit()
        let deadline = Date().addingTimeInterval(timeout)
        while Date() < deadline {
            if let app = NSRunningApplication.runningApplications(withBundleIdentifier: bundleID).first {
                let windows = AX.windows(pid: app.processIdentifier)
                if let window = windows.first(where: { AX.frame($0) != nil }) {
                    app.activate()
                    Thread.sleep(forTimeInterval: 0.5)
                    return TestApp(name: name, app: app, window: window)
                }
            }
            RunLoop.current.run(until: Date().addingTimeInterval(0.25))
        }
        log("\(name): no window within \(Int(timeout)) s")
        return nil
    }
}
