// Settings → Videoconferencing's Zoom section (docs/conferencing.md rule 17): what it says a sign-in
// or a disconnect came to, and the browser the sign-in opens, which returns to Zoom's own path on
// the loopback port bound for it.

import Foundation
import MailcalBindings
import Testing

@testable import MailcalUI

@Suite struct ZoomAccountsSectionTests {
    @Test func aSignInThatDidNotCompleteIsWordedAsAnAccountsIs() {
        #expect(ZoomLabels.failure(.signIn(refusal: .browserNotOpened)) == L10n.account_signin_browser_failed())
        #expect(ZoomLabels.failure(.signIn(refusal: .signInRefused)) == L10n.signin_refused())
        #expect(
            ZoomLabels.failure(.signIn(refusal: .signInRefused))
                == AccountSettingsLabels.refused(.signInRefused))
    }

    @Test func aDisconnectTheStoreKeptNamesTheAccount() {
        #expect(
            ZoomLabels.failure(.disconnect(address: "a@example.com"))
                == L10n.settings_zoom_disconnect_failed(address: "a@example.com"))
    }
}

/// The loopback the sign-in binds takes Zoom's redirect at `/zoom` whole, query and all, as the
/// core needs it to complete the sign-in.
@MainActor
struct ZoomLoopbackTests {
    @Test(.timeLimit(.minutes(1))) func theRedirectToZoomsPathIsTakenWhole() async throws {
        let flow = LoopbackFlow(route: "zoom")
        let bound = try await flow.redirectURI()
        let port = try #require(URL(string: bound)?.port)
        let redirect = "http://127.0.0.1:\(port)/zoom"
        #expect(AccountSignInRules.listener(redirect: redirect, loopback: bound) == .loopback)

        let wait = Task { try await flow.awaitRedirect {} }
        let (_, response) = try await URLSession.shared.data(
            from: try #require(URL(string: "\(redirect)?code=c&state=s")))
        #expect((response as? HTTPURLResponse)?.statusCode == 200)
        #expect(try await wait.value == "\(redirect)?code=c&state=s")
    }
}
