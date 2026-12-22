// Opening the engine over the stored accounts, and wiring the OS-level observers the running app
// reacts to. Factored into its own `MailboxModel` extension to keep MailcalModel.swift under the
// 500-line limit (the model is already split this way, see MailcalModel.Actions.swift,
// MailcalModel.Composer.swift, …).

import Foundation
import MailcalBindings
import Network

/// Why a launch stopped before it had a core.
enum LaunchFailure: Equatable {
    /// The Keychain did not say which accounts there are, or gave none of them.
    case accountsUnreadable
    /// The core could not open its store, and why.
    case coreFailed(String)
}

extension MailboxModel {
    /// Reads every stored account from the Keychain and opens them all over one engine. With
    /// nothing stored the app comes up account-less and shows the setup form, which adds the first
    /// account via `addAccount`.
    ///
    /// A Keychain that cannot be read is not one with nothing stored: nothing is opened, and the
    /// root view says so with a Retry, which runs this again (docs/boot-sequence.md).
    ///
    /// Read off the main actor, because the Mac's Keychain can hold the call for as long as its
    /// password prompt is up. The root view shows `LaunchView` from here on, so a Retry is seen to
    /// be working. A second Retry pressed before that (the Mac shows it in two windows) starts
    /// nothing: two cores must not open one store.
    func connectStoredAccounts() {
        guard !isOpening else { return }
        beginOpening()
        readStoredAccounts()
    }

    private func readStoredAccounts() {
        let store = accountStore
        Task {
            let read = await Task.detached { Result { try store.configs() } }.value
            switch read {
            case .success(let configs):
                openStoredAccounts(configs)
            case .failure(let error):
                logLaunchFailure("the stored accounts could not be read, so none was opened: \(error)")
                openingFailed(.accountsUnreadable)
            }
        }
    }

    /// Retry, pressed by a person. The app trying again by itself is not one.
    func retryLaunch() {
        guard !isOpening else { return }
        launchRetried = true
        connectStoredAccounts()
    }

    /// Removes the stored accounts, which a person confirmed, and launches without them.
    func removeStoredAccounts() {
        guard !isOpening else { return }
        beginOpening()
        let store = accountStore
        let dataDir = DevNamespace.storeDirectory()
        Task {
            let removed = await Task.detached {
                Result<Void, any Error> {
                    try AccountRemovals.shared.removing { try store.removeEverything() }
                    // A background pass can still hold these accounts, and the core offers a
                    // renewed sign-in the Keychain refused again. Neither stores one after this;
                    // what was stored in between goes with the second removal.
                    forgetStoredAccounts(dataDir: dataDir)
                    try store.removeEverything()
                }
            }.value
            switch removed {
            case .success:
                logAppleLifecycle("launch: the stored accounts were removed, as a person confirmed")
                readStoredAccounts()
            case .failure(let error):
                logLaunchFailure("the stored accounts could not be removed: \(error)")
                openingFailed(.accountsUnreadable)
                launchRemovalRefused = true
            }
        }
    }

    private func openStoredAccounts(_ configs: [String]) {
        // Set before connecting, so the setup form is what the opened app shows.
        //
        // The Allodia grant and the own endpoint's key live in this same store under reserved
        // ids, so `configs` is not the list of mail accounts and `isEmpty` is not the question.
        // Somebody who signs in on the first-run screen and quits before adding a mailbox would
        // otherwise be met at the next launch by an empty inbox and no way back to setup. The
        // core routes those entries out before anything reads them as a mailbox; this asks it the
        // same question.
        needsSetup = holdsNoMailAccount(configs)
        connect(configs)
    }

