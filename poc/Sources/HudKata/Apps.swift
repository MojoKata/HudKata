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
        task.arguments = ["-b", bundleID] + (argument.isEmpty ? [] : [argument])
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

/// The processes `launch` started, ended by `endLaunched`.
nonisolated(unsafe) var launched: [Process] = []

extension Apps {
    static func endLaunched() {
        for task in launched where task.isRunning { task.terminate() }
    }

    /// Starts `executable` with `arguments` and waits for the first window of the process.
    static func launch(name: String, executable: String, arguments: [String], timeout: Double = 60) -> TestApp? {
        let task = Process()
        task.executableURL = URL(fileURLWithPath: executable)
        task.arguments = arguments
        // Not this process's output: round 6's Electron held it open, so the step's `tee` never ended.
        task.standardOutput = FileHandle.nullDevice
        task.standardError = FileHandle.nullDevice
        launched.append(task)
        do { try task.run() } catch {
            log("\(name): launch failed: \(error)")
            return nil
        }
        let deadline = Date().addingTimeInterval(timeout)
        while Date() < deadline {
            if let app = NSRunningApplication(processIdentifier: task.processIdentifier),
               let window = AX.windows(pid: app.processIdentifier).first(where: { AX.frame($0) != nil }) {
                app.activate()
                Thread.sleep(forTimeInterval: 0.5)
                return TestApp(name: name, app: app, window: window)
            }
            RunLoop.current.run(until: Date().addingTimeInterval(0.25))
        }
        log("\(name): no window within \(Int(timeout)) s")
        return nil
    }
}

enum Mouse {
    /// A left-button drag from `from` by `by`, in `steps` moves a frame apart, as a person would.
    static func drag(from: CGPoint, by: CGVector, steps: Int = 20) async {
        let source = CGEventSource(stateID: .hidSystemState)
        func post(_ type: CGEventType, _ p: CGPoint) {
            CGEvent(mouseEventSource: source, mouseType: type, mouseCursorPosition: p, mouseButton: .left)?
                .post(tap: .cghidEventTap)
        }
        post(.mouseMoved, from)
        try? await Task.sleep(nanoseconds: 100_000_000)
        post(.leftMouseDown, from)
        try? await Task.sleep(nanoseconds: 100_000_000)
        var p = from
        for i in 1...steps {
            p = CGPoint(x: from.x + by.dx * CGFloat(i) / CGFloat(steps), y: from.y + by.dy * CGFloat(i) / CGFloat(steps))
            post(.leftMouseDragged, p)
            try? await Task.sleep(nanoseconds: 16_000_000)
        }
        post(.leftMouseUp, p)
    }
}

extension Mouse {
    /// The mouse moved to `p`, no button down.
    static func move(to p: CGPoint) {
        CGEvent(mouseEventSource: CGEventSource(stateID: .hidSystemState), mouseType: .mouseMoved,
                mouseCursorPosition: p, mouseButton: .left)?.post(tap: .cghidEventTap)
    }

    /// A left click at `p`, as a person would.
    static func click(at p: CGPoint) async {
        let source = CGEventSource(stateID: .hidSystemState)
        for type in [CGEventType.mouseMoved, .leftMouseDown, .leftMouseUp] {
            CGEvent(mouseEventSource: source, mouseType: type, mouseCursorPosition: p, mouseButton: .left)?.post(tap: .cghidEventTap)
            try? await Task.sleep(nanoseconds: 60_000_000)
        }
    }
}
