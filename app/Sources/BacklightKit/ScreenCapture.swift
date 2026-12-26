import CoreGraphics
import CoreMedia
import ScreenCaptureKit

public enum CaptureError: Error { case displayMissing }

/// What to record: small pictures of one display, or the sound of the whole Mac.
/// macOS gives access to both with the screen recording permission.
public enum Recording: Equatable, Sendable {
    case picture(Display, Config.Capture)
    /// Sound still has to be recorded through a display; any will do.
    case sound(Display)

    var display: Display {
        switch self {
        case .picture(let d, _), .sound(let d): d
        }
    }
}

@MainActor
public final class ScreenCapture {
    private final class Output: NSObject, SCStreamOutput, SCStreamDelegate, Sendable {
        let engine: Engine
        let recording: Recording
        let onStop: @Sendable (ObjectIdentifier) -> Void
        init(engine: Engine, recording: Recording, onStop: @escaping @Sendable (ObjectIdentifier) -> Void) {
            (self.engine, self.recording, self.onStop) = (engine, recording, onStop)
        }
        func stream(_ stream: SCStream, didOutputSampleBuffer buffer: CMSampleBuffer, of type: SCStreamOutputType) {
            switch (recording, type) {
            case (.picture, .screen):
                // A static screen sends samples without a picture.
                if let image = buffer.imageBuffer { engine.push(image) }
            case (.sound, .audio):
                try? buffer.withAudioBufferList { list, _ in
                    if let first = list.first { engine.push(sound: UnsafeBufferPointer(UnsafeMutableBufferPointer<Float>(first))) }
                }
            default: break
            }
        }
        func stream(_ stream: SCStream, didStopWithError error: any Error) { onStop(ObjectIdentifier(stream)) }
    }

    private var stream: SCStream?
    private var output: Output?
    private let queue = DispatchQueue(label: "backlight.capture")
    /// The system ended the capture.
    public var onStop: (() -> Void)?

    public init() {}

    public static var isAllowed: Bool { CGPreflightScreenCaptureAccess() }
    public static func requestAccess() { CGRequestScreenCaptureAccess() }

    public func start(_ recording: Recording, into engine: Engine) async throws {
        await stop()
        let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
        guard let target = content.displays.first(where: { $0.displayID == recording.display.displayID }) else {
            throw CaptureError.displayMissing
        }
        let c = SCStreamConfiguration()
        switch recording {
        case .picture(let display, let capture):
            c.width = capture.width
            c.height = max(2, Int((Double(capture.width) / display.aspect).rounded()))
            c.minimumFrameInterval = CMTime(value: 1, timescale: CMTimeScale(capture.fps))
        case .sound:
            c.capturesAudio = true
            c.excludesCurrentProcessAudio = true
            c.sampleRate = 48_000
            c.channelCount = 1
            // Pictures come along regardless: tiny, rare and unused.
            (c.width, c.height) = (2, 2)
            c.minimumFrameInterval = CMTime(value: 10, timescale: 1)
        }
        c.pixelFormat = kCVPixelFormatType_32BGRA
        c.colorSpaceName = CGColorSpace.sRGB
        c.showsCursor = false
        c.queueDepth = 3
        let output = Output(engine: engine, recording: recording) { [weak self] ended in
            Task { @MainActor in
                // Word of an older recording ending can arrive after a new one has started.
                guard let self, let current = self.stream, ObjectIdentifier(current) == ended else { return }
                self.stream = nil
                self.onStop?()
            }
        }
        let s = SCStream(filter: SCContentFilter(display: target, excludingWindows: []), configuration: c, delegate: output)
        try s.addStreamOutput(output, type: .screen, sampleHandlerQueue: queue)
        if case .sound = recording { try s.addStreamOutput(output, type: .audio, sampleHandlerQueue: queue) }
        // Known before it starts, so that an ending right away is noticed too.
        (stream, self.output) = (s, output)
        do { try await s.startCapture() } catch {
            (stream, self.output) = (nil, nil)
            throw error
        }
    }

    public func stop() async {
        let s = stream
        (stream, output) = (nil, nil)
        try? await s?.stopCapture()
    }
}
