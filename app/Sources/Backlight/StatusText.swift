import BacklightKit

extension AppState {
    var title: String {
        switch self {
        case .needsSetup: "Not set up yet"
        case .off: "Off"
        case .running: "Connected"
        case .notConnected: "Lights not connected"
        case .portBusy(hyperion: true): "Hyperion is using the lights"
        case .portBusy(hyperion: false): "Another app is using the lights"
        case .displayMissing: "Display not connected"
        case .needsPermission: "Screen recording is not allowed"
        case .captureFailed: "Screen recording stopped"
        case .failed: "The lights are not responding"
        }
    }

    var advice: String? {
        switch self {
        case .needsSetup, .off, .running: nil
        case .notConnected: "Plug the controller’s USB cable into this Mac."
        case .portBusy(hyperion: true): "Quit Hyperion to use Backlight."
        case .portBusy(hyperion: false): "Quit the other app, and Backlight will connect."
        case .displayMissing: "The lights come back when the display does."
        case .needsPermission: "Backlight needs it to match your lights to the picture or the music."
        case .captureFailed: "Trying again. If this stays, turn screen recording off and on for Backlight."
        case .failed: "Unplug the USB cable and plug it back in."
        }
    }

    var symbol: String {
        switch self {
        case .running: "checkmark.circle.fill"
        case .off: "power.circle"
        case .needsSetup: "wand.and.sparkles"
        default: "exclamationmark.triangle.fill"
        }
    }
}
