// Screenshot/showcase mode: the `MAILCAL_SHOWCASE` launch flag brings the app up on the in-memory
// showcase dataset (two fictional accounts, seeded sample content) instead of the Keychain's real
// accounts, so store screenshots need no personal mail. The Store wants a screenshot set per listing
// language, so the flag doubles as the language switch: `MAILCAL_SHOWCASE=nl` seeds Dutch sample mail
// to sit under Dutch chrome. Nothing is persisted. The Apple twin of Windows' Services/ShowcaseMode.cs.
//
// `isOn` is hard-`false` outside DEBUG, so no showcase path can run in a shipped build, the call
// sites stay free of `#if DEBUG` and the compiler drops the branches.

#if os(macOS)
import AppKit
#endif
import Foundation
import MailcalBindings

/// Reads `MAILCAL_SHOWCASE` / `MAILCAL_SHOWCASE_SCREEN` and resolves what the showcase seeds and shows.
enum ShowcaseMode {
    /// Which screen a screenshot run should drive to once the mailbox has loaded.
    enum Screen: String {
        /// The message list. On a platform with a persistent reading pane the first message is
        /// opened into it; on iPhone the list stands alone.
        case list
        /// The reply composer for the showcase's designated message, pre-filled with sample text.
        case reply
        /// The settings surface.
        case settings
        /// The add-an-account form.
        case addAccount = "add-account"
        /// The calendar grid, opened on today's week.
        case calendar
        /// The showcase's meeting invitation, opened in the reading view, the mail-and-calendar
        /// surface: Accept / Maybe / Decline over a preview of the day the meeting would land on.
        case invitation
        /// The showcase's video meeting, the Monday design sync, open in the event detail over the
        /// calendar: Join first, then the meeting ID and the number to dial in on.
        case meeting
        /// The same design sync open in the editor window, All events, with the scheduling
        /// assistant in front showing everybody's busy times. A desktop screen: no phone or tablet
        /// draws the assistant as a window of its own.
        case scheduling

        // ---- documentation screens (docs/user-docs.md) ------------------------------------
        //
        // Captured by `showcase.sh <platform> --set docs` for the user guides, not for a store
        // listing. The four `setup*` screens are one flow photographed at four moments, and they
        // are driven by *one* seam, the address to type and whether to run detection, because
        // in a showcase build detection answers from a script keyed on the domain
        // (`MailcalApp::detect_account_settings`). So the core decides which screen appears, and
        // the client never has to fake a result it would not really show.

        /// The email-first setup step with an address typed and detection not yet run.
        case setupEmail = "setup-email"
        /// The detected-settings card for a domain that published everything over HTTPS:
        /// the trusted, calendar-included happy path.
        case setupDetected = "setup-detected"
        /// The same card for settings that were only reachable over a plain-HTTP hop: the
        /// approval gate a user must tick before any password is sent.
        case setupUntrusted = "setup-untrusted"
        /// The manual IMAP/SMTP form, reached because nothing was published for the domain.
        case setupManual = "setup-manual"
        /// Agent access (MCP) in Settings, off, which is how every install starts.
        case mcpOff = "mcp-off"
        /// Agent access switched on, showing the endpoint an assistant connects to.
        case mcpOn = "mcp-on"
        /// The per-account allow list, empty, turning the server on and granting a mailbox
        /// are deliberately two decisions.
        case mcpAccounts = "mcp-accounts"
        /// Direct send, the third toggle, whose tool is absent from the listing while it is off.
        case mcpSend = "mcp-send"
    }

    /// How a documentation run should open the account-setup flow: the address to prefill, and
    /// whether to run detection on it immediately.
    ///
    /// `nil` for every screen that is not part of the setup walkthrough, and for every real
    /// launch, where the field starts empty as it should.
    struct SetupSeed {
        let email: String
        let runDetection: Bool
    }

    /// The Settings category a documentation run should open on, or `nil` to keep the default.
    ///
    /// Addressed by category rather than by adding a screen case per settings pane: the panes are
    /// already an enum (`SettingsCategory`), and a second list of them would be one more thing to
    /// keep in step.
    static var settingsCategory: SettingsCategory? {
        switch screen {
        case .mcpOff, .mcpOn, .mcpAccounts, .mcpSend: return .advanced
        default: return nil
        }
    }

    /// The showcase's fictional addresses, chosen to match what the core's detection script
    /// answers for (see `SHOWCASE_TRUSTED_DOMAIN` / `SHOWCASE_UNTRUSTED_DOMAIN` in the core).
    /// `northwind.example` is also the showcase's own work account, so the setup walkthrough and
    /// the mailbox screenshots tell one story.
    static var setupSeed: SetupSeed? {
        switch screen {
        case .setupEmail: return SetupSeed(email: "eva@northwind.example", runDetection: false)
        case .setupDetected: return SetupSeed(email: "eva@northwind.example", runDetection: true)
        case .setupUntrusted: return SetupSeed(email: "bram@oldschool.example", runDetection: true)
        case .setupManual: return SetupSeed(email: "eva.jansen@example.com", runDetection: true)
        default: return nil
        }
    }

