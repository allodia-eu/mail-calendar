// What the Mac app downloaded from the publisher's own server has and the App Store's does not: an
// updater, and a shop that is not Apple's. Which of the two a copy is, and so what Settings → About
// says keeps it current (docs/updates.md).
//
// The updater is Sparkle, and only the app target of that one build links it (clients/apple/Direct):
// this package names what it needs of one, so the App Store's build has no Sparkle to carry.

import Foundation

/// The updater of the Mac download, observable so a view follows it.
@MainActor
public protocol MacDownloadUpdater: AnyObject {
    /// `false` while a check or an update is already on screen.
    var canCheckForUpdates: Bool { get }
    /// Once a day, on until the person turns it off in Settings → About.
    var checksAutomatically: Bool { get set }
    /// Asks now. The updater answers in a window of its own: the latest version, an update to
    /// install, or a check that did not get through.
    func checkForUpdates()
}

/// What keeps this copy of the Mac app current.
enum MacUpdateChannel {
    case appStore
    case download
    /// A build made here: nothing updates it, so About shows no Updates group.
    case none

    /// An App Store copy is known by the receipt the store leaves in it, the platform's own answer.
    static func resolve(hasUpdater: Bool, bundle: URL = Bundle.main.bundleURL) -> MacUpdateChannel {
        if hasUpdater { return .download }
        let receipt = bundle.appending(path: "Contents/_MASReceipt/receipt")
        return FileManager.default.fileExists(atPath: receipt.path) ? .appStore : .none
    }
}
