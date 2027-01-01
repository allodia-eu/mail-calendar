// What every window of this app shares.
//
// One object, held by the app entry point and handed to each scene, because the thing it holds is
// the thing there must be exactly one of: the model, and through it the `MailcalApp` that owns the
// engine and the SQLite store. A second model is a second connection to the same database
// (`docs/reading-window.md`), so a window is given this rather than being allowed to build its
// own.
//
// It is the package's one public handle on the model: the model itself stays internal, so the app
// target composes scenes without the sixty published properties behind them becoming API.

import MailcalBindings
import SwiftUI
#if os(macOS)
import AppKit
#endif

@MainActor
@Observable
public final class AppSession {
    /// The SwiftUI source of truth, driven by the Rust core.
    let model = MailboxModel()
    #if os(macOS)
    /// The drafts the open composer windows are writing. Host state: a message exists to the core
    /// only once it is sent.
    let drafts = DesktopDrafts()
    /// The calendar's flyout, peek and editor window, shared by the main window and the editor's.
    public let events: EventSurfaces
    /// What the main window and the Settings window ask of each other.
    let settingsWindow = SettingsWindowRequests()
    #endif

    /// `updater` is the Mac download's, and `nil` in every other build.
    public init(updater: (any MacDownloadUpdater)? = nil) {
        model.updater = updater
        #if os(macOS)
        events = EventSurfaces(model: model)
        if let updater { reportUpdates(from: updater) }
        #endif
        #if DEBUG
        TestAgent.start()
        MainThreadTrace.start()
        #endif
        #if os(macOS)
        // Posted on the main thread as the process ends, so both saves are waited on here: a task
        // started now would never run.
        _ = NotificationCenter.default.addObserver(
            forName: NSApplication.willTerminateNotification, object: nil, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated {
                self?.model.stopListFeed()
                guard let app = self?.model.app else { return }
                app.finishSavingSettings()
                if !app.storeUnsavedSignIns() { logAppleLifecycle(unsavedSignIn) }
            }
        }
        #endif
    }
}

/// The log's words for a sign-in the Keychain still refuses as the app closes or leaves the screen.
let unsavedSignIn = "a renewed sign-in could not be saved; its account may ask to sign in again"
