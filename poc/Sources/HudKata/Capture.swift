// Pictures of one window with ScreenCaptureKit (A2.4).
import AppKit
import ScreenCaptureKit

enum Capture {
    /// The ScreenCaptureKit window of `pid` whose frame is nearest `frame` (Accessibility's, top-left
    /// origin, which ScreenCaptureKit's frames also use).
    /// The ScreenCaptureKit window with this id, wherever it is now.
    static func scWindow(id: CGWindowID) async throws -> SCWindow? {
        let content = try await withTimeout(5) {
            try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: false)
        }
        return content.windows.first { $0.windowID == id }
    }

    static func scWindow(pid: pid_t, near frame: CGRect?) async throws -> SCWindow? {
        let content = try await withTimeout(5) {
            try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: false)
        }
        // On screen only: after a window is minimized and restored, a stale entry for it stays listed
        // off screen, and capturing that never answers (round 6).
        let mine = content.windows.filter { $0.owningApplication?.processID == pid && $0.windowLayer == 0 && $0.isOnScreen }
        guard let frame else { return mine.first }
        return mine.min(by: { distance($0.frame, frame) < distance($1.frame, frame) })
    }

    static func distance(_ a: CGRect, _ b: CGRect) -> CGFloat {
        abs(a.minX - b.minX) + abs(a.minY - b.minY) + abs(a.width - b.width) + abs(a.height - b.height)
    }

    /// A still of `window`, with its shadow unless `shadow` is false.
    static func still(_ window: SCWindow, scale: CGFloat, shadow: Bool = true, timeout: Double = 5) async throws -> CGImage {
        let filter = SCContentFilter(desktopIndependentWindow: window)
        let config = SCStreamConfiguration()
        config.width = Int(filter.contentRect.width * scale)
        config.height = Int(filter.contentRect.height * scale)
        config.ignoreShadowsSingleWindow = !shadow
        config.showsCursor = false
        return try await withTimeout(timeout) {
            try await SCScreenshotManager.captureImage(contentFilter: filter, configuration: config)
        }
    }

    /// A still of `window` with its own shadow, 1:1, and where the window is in it, in points from the
    /// picture's top left. The display, with only this window drawn, around the window's frame and a
    /// margin for its shadow: a capture of the window alone with its shadow is squeezed into the
    /// window's size (rounds 1 and 7: to 70–79%).
    static func stillWithShadow(_ window: SCWindow, frame: CGRect, scale: CGFloat, margin: CGFloat = 60) async throws -> (image: CGImage, window: CGRect) {
        let content = try await withTimeout(5) {
            try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
        }
        guard let display = content.displays.first(where: { $0.frame.intersects(frame) }) ?? content.displays.first else {
            throw TimedOut(seconds: 0)
        }
        let filter = SCContentFilter(display: display, including: [window])
        let area = frame.insetBy(dx: -margin, dy: -margin)
        let source = CGRect(x: area.minX - display.frame.minX, y: area.minY - display.frame.minY, width: area.width, height: area.height)
        let config = SCStreamConfiguration()
        config.sourceRect = source
        config.width = Int((area.width * scale).rounded())
        config.height = Int((area.height * scale).rounded())
        // The system's constant: a CGColor made here crashed ScreenCaptureKit, freed before it read it
        // (round 7's crash report: CGColorSpaceGetModel in -[SCStream serializeStreamProperties]).
        config.backgroundColor = CGColor.clear
        config.showsCursor = false
        let image = try await withTimeout(5) {
            try await SCScreenshotManager.captureImage(contentFilter: filter, configuration: config)
        }
        return (image, CGRect(x: margin, y: margin, width: frame.width, height: frame.height))
    }

    /// The display as it is over `rect` (Accessibility's coordinates), less the windows `excluding`:
    /// what the user sees there, for a cover that freezes it (R5.2).
    static func region(_ rect: CGRect, excluding: [SCWindow], scale: CGFloat) async throws -> CGImage {
        let content = try await withTimeout(5) {
            try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
        }
        guard let display = content.displays.first(where: { $0.frame.intersects(rect) }) ?? content.displays.first else {
            throw TimedOut(seconds: 0)
        }
        let filter = SCContentFilter(display: display, excludingWindows: excluding)
        let config = SCStreamConfiguration()
        config.sourceRect = CGRect(x: rect.minX - display.frame.minX, y: rect.minY - display.frame.minY,
                                   width: rect.width, height: rect.height)
        config.width = Int((rect.width * scale).rounded())
        config.height = Int((rect.height * scale).rounded())
        config.showsCursor = false
        return try await withTimeout(5) {
            try await SCScreenshotManager.captureImage(contentFilter: filter, configuration: config)
        }
    }

    /// The bounding box, in pixels from the top left, of the pixels whose alpha is 255.
    static func opaqueBox(_ image: CGImage) -> CGRect {
        let w = image.width, h = image.height
        var pixels = [UInt8](repeating: 0, count: w * h * 4)
        pixels.withUnsafeMutableBytes { buffer in
            guard let ctx = CGContext(data: buffer.baseAddress, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4,
                                      space: CGColorSpaceCreateDeviceRGB(),
                                      bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return }
            ctx.draw(image, in: CGRect(x: 0, y: 0, width: w, height: h))
        }
        var minX = w, minY = h, maxX = -1, maxY = -1
        for y in 0..<h {
            let row = y * w * 4
            for x in 0..<w where pixels[row + x * 4 + 3] == 255 {
                if x < minX { minX = x }
                if x > maxX { maxX = x }
                if y < minY { minY = y }
                if y > maxY { maxY = y }
            }
        }
        guard maxX >= minX, maxY >= minY else { return CGRect(x: 0, y: 0, width: w, height: h) }
        return CGRect(x: minX, y: minY, width: maxX - minX + 1, height: maxY - minY + 1)
    }

    /// The share of pixels that aren't fully transparent or black: near 0 is a blank picture.
    static func inkShare(_ image: CGImage) -> Double {
        let w = 64, h = 64
        var pixels = [UInt8](repeating: 0, count: w * h * 4)
        let ok = pixels.withUnsafeMutableBytes { buffer -> Bool in
            guard let ctx = CGContext(data: buffer.baseAddress, width: w, height: h, bitsPerComponent: 8,
                                      bytesPerRow: w * 4, space: CGColorSpaceCreateDeviceRGB(),
                                      bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return false }
            ctx.draw(image, in: CGRect(x: 0, y: 0, width: w, height: h))
            return true
        }
        guard ok else { return -1 }
        var ink = 0
        for i in stride(from: 0, to: pixels.count, by: 4) where pixels[i + 3] > 8 && (pixels[i] > 8 || pixels[i + 1] > 8 || pixels[i + 2] > 8) {
            ink += 1
        }
        return round2(Double(ink) / Double(w * h))
    }

    static func savePNG(_ image: CGImage, to url: URL) {
        guard let dest = CGImageDestinationCreateWithURL(url as CFURL, "public.png" as CFString, 1, nil) else { return }
        CGImageDestinationAddImage(dest, image, nil)
        CGImageDestinationFinalize(dest)
    }
}

