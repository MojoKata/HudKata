// Round 8's spike: the double-tap chord (Cmd, Cmd+1) through an event tap, driven by synthetic key
// events: it toggles the HUD, swallowing the 1, and every near miss passes through.
import AppKit

@MainActor
enum Round8 {
    static func doubleTap(_ hud: Hud) async -> [String: Any] {
        guard let tap = DoubleTap() else { return ["error": "no event tap"] }
        keep.append(tap)
        var fired: [Int] = []
        DoubleTap.fired = { digit in
            fired.append(digit)
            if digit == 1 { Task { @MainActor in await hud.toggle() } }
        }
        func pause(_ s: Double) async { try? await Task.sleep(nanoseconds: UInt64(s * 1e9)) }
        func tapCommand(hold: Double = 0.08) async {
            DoubleTap.command(true)
            await pause(hold)
            DoubleTap.command(false)
        }
        func commandOne() async {
            DoubleTap.command(true)
            await pause(0.05)
            DoubleTap.digit(1)
            await pause(0.05)
            DoubleTap.command(false)
        }
        var out: [String: Any] = [:]
        func run(_ name: String, settle: Double = 1.5, _ gesture: () async -> Void) async {
            fired = []
            let events = hud.events.count
            let decisions = DoubleTap.decisions.count
            await gesture()
            await pause(settle)
            let r: [String: Any] = ["fired": fired, "hud": hud.events.dropFirst(events).map { $0["did"] ?? "?" },
                                    "decisions": Array(DoubleTap.decisions.dropFirst(decisions))]
            out[name] = r
            log("doubleTap.\(name): \(r)")
        }
        await run("plainCommand1") { await commandOne() }
        await run("chordOut", settle: 2.0) {
            await tapCommand()
            await pause(0.12)
            await commandOne()
        }
        await run("chordIn", settle: 2.0) {
            await tapCommand()
            await pause(0.12)
            await commandOne()
        }
        await run("tooSlow") {
            await tapCommand()
            await pause(0.6)
            await commandOne()
        }
        await run("tapTooLong") {
            await tapCommand(hold: 0.4)
            await pause(0.12)
            await commandOne()
        }
        await run("keyBetween") {
            DoubleTap.command(true)
            await pause(0.05)
            DoubleTap.digit(2)
            await pause(0.05)
            DoubleTap.command(false)
            await pause(0.12)
            await commandOne()
        }
        out["reenabled"] = DoubleTap.reenabled
        return out
    }
}
