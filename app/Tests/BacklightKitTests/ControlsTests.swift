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