struct TimedOut: Error, CustomStringConvertible {
    let seconds: Double
    var description: String { "timed out after \(seconds) s" }
}

/// `op`, or `TimedOut` after `seconds` if it hasn't finished: an API that never answers (a capture of
/// a hidden window) can't stall a round.
func withTimeout<T>(_ seconds: Double, _ op: @escaping () async throws -> T) async throws -> T {
    let once = Once()
    return try await withCheckedThrowingContinuation { (cont: CheckedContinuation<T, Error>) in
        Task {
            do {
                let value = try await op()
                if once.claim() { cont.resume(returning: value) }
            } catch {
                if once.claim() { cont.resume(throwing: error) }
            }
        }
        DispatchQueue.global().asyncAfter(deadline: .now() + seconds) {
            if once.claim() { cont.resume(throwing: TimedOut(seconds: seconds)) }
        }
    }
}

/// True for the first caller of `claim` alone.
final class Once: @unchecked Sendable {
    let lock = NSLock()
    var done = false
    func claim() -> Bool { lock.lock(); defer { lock.unlock() }; if done { return false }; done = true; return true }
}

/// Runs the main run loop for `seconds`, so AppKit's state (an app's `isHidden`) keeps up; callable from
/// async code, unlike `RunLoop.current.run` itself.
func pump(_ seconds: Double) {
    RunLoop.current.run(until: Date().addingTimeInterval(seconds))
}
