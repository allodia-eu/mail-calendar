// The updater of the Mac download: Sparkle, with its own windows (docs/updates.md).
//
// ⚠️ This directory is compiled into that one build (project.direct.yml). Apple refuses an App
// Store app that can install code of its own, so nothing outside it may import Sparkle.

import Foundation
import MailcalUI
import Observation
import Sparkle

@MainActor
@Observable
final class SparkleUpdater: MacDownloadUpdater {
    private(set) var canCheckForUpdates = false
    var checksAutomatically = false {
        didSet {
            // Sparkle stores any write as the person's own choice over the build's default, so only
            // a change is one.
            guard checksAutomatically != controller.updater.automaticallyChecksForUpdates else { return }
            controller.updater.automaticallyChecksForUpdates = checksAutomatically
        }
    }

    var installsAutomatically = false {
        didSet {
            // As above.
            guard installsAutomatically != controller.updater.automaticallyDownloadsUpdates else { return }
            controller.updater.automaticallyDownloadsUpdates = installsAutomatically
        }
    }
    private(set) var waiting: MacWaitingUpdate?

    @ObservationIgnored private let events = UpdateEvents()
    @ObservationIgnored private let controller: SPUStandardUpdaterController
    @ObservationIgnored private var observed: [NSKeyValueObservation] = []

    init() {
        controller = SPUStandardUpdaterController(
            startingUpdater: true, updaterDelegate: events, userDriverDelegate: events)
        events.waitingChanged = { [weak self] in self?.waiting = $0 }
        // Sparkle's own windows change both, so they are followed rather than read once.
        observed = [
            controller.updater.observe(\.canCheckForUpdates, options: [.initial, .new]) { [weak self] _, change in
                let value = change.newValue ?? false
                MainActor.assumeIsolated { self?.canCheckForUpdates = value }
            },
            controller.updater.observe(\.automaticallyChecksForUpdates, options: [.initial, .new]) { [weak self] _, change in
                let value = change.newValue ?? false
                MainActor.assumeIsolated { self?.checksAutomatically = value }
            },
            controller.updater.observe(\.automaticallyDownloadsUpdates, options: [.initial, .new]) { [weak self] _, change in
                let value = change.newValue ?? false
                MainActor.assumeIsolated { self?.installsAutomatically = value }
            },
        ]
    }

    func checkForUpdates() {
        controller.checkForUpdates(nil)
    }

    func restartToUpdate() {
        events.installNow?()
    }
}

/// What Sparkle reports: a version that waits, which the app says in a notice, and what each check
/// came to, for the diagnostic log: a copy that has quietly stopped updating looks exactly like one
/// that is current.
///
/// `@preconcurrency` because Sparkle calls the second delegate on the main thread, as it does the
/// first, without declaring it.
@MainActor
private final class UpdateEvents: NSObject, SPUUpdaterDelegate, @preconcurrency SPUStandardUserDriverDelegate {
    var waitingChanged: (MacWaitingUpdate?) -> Void = { _ in }
    /// Installs the prepared version and opens the app again. Sparkle allows it more than once, as a
    /// person may cancel the quit.
    private(set) var installNow: (() -> Void)?

    /// Answering `true` keeps Sparkle's own window away: left to itself it asks after a week, and a
    /// mail app stays open longer than that. It installs when the app quits either way.
    func updater(
        _ updater: SPUUpdater, willInstallUpdateOnQuit item: SUAppcastItem,
        immediateInstallationBlock immediateInstallHandler: @escaping () -> Void
    ) -> Bool {
        logAppleLifecycle("update: version \(item.displayVersionString) is installed when the app quits")
        installNow = immediateInstallHandler
        waitingChanged(.installsOnQuit(version: item.displayVersionString))
        return true
    }

    // What a daily check finds and Sparkle may not install by itself: a notice says so, and its
    // button brings up Sparkle's window. A check by hand is answered in that window at once.
    var supportsGentleScheduledUpdateReminders: Bool { true }

    func standardUserDriverShouldHandleShowingScheduledUpdate(
        _ update: SUAppcastItem, andInImmediateFocus immediateFocus: Bool
    ) -> Bool {
        false
    }

    func standardUserDriverWillHandleShowingUpdate(
        _ handleShowingUpdate: Bool, forUpdate update: SUAppcastItem, state: SPUUserUpdateState
    ) {
        guard !handleShowingUpdate else { return }
        waitingChanged(.available(version: update.displayVersionString))
    }

    func updater(_ updater: SPUUpdater, didFindValidUpdate item: SUAppcastItem) {
        logAppleLifecycle("update: version \(item.displayVersionString) is available")
    }

    func updater(_ updater: SPUUpdater, willInstallUpdate item: SUAppcastItem) {
        logAppleLifecycle("update: installing version \(item.displayVersionString)")
    }

    func updater(
        _ updater: SPUUpdater, didFinishUpdateCycleFor updateCheck: SPUUpdateCheck, error: (any Error)?
    ) {
        // A version that waits holds its cycle open, so at the end of one none does: the person
        // answered, or preparing it failed.
        installNow = nil
        waitingChanged(nil)
        guard let error = error as NSError? else {
            logAppleLifecycle("update: check finished")
            return
        }
        // Sparkle reports "this is the latest version" as an error too.
        let current = error.domain == SUSparkleErrorDomain && error.code == Int(SUError.noUpdateError.rawValue)
        logAppleLifecycle(
            current ? "update: this is the latest version"
                : "update: check failed (\(error.domain) \(error.code))")
    }
}
