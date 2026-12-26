import Foundation

/// A colour as three bytes, stored as a JSON array.
public struct RGB: Codable, Hashable, Sendable {
    public var r, g, b: UInt8
    public init(_ r: UInt8, _ g: UInt8, _ b: UInt8) { (self.r, self.g, self.b) = (r, g, b) }
    public init(from decoder: Decoder) throws {
        var c = try decoder.unkeyedContainer()
        self.init(try c.decode(UInt8.self), try c.decode(UInt8.self), try c.decode(UInt8.self))
    }
    public func encode(to encoder: Encoder) throws {
        var c = encoder.unkeyedContainer()
        try [r, g, b].forEach { try c.encode($0) }
    }
    public static let black = RGB(0, 0, 0)
}

/// A screen region as fractions of the picture.
public struct LEDRect: Codable, Hashable, Sendable {
    public var hmin, hmax, vmin, vmax: Double
    public init(hmin: Double, hmax: Double, vmin: Double, vmax: Double) {
        (self.hmin, self.hmax, self.vmin, self.vmax) = (hmin, hmax, vmin, vmax)
    }
}

/// Engine settings. Names and defaults match `engine/src/config.rs`.
public struct Config: Codable, Equatable, Sendable {
    public struct Device: Codable, Equatable, Sendable {
        public var total = 150
        public var speed = 1_000_000
        public var order = "rgb"
        public var rewriteMs = 1000
        public var latchMs = 30
        public init() {}
    }
    public struct Corners: Codable, Equatable, Sendable {
        public var tl = [0.0, 0.0]
        public var tr = [1.0, 0.0]
        public var br = [1.0, 1.0]
        public var bl = [0.0, 1.0]
        public init() {}
    }
    public struct Layout: Codable, Equatable, Sendable {
        public var top = 36
        public var bottom = 36
        public var left = 21
        public var right = 21
        public var gapLen = 0
        public var gapPos = 0
        public var position = 93
        public var reverse = false
        public var hdepth = 0.08
        public var vdepth = 0.05
        public var overlap = 0.0
        public var edgeGap = 0.0
        public var corners = Corners()
        public var off: [Int] = []
        public var overrides: [Int: LEDRect] = [:]
        public init() {}

        /// One light. Fits every strip.
        static var placeholder: Layout {
            var l = Layout()
            (l.top, l.right, l.bottom, l.left, l.position) = (1, 0, 0, 0, 0)
            return l
        }

        public var hasManualChanges: Bool { !off.isEmpty || !overrides.isEmpty }
    }
    public enum Mapping: String, Codable, CaseIterable, Sendable { case mean, squared, dominant, screen }
    public struct ColorSettings: Codable, Equatable, Sendable {
        public var mapping = Mapping.mean
        public var brightness = 100
        public var compensation = 100
        public var gamma = [2.2, 2.2, 2.2]
        public var saturationGain = 1.0
        public var brightnessGain = 1.0
        public var red = RGB(255, 0, 0)
        public var green = RGB(0, 255, 0)
        public var blue = RGB(0, 0, 255)
        public var cyan = RGB(0, 255, 255)
        public var magenta = RGB(255, 0, 255)
        public var yellow = RGB(255, 255, 0)
        public var white = RGB(255, 255, 255)
        public var backlightThreshold = 0
        public var backlightColored = false
        public var temperature = 6600
        public var turnOn = 0
        public var turnOff = 0
        public init() {}
    }
    public enum SmoothKind: String, Codable, CaseIterable, Sendable { case linear, decay }
    public struct Smoothing: Codable, Equatable, Sendable {
        public var enabled = true
        public var kind = SmoothKind.linear
        public var timeMs = 150
        public var hz = 25
        public var decay = 1.0
        public var delayMs = 0
        public init() {}
    }
    public enum BarMode: String, Codable, CaseIterable, Sendable { case `default`, classic, osd, letterbox }
    public struct Bars: Codable, Equatable, Sendable {
        public var enabled = true
        public var threshold = 0.05
        public var mode = BarMode.default
        public var holdFrames = 50
        public var maxInconsistent = 10
        public var blur = 1
        public var keepAxis = false
        public init() {}
    }
    public struct Crop: Codable, Equatable, Sendable {
        public var left = 0.0
        public var right = 0.0
        public var top = 0.0
        public var bottom = 0.0
        public init() {}
    }
    public struct Capture: Codable, Equatable, Sendable {
        public var fps = 25
        public var width = 320
        public var crop = Crop()
        public init() {}
    }

    public struct Effect: Codable, Equatable, Sendable {
        public var kind = EffectKind.rainbowSwirl
        public var speed = 1.0
        /// Replaces the effect's own colour, for effects that have one.
        public var color: RGB?
        public init() {}
    }

    public enum MusicStyle: String, Codable, CaseIterable, Sendable { case spectrum, pulse, level }
    public struct Music: Codable, Equatable, Sendable {
        public var style = MusicStyle.spectrum
        public var sensitivity = 1.0
        /// Replaces the style's own colours.
        public var color: RGB?
        public init() {}
    }

    public var device = Device()
    public var layout = Layout()
    public var color = ColorSettings()
    public var smoothing = Smoothing()
    public var bars = Bars()
    public var capture = Capture()
    public var effect = Effect()
    public var music = Music()
    public init() {}
}

enum JSON {
    static func encode(_ value: some Encodable) throws -> Data {
        let e = JSONEncoder()
        e.keyEncodingStrategy = .convertToSnakeCase
        e.outputFormatting = .sortedKeys
        return try e.encode(value)
    }

    /// Keys missing from `data` keep the value they have in `defaults`.
    static func decode<T: Codable>(_ data: Data, defaults: T) throws -> T {
        let base = try JSONSerialization.jsonObject(with: encode(defaults))
        let saved = try JSONSerialization.jsonObject(with: data)
        let merged = try JSONSerialization.data(withJSONObject: merge(base, saved))
        let d = JSONDecoder()
        d.keyDecodingStrategy = .convertFromSnakeCase
        return try d.decode(T.self, from: merged)
    }

    private static func merge(_ base: Any, _ new: Any) -> Any {
        guard let base = base as? [String: Any], let new = new as? [String: Any] else { return new }
        return base.merging(new) { merge($0, $1) }
    }
}
