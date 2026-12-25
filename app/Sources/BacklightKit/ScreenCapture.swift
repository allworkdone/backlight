import CoreGraphics
import CoreMedia
import ScreenCaptureKit

public enum CaptureError: Error { case displayMissing }

/// Small pictures of one display, a few times a second.
@MainActor
public final class ScreenCapture {
    private final class Output: NSObject, SCStreamOutput, SCStreamDelegate, Sendable {
        let onFrame: @Sendable (CVPixelBuffer) -> Void
        let onStop: @Sendable () -> Void
        init(onFrame: @escaping @Sendable (CVPixelBuffer) -> Void, onStop: @escaping @Sendable () -> Void) {
            (self.onFrame, self.onStop) = (onFrame, onStop)
        }
        func stream(_ stream: SCStream, didOutputSampleBuffer buffer: CMSampleBuffer, of type: SCStreamOutputType) {
            // A static screen sends samples without a picture.
            if type == .screen, let image = buffer.imageBuffer { onFrame(image) }
        }
        func stream(_ stream: SCStream, didStopWithError error: any Error) { onStop() }
    }

    private var stream: SCStream?
    private var output: Output?
    private let queue = DispatchQueue(label: "backlight.capture")
    /// The system ended the capture.
    public var onStop: (() -> Void)?

    public init() {}

    public static var isAllowed: Bool { CGPreflightScreenCaptureAccess() }
    public static func requestAccess() { CGRequestScreenCaptureAccess() }

    public func start(
        display: Display, capture: Config.Capture, onFrame: @escaping @Sendable (CVPixelBuffer) -> Void
    ) async throws {
        await stop()
        let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
        guard let target = content.displays.first(where: { $0.displayID == display.displayID }) else {
            throw CaptureError.displayMissing
        }
        let c = SCStreamConfiguration()
        c.width = capture.width
        c.height = max(2, Int((Double(capture.width) / display.aspect).rounded()))
        c.minimumFrameInterval = CMTime(value: 1, timescale: CMTimeScale(capture.fps))
        c.pixelFormat = kCVPixelFormatType_32BGRA
        c.colorSpaceName = CGColorSpace.sRGB
        c.showsCursor = false
        c.queueDepth = 3
        let output = Output(onFrame: onFrame) { [weak self] in
            Task { @MainActor in
                self?.stream = nil
                self?.onStop?()
            }
        }
        let s = SCStream(filter: SCContentFilter(display: target, excludingWindows: []), configuration: c, delegate: output)
        try s.addStreamOutput(output, type: .screen, sampleHandlerQueue: queue)
        try await s.startCapture()
        (stream, self.output) = (s, output)
    }

    public func stop() async {
        let s = stream
        (stream, output) = (nil, nil)
        try? await s?.stopCapture()
    }
}