    /// Opens the engine over every stored account `configs` and wires the reactive loop. An empty
    /// `configs` brings up an account-less app for first-run setup. A failure is `launchFailure`:
    /// the setup form cannot add an account without a core, and accounts may well be stored.
    ///
    /// The open can run the store's migrations, seconds after an update, so `newAccounts` runs off
    /// the main actor and the root view shows `LaunchView` while `isOpening` holds
    /// (docs/boot-sequence.md).
    func connect(_ configs: [String], dataDirName: String = DevNamespace.currentDataDirName) {
        beginOpening()
        guard let observer else { return openingFailed(nil) }
        let dataDir = DevNamespace.storeDirectory(dataDirName)
        // Ensure the store directory exists, a fresh dev store dir won't yet.
        try? FileManager.default.createDirectory(atPath: dataDir, withIntermediateDirectories: true)
        let logLevel = DiagnosticsPrefs.coreLogLevel
        let deviceTimezone = deviceTimeZone()
        let deviceInfo = DeviceFacts.current()
        Task {
            let opened = await Task.detached {
                Result<MailcalApp, any Error> {
                    let app = try MailcalApp.newAccounts(
                        observer: observer,
                        logger: CoreLogger(),
                        // INFO by default keeps the rotating file log useful over a long window;
                        // the Diagnostics settings' "include more detail" toggle persists a DEBUG
                        // opt-in for a support session, honoured here at boot and live via
                        // setLogLevel.
                        logLevel: logLevel,
                        configs: configs,
                        dataDir: dataDir,
                        deviceTimezone: deviceTimezone,
                        // Reported raw; the core coarsens them, and sends nothing until the user
                        // opts in.
                        deviceInfo: deviceInfo,
                        // The Keychain writer, handed over HERE rather than set on the returned
                        // app. This constructor starts dialing before it returns, the first OAuth
                        // refresh follows within milliseconds, so there is no "immediately
                        // afterwards" early enough to install one (docs/provider-oauth.md rule 5).
                        credentialStore: KeychainCredentialStore()
                    )
                    // Here, off the main actor because it waits on the disk, and before the model
                    // holds the core, so no scan for new mail can run first.
                    NotificationChoiceImport.run(on: app)
                    return app
                }
            }.value
            switch opened {
            case .success(let app):
                isOpening = false
                // The DNS setup uses, so a calendar server found through an SRV record can be
                // looked for again when it stops answering. Until it is set, the core does not
                // look again.
                app.setDnsResolver(resolver: SystemMxResolver())
                didOpen(app, dataDir: dataDir, dataDirName: dataDirName)
            case .failure(let error):
                logLaunchFailure("the mailbox could not be opened: \(coreMessage(error))")
                openingFailed(.coreFailed(coreMessage(error)))
            }
        }
    }

    /// `false` until there is a mailbox to open anything over: while the launch runs, and once it
    /// has failed. Only the Mac's Settings can be asked for then.
    var hasLaunched: Bool { !isOpening && launchFailure == nil }

    private func beginOpening() {
        launchFailure = nil
        launchRemovalRefused = false
        isOpening = true
        #if os(iOS)
        LiveCore.shared.beginOpening()
        #endif
    }

    private func openingFailed(_ failure: LaunchFailure?) {
        #if os(iOS)
        LiveCore.shared.openingFailed()
        #endif
        isOpening = false
        launchFailure = failure
    }

    private func logLaunchFailure(_ message: String) {
        FileLog.shared.append(level: "ERROR", target: "accounts", message: message)
    }

    /// Everything that needs the opened core, on the main actor once `newAccounts` has returned.
    private func didOpen(_ app: MailcalApp, dataDir: String, dataDirName: String) {
        self.app = app
        excludeMailStoreFromBackup(dataDir: dataDir)
        // Where this device remembers what it has synced with the account service. The core
        // starts the other devices' pass once it has it, off this thread.
        installAllodiaSyncStore(app)
        // The App Store side of a subscription. Started at launch rather than when the
        // subscription screen opens, because a renewal, a refund, an Ask to Buy approved by a
        // parent and a purchase made on another device all arrive on the updates stream and
        // nowhere else, and one nobody is listening for is one nobody attaches.
        startAllodiaPurchases(app)
        #if os(iOS)
        // Expose the live core to the background-sync task so a BGAppRefreshTask reuses this
        // instance instead of opening a second store/runtime while the app is merely suspended
        // (docs/background-sync.md).
        LiveCore.shared.set(app)
        #endif
        // The agent (MCP) surface. Both calls are what make it exist at all: without an
        // endpoint the core has nowhere to listen, and without the composer port an
        // assistant's `create_draft` reports that this build has no composer. iOS returns
        // nil from `McpEndpoint.host`, so it is excluded by construction rather than by an
        // `#if` here. Setting the host applies the persisted settings, so a user who had
        // it on last session is listening again from this point.
        app.setAgentHostUi(ui: AgentComposerBridge(model: self))
        app.setMcpHost(host: McpEndpoint.host(dataDirName: dataDirName))
        advancedPage = app.advancedPage()
        refreshAccountsSnapshot()
        refreshAllodiaCard()
        // The preferences, before the first `Surface::Settings` signal: the swipe actions are
        // read while rendering every row, Settings → Composing draws the send account, the
        // calendar opens on the stored horizon and shape, and
        // `analyticsConsent.asked == false` puts the welcome screen up.
        reloadPreferences(app, repaint: false)
        // The composer resolves the account's signature when it opens, so the library has to
        // be mirrored before the first compose, not on the first `Surface::Settings` signal.
        signatures = app.signaturesPage()
        aiEndpoint = app.aiEndpointForm()
        reloadWritingStyle()
        // The retention signal, once per launch. A no-op until the user opts in, and on the
        // very first launch the opt-in itself reports the session, so consenting is never a
        // launch we fail to count.
        app.reportAppOpened()
        // What is wrong at launch, read now: the stored accounts that could not be read never
        // change after this, so no signal would ever bring their notice (docs/notices.md).
        reloadNotices()
        // Pull the initial timezone setting (which may already carry a pending change
        // if the stored zone differs from this device's zone), then watch for the OS
        // zone changing while the app runs.
        self.timezone = app.timezoneSettings()
        self.observeSystemTimeZone()
        self.observeNetworkReachability()
        app.dispatch(intent: .refreshMail)
        #if DEBUG
        // A harness account is injected as a stored config, so the step that asks what to call
        // its sender never runs; give it the name the harness already holds
        // (MailcalModel+DevAccount.swift).
        seedHarnessSenderNames(app)
        #endif
    }

