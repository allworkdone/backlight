import CBacklight
import CoreVideo
import Foundation

public enum EngineError: Error, Equatable {
    case badData, outOfRange, failed

    init(code: Int32) {
        self = switch code {
        case -1: .badData
        case -2: .outOfRange
        default: .failed
        }
    }
}

public enum EngineMode: Equatable, Sendable {
    case off, screen
    case color(RGB)
    case effect, music
}

public enum EngineStatus: Int32, Sendable {
    case noPort = 0, connected, busy, error
}

/// The Rust engine. Its functions lock internally, so any thread may call them.
public final class Engine: @unchecked Sendable {
    private let raw: OpaquePointer?

    public init() { raw = bl_create() }
    /// Turns the strip off.
    deinit { bl_destroy(raw) }

    public func apply(_ config: Config) throws {
        let code = bl_set_config(raw, String(decoding: try JSON.encode(config), as: UTF8.self))
        if code != 0 { throw EngineError(code: code) }
    }

    /// Turns the strip off and ends all work. The engine cannot be started again.
    public func stop() { bl_stop(raw) }

    /// Throws if `apply` would.
    public static func check(_ config: Config) throws {
        let code = bl_check_config(String(decoding: try JSON.encode(config), as: UTF8.self))
        if code != 0 { throw EngineError(code: code) }
    }

    public func setPort(_ path: String?) { bl_set_port(raw, path) }

    public func setMode(_ mode: EngineMode) {
        switch mode {
        case .off: bl_set_mode(raw, 0, 0, 0, 0)
        case .screen: bl_set_mode(raw, 1, 0, 0, 0)
        case .effect: bl_set_mode(raw, 3, 0, 0, 0)
        case .music: bl_set_mode(raw, 4, 0, 0, 0)
        case .color(let c): bl_set_mode(raw, 2, c.r, c.g, c.b)
        }
    }

    public func push(_ buffer: CVPixelBuffer) {
        guard CVPixelBufferLockBaseAddress(buffer, .readOnly) == kCVReturnSuccess else { return }
        defer { CVPixelBufferUnlockBaseAddress(buffer, .readOnly) }
        guard let base = CVPixelBufferGetBaseAddress(buffer) else { return }
        bl_push_frame(
            raw, base.assumingMemoryBound(to: UInt8.self), UInt32(CVPixelBufferGetWidth(buffer)),
            UInt32(CVPixelBufferGetHeight(buffer)), UInt32(CVPixelBufferGetBytesPerRow(buffer)))
    }

    /// One channel at 48,000 samples a second, as `ScreenCapture.sound` delivers it.
    public func push(sound: UnsafeBufferPointer<Float>) {
        bl_push_audio(raw, sound.baseAddress, UInt32(sound.count))
    }

    /// Shows these exact colours until called with `nil`.
    public func test(_ leds: [RGB]?) {
        bl_set_test(raw, leds?.flatMap { [$0.r, $0.g, $0.b] }, UInt32(leds?.count ?? 0))
    }

    public var status: EngineStatus { EngineStatus(rawValue: bl_status(raw)) ?? .error }

    public var leds: [RGB] {
        var bytes = [UInt8](repeating: 0, count: 2000 * 3)
        let n = Int(bl_copy_leds(raw, &bytes, 2000))
        return (0..<n).map { RGB(bytes[$0 * 3], bytes[$0 * 3 + 1], bytes[$0 * 3 + 2]) }
    }

    /// Where each light looks. `nil` is a light that stays off.
    public static func layout(_ layout: Config.Layout) throws -> [LEDRect?] {
        var v = [Float](repeating: 0, count: 2000 * 4)
        let n = bl_layout(String(decoding: try JSON.encode(layout), as: UTF8.self), &v, 2000)
        if n < 0 { throw EngineError(code: n) }
        return (0..<Int(n)).map { i in
            // Back to the four decimals the engine rounds to.
            let r = v[i * 4..<i * 4 + 4].map { (Double($0) * 10_000).rounded() / 10_000 }
            return r[0] == r[1] ? nil : LEDRect(hmin: r[0], hmax: r[1], vmin: r[2], vmax: r[3])
        }
    }

    public static func layout(marks: Marks, base: Config.Layout) throws -> Config.Layout {
        var out = [CChar](repeating: 0, count: 65_536)
        let values = marks.values.map { UInt16(clamping: $0) }
        let n = bl_layout_from_marks(
            String(decoding: try JSON.encode(base), as: UTF8.self), values, &out, UInt32(out.count))
        if n < 0 { throw EngineError(code: n) }
        return try JSON.decode(Data(out.prefix(Int(n)).map(UInt8.init)), defaults: Config.Layout())
    }
}

/// The first light after each corner, and the last light in use.
public struct Marks: Equatable, Sendable {
    /// Top left, top right, bottom right, bottom left, last.
    public var values = [21, 57, 78, 0, 113]
    public init(_ values: [Int] = [21, 57, 78, 0, 113]) { self.values = values }

    /// The marks that produce `layout`, or `nil` if a side has no lights.
    public init?(_ layout: Config.Layout) {
        var m = [UInt16](repeating: 0, count: 5)
        guard let json = try? JSON.encode(layout),
            bl_marks_from_layout(String(decoding: json, as: UTF8.self), &m) == 0
        else { return nil }
        values = m.map(Int.init)
    }
}
