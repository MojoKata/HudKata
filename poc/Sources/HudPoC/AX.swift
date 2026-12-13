// Accessibility helpers: other apps' windows, their frames, and timing (A2.2).
import AppKit
import ApplicationServices

enum AX {
    static func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success else { return nil }
        return value
    }

    static func windows(pid: pid_t) -> [AXUIElement] {
        let app = AXUIElementCreateApplication(pid)
        return (attribute(app, kAXWindowsAttribute) as? [AXUIElement]) ?? []
    }

    static func title(_ window: AXUIElement) -> String {
        (attribute(window, kAXTitleAttribute) as? String) ?? ""
    }

    static func position(_ window: AXUIElement) -> CGPoint? {
        guard let value = attribute(window, kAXPositionAttribute) else { return nil }
        var point = CGPoint.zero
        guard AXValueGetValue(value as! AXValue, .cgPoint, &point) else { return nil }
        return point
    }

    static func size(_ window: AXUIElement) -> CGSize? {
        guard let value = attribute(window, kAXSizeAttribute) else { return nil }
        var size = CGSize.zero
        guard AXValueGetValue(value as! AXValue, .cgSize, &size) else { return nil }
        return size
    }

    static func frame(_ window: AXUIElement) -> CGRect? {
        guard let p = position(window), let s = size(window) else { return nil }
        return CGRect(origin: p, size: s)
    }

    @discardableResult
    static func setPosition(_ window: AXUIElement, _ point: CGPoint) -> AXError {
        var p = point
        let value = AXValueCreate(.cgPoint, &p)!
        return AXUIElementSetAttributeValue(window, kAXPositionAttribute as CFString, value)
    }

    @discardableResult
    static func setSize(_ window: AXUIElement, _ size: CGSize) -> AXError {
        var s = size
        let value = AXValueCreate(.cgSize, &s)!
        return AXUIElementSetAttributeValue(window, kAXSizeAttribute as CFString, value)
    }

    @discardableResult
    static func setMinimized(_ window: AXUIElement, _ on: Bool) -> AXError {
        AXUIElementSetAttributeValue(window, kAXMinimizedAttribute as CFString, (on ? kCFBooleanTrue : kCFBooleanFalse)!)
    }

    static func minimized(_ window: AXUIElement) -> Bool? {
        attribute(window, kAXMinimizedAttribute) as? Bool
    }

    @discardableResult
    static func raise(_ window: AXUIElement) -> AXError {
        AXUIElementPerformAction(window, kAXRaiseAction as CFString)
    }
}

/// Milliseconds since `start`.
func ms(since start: UInt64) -> Double {
    Double(DispatchTime.now().uptimeNanoseconds - start) / 1_000_000
}

func now() -> UInt64 { DispatchTime.now().uptimeNanoseconds }

func summary(_ values: [Double]) -> [String: Any] {
    guard !values.isEmpty else { return ["n": 0] }
    let sorted = values.sorted()
    func pct(_ p: Double) -> Double { sorted[min(sorted.count - 1, Int(Double(sorted.count - 1) * p))] }
    return [
        "n": values.count,
        "min": round2(sorted.first!), "median": round2(pct(0.5)), "p95": round2(pct(0.95)),
        "max": round2(sorted.last!),
    ]
}

func round2(_ x: Double) -> Double { (x * 100).rounded() / 100 }

func rect(_ r: CGRect?) -> Any {
    guard let r else { return NSNull() }
    return ["x": round2(r.origin.x), "y": round2(r.origin.y), "w": round2(r.width), "h": round2(r.height)]
}

func point(_ p: CGPoint?) -> Any {
    guard let p else { return NSNull() }
    return ["x": round2(p.x), "y": round2(p.y)]
}
