// swift-tools-version: 6.2
import PackageDescription

let engine = Context.packageDirectory + "/../engine/target/release"

// The heavy work is in the engine, so the app itself is built for size.
let small: [SwiftSetting] = [.unsafeFlags(["-Osize"], .when(configuration: .release))]

let package = Package(
    name: "Backlight",
    platforms: [.macOS(.v26)],
    targets: [
        .target(
            name: "CBacklight",
            linkerSettings: [
                .unsafeFlags(["-L\(engine)"]),
                .linkedLibrary("backlight_engine"),
                .linkedFramework("IOKit"),
                .linkedFramework("CoreFoundation"),
            ]),
        .target(name: "BacklightKit", dependencies: ["CBacklight"], swiftSettings: small),
        .executableTarget(name: "Backlight", dependencies: ["BacklightKit"], swiftSettings: small),
        .testTarget(name: "BacklightKitTests", dependencies: ["BacklightKit", "CBacklight"]),
    ]
)
