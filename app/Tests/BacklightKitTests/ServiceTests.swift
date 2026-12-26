import Foundation
import Testing

@testable import BacklightKit

@MainActor
func scratchDefaults() -> UserDefaults {
    let name = "backlight.tests.\(UUID().uuidString)"
    let d = UserDefaults(suiteName: name)!
    d.removePersistentDomain(forName: name)
    return d
}

@MainActor @Suite struct StoreTests {
    @Test func roundTrip() {
        let d = scratchDefaults()
        let store = SettingsStore(defaults: d)
        store.settings.config.layout.overrides[37] = LEDRect(hmin: 0.1, hmax: 0.2, vmin: 0, vmax: 0.1)
        store.settings.config.color.saturationGain = 1.5
        store.settings.displayKey = "abc"
        #expect(SettingsStore(defaults: d).settings == store.settings)
    }

    @Test func unreadableDataIsKept() {
        let d = scratchDefaults()
        let broken = Data("{oops".utf8)
        d.set(broken, forKey: "settings")
        #expect(SettingsStore(defaults: d).settings == AppSettings())
        #expect(d.data(forKey: "settings.backup") == broken)
    }

    @Test func unusableValuesAreKeptAside() {
        for bad in [#"{"config":{"layout":{"top":500}}}"#, #"{"config":{"color":{"gamma":[2]}}}"#] {
            let d = scratchDefaults()
            d.set(Data(bad.utf8), forKey: "settings")
            #expect(SettingsStore(defaults: d).settings == AppSettings())
            #expect(d.data(forKey: "settings.backup") == Data(bad.utf8))
        }
    }

