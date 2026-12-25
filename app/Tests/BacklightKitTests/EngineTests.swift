import CBacklight
import CoreVideo
import Foundation
import Testing

@testable import BacklightKit

@Test func defaultsMatchTheEngine() throws {
    var out = [CChar](repeating: 0, count: 65_536)
    let n = bl_default_config(&out, UInt32(out.count))
    try #require(n > 0)
    let rust = try JSONSerialization.jsonObject(with: Data(out.prefix(Int(n)).map(UInt8.init))) as? NSDictionary
    let swift = try JSONSerialization.jsonObject(with: JSON.encode(Config())) as? NSDictionary
    #expect(rust == swift)
}

@Test func layoutAndMarks() throws {
    var l = Config.Layout()
    l.off = [5]
    l.overrides[37] = LEDRect(hmin: 0.1, hmax: 0.2, vmin: 0.3, vmax: 0.4)
    let r = try Engine.layout(l)
    #expect(r.count == 114 && r[5] == nil && r[37] == l.overrides[37])
    #expect(try Engine.layout(marks: Marks(), base: Config.Layout()) == Config.Layout())
    #expect(throws: EngineError.outOfRange) {
        try Engine.layout(marks: Marks([0, 50, 20, 70, 113]), base: Config.Layout())
    }
}

@Test func framesReachTheLights() async throws {
    let engine = Engine()
    var c = Config()
    c.smoothing.enabled = false
    try engine.apply(c)
    engine.setMode(.screen)
    var buffer: CVPixelBuffer?
    CVPixelBufferCreate(nil, 320, 180, kCVPixelFormatType_32BGRA, nil, &buffer)
    let b = try #require(buffer)
    CVPixelBufferLockBaseAddress(b, [])
    var red: UInt32 = 0xFFFF_0000
    memset_pattern4(CVPixelBufferGetBaseAddress(b)!, &red, CVPixelBufferGetBytesPerRow(b) * 180)
    CVPixelBufferUnlockBaseAddress(b, [])
    engine.push(b)
    try await Task.sleep(for: .milliseconds(400))
    #expect(engine.leds == [RGB](repeating: RGB(255, 0, 0), count: 114))

    c.device.total = 0
    #expect(throws: EngineError.outOfRange) { try engine.apply(c) }
    try await Task.sleep(for: .milliseconds(100))
    #expect(engine.leds.count == 114 && engine.status == .noPort)
}

@Test func everyEffectIsKnownToTheEngine() throws {
    for kind in EffectKind.allCases {
        var c = Config()
        c.effect.kind = kind
        #expect(throws: Never.self, "\(kind)") { try Engine.check(c) }
    }
    #expect(EffectKind.allCases.count == 41)
}

@Test func soundLightsTheStrip() async throws {
    let engine = Engine()
    for style in Config.MusicStyle.allCases {
        var c = Config()
        c.music.style = style
        try engine.apply(c)
        engine.setMode(.music)
        try await Task.sleep(for: .milliseconds(60))
        let sound = (0..<2048).map { Float(sin(Double($0) * 60 * 2 * .pi / 48_000)) / 2 }
        sound.withUnsafeBufferPointer { engine.push(sound: $0) }
        try await Task.sleep(for: .milliseconds(60))
        #expect(engine.leds.contains { max($0.r, $0.g, $0.b) > 40 }, "\(style)")
        engine.setMode(.off)
        try await Task.sleep(for: .milliseconds(60))
    }
}
