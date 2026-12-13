// HudPoC RESULTS_DIR [ROUND]: runs a round's spikes (3 by default; 1 for rounds 1 and 2's) and writes
// RESULTS_DIR/results.json, with pictures beside it.
import AppKit

let args = CommandLine.arguments
let results = URL(fileURLWithPath: args.count > 1 ? args[1] : "results", isDirectory: true)
let round = args.count > 2 ? args[2] : "3"
try? FileManager.default.createDirectory(at: results, withIntermediateDirectories: true)

// A round that stalls ends here, with what it has logged, rather than at the job's time limit.
DispatchQueue.global().asyncAfter(deadline: .now() + 600) {
    log("watchdog: the round took more than 10 minutes; stopping")
    exit(2)
}

_ = NSApplication.shared
NSApp.setActivationPolicy(.accessory)

var report: [String: Any] = [:]
report["environment"] = Spikes.environment()
log("environment: \(report["environment"]!)")

let permissions = await Spikes.permissions()
report["permissions"] = permissions
log("permissions: \(permissions)")

func save() {
    do {
        let data = try JSONSerialization.data(withJSONObject: report, options: [.prettyPrinted, .sortedKeys])
        try data.write(to: results.appendingPathComponent("results.json"))
    } catch {
        log("couldn't write results.json: \(error)")
    }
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
