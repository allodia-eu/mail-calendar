// Settings → Videoconferencing's Zoom section (docs/conferencing.md rule 17, docs/settings.md
// Videoconferencing): each Zoom account connected for meetings alone with its Disconnect, then
// Connect Zoom where the build offers it, the sign-in while the browser holds it, and what the
// last sign-in or disconnect came to. The core decides all of it (`VideoconferencingPage.zoom`);
// Disconnect asks nothing first, since connecting again is one sign-in.

import MailcalBindings
import SwiftUI

enum ZoomLabels {
    /// What the section says the last sign-in or disconnect came to.
    static func failure(_ failure: ZoomFailure) -> String {
        switch failure {
        case let .signIn(refusal): AccountSettingsLabels.refused(refusal)
        case let .disconnect(address): L10n.settings_zoom_disconnect_failed(address: address)
        }
    }

    /// The sign-in the section says waits in the browser, with its Cancel: only while it does.
    /// While it starts and completes, Connect Zoom's own spinner says it runs.
    static func waiting(_ section: ZoomSection) -> BrowserSignIn? {
        guard let browser = section.browser, case .inBrowser = browser.stage else { return nil }
        return browser
    }
}

struct ZoomAccountsSection: View {
    var model: MailboxModel
    let section: ZoomSection

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            ForEach(section.accounts, id: \.account) { account in
                HStack(spacing: 8) {
                    Text(account.address)
                        .lineLimit(1)
                        .truncationMode(.middle)
                    Spacer(minLength: 0)
                    ControlButton(
                        title: L10n.settings_zoom_disconnect(),
                        control: account.disconnect,
                        spoken: L10n.settings_zoom_disconnect_label(address: account.address)
                    ) { model.disconnectZoom(account) }
                        .accessibilityIdentifier("settings-zoom-disconnect-\(account.address)")
                }
            }
            if let connect = section.connect {
                ControlButton(title: L10n.settings_zoom_connect(), control: connect) {
                    model.connectZoom()
                }
                .accessibilityIdentifier("settings-zoom-connect")
            }
            if let browser = ZoomLabels.waiting(section) {
                HStack(spacing: 8) {
                    ProgressView().controlSize(.small)
                    Text(L10n.settings_zoom_waiting())
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                    Spacer(minLength: 0)
                    ControlButton(title: L10n.action_cancel(), control: browser.cancel) {
                        model.cancelZoomSignIn(browser)
                    }
                    .accessibilityIdentifier("settings-zoom-cancel")
                }
            }
            if let failure = section.failure {
                Text(ZoomLabels.failure(failure))
                    .font(.footnote)
                    .foregroundStyle(.red)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("settings-zoom-failure")
            }
        }
    }
}
