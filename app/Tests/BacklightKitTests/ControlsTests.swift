import Foundation
import Testing

@testable import BacklightKit

/// Every engine setting has to be reachable from the interface.
@Test func everySettingHasAControl() throws {
    let views = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "../../Sources/Backlight")
    let source = try FileManager.default.enumerator(at: views, includingPropertiesForKeys: nil)!
        .compactMap { $0 as? URL }.filter { $0.pathExtension == "swift" }
        .map { try String(contentsOf: $0, encoding: .utf8) }.joined()
    let edited = ["off": "toggleOff", "overrides": "setEdge"]

    func check(_ value: Any) {
        for child in Mirror(reflecting: value).children {
            let name = child.label!
            let nested = Mirror(reflecting: child.value)
            if nested.displayStyle == .struct, !(child.value is RGB), "\(type(of: child.value))".first!.isUppercase,
                !["Int", "Double", "Bool", "String"].contains("\(type(of: child.value))"),
                !"\(type(of: child.value))".hasPrefix("Array"), !"\(type(of: child.value))".hasPrefix("Dictionary") {
                check(child.value)
            } else {
                #expect(source.contains(edited[name] ?? ".\(name)"), "no control for \(name)")
            }
        }
    }
    check(Config())
}

@Test func hueAndSaturationMakeTheRightColour() {
    #expect(RGB(hue: 0, saturation: 1) == RGB(255, 0, 0))
    #expect(RGB(hue: 1, saturation: 1) == RGB(255, 0, 0))
    #expect(RGB(hue: 1.0 / 3, saturation: 1) == RGB(0, 255, 0))
    #expect(RGB(hue: 2.0 / 3, saturation: 1) == RGB(0, 0, 255))
    #expect(RGB(hue: 0.4, saturation: 0) == RGB(255, 255, 255))
    for c in [RGB(255, 180, 107), RGB(128, 0, 255), RGB(0, 120, 255), RGB(255, 0, 40)] {
        let (h, s) = c.hueAndSaturation
        #expect(RGB(hue: h, saturation: s) == c)
    }
}

/// ColorPicker opens a separate window that does not reliably appear from the menu bar panel.
@Test func panelPicksColoursInPlace() throws {
    let panel = URL(filePath: #filePath).deletingLastPathComponent()
        .appending(path: "../../Sources/Backlight/MenuPanel.swift")
    #expect(try !String(contentsOf: panel, encoding: .utf8).contains("ColorPicker("))
}
