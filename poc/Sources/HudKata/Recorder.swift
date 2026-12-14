// Records the display with ScreenCaptureKit while a slide runs, frame by frame with their times, so a
// round can show each frame of a slide and its handover (A1.5) as a contact sheet.
import AppKit
import CoreImage
import ScreenCaptureKit

final class Recorder: NSObject, SCStreamOutput, @unchecked Sendable {
    private let lock = NSLock()
    private var frames: [(time: Double, image: CGImage)] = []
    private var stream: SCStream?
    private let context = CIContext()
    private let queue = DispatchQueue(label: "recorder")
    /// Every frame the stream delivered, by its status, for the round's log.
    private(set) var statuses: [String: Int] = [:]

    /// Starts recording the main display at `width` pixels wide, 60 frames a second at most.
    func start(width: Int) async throws {
        let content = try await withTimeout(5) {
            try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
        }
        guard let display = content.displays.first else { throw TimedOut(seconds: 0) }
        let filter = SCContentFilter(display: display, excludingWindows: [])
        let config = SCStreamConfiguration()
        config.width = width
        config.height = Int(Double(width) * Double(display.height) / Double(display.width))
        config.minimumFrameInterval = CMTime(value: 1, timescale: 60)
        config.queueDepth = 8
        config.showsCursor = false
        let stream = SCStream(filter: filter, configuration: config, delegate: nil)
        try stream.addStreamOutput(self, type: .screen, sampleHandlerQueue: queue)
        try await withTimeout(5) { try await stream.startCapture() }
        self.stream = stream
    }

    /// Stops recording and returns the frames, oldest first, with their times on `CACurrentMediaTime`'s
    /// clock.
    func stop() async -> [(time: Double, image: CGImage)] {
        if let stream { try? await withTimeout(5) { try await stream.stopCapture() } }
        stream = nil
        lock.lock(); defer { lock.unlock() }
        let out = frames
        frames = []
        return out
    }

    func stream(_ stream: SCStream, didOutputSampleBuffer buffer: CMSampleBuffer, of type: SCStreamOutputType) {
        guard type == .screen, buffer.isValid,
              let attachments = CMSampleBufferGetSampleAttachmentsArray(buffer, createIfNecessary: false) as? [[SCStreamFrameInfo: Any]],
              let raw = attachments.first?[.status] as? Int else { return }
        lock.lock(); statuses["\(raw)", default: 0] += 1; lock.unlock()
        guard SCFrameStatus(rawValue: raw) == .complete, let pixels = buffer.imageBuffer else { return }
        let image = CIImage(cvPixelBuffer: pixels)
        guard let cg = context.createCGImage(image, from: image.extent) else { return }
        let time = CMSampleBufferGetPresentationTimeStamp(buffer).seconds
        lock.lock(); frames.append((time, cg)); lock.unlock()
    }
}

enum Sheet {
    /// The frames side by side, `columns` to a row, each `cellWidth` wide, on magenta, so a frame
    /// that differs from the ones around it shows.
    static func make(_ images: [CGImage], columns: Int, cellWidth: Int) -> CGImage? {
        guard let first = images.first else { return nil }
        let gap = 4
        let cellHeight = Int(Double(cellWidth) * Double(first.height) / Double(first.width))
        let rows = (images.count + columns - 1) / columns
        let width = gap + columns * (cellWidth + gap), height = gap + rows * (cellHeight + gap)
        guard let ctx = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0,
                                  space: CGColorSpaceCreateDeviceRGB(),
                                  bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
        ctx.setFillColor(CGColor(red: 1, green: 0, blue: 1, alpha: 1))
        ctx.fill(CGRect(x: 0, y: 0, width: width, height: height))
        for (i, image) in images.enumerated() {
            let row = i / columns, column = i % columns
            let x = gap + column * (cellWidth + gap)
            let y = height - (row + 1) * (cellHeight + gap)
            ctx.draw(image, in: CGRect(x: x, y: y, width: cellWidth, height: cellHeight))
        }
        return ctx.makeImage()
    }
}

enum Changes {
    /// Each frame's pixels at 256 wide, RGBA.
    static func pixels(_ image: CGImage) -> (bytes: [UInt8], width: Int, height: Int) {
        let w = 256, h = max(1, Int(Double(w) * Double(image.height) / Double(image.width)))
        var bytes = [UInt8](repeating: 0, count: w * h * 4)
        bytes.withUnsafeMutableBytes { buffer in
            guard let ctx = CGContext(data: buffer.baseAddress, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4,
                                      space: CGColorSpaceCreateDeviceRGB(),
                                      bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return }
            ctx.draw(image, in: CGRect(x: 0, y: 0, width: w, height: h))
        }
        return (bytes, w, h)
    }

    /// For each frame after the first: its time in ms from `start`, and how many pixels (at 256 wide)
    /// differ from the frame before by more than 24 in a channel, leaving out the top `skipTop` share
    /// of the height (the menu bar, whose app name changes when an app hides).
    static func between(_ frames: [(time: Double, image: CGImage)], start: Double, skipTop: Double) -> [[Double]] {
        var out: [[Double]] = []
        var previous: (bytes: [UInt8], width: Int, height: Int)?
        for f in frames {
            let current = pixels(f.image)
            if let previous, previous.width == current.width, previous.height == current.height {
                let firstRow = Int(Double(current.height) * skipTop)
                var changed = 0
                // A bitmap context's memory starts at the image's top row, so the menu bar's rows come first.
                for row in firstRow..<current.height {
                    let base = row * current.width * 4
                    for x in 0..<current.width {
                        let i = base + x * 4
                        let d = max(abs(Int(current.bytes[i]) - Int(previous.bytes[i])),
                                    abs(Int(current.bytes[i + 1]) - Int(previous.bytes[i + 1])),
                                    abs(Int(current.bytes[i + 2]) - Int(previous.bytes[i + 2])))
                        if d > 24 { changed += 1 }
                    }
                }
                out.append([round2((f.time - start) * 1000), Double(changed)])
            }
            previous = current
        }
        return out
    }
}
