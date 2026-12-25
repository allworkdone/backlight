import AppKit

/// Hyperion and this app cannot drive the same strip at once.
@MainActor
public enum HyperionConflict {
    private static var apps: [NSRunningApplication] {
        NSRunningApplication.runningApplications(withBundleIdentifier: "com.hyperion-project.Hyperion")
    }

    public static var isRunning: Bool { ControllerFinder.fakePort == nil && !apps.isEmpty }

    /// Asks Hyperion to quit normally. Returns false if it is still running after 5 seconds.
    public static func quit() async -> Bool {
        apps.forEach { $0.terminate() }
        for _ in 0..<50 where isRunning { try? await Task.sleep(for: .milliseconds(100)) }
        return !isRunning
    }
}
