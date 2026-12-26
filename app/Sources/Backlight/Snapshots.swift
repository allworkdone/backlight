#if DEBUG
import BacklightKit
import SwiftUI

/// Debug builds started with BACKLIGHT_SHOTS=<folder> draw every screen to a file and quit.
@MainActor
enum Snapshots {
    static var folder: String? { ProcessInfo.processInfo.environment["BACKLIGHT_SHOTS"] }

    static func run(into folder: String) async {
        NSApp.setActivationPolicy(.prohibited)
        for dark in [false, true] {
            let defaults = UserDefaults(suiteName: "dev.allworkdone.backlight.shots")!
            defaults.removePersistentDomain(forName: "dev.allworkdone.backlight.shots")
            let model = AppModel(store: SettingsStore(defaults: defaults))
            model.start()
            var updates = Updater.State.idle
            func shot(_ name: String, _ view: some View, press: (() -> Void)? = nil) async {
                let host = NSHostingView(rootView: view.environment(model).environment(Updater(defaults: defaults, state: updates)).background(Color(nsColor: .windowBackgroundColor)))
                let window = NSWindow(contentRect: .init(origin: .zero, size: host.fittingSize), styleMask: [.titled], backing: .buffered, defer: false)
                window.isReleasedWhenClosed = false
                window.appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
                window.contentView = host
                window.setFrameOrigin(.init(x: -5000, y: -5000))
                window.orderBack(nil)
                try? await Task.sleep(for: .milliseconds(350))
                press?()
                try? await Task.sleep(for: .milliseconds(350))
                if let rep = host.bitmapImageRepForCachingDisplay(in: host.bounds) {
                    host.cacheDisplay(in: host.bounds, to: rep)
                    let url = URL(filePath: folder).appending(path: "\(name)\(dark ? "-dark" : "").png")
                    try? rep.representation(using: .png, properties: [:])?.write(to: url)
                }
                window.close()
            }
            await shot("panel-new", MenuPanel())
            await shot("setup-1", SetupWindow())
            let steps: [(String, (SetupModel) -> Void)] = [
                ("setup-2-red", { $0.step = .lights; $0.beginCheck() }),
                ("setup-2-colour", { $0.step = .lights; $0.beginCheck(); $0.pickAnotherColor() }),
                ("setup-2-power", { $0.step = .lights; $0.beginCheck(); $0.answer(.nothing) }),
                ("setup-3", { $0.step = .lineUp }),
                ("setup-4", { $0.step = .permission }),
            ]
            for (name, go) in steps {
                await shot(name, SetupWindow()) { model.setup.map(go) }
            }
            model.beginSetup()
            model.setup?.draft.displayKey = model.displays.first?.id
            model.finishSetup()
            try? await Task.sleep(for: .seconds(2))  // Time for the real screen to reach the lights.
            await shot("panel", MenuPanel())
            model.update { $0.source = .color }
            await shot("panel-colour", MenuPanel())
            model.update { $0.source = .effect; $0.config.effect.kind = .strobeRed }
            await shot("panel-effect", MenuPanel())
            model.update { $0.source = .music; $0.config.music.style = .pulse }
            await shot("panel-music", MenuPanel())
            let release = #"{"tag_name":"v9.9.9","assets":[]}"#
            if let found = try? JSONDecoder().decode(Updater.Release.self, from: Data(release.utf8)) {
                for (name, state) in [("found", Updater.State.available(found)), ("installing", .installing), ("failed", .failed("The update could not be installed. Download it and replace Backlight by hand."))] {
                    updates = state
                    await shot("update-\(name)", MenuPanel())
                }
                updates = .upToDate
            }
            for pane in SettingsView.Pane.allCases {
                await shot("settings-\(pane.rawValue)", SettingsView(pane: pane))
            }
            model.shutdown()
        }
        NSApp.terminate(nil)
    }
}
#endif
