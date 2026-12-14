// A double-tap chord: tap Cmd, then hold Cmd and press a digit (Cmd, Cmd+1), through an event tap that
// sees keys before any app and swallows the digit, so the app in front never sees Cmd+1 (R3). A plain
// Cmd+1, without the tap first, passes through untouched. An event tap that can swallow keys needs
// Accessibility, which HudKata has (A2.1); macOS turns a tap off if its callback stalls, so it is
// turned back on.
import AppKit
import Carbon

@MainActor
final class DoubleTap {
    /// Called with the digit of a chord.
    static var fired: ((Int) -> Void)?
    /// What the tap decided, for the round's log.
    static var decisions: [String] = []
    static var reenabled = 0

    private var tap: CFMachPort?
    /// How soon the second press must follow the tap, and how short a tap is.
    let window: Double = 0.3
    let tapLength: Double = 0.25

    private var commandDownAt: UInt64 = 0
    private var lastTapAt: UInt64 = 0
    private var keyDuringCommand = false
    private var armed = false
    private var swallowKeyUp: Int64 = -1

    private static let digits: [Int64: Int] = [
        Int64(kVK_ANSI_1): 1, Int64(kVK_ANSI_2): 2, Int64(kVK_ANSI_3): 3, Int64(kVK_ANSI_4): 4, Int64(kVK_ANSI_5): 5,
        Int64(kVK_ANSI_6): 6, Int64(kVK_ANSI_7): 7, Int64(kVK_ANSI_8): 8, Int64(kVK_ANSI_9): 9,
    ]

    init?() {
        let mask = (1 << CGEventType.keyDown.rawValue) | (1 << CGEventType.keyUp.rawValue) | (1 << CGEventType.flagsChanged.rawValue)
        let callback: CGEventTapCallBack = { _, type, event, refcon in
            guard let refcon else { return Unmanaged.passUnretained(event) }
            let me = Unmanaged<DoubleTap>.fromOpaque(refcon).takeUnretainedValue()
            return MainActor.assumeIsolated { me.handle(type, event) }
        }
        guard let tap = CGEvent.tapCreate(tap: .cgSessionEventTap, place: .headInsertEventTap, options: .defaultTap,
                                          eventsOfInterest: CGEventMask(mask), callback: callback,
                                          userInfo: Unmanaged.passUnretained(self).toOpaque()) else {
            log("doubleTap: no event tap (Accessibility?)")
            return nil
        }
        self.tap = tap
        CFRunLoopAddSource(CFRunLoopGetMain(), CFMachPortCreateRunLoopSource(nil, tap, 0), .commonModes)
        CGEvent.tapEnable(tap: tap, enable: true)
    }

    private func handle(_ type: CGEventType, _ event: CGEvent) -> Unmanaged<CGEvent>? {
        let pass = Unmanaged.passUnretained(event)
        switch type {
        case .tapDisabledByTimeout, .tapDisabledByUserInput:
            if let tap { CGEvent.tapEnable(tap: tap, enable: true) }
            DoubleTap.reenabled += 1
            return pass
        case .flagsChanged:
            let flags = event.flags
            let command = flags.contains(.maskCommand)
            let others = !flags.intersection([.maskControl, .maskAlternate, .maskShift]).isEmpty
            if command && !others {
                // Down: a second press soon after a tap arms the chord.
                let t = now()
                armed = lastTapAt != 0 && Double(t - lastTapAt) / 1e9 < window
                commandDownAt = t
                keyDuringCommand = false
            } else if !command {
                // Up: a short press with no key during it is a tap.
                let t = now()
                if commandDownAt != 0 && !keyDuringCommand && !others && Double(t - commandDownAt) / 1e9 < tapLength {
                    lastTapAt = t
                } else {
                    lastTapAt = 0
                }
                commandDownAt = 0
                armed = false
            } else {
                lastTapAt = 0
                armed = false
            }
            return pass
        case .keyDown:
            let code = event.getIntegerValueField(.keyboardEventKeycode)
            let flags = event.flags
            if flags.contains(.maskCommand) {
                keyDuringCommand = true
                if armed, let digit = DoubleTap.digits[code],
                   flags.intersection([.maskControl, .maskAlternate, .maskShift]).isEmpty {
                    armed = false
                    lastTapAt = 0
                    swallowKeyUp = code
                    DoubleTap.decisions.append("chord \(digit): swallowed")
                    DispatchQueue.main.async { MainActor.assumeIsolated { DoubleTap.fired?(digit) } }
                    return nil
                }
                if let digit = DoubleTap.digits[code] { DoubleTap.decisions.append("Cmd+\(digit): passed") }
            } else {
                lastTapAt = 0
            }
            return pass
        case .keyUp:
            let code = event.getIntegerValueField(.keyboardEventKeycode)
            if code == swallowKeyUp {
                swallowKeyUp = -1
                return nil
            }
            return pass
        default:
            return pass
        }
    }

    // MARK: Synthetic keys, for the round

    private static func post(_ code: Int, down: Bool, flags: CGEventFlags, type: CGEventType? = nil) {
        let source = CGEventSource(stateID: .hidSystemState)
        guard let event = CGEvent(keyboardEventSource: source, virtualKey: CGKeyCode(code), keyDown: down) else { return }
        event.flags = flags
        if let type { event.type = type }
        event.post(tap: .cghidEventTap)
    }

    static func command(_ down: Bool) {
        post(kVK_Command, down: down, flags: down ? .maskCommand : [], type: .flagsChanged)
    }

    static func digit(_ n: Int, command: Bool = true) {
        let code = [kVK_ANSI_1, kVK_ANSI_2, kVK_ANSI_3, kVK_ANSI_4, kVK_ANSI_5, kVK_ANSI_6, kVK_ANSI_7, kVK_ANSI_8, kVK_ANSI_9][n - 1]
        post(code, down: true, flags: command ? .maskCommand : [])
        post(code, down: false, flags: command ? .maskCommand : [])
    }
}
