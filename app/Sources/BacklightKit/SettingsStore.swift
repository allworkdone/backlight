import Foundation

/// Which driver's port to use for the controller.
public enum PortKind: String, Codable, CaseIterable, Sendable { case apple, wch }
public enum Source: String, Codable, CaseIterable, Sendable { case screen, color }

public struct AppSettings: Codable, Equatable, Sendable {
    public var config = Config()
    public var marks = Marks()
    public var displayKey: String?
    public var controllerKey: String?
    public var portKind = PortKind.apple
    public var isOn = true
    public var source = Source.screen
    public var fixedColor = RGB(255, 170, 90)
    public var setupDone = false
    public init() {}
}

@MainActor
public final class SettingsStore {
    static let key = "settings", backupKey = "settings.backup", draftKey = "setupDraft"
    private let defaults: UserDefaults

    public var settings: AppSettings { didSet { save(settings, Self.key) } }

    public init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        settings = AppSettings()
        guard let data = defaults.data(forKey: Self.key) else { return }
        do {
            settings = try JSON.decode(data, defaults: AppSettings())
        } catch {
            defaults.set(data, forKey: Self.backupKey)
        }
    }

    /// Setup choices kept while macOS restarts the app for the screen permission.
    public var setupDraft: AppSettings? {
        get { defaults.data(forKey: Self.draftKey).flatMap { try? JSON.decode($0, defaults: AppSettings()) } }
        set { newValue == nil ? defaults.removeObject(forKey: Self.draftKey) : save(newValue, Self.draftKey) }
    }

    private func save(_ value: AppSettings?, _ key: String) {
        if let data = try? JSON.encode(value) { defaults.set(data, forKey: key) }
    }
}
