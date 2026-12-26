import BacklightKit
import SwiftUI

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    let model = AppModel()
    let updater = Updater()

    func applicationDidFinishLaunching(_ notification: Notification) {
        #if DEBUG
        if let folder = Snapshots.folder {
            Task { await Snapshots.run(into: folder) }
            return
        }
        #endif
        model.start()
        updater.schedule()
    }
    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        model.isQuitting = true
        return .terminateNow
    }
    func applicationWillTerminate(_ notification: Notification) { model.shutdown() }
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { false }
}

@main
struct BacklightApp: App {
    @NSApplicationDelegateAdaptor private var delegate: AppDelegate

    var body: some Scene {
        MenuBarExtra {
            MenuPanel().environment(delegate.model).environment(delegate.updater)
        } label: {
            MenuIcon().environment(delegate.model)
        }
        .menuBarExtraStyle(.window)

        Window("Set Up Backlight", id: "setup") {
            SetupWindow().environment(delegate.model).modifier(ForegroundWindow())
        }
        .windowResizability(.contentSize)
        .defaultPosition(.center)
        .defaultLaunchBehavior(.suppressed)
        .restorationBehavior(.disabled)

        Settings {
            SettingsView().environment(delegate.model).environment(delegate.updater).modifier(ForegroundWindow())
        }
    }
}

/// The menu bar icon. It is always on screen, so it also opens setup on first launch.
private struct MenuIcon: View {
    @Environment(AppModel.self) private var model
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        Image(systemName: model.state == .running ? "light.panel.fill" : "light.panel")
            .accessibilityLabel("Backlight")
            .task {
                #if DEBUG
                if Snapshots.folder != nil { return }
                #endif
                if !model.settings.setupDone || model.setup != nil { openWindow(id: "setup") }
            }
    }
}

/// Shows the app in the Dock and brings it forward while it has a window open.
private struct ForegroundWindow: ViewModifier {
    @MainActor private static var open = 0

    func body(content: Content) -> some View {
        content
            .onAppear {
                Self.open += 1
                NSApp.setActivationPolicy(.regular)
                NSApp.activate()
            }
            .onDisappear {
                Self.open -= 1
                if Self.open == 0 { NSApp.setActivationPolicy(.accessory) }
            }
    }
}

extension Color {
    init(_ c: RGB) {
        self.init(.sRGB, red: Double(c.r) / 255, green: Double(c.g) / 255, blue: Double(c.b) / 255)
    }
}
extension RGB {
    init(_ color: Color) {
        let c = NSColor(color).usingColorSpace(.sRGB) ?? .white
        let byte = { (v: CGFloat) in UInt8((min(max(v, 0), 1) * 255).rounded()) }
        self.init(byte(c.redComponent), byte(c.greenComponent), byte(c.blueComponent))
    }
}
extension AppModel {
    /// A binding that goes through `update`, so every change is checked.
    func binding<T: Equatable>(_ path: WritableKeyPath<AppSettings, T>) -> Binding<T> {
        Binding { self.settings[keyPath: path] } set: { v in self.update { $0[keyPath: path] = v } }
    }
    func colorBinding(_ path: WritableKeyPath<AppSettings, RGB>) -> Binding<Color> {
        Binding { Color(self.settings[keyPath: path]) } set: { v in self.update { $0[keyPath: path] = RGB(v) } }
    }
    var chosenDisplay: Display? { displays.first { $0.id == settings.displayKey } }
}
