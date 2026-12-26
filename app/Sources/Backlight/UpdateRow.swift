import BacklightKit
import SwiftUI

/// Offers an update in the menu bar panel. Shows nothing when there is none.
struct UpdateOffer: View {
    @Environment(Updater.self) private var updater

    var body: some View {
        switch updater.state {
        case .available, .installing, .failed:
            Divider()
            UpdateStatus()
        case .idle, .checking, .upToDate:
            EmptyView()
        }
    }
}

struct UpdateStatus: View {
    @Environment(Updater.self) private var updater
    @Environment(\.openURL) private var openURL

    var body: some View {
        switch updater.state {
        case .idle: EmptyView()
        case .checking: Text("Checking for updates…").foregroundStyle(.secondary)
        case .upToDate: Text("Backlight is up to date.").foregroundStyle(.secondary)
        case .installing:
            HStack { ProgressView().controlSize(.small); Text("Installing the update…") }
        case .available(let release):
            HStack {
                Text("Version \(release.version) is available")
                Spacer()
                Button("Update") { Task { await updater.install() } }
                    .buttonStyle(.borderedProminent)
                    .help("Installs the update and reopens Backlight")
            }
        case .failed(let problem):
            VStack(alignment: .leading, spacing: 8) {
                Text(problem).fixedSize(horizontal: false, vertical: true)
                Button("Open Download Page") { openURL(Updater.page) }
            }
        }
    }
}
