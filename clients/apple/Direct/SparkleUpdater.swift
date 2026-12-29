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

    @ObservationIgnored private let log = UpdateLog()
    @ObservationIgnored private let controller: SPUStandardUpdaterController
    @ObservationIgnored private var observed: [NSKeyValueObservation] = []

    init() {
        controller = SPUStandardUpdaterController(
            startingUpdater: true, updaterDelegate: log, userDriverDelegate: nil)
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
        ]
    }

    func checkForUpdates() {
        controller.checkForUpdates(nil)
    }
}

/// What each check came to, for the diagnostic log: a copy that has quietly stopped updating looks
/// exactly like one that is current.
@MainActor
private final class UpdateLog: NSObject, SPUUpdaterDelegate {
    func updater(_ updater: SPUUpdater, didFindValidUpdate item: SUAppcastItem) {
        logAppleLifecycle("update: version \(item.displayVersionString) is available")
    }

    func updater(_ updater: SPUUpdater, willInstallUpdate item: SUAppcastItem) {
        logAppleLifecycle("update: installing version \(item.displayVersionString)")
    }

    func updater(
        _ updater: SPUUpdater, didFinishUpdateCycleFor updateCheck: SPUUpdateCheck, error: (any Error)?
    ) {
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