    @Test func missingKeysTakeDefaults() {
        let d = scratchDefaults()
        d.set(Data(#"{"config":{"device":{"total":200}},"is_on":false}"#.utf8), forKey: "settings")
        var want = AppSettings()
        want.config.device.total = 200
        want.isOn = false
        #expect(SettingsStore(defaults: d).settings == want)
    }
}

@MainActor @Suite struct FinderTests {
    typealias Port = ControllerFinder.Port
    let apple = "com.apple.DriverKit-AppleUSBCHCOM", wch = "cn.wch.CH34xVCPDriver"

    @Test func onePerDevice() {
        let one = ControllerFinder.group([
            Port(location: 1, serial: nil, driver: wch, path: "/w"),
            Port(location: 1, serial: nil, driver: apple, path: "/a"),
        ])
        #expect(one == [Controller(id: "ch340@1", ports: [.apple: "/a", .wch: "/w"])])
        #expect(one[0].path(preferring: .apple) == "/a" && one[0].path(preferring: .wch) == "/w")
        #expect(Controller(id: "x", ports: [.wch: "/w"]).path(preferring: .apple) == "/w")
    }

    @Test func twoDevices() {
        let two = ControllerFinder.group([
            Port(location: 1, serial: nil, driver: apple, path: "/a"),
            Port(location: 2, serial: nil, driver: apple, path: "/b"),
        ])
        #expect(two.map(\.id) == ["ch340@1", "ch340@2"])
    }
}

@Suite struct StateTests {
    func state(_ change: (inout AppState.Inputs) -> Void) -> AppState {
        var i = AppState.Inputs()
        change(&i)
        return .resolve(i)
    }

    @Test func everyState() {
        #expect(state { _ in } == .running)
        #expect(state { $0.setupDone = false; $0.isOn = false } == .needsSetup)
        #expect(state { $0.isOn = false; $0.hasController = false } == .off)
        #expect(state { $0.hasController = false; $0.hyperionRunning = true } == .notConnected)
        #expect(state { $0.hyperionRunning = true; $0.engine = .noPort } == .portBusy(hyperion: true))
        #expect(state { $0.engine = .busy } == .portBusy(hyperion: false))
        #expect(state { $0.engine = .error } == .failed)
        #expect(state { $0.allowed = false; $0.hasDisplay = false } == .needsPermission)
        #expect(state { $0.hasDisplay = false } == .displayMissing)
        #expect(state { $0.captureFailed = true } == .captureFailed)
        #expect(state { $0.allowed = false; $0.captureFailed = true; $0.source = .effect } == .running)
        #expect(state { $0.allowed = false; $0.hasDisplay = false; $0.source = .color } == .running)
        #expect(state { $0.allowed = false; $0.source = .music } == .needsPermission)
        #expect(state { $0.captureFailed = true; $0.source = .music } == .captureFailed)
    }
}

@MainActor @Suite struct AppModelTests {
    @Test func rejectedChangeKeepsTheOldValue() {
        let model = AppModel(store: SettingsStore(defaults: scratchDefaults()))
        model.update { $0.config.color.gamma = [0, 0, 0] }
        #expect(model.settings.config == Config() && model.rejected != nil)
        model.update { $0.config.device.total = 100 }
        #expect(model.settings.config.device.total == 150)
        model.update { $0.config.color.brightness = 40 }
        #expect(model.settings.config.color.brightness == 40 && model.rejected == nil)
    }

    @Test func changesWhileLockedApplyAfterUnlock() async throws {
        let store = SettingsStore(defaults: scratchDefaults())
        store.settings.setupDone = true
        store.settings.source = .color
        store.settings.fixedColor = RGB(255, 0, 0)
        store.settings.config.smoothing.enabled = false
        let model = AppModel(store: store)
        model.previewUsers = 1
        func lit() async throws -> RGB? {
            try await Task.sleep(for: .milliseconds(200))
            return model.currentLEDs.first
        }
        model.setPaused(.lock, true)
        #expect(try await lit() == .black)
        model.update { $0.fixedColor = RGB(0, 0, 255) }
        #expect(try await lit() == .black)
        model.setPaused(.lock, false)
        #expect(try await lit() == RGB(0, 0, 255))
        model.setOn(false)
        #expect(try await lit() == .black)
    }

    @Test func previewRunsOnlyWhileShown() async throws {
        let store = SettingsStore(defaults: scratchDefaults())
        store.settings.setupDone = true
        store.settings.source = .effect
        let model = AppModel(store: store)
        model.refresh()
        try await Task.sleep(for: .milliseconds(250))
        #expect(model.previewLEDs.isEmpty)
        model.previewUsers += 1
        try await Task.sleep(for: .milliseconds(250))
        #expect(model.previewLEDs.count == 114)
        model.previewUsers -= 1
        try await Task.sleep(for: .milliseconds(250))
        let last = model.previewLEDs
        try await Task.sleep(for: .milliseconds(250))
        #expect(model.previewLEDs == last)
        model.previewUsers += 1
        try await Task.sleep(for: .milliseconds(250))
        #expect(model.previewLEDs != last)
    }

    @Test func effectsPlayAndQuitTurnsTheStripOff() async throws {
        let store = SettingsStore(defaults: scratchDefaults())
        store.settings.setupDone = true
        store.settings.source = .effect
        let model = AppModel(store: store)
        model.refresh()
        model.update { $0.config.effect.kind = .ledTest }
        try await Task.sleep(for: .milliseconds(250))
        #expect(model.currentLEDs.count == 114 && model.currentLEDs.contains { $0 != .black })
        #expect(!model.update { $0.config.effect.speed = 0 })
        model.shutdown()
        #expect(model.currentLEDs.isEmpty)
    }

    @Test func refusedSetupStaysOpen() {
        let model = AppModel(store: SettingsStore(defaults: scratchDefaults()))
        model.beginSetup()
        model.setup?.draft.config.device.total = 20
        #expect(!model.finishSetup() && model.setup != nil && !model.settings.setupDone)
    }

    @Test func cancelledSetupChangesNothing() {
        let model = AppModel(store: SettingsStore(defaults: scratchDefaults()))
        let before = model.settings
        model.beginSetup()
        model.setup?.draft.config.device.total = 60
        model.setup?.draft.displayKey = "x"
        model.cancelSetup()
        #expect(model.settings == before && model.setup == nil)
    }

    @Test func setupResumesAtPermission() {
        let d = scratchDefaults()
        let first = AppModel(store: SettingsStore(defaults: d))
        first.beginSetup()
        first.setup?.draft.displayKey = "x"
        first.saveSetupDraft()
        let second = AppModel(store: SettingsStore(defaults: d))
        second.beginSetup()
        #expect(second.setup?.step == .permission && second.setup?.draft.displayKey == "x")
        second.finishSetup()
        #expect(second.settings.setupDone && second.settings.displayKey == "x")
        #expect(SettingsStore(defaults: d).setupDraft == nil)
    }
}

/// Displays come and go for a moment after connecting or waking. That is not a fault to report.
@Test func shortTroubleIsNotReported() {
    var i = AppState.Inputs()
    i.settled = false
    i.hasDisplay = false
    #expect(AppState.resolve(i) == .starting)
    i.hasDisplay = true
    i.captureFailed = true
    #expect(AppState.resolve(i) == .starting)
    i.allowed = false
    #expect(AppState.resolve(i) == .starting)
    i.source = .color
    #expect(AppState.resolve(i) == .running)
}

@Test func troubleIsReportedOnceItLasts() {
    var trouble = Trouble()
    let start = ContinuousClock.now
    // Getting better, even briefly, starts the wait again.
    let steps = [(true, 0), (true, 4), (true, 6), (false, 7), (true, 8), (true, 12), (true, 13)]
    let lasted = steps.map { trouble.hasLasted($0.0, now: start + .seconds($0.1)) }
    #expect(lasted == [false, false, true, false, false, false, true])
}
