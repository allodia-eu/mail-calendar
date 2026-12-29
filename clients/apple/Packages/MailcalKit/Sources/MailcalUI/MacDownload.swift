// What the Mac app downloaded from the publisher's own server has and the App Store's does not: an
// updater, and a shop that is not Apple's. Which of the two a copy is, and so what Settings → About
// says keeps it current (docs/updates.md).
//
// The updater is Sparkle, and only the app target of that one build links it (clients/apple/Direct):
// this package names what it needs of one, so the App Store's build has no Sparkle to carry.

import Foundation
import MailcalBindings
import Observation

/// The updater of the Mac download, observable so a view follows it.
@MainActor
public protocol MacDownloadUpdater: AnyObject, Sendable {
    /// `false` while a check or an update is already on screen.
    var canCheckForUpdates: Bool { get }
    /// Once a day, on until the person turns it off in Settings → About.
    var checksAutomatically: Bool { get set }
    /// Downloads what a check finds and installs it when the app quits, on until the person turns
    /// it off there. Says nothing while `checksAutomatically` is off: nothing is found then.
    var installsAutomatically: Bool { get set }
    /// The newer version to tell the person about, drawn as a notice and never as a window of the
    /// updater's own.
    var waiting: MacWaitingUpdate? { get }
    /// Asks now. The updater answers in a window of its own: the latest version, an update to
    /// install, or a check that did not get through.
    func checkForUpdates()
    /// Installs the version that is on this Mac and opens the app again. Does nothing unless
    /// `waiting` is one.
    func restartToUpdate()
}

/// How far a newer version has come on this Mac.
public enum MacWaitingUpdate: Equatable {
    /// Found, and the person's to start: automatic installing is off, or it needs an
    /// administrator.
    case available(version: String)
    /// On this Mac, and installed when the app quits.
    case installsOnQuit(version: String)
}

extension MacWaitingUpdate {
    /// What the core is told, which decides the notice (docs/updates.md). `writing` is whether a
    /// message or an event is open that a restart would close.
    func reported(writing: Bool) -> WaitingUpdate {
        switch self {
        case .available(let version): .available(version: version)
        case .installsOnQuit(let version): .installsOnQuit(version: version, canRestart: !writing)
        }
    }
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

#if os(macOS)
extension AppSession {
    /// Whether a message or an event is open that quitting would close.
    var writing: Bool {
        drafts.writing || events.flyout != nil || events.window != nil || events.windowOpen
    }

    /// Reports the waiting update to the core now, and again whenever it, or what is being
    /// written, changes. The core ignores a report that says nothing new.
    func reportUpdates(from updater: any MacDownloadUpdater) {
        let (app, waiting) = withObservationTracking {
            (model.app, updater.waiting?.reported(writing: writing))
        } onChange: { [weak self] in
            // Called before the change lands, so it is read on the next turn.
            Task { @MainActor in self?.reportUpdates(from: updater) }
        }
        app?.dispatch(intent: .notices(intent: .reportUpdate(waiting: waiting)))
    }
}
#endif
