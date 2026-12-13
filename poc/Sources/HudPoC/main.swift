// HudPoC hud: the HUD, for a person to try: Ctrl+Option+Cmd+H docks the focused window to the top
//   edge, then slides it out and in; Ctrl+C quits, bringing it back.
// HudPoC RESULTS_DIR [ROUND]: runs a round's spikes (4 by default; 3; 1 for rounds 1 and 2's) and
//   writes RESULTS_DIR/results.json, with pictures beside it.
import AppKit

let args = CommandLine.arguments
let results = URL(fileURLWithPath: args.count > 1 ? args[1] : "results", isDirectory: true)
let round = args.count > 2 ? args[2] : "4"
let interactive = args.count > 1 && args[1] == "hud"
if !interactive { try? FileManager.default.createDirectory(at: results, withIntermediateDirectories: true) }

// A round that stalls ends here, with what it has logged, rather than at the job's time limit.
if !interactive { DispatchQueue.global().asyncAfter(deadline: .now() + 600) {
    log("watchdog: the round took more than 10 minutes; stopping")
    exit(2)
} }

var report: [String: Any] = [:]
/// What must live as long as the process: the hotkey, the Ctrl+C handler.
var keep: [Any] = []

func save() {
    do {
        let data = try JSONSerialization.data(withJSONObject: report, options: [.prettyPrinted, .sortedKeys])
        try data.write(to: results.appendingPathComponent("results.json"))
    } catch {
        log("couldn't write results.json: \(error)")
    }
}

/// The round, or the HUD for a person, run as a task inside AppKit's event loop: hotkeys arrive through
/// that loop, and the round's awaits resume on the main queue it drains. (Round 4 ran the loop from
/// inside an async main, which holds the main queue, so nothing queued on it ever ran.)
@MainActor
func runMain() async {
    report["environment"] = Spikes.environment()
    log("environment: \(report["environment"]!)")

    let permissions = await Spikes.permissions()
    report["permissions"] = permissions
    log("permissions: \(permissions)")

    if interactive {
        guard permissions["accessibility"] as? Bool == true, permissions["screenCaptureKit"] as? Bool == true else {
            log("HudPoC needs Accessibility and Screen Recording for the terminal it runs in (poc/README.md)")
            exit(1)
        }
        let hud = Hud(display: Display.main)
        guard let hotKey = HotKey() else { exit(1) }
        HotKey.pressed = { Task { @MainActor in await hud.toggle() } }
        signal(SIGINT, SIG_IGN)
        let quit = DispatchSource.makeSignalSource(signal: SIGINT, queue: .main)
        quit.setEventHandler {
            MainActor.assumeIsolated { hud.restore() }
            log("brought the window back; bye")
            exit(0)
        }
        quit.resume()
        log("Ctrl+Option+Cmd+H: the first press docks the focused window to the top edge; each press after slides it out or in. Ctrl+C quits, bringing it back.")
        keep += [hotKey, quit]
        return
    }

    save()

    guard permissions["accessibility"] as? Bool == true else {
        log("no Accessibility: the spikes that need it are skipped")
        exit(0)
    }

    let display = Display.main
    let note = results.appendingPathComponent("note.txt")
    try? "A HudKata proof-of-concept window.\n".write(to: note, atomically: true, encoding: .utf8)

    let apps: [(String, String, String)] = [
        ("TextEdit", "com.apple.TextEdit", note.path),
        ("Safari", "com.apple.Safari", "https://example.com"),
    ]
    var perApp: [String: Any] = [:]
    if round == "4" {
        // The overlay now below the Dock: Safari's handover again, where round 3's picture covered the Dock.
        log("== Safari, round 4")
        if let safari = Apps.open(name: "Safari", bundleID: "com.apple.Safari", argument: "https://example.com") {
            pump(4.0) // the page loaded, so the picture isn't of a blank page (round 4's was)
            perApp["Safari"] = ["slideAppHidden": await Round3.slide(safari, display: display, away: .appHidden, results: results)]
        } else {
            perApp["Safari"] = ["error": "no window"]
        }
        report["apps"] = perApp
        save()

        // TextEdit with two windows: one out of sight and back while the other stays.
        log("== TextEdit, round 4")
        let note2 = results.appendingPathComponent("note2.txt")
        try? "The other window.\n".write(to: note2, atomically: true, encoding: .utf8)
        guard let first = Apps.open(name: "TextEdit", bundleID: "com.apple.TextEdit", argument: note.path),
              let second = Apps.open(name: "TextEdit", bundleID: "com.apple.TextEdit", argument: note2.path) else {
            log("TextEdit: no windows")
            exit(0)
        }
        pump(1.0)
        let windows = AX.windows(pid: first.app.processIdentifier)
        let target = windows.first { AX.title($0).hasPrefix("note.txt") } ?? first.window
        let other = windows.first { AX.title($0).hasPrefix("note2") } ?? second.window
        report["oneWindow"] = await Round4.oneWindow(app: first.app, target: target, other: other, display: display, results: results)
        save()

        // The HUD, by its hotkey: the note window focused, then five presses.
        first.app.activate()
        AX.raise(target)
        AXUIElementSetAttributeValue(target, kAXMainAttribute as CFString, kCFBooleanTrue)
        pump(0.5)
        let hud = Hud(display: display)
        guard let hotKey = HotKey() else {
            report["hud"] = ["error": "no hotkey"]
            save()
            exit(0)
        }
        HotKey.pressed = { Task { @MainActor in await hud.toggle() } }
        keep.append(hotKey)
        await Round4.driveHud(hud, presses: 5, results: results) { out in
            report["hud"] = out
            save()
            log("done")
            exit(0)
        }
    }
    if round == "3" {
        for (name, bundleID, argument) in apps {
            log("== \(name), round 3")
            guard let t = Apps.open(name: name, bundleID: bundleID, argument: argument) else {
                perApp[name] = ["error": "no window"]
                continue
            }
            var r: [String: Any] = ["title": AX.title(t.window), "frame": rect(AX.frame(t.window))]
            r["axHide"] = await Round3.axHide(t, display: display, results: results)
            r["slideAppHidden"] = await Round3.slide(t, display: display, away: .appHidden, results: results)
            r["slideParkedBottom"] = await Round3.slide(t, display: display, away: .parkedBottom, results: results)
            perApp[name] = r
            report["apps"] = perApp
            save()
        }
        log("done")
        exit(0)
    }
    for (name, bundleID, argument) in apps {
        log("== \(name)")
        guard let t = Apps.open(name: name, bundleID: bundleID, argument: argument) else {
            perApp[name] = ["error": "no window"]
            continue
        }
        var r: [String: Any] = ["title": AX.title(t.window), "frame": rect(AX.frame(t.window))]
        r["axTiming"] = Spikes.axTiming(t)
        log("axTiming: \(r["axTiming"]!)")
        r["walls"] = Spikes.walls(t, display: display)
        log("walls: \(r["walls"]!)")
        r["pictures"] = await Spikes.pictures(t, display: display, results: results)
        log("pictures: \(r["pictures"]!)")
        r["outOfSight"] = await Spikes.outOfSight(t, display: display, results: results)
        log("outOfSight: \(r["outOfSight"]!)")
        perApp[name] = r
        report["apps"] = perApp
        save()
    }
    report["apps"] = perApp
    save()
    log("done")
    exit(0)
}

MainActor.assumeIsolated {
    _ = NSApplication.shared
    NSApp.setActivationPolicy(.accessory)
    Task { @MainActor in
        await runMain()
    }
    NSApp.run()
}