    /// The event the meeting screenshot opens over the calendar, or `nil` on every other run.
    /// Locale-free, as the invitation's is: only the event's title is translated.
    static var openingEvent: EventRefID? {
        guard isOn, screen == .meeting else { return nil }
        return meetingRef
    }

    /// The event the scheduling screenshot opens in the editor window, until the calendar has
    /// opened it; `nil` on every other run.
    @MainActor static var editingEvent: EventRefID? = isOn && screen == .scheduling ? meetingRef : nil

    /// Whether the editor window opens the scheduling assistant as it appears.
    static var opensAssistant: Bool { isOn && screen == .scheduling }

    private static var meetingRef: EventRefID {
        let meeting = showcaseMeeting()
        return EventRefID(account: meeting.account, key: meeting.eventKey, occurrence: "")
    }

    #if os(macOS)
    /// Sizes `window` to a store-valid screenshot frame and centres it. `screencapture -l` captures
    /// the window frame (title bar included), and a Retina display doubles it, so 1440×900 points
    /// lands exactly on the Mac App Store's 2880×1800. The frame autosave is detached, or AppKit
    /// would put the developer's saved frame back.
    static func sizeForStore(_ window: NSWindow) {
        _ = window.setFrameAutosaveName("")
        var frame = window.frame
        frame.size = NSSize(width: 1440, height: 900)
        window.setFrame(frame, display: true)
        window.center()
        logAppleLifecycle("showcase: window sized to \(Int(frame.width))x\(Int(frame.height)) points")
    }
    #endif

    /// The trimmed, lower-cased flag; nil when unset.
    private static var raw: String? {
        ProcessInfo.processInfo.environment["MAILCAL_SHOWCASE"]?
            .trimmingCharacters(in: .whitespaces)
            .lowercased()
    }

    /// Whether showcase mode is on, `MAILCAL_SHOWCASE` set to anything other than
    /// `0`/`false`/`no`/`off`. Always `false` in a release build.
    static var isOn: Bool {
        #if DEBUG
        guard let raw, !["", "0", "false", "no", "off"].contains(raw) else { return false }
        return true
        #else
        return false
        #endif
    }

    /// The language the flag pins the sample content to (any locale the catalog ships, e.g.
    /// `de`), or nil when it names none (`MAILCAL_SHOWCASE=1`) and the app's own language
    /// choice stands.
    static var languageOverride: String? {
        raw.flatMap { L10n.locales.contains($0) ? $0 : nil }
    }

    /// The locale to seed the showcase mailbox and calendar in: the pinned language when the flag
    /// names one, else whatever the chrome resolved to. Dutch chrome over English mail reads as a
    /// broken screenshot, so the sample content always follows the UI. The code → locale mapping
    /// lives in the core, so all three clients seed the same content for the same language.
    ///
    /// The chrome's language is fixed at process start from `Locale.preferredLanguages`, which a
    /// screenshot run pins with the `-AppleLanguages` launch argument, so it never rewrites the
    /// developer's stored Settings preference.
    static var seedLocale: ShowcaseLocale {
        showcaseLocaleForLanguage(code: languageOverride ?? chromeLanguage())
    }

    /// The screen to drive to; `.list` when unset or unrecognized.
    static var screen: Screen {
        let name = ProcessInfo.processInfo.environment["MAILCAL_SHOWCASE_SCREEN"]?
            .trimmingCharacters(in: .whitespaces)
            .lowercased()
        return name.flatMap(Screen.init(rawValue:)) ?? .list
    }

    /// The instant a showcase run treats as now (today, at the wall clock the sample content is
    /// dated from), else nil. The calendar frames itself and draws its now line from it, so a
    /// capture's grid agrees with the seeded mail and the status bar at any hour.
    static var now: Date? {
        guard isOn else { return nil }
        return Date(timeIntervalSince1970: TimeInterval(showcaseNow(deviceTimezone: deviceTimeZone())))
    }

    /// The day the calendar opens on in `layout` on a showcase run, else nil: the core's, so a
    /// phone's three days captured at the weekend stay in the seeded week (docs/store-screenshots.md).
    static func calendarOpening(_ layout: CalendarLayout, calendar: Calendar) -> Date? {
        guard isOn else { return nil }
        let day = showcaseCalendarOpens(deviceTimezone: deviceTimeZone(), layout: layout)
        return parseISODate(day, calendar: calendar)
    }

    /// The sample reply text to open the composer pre-filled with when replying to the showcase's
    /// designated message, else nil, every other message, and every non-showcase run, keeps the
    /// normal empty composer. Plain text; see `docs/composer-security.md` Gate 11.
    static func replyText(account: String, key: String) -> String? {
        guard isOn else { return nil }
        let reply = showcaseReply(locale: seedLocale)
        return account == reply.account && key == reply.messageKey ? reply.text : nil
    }

    /// The first of the app's shipped languages among the OS's preferred ones, the same rule the
    /// generated `L10n` uses to pick its table (whose own resolver is private to it), read off the
    /// same `L10n.locales` list so the two cannot drift.
    private static func chromeLanguage() -> String {
        for language in Locale.preferredLanguages {
            let lower = language.lowercased()
            for locale in L10n.locales where lower == locale || lower.hasPrefix(locale + "-") {
                return locale
            }
        }
        return "en"
    }
}