    /// Watches for the OS reporting a different time zone (e.g. a laptop changing
    /// regions) and forwards it to the core, which raises a pending change the UI
    /// prompts on. Detection is shared Rust (`deviceTimeZone()`), which reads the OS
    /// fresh and region-aware each call (it resets CoreFoundation's cached system zone
    /// internally), so the reported zone is the real current city.
    private func observeSystemTimeZone() {
        timeZoneObserver = NotificationCenter.default.addObserver(
            forName: Notification.Name.NSSystemTimeZoneDidChange,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            let id = deviceTimeZone()
            Task { @MainActor in self?.app?.dispatch(intent: .reportDeviceTimeZone(id: id)) }
        }
    }

    /// Keeps the mail store out of the iCloud device backup (iOS) and Time Machine (macOS): a sync
    /// rebuilds it, and a large mailbox would otherwise cost gigabytes of the user's iCloud storage.
    /// Preferences and signatures beside it stay in the backup. Runs after the core has opened the
    /// store, because each open can create a fresh WAL file, which starts without the flag.
    private func excludeMailStoreFromBackup(dataDir: String) {
        for path in mailStorePaths(dataDir: dataDir) {
            var url = URL(fileURLWithPath: path)
            var values = URLResourceValues()
            values.isExcludedFromBackup = true
            // A WAL or shared-memory file that does not exist right now has nothing to flag.
            try? url.setResourceValues(values)
        }
    }

    /// Watches the device's network reachability (`NWPathMonitor`) and forwards each change to
    /// the core: offline stops it attempting syncs (and raises the banner), online triggers a
    /// catch-up refresh that also re-dials any dropped provider connections. The first update
    /// fires on start, so the core learns the initial state without a special-case launch call.
    private func observeNetworkReachability() {
        if reportsOfflineIfAsked() { return }
        let monitor = NWPathMonitor()
        self.pathMonitor = monitor
        // Delivered on the main queue and dispatched there, in order: a `Task` per change may run
        // out of order, and an "offline" landing after the "online" that followed it leaves the
        // app offline on a working network.
        monitor.pathUpdateHandler = { [weak self] path in
            let reachable = path.status == .satisfied
            MainActor.assumeIsolated {
                self?.app?.dispatch(intent: .reportNetworkReachable(reachable: reachable))
            }
        }
        monitor.start(queue: .main)
    }

    /// `MAILCAL_OFFLINE=1`: the device reads as offline for the whole session, which is what puts
    /// the offline banner up for the UI suite and a screenshot (`docs/debugging.md`). `true` when it
    /// took, so nothing then watches the real network.
    func reportsOfflineIfAsked() -> Bool {
        #if DEBUG
        guard ProcessInfo.processInfo.environment["MAILCAL_OFFLINE"] == "1" else { return false }
        app?.dispatch(intent: .reportNetworkReachable(reachable: false))
        return true
        #else
        return false
        #endif
    }
}
