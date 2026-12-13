// Pictures of one window with ScreenCaptureKit (A2.4).
import AppKit
import ScreenCaptureKit

enum Capture {
    /// The ScreenCaptureKit window of `pid` whose frame is nearest `frame` (Accessibility's, top-left
    /// origin, which ScreenCaptureKit's frames also use).
    static func scWindow(pid: pid_t, near frame: CGRect?) async throws -> SCWindow? {
        let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: false)
        let mine = content.windows.filter { $0.owningApplication?.processID == pid && $0.windowLayer == 0 }
        guard let frame else { return mine.first }
        return mine.min(by: { distance($0.frame, frame) < distance($1.frame, frame) })
    }

    static func distance(_ a: CGRect, _ b: CGRect) -> CGFloat {
        abs(a.minX - b.minX) + abs(a.minY - b.minY) + abs(a.width - b.width) + abs(a.height - b.height)
    }

    /// A still of `window`, with its shadow unless `shadow` is false.
    static func still(_ window: SCWindow, scale: CGFloat, shadow: Bool = true) async throws -> CGImage {
        let filter = SCContentFilter(desktopIndependentWindow: window)
        let config = SCStreamConfiguration()
        config.width = Int(filter.contentRect.width * scale)
        config.height = Int(filter.contentRect.height * scale)
        config.ignoreShadowsSingleWindow = !shadow
        config.showsCursor = false
        return try await SCScreenshotManager.captureImage(contentFilter: filter, configuration: config)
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
