// The single multiplatform entry point for macOS, iPhone, and iPadOS. This is the ONE file that
// diverges by platform: macOS needs the AppKit delegate to force a regular (dock + frontmost)
// activation (ported from the old AppEntry.swift), and it is the only platform with more than one
// window; iOS/iPadOS use the scene lifecycle as-is.
import SwiftUI
import MailcalUI
import MailcalBindings

#if os(macOS)
import AppKit

/// Forces a regular (dock + frontmost) activation on macOS.
final class AppDelegate: NSObject, NSApplicationDelegate {
    func applicationDidFinishLaunching(_ notification: Notification) {
        logAppleLifecycle("app finished launching")
        NSApp.setActivationPolicy(.regular)
        // Not `activate()`: it is cooperative, and leaves a copy started from a terminal behind the
        // app in front.
        NSApp.activate(ignoringOtherApps: true)
    }

    func applicationWillTerminate(_ notification: Notification) {
        logAppleLifecycle("app will terminate")
    }
}
#endif

@main
struct AllodiaApp: App {
    #if os(macOS)
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    #endif

    /// What every window shares: the one model, and through it the one core.
    ///
    /// It lives here rather than inside `ContentView` because a second model is a second
    /// `MailcalApp`, and that is a second connection to the same SQLite store: two writers, two
    /// caches, and whichever wrote last winning (`docs/reading-window.md`). Hoisting it is what
    /// makes a reading window and a composer window *views* of the running app rather than
    /// instances of it.
    ///
    /// The Mac download hands it the updater the App Store's build is compiled without
    /// (project.direct.yml).
    #if MAILCAL_MAC_DOWNLOAD
    @State private var session = AppSession(updater: SparkleUpdater())
    #else
    @State private var session = AppSession()
    #endif

    // Both platforms arm the crash log here rather than in a delegate: this runs before the scene
    // is built, it is earlier than any AppKit callback, and iOS has no delegate to use instead.
    // CrashLog defers the one half that must not be armed this early, see its comment.
    init() {
        #if DEBUG
        KeychainKillCheck.runIfRequested()
        #endif
        CrashLog.install()
        // The deaths CrashLog cannot narrate, because the process was taken away rather than
        // faulting: a memory-pressure kill, a watchdog kill, a hang. MetricKit reports those at the
        // launch after they happened, so this is armed for the *previous* session, not this one.
        CrashDiagnostics.watchForEndedSessions()
    }

    var body: some Scene {
        WindowGroup(L10n.app_title()) {
            #if os(macOS)
            // The mailbox is what the other windows were opened out of, so they go when it does.
            //
            // Every URL the app is handed, a `mailto:` link, the Share Extension's doorbell and a
            // message file alike, goes to the mailbox already open. Left to itself SwiftUI answers
            // each one with a new main window, which is the second mailbox the ⌘N removal below
            // exists to prevent.
            ContentView(session: session).closesItsWindows(session: session)
                .handlesExternalEvents(preferring: ["*"], allowing: ["*"])
                .environment(session.events)
            #else
            ContentView(session: session)
            #endif
        }
        #if os(macOS)
        // The title row holds only the window buttons and search, the actions being on the
        // command bar beneath it, so it takes the compact height rather than the toolbar's full one:
        // at full height the two rows stood a hand's width apart under the traffic lights.
        .windowToolbarStyle(.unifiedCompact)
        #endif
        #if os(iOS)
        // The periodic background mail sync: iOS launches this handler for the registered
        // BGAppRefreshTask; it runs one bounded pass, raises new-mail notifications, and
        // reschedules. macOS keeps its always-on foreground runtime (docs/background-sync.md).
        .backgroundTask(.appRefresh(backgroundRefreshTaskId)) {
            await handleBackgroundRefresh()
        }
        #endif
        // **No File ▸ New Window.** SwiftUI offers ⌘N for a `WindowGroup` by default, and on the Mac
        // a second main window would build a second `ContentView`, a second core and a second
        // connection to the store. The windows this app does open are the two below, and both share
        // the session above (`docs/reading-window.md`). `MailcalCommands` puts New Mail where it
        // was, on every platform.
        .commands { MailcalCommands(session: session) }

        #if os(macOS)
        // One message, in a window of its own: opened by double-clicking a row, keyed by the
        // message, so double-clicking it again brings its window forward.
        WindowGroup(id: DesktopWindow.reading, for: ReadingWindowID.self) { $window in
            if let window {
                ReadingWindow(session: session, window: window)
            }
        }
        // A window restored at the next launch has no message behind it: the header and the body
        // both live in this session. It would open blank and close itself, so it is not offered.
        .restorationBehavior(.disabled)

        // A message file the system handed over (a `.eml` opened from Finder), read-only in a
        // window of its own, keyed by the file, so opening it again brings its window forward
        // (docs/os-integration.md).
        WindowGroup(id: DesktopWindow.messageFile, for: MessageFileWindowID.self) { $window in
            if let window {
                MessageFileWindow(session: session, window: window)
            }
        }
        .restorationBehavior(.disabled)

        // One draft, in a window of its own: opened by replying or forwarding from a reading
        // window.
        WindowGroup(id: DesktopWindow.composer, for: ComposerWindowID.self) { $window in
            if let window {
                ComposerWindow(session: session, window: window)
            }
        }
        .restorationBehavior(.disabled)

        // The event editor, opened from the calendar's flyout and peek (docs/event-editor.md): one
        // at a time, as the scheduling assistant beside it is one.
        Window(L10n.event_new_title(), id: DesktopWindow.event) {
            EventEditorWindow(session: session)
        }
        .restorationBehavior(.disabled)
        .commandsRemoved()

        // The scheduling assistant beside the event editor: one at a time, as there is one editor
        // (docs/scheduling-assistant.md, rule 14). Opened from the editor, so the Window menu does
        // not offer it.
        Window(L10n.scheduling_title(), id: DesktopWindow.scheduling) {
            SchedulingWindow(session: session)
        }
        .restorationBehavior(.disabled)
        .commandsRemoved()

        // Settings, in a window of its own beside the mailbox (docs/settings.md): one, opened by
        // Settings… (⌘,) and by everything that points at a setting. It stays in the Window menu.
        Window(L10n.settings_title(), id: DesktopWindow.settings) {
            SettingsWindow(session: session)
        }
        .defaultSize(width: 900, height: 640)
        .defaultPosition(.center)
        .windowResizability(.contentMinSize)
        .restorationBehavior(.disabled)
        #endif
    }
}
