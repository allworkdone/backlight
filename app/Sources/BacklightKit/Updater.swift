import AppKit
import Observation
import Security

/// Finds new versions among the GitHub releases and installs them over this copy.
@MainActor
@Observable
public final class Updater {
    public struct Release: Decodable, Equatable, Sendable {
        struct Asset: Decodable, Equatable { var name: String; var browser_download_url: URL }
        var tag_name: String
        var assets: [Asset]
        public var version: String { tag_name.hasPrefix("v") ? String(tag_name.dropFirst()) : tag_name }
        var image: URL? { assets.first { $0.name.hasSuffix(".dmg") }?.browser_download_url }
    }

    public enum State: Equatable, Sendable {
        case idle, checking, upToDate, installing
        case available(Release)
        case failed(String)
    }

    enum Problem: Error { case badReply, badImage, notGenuine }

    public private(set) var state = State.idle
    public var isAutomatic: Bool {
        didSet {
            defaults.set(isAutomatic, forKey: Self.key)
            schedule()
        }
    }
    public static let page = URL(string: "https://github.com/allworkdone/backlight/releases/latest")!
    public static var current: String {
        Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0"
    }

    static let key = "checksForUpdates"
    private nonisolated static let feed = URL(string: "https://api.github.com/repos/allworkdone/backlight/releases/latest")!
    /// Only an app signed with the release certificate is installed, wherever the file came from.
    /// Changing the certificate cuts off every copy already out there.
    nonisolated static let genuine =
        #"identifier "dev.allworkdone.backlight" and certificate leaf = H"76ff3e161b93f8c7f3c9d29025717a147a3b4d4b""#

    @ObservationIgnored private let defaults: UserDefaults
    @ObservationIgnored private var timer: Task<Void, Never>?

    public init(defaults: UserDefaults = .standard, state: State = .idle) {
        self.defaults = defaults
        self.state = state
        isAutomatic = defaults.object(forKey: Self.key) as? Bool ?? true
    }

    /// Checks now and then once a day, if the user allows it.
    public func schedule() {
        timer?.cancel()
        guard isAutomatic else { return }
        timer = Task { [weak self] in
            while !Task.isCancelled {
                await self?.check(quietly: true)
                try? await Task.sleep(for: .seconds(24 * 60 * 60), tolerance: .seconds(60 * 60))
            }
        }
    }

    /// A quiet check says nothing when it fails, such as with no network.
    public func check(quietly: Bool = false) async {
        guard state != .checking, state != .installing else { return }
        let before = state
        state = .checking
        do {
            let release = try await Self.latest()
            state = Self.isNewer(release.version, than: Self.current) && release.image != nil ? .available(release) : .upToDate
        } catch {
            state = quietly ? before : .failed("Backlight could not check for updates. Try again later.")
        }
    }

    /// Installs the update found and starts it. The app quits on success.
    public func install() async {
        guard case .available(let release) = state, let image = release.image else { return }
        state = .installing
        do {
            let app = Bundle.main.bundleURL
            try await Self.install(image, version: release.version, over: app)
            try Self.reopen(app)
            NSApp.terminate(nil)
        } catch Problem.notGenuine {
            state = .failed("The download was not a genuine copy of Backlight, so it was not installed.")
        } catch {
            state = .failed("The update could not be installed. Download it and replace Backlight by hand.")
        }
    }

    nonisolated static func isNewer(_ version: String, than current: String) -> Bool {
        version.compare(current, options: .numeric) == .orderedDescending
    }

    nonisolated static func latest() async throws -> Release {
        var request = URLRequest(url: feed, cachePolicy: .reloadIgnoringLocalCacheData)
        request.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
        let (data, response) = try await URLSession.shared.data(for: request)
        guard (response as? HTTPURLResponse)?.statusCode == 200 else { throw Problem.badReply }
        return try JSONDecoder().decode(Release.self, from: data)
    }

    @concurrent nonisolated static func install(_ image: URL, version: String, over app: URL) async throws {
        let files = FileManager.default
        // On the same disk as the app, so that the swap at the end is a single step.
        let folder = try files.url(for: .itemReplacementDirectory, in: .userDomainMask, appropriateFor: app, create: true)
        defer { try? files.removeItem(at: folder) }

        let (download, response) = try await URLSession.shared.download(from: image)
        defer { try? files.removeItem(at: download) }
        if let http = response as? HTTPURLResponse, http.statusCode != 200 { throw Problem.badReply }

        let mount = folder.appending(path: "image"), new = folder.appending(path: "Backlight.app")
        try files.createDirectory(at: mount, withIntermediateDirectories: false)
        try run("/usr/bin/hdiutil", "attach", "-quiet", "-nobrowse", "-readonly", "-mountpoint", mount.path, download.path)
        let copied = Result { try files.copyItem(at: mount.appending(path: "Backlight.app"), to: new) }
        try run("/usr/bin/hdiutil", "detach", "-quiet", "-force", mount.path)
        try copied.get()

        // The copy is checked, not the image, so nothing can change in between.
        try verify(new)
        let info = NSDictionary(contentsOf: new.appending(path: "Contents/Info.plist"))
        // An old release under a new tag would otherwise bring old faults back.
        guard info?["CFBundleShortVersionString"] as? String == version else { throw Problem.badImage }
        _ = try files.replaceItemAt(app, withItemAt: new)
    }

    nonisolated static func verify(_ app: URL) throws {
        var code: SecStaticCode?, rule: SecRequirement?
        let flags = SecCSFlags(rawValue: kSecCSStrictValidate | kSecCSCheckAllArchitectures | kSecCSCheckNestedCode)
        guard SecStaticCodeCreateWithPath(app as CFURL, [], &code) == errSecSuccess, let code,
            SecRequirementCreateWithString(genuine as CFString, [], &rule) == errSecSuccess, let rule,
            SecStaticCodeCheckValidity(code, flags, rule) == errSecSuccess
        else { throw Problem.notGenuine }
    }

    private nonisolated static func run(_ tool: String, _ arguments: String...) throws {
        let p = try Process.run(URL(filePath: tool), arguments: arguments)
        p.waitUntilExit()
        guard p.terminationStatus == 0 else { throw Problem.badImage }
    }

    /// Opens the app again once this process has quit and let go of the lights.
    nonisolated static func reopen(_ app: URL) throws {
        let script = #"while kill -0 "$1" 2>/dev/null; do sleep 0.2; done; exec open "$2""#
        try Process.run(
            URL(filePath: "/bin/sh"), arguments: ["-c", script, "sh", "\(ProcessInfo.processInfo.processIdentifier)", app.path])
    }
}
