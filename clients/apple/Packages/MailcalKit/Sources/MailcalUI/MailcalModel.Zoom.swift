// Settings → Videoconferencing's Zoom accounts on the model (docs/conferencing.md rule 17). Connect
// Zoom binds the loopback port Zoom returns to and asks the core for the sign-in, which the
// browser driver opens as it opens an account's (MailcalModel.BrowserSignIn.swift); the core runs
// it, and Disconnect, from there.

import Foundation
import MailcalBindings

extension MailboxModel {
    /// Connects a Zoom account. It supersedes a sign-in still out.
    func connectZoom() {
        Task {
            await self.startLoopbackSignIn(route: "zoom") { redirect in
                self.sendMeetingService(.connectZoom(redirectUri: redirect))
            }
        }
    }

    /// Cancels the Zoom sign-in `browser` is, from its Cancel.
    func cancelZoomSignIn(_ browser: BrowserSignIn) {
        sendMeetingService(.cancelSignIn(attempt: browser.attempt))
    }

    /// Disconnects `account`, erasing its sign-in from this device.
    func disconnectZoom(_ account: ZoomAccount) {
        sendMeetingService(.disconnect(account: account.account))
    }

    private func sendMeetingService(_ intent: MeetingServiceIntent) {
        app?.dispatch(intent: .meetingServices(intent: intent))
    }
}
