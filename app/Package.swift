// swift-tools-version: 6.2
import PackageDescription

let engine = Context.packageDirectory + "/../engine/target/release"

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
        .target(name: "BacklightKit", dependencies: ["CBacklight"]),
        .executableTarget(name: "Backlight", dependencies: ["BacklightKit"]),
        .testTarget(name: "BacklightKitTests", dependencies: ["BacklightKit", "CBacklight"]),
    ]
)
