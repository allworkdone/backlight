import AppKit

public struct Display: Identifiable, Equatable, Sendable {
    /// Stays the same across restarts and reconnects.
    public let id: String
    public let name: String
    public let displayID: CGDirectDisplayID
    public let aspect: Double

    public init(id: String, name: String, displayID: CGDirectDisplayID, aspect: Double) {
        (self.id, self.name, self.displayID, self.aspect) = (id, name, displayID, aspect)
    }

    @MainActor
    public static func all() -> [Display] {
        NSScreen.screens.compactMap { screen in
            let key = NSDeviceDescriptionKey("NSScreenNumber")
            guard let id = (screen.deviceDescription[key] as? NSNumber)?.uint32Value,
                let uuid = CGDisplayCreateUUIDFromDisplayID(id)?.takeRetainedValue()
            else { return nil }
            return Display(
                id: CFUUIDCreateString(nil, uuid) as String, name: screen.localizedName, displayID: id,
                aspect: screen.frame.width / max(screen.frame.height, 1))
        }
    }
}
