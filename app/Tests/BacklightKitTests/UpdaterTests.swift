import Foundation
import Testing

@testable import BacklightKit

@Test func newerVersionsAreRecognised() {
    #expect(Updater.isNewer("0.3.0", than: "0.2.9"))
    #expect(Updater.isNewer("0.10.0", than: "0.9.0"))
    #expect(!Updater.isNewer("0.3.0", than: "0.3.0"))
    #expect(!Updater.isNewer("0.2.9", than: "0.3.0"))
}

@Test func releaseReplyIsRead() throws {
    let reply = #"{"tag_name":"v1.2.3","draft":false,"assets":[{"name":"notes.txt","browser_download_url":"https://example.com/n"},{"name":"Backlight-1.2.3.dmg","browser_download_url":"https://example.com/d"}]}"#
    let release = try JSONDecoder().decode(Updater.Release.self, from: Data(reply.utf8))
    #expect(release.version == "1.2.3")
    #expect(release.image?.absoluteString == "https://example.com/d")
}

/// An app that is validly signed, but not by us, must not be installed.
@Test func otherAppsAreNotGenuine() {
    #expect(throws: Updater.Problem.notGenuine) { try Updater.verify(URL(filePath: "/System/Applications/Calculator.app")) }
    #expect(throws: Updater.Problem.notGenuine) { try Updater.verify(URL(filePath: "/nowhere/Backlight.app")) }
}
