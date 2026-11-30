// The parts of the email-first setup flow that hold no view state: what the manual form is
// prefilled with, the lines that explain a result, and the small views every step shares.
//
// Split from AccountSetupDetectView.swift, which had reached the size limit; nothing here reads
// the view's state, so it moves without widening anything the view keeps private.

import SwiftUI
import MailcalBindings

/// The host of a discovered URL (CalDAV endpoint, JMAP base), for a compact confirmation line,
/// so an untrusted result's "check the server names" has a name to check; the full URL is the
/// fallback if it somehow doesn't parse.
func urlHost(_ url: String) -> String {
    URLComponents(string: url)?.host ?? url
}

/// A running step's readout: a small spinner and what it is waiting for.
func progress(_ label: String) -> some View {
    HStack(spacing: 8) {
        ProgressView().controlSize(.small)
        Text(label).foregroundStyle(.secondary)
    }
}

/// What to prefill in the manual form when the user edits a discovered config.
struct ManualPrefill: Equatable {
    var kind: SetupAccountKind = .imap
    var email = ""
    var imapHost = ""
    var smtpHost = ""
    /// Each server's detected port and security, with the hosts above holding the bare name.
    var servers = ManualServerPair()
    var jmapServer = ""
    var caldavURL = ""
    var carddavURL = ""
}

/// The manual form for a found card the person chose to edit, carrying the calendar and address
/// book found beside its route; or, with nothing found, the IMAP form with the address typed.
func manualPrefill(_ edit: DetectedSetup?, typedEmail: String) -> ManualPrefill {
    var prefill: ManualPrefill
    switch edit?.recommendation {
    case let .imap(email, imapHost, smtpHost, imapSecurity, smtpSecurity, _, _, _, _, _, _):
        var servers = ManualServerPair()
        servers.imap.adoptDetected(host: imapHost, security: imapSecurity)
        if let smtpHost { servers.smtp.adoptDetected(host: smtpHost, security: smtpSecurity) }
        prefill = ManualPrefill(
            kind: .imap, email: email,
            imapHost: ManualServerField.splitHost(imapHost).host,
            smtpHost: smtpHost.map { ManualServerField.splitHost($0).host } ?? "",
            servers: servers)
    case let .jmap(email, serverURL, _, _):
        prefill = ManualPrefill(kind: .jmap, email: email, jmapServer: serverURL)
    case let .microsoft(email):
        prefill = ManualPrefill(kind: .microsoft, email: email)
    case let .google(email):
        prefill = ManualPrefill(kind: .google, email: email)
    // A found card with no mail route is the calendar-and-contacts one, so editing it by hand is
    // that form.
    case .manual where edit?.calendarAndContacts == true:
        prefill = ManualPrefill(kind: .dav, email: typedEmail)
    default:
        prefill = ManualPrefill(email: typedEmail)
    }
    prefill.caldavURL = edit?.caldavUrl ?? ""
    prefill.carddavURL = edit?.carddavUrl ?? ""
    return prefill
}

/// The localised line explaining why detection sent the user to manual setup.
func reasonNote(_ reason: MissReason) -> String {
    switch reason {
    case .networkError: return L10n.setup_detect_reason_network()
    case .oauthOnlyProvider: return L10n.setup_detect_reason_oauth_only()
    case .nothingFound, .invalidEmail: return L10n.setup_detect_reason_nothing()
    }
}

extension AccountSetupDetectView {
    /// Connect, or a progress readout while a connect runs.
    func connectButton(enabled: Bool, action: @escaping () -> Void) -> some View {
        Group {
            if model.isConnecting {
                progress(L10n.status_connecting())
            } else {
                Button(L10n.action_connect(), action: action)
                    .buttonStyle(.borderedProminent)
                    .keyboardShortcut(.defaultAction)
                    .disabled(!enabled)
            }
        }
    }
}
