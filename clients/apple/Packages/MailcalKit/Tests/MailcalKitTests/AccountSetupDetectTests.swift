// The detection connect-form gating, especially the untrusted-settings approval, a
// cross-platform security contract. Pure logic, no SwiftUI.

import Foundation
import MailcalBindings
import Testing

@testable import MailcalUI

struct AccountSetupDetectTests {
    private func jmap(_ isTrusted: Bool) -> SetupRecommendation {
        .jmap(
            email: "alice@example.com",
            serverUrl: "https://example.com",
            isTrusted: isTrusted,
            source: "https://example.com/.well-known/jmap"
        )
    }

    private func imap(_ isTrusted: Bool, withSmtp: Bool = true, caldavURL: String? = nil) -> SetupRecommendation {
        .imap(
            email: "alice@example.com",
            imapHost: "imap.example.com",
            smtpHost: withSmtp ? "smtp.example.com" : nil,
            imapSecurity: .implicitTls,
            smtpSecurity: .implicitTls,
            incoming: DetectedServerRow(
                protocol: "IMAP", hostname: "imap.example.com", port: 993,
                security: "SSL/TLS", username: "alice@example.com"
            ),
            outgoing: withSmtp
                ? DetectedServerRow(
                    protocol: "SMTP", hostname: "smtp.example.com", port: 465,
                    security: "SSL/TLS", username: "alice@example.com"
                )
                : nil,
            caldavUrl: caldavURL,
            oauthIssuer: nil,
            isTrusted: isTrusted,
            source: "https://autoconfig.example.com/mail/config-v1.1.xml"
        )
    }

    @Test func jmapConnectsWithASecret() {
        var form = DetectedConnectForm(recommendation: jmap(true))
        #expect(!form.canConnect)
        form.password = "secret"
        #expect(form.canConnect)
    }

    @Test func jmapTakesAnApiTokenInTheSameSecretField() {
        // One field, either kind of secret: the detected card no longer asks the user to
        // classify what their provider issued them.
        var form = DetectedConnectForm(recommendation: jmap(true))
        form.password = "api-token"
        #expect(form.canConnect)
    }

    @Test func untrustedJmapRequiresApproval() {
        var form = DetectedConnectForm(recommendation: jmap(false))
        form.password = "secret"
        #expect(form.needsApproval)
        #expect(!form.canConnect)
        form.approved = true
        #expect(form.canConnect)
    }

    @Test func imapConnectsWithAPassword() {
        var form = DetectedConnectForm(recommendation: imap(true))
        #expect(!form.needsApproval)
        #expect(!form.canConnect)
        form.password = "hunter2"
        #expect(form.canConnect)
    }

    @Test func untrustedImapRequiresApproval() {
        var form = DetectedConnectForm(recommendation: imap(false))
        form.password = "hunter2"
        #expect(!form.canConnect)
        form.approved = true
        #expect(form.canConnect)
    }

    @Test func untrustedImapIsApprovedBeforeASignIn() {
        // The config decides which server the token is presented to, so approving it matters as
        // much for a sign-in as for a typed password.
        var form = DetectedConnectForm(recommendation: imap(false))
        #expect(!form.canSignIn)
        form.approved = true
        #expect(form.canSignIn)
        #expect(DetectedConnectForm(recommendation: imap(true)).canSignIn)
    }

    /// A refused certificate gates Connect the way an untrusted result does, and nothing is
    /// handed back to store until somebody has accepted it (`docs/certificate-exceptions.md`).
    @Test func aRefusedCertificateGatesConnectUntilItIsAccepted() {
        var form = DetectedConnectForm(recommendation: imap(true))
        form.password = "hunter2"
        #expect(form.canConnect)

        form.rejectedCertificate = refusedCertificate()
        #expect(!form.canConnect)
        #expect(form.acceptedCertificate == nil)

        form.certificateAccepted = true
        #expect(form.canConnect)
        #expect(form.acceptedCertificate == form.refusedCertificate)
    }

    /// The two gates are independent: accepting the certificate does not also approve
    /// settings that arrived over a connection that was not secure.
    @Test func acceptingACertificateDoesNotApproveUntrustedSettings() {
        var form = DetectedConnectForm(recommendation: imap(false))
        form.password = "hunter2"
        form.rejectedCertificate = refusedCertificate()
        form.certificateAccepted = true
        #expect(!form.canConnect)

        form.approved = true
        #expect(form.canConnect)
    }

    private func refusedCertificate() -> RejectedCertificate {
        RejectedCertificate(
            serverName: "imap.example.com",
            sha256: "AB:CD",
            subjectCommonName: "imap.example.com",
            subjectOrganisation: "Example Ltd",
            issuerCommonName: "imap.example.com",
            issuerOrganisation: "Example Ltd",
            notBefore: 0,
            notAfter: 1
        )
    }

    @Test func oauthAndManualNeverConnectDirectly() {
        // OAuth providers (Microsoft, Google) sign in via the browser, not this connect form, so
        // the form never enables Connect for them, nor for a manual-fallback recommendation.
        #expect(!DetectedConnectForm(recommendation: .microsoft(email: "a@b.com")).canConnect)
        #expect(!DetectedConnectForm(recommendation: .google(email: "a@b.com")).canConnect)
        #expect(!DetectedConnectForm(recommendation: .manual(reason: .nothingFound)).canConnect)
    }

    @Test func editingACalendarAndContactsCardByHandOpensThatForm() {
        // The card's route is `.manual` with calendar and contacts found, so "Set up manually"
        // lands on the calendar-and-contacts form, carrying the servers the card found.
        let found = DetectedSetup(
            recommendation: .manual(reason: .nothingFound), calendarAndContacts: true,
            caldavUrl: "https://dav.cloud.example/caldav/",
            carddavUrl: "https://dav.cloud.example/carddav/", choices: [])
        let prefill = manualPrefill(found, typedEmail: "eva@cloud.example")
        #expect(prefill.kind == .dav)
        #expect(prefill.email == "eva@cloud.example")
        #expect(prefill.caldavURL == "https://dav.cloud.example/caldav/")
        #expect(prefill.carddavURL == "https://dav.cloud.example/carddav/")
        // Nothing found at all reaches the form with no route, and opens on mail.
        #expect(manualPrefill(nil, typedEmail: "eva@cloud.example").kind == .imap)
    }

    @Test func editingAnImapCardByHandKeepsTheCalendarItFound() {
        let found = DetectedSetup(
            recommendation: imap(true, caldavURL: "https://caldav.example.com/"),
            calendarAndContacts: false, caldavUrl: "https://caldav.example.com/", carddavUrl: nil,
            choices: [])
        let prefill = manualPrefill(found, typedEmail: "alice@example.com")
        #expect(prefill.kind == .imap)
        #expect(prefill.imapHost == "imap.example.com")
        #expect(prefill.caldavURL == "https://caldav.example.com/")
        #expect(prefill.carddavURL.isEmpty)
    }

    @Test func editingAStarttlsCardByHandKeepsItsPortsAndSecurity() {
        let found = DetectedSetup(
            recommendation: .imap(
                email: "alice@example.net", imapHost: "imap.example.net:1993",
                smtpHost: "smtp.example.net:1587", imapSecurity: .startTls, smtpSecurity: .startTls,
                incoming: DetectedServerRow(
                    protocol: "IMAP", hostname: "imap.example.net", port: 1993,
                    security: "STARTTLS", username: "alice@example.net"),
                outgoing: nil, caldavUrl: nil, oauthIssuer: nil, isTrusted: true,
                source: "https://autoconfig.example.net/mail/config-v1.1.xml"),
            calendarAndContacts: false, caldavUrl: nil, carddavUrl: nil, choices: [])
        let prefill = manualPrefill(found, typedEmail: "alice@example.net")
        #expect(prefill.imapHost == "imap.example.net")
        #expect(prefill.smtpHost == "smtp.example.net")
        #expect(prefill.servers.imap.port == "1993")
        #expect(prefill.servers.imap.security == .startTls)
        #expect(prefill.servers.imap.dial(prefill.imapHost) == "imap.example.net:1993")
        #expect(prefill.servers.smtp.port == "1587")
        #expect(prefill.servers.smtp.security == .startTls)
        #expect(prefill.servers.smtp.dial(prefill.smtpHost) == "smtp.example.net:1587")
    }

    @Test func aCalendarAndContactsCardConnectsWithAPasswordAndTakesARefusedCertificate() {
        // No mail server was found, so the account is a standards one used for its calendar and
        // contacts, whose stored config carries a certificate exception like an IMAP one's.
        var form = DetectedConnectForm(
            recommendation: .manual(reason: .nothingFound), calendarAndContacts: true)
        #expect(!form.canConnect)
        form.password = "hunter2"
        #expect(form.canConnect)
        form.rejectedCertificate = RejectedCertificate(
            serverName: "dav.example.org", sha256: "AA:BB", subjectCommonName: nil,
            subjectOrganisation: nil, issuerCommonName: nil, issuerOrganisation: nil,
            notBefore: nil, notAfter: nil)
        #expect(form.refusedCertificate != nil)
        #expect(!form.canConnect)
        form.certificateAccepted = true
        #expect(form.canConnect)
        #expect(form.acceptedCertificate == form.rejectedCertificate)
    }

    // What the setup card asks for once the server has answered. Three states rather than a flag,
    // and the middle one is the reason: a provider whose sign-in is closed to this application is
    // not the same as one that offers none.

    @Test func nothingIsAskedForWhileTheServerIsStillBeingAsked() {
        // A credential field that appears and is then taken away reads as the app changing its
        // mind, and the answer decides whether it belongs there at all.
        let state = ImapAuthState.checking
        #expect(!state.showsPassword)
        #expect(!state.offersSignIn)
    }

    @Test func aProviderOfferingSignInKeepsThePasswordRouteWhereItWorks() {
        let state = ImapAuthState(
            .signIn(issuer: "https://login.example.com", providerLabel: nil, passwordAlsoWorks: true)
        )
        #expect(state.offersSignIn)
        #expect(state.showsPassword)
    }

    @Test func aServerThatRefusesPasswordsIsNotOfferedAPasswordField() {
        // Microsoft 365's shape: OAuth only. That field would be a dead end nobody finds until
        // they have typed one into it.
        let state = ImapAuthState(
            .signIn(issuer: "https://login.example.com", providerLabel: nil, passwordAlsoWorks: false)
        )
        #expect(state.offersSignIn)
        #expect(!state.showsPassword)
    }

    @Test func besideASignInThePasswordFieldWaitsUntilItIsAskedFor() {
        // A field on screen reads as "type your password here", whatever the button under it
        // says, so beside a sign-in it stays behind "Use a password instead" (rule 2).
        let state = ImapAuthState(
            .signIn(issuer: "https://login.example.com", providerLabel: nil, passwordAlsoWorks: true)
        )
        #expect(!state.showsPasswordField(chosen: false))
        #expect(state.offersPasswordInstead(chosen: false))
        #expect(state.showsPasswordField(chosen: true))
        #expect(!state.offersPasswordInstead(chosen: true))
    }

    @Test func noPasswordRouteIsOfferedWhereTheServerRefusesOne() {
        let state = ImapAuthState(
            .signIn(issuer: "https://login.example.com", providerLabel: nil, passwordAlsoWorks: false)
        )
        #expect(!state.offersPasswordInstead(chosen: false))
        #expect(!state.showsPasswordField(chosen: true))
    }

    @Test func withoutASignInThePasswordFieldNeedsNoAsking() {
        for state in [ImapAuthState.password, .registrationNeeded(passwordAlsoWorks: true), .failed] {
            #expect(state.showsPasswordField(chosen: false))
            #expect(!state.offersPasswordInstead(chosen: false))
        }
        #expect(!ImapAuthState.checking.showsPasswordField(chosen: true))
    }

    @Test func aClosedSignInStillLeadsToThePasswordField() {
        // The explanation is what differs from `.password`; the route offered is the same one.
        let state = ImapAuthState(.registrationNeeded(passwordAlsoWorks: true))
        #expect(!state.offersSignIn)
        #expect(state.showsPassword)
    }

    @Test func aClosedSignInThatRefusesPasswordsDrawsNoField() {
        // Nothing can add this account here, so a field would be a dead end the person finds
        // only after typing into it (docs/mail-oauth.md rule 3).
        let state = ImapAuthState(.registrationNeeded(passwordAlsoWorks: false))
        #expect(!state.offersSignIn)
        #expect(!state.showsPasswordField(chosen: true))
    }

    @Test func aFailedSignInBringsThePasswordFieldBack() {
        // It is the route left, so it must be there, and the line beside it says why.
        #expect(ImapAuthState.failed.showsPassword)
        #expect(!ImapAuthState.failed.offersSignIn)
    }

    // What the manual pane asks the server about. Its answer depends on every field the probe
    // reads, so a change to any of them must ask again, and only those.

    private func typed(
        _ servers: ManualServerPair, smtpHost: String? = nil, caldavURL: String? = nil
    ) -> ImapLoginRequest {
        imapLoginRequest(
            email: "alice@example.com", imapHost: servers.imap.dial("imap.example.com"),
            smtpHost: smtpHost, caldavURL: caldavURL, imapSecurity: servers.imap.security,
            smtpSecurity: servers.smtp.security, oauthIssuer: nil
        )
    }

    @Test func aChangedPortAsksTheServerAgain() {
        // Otherwise the answer on screen is about a listener the account will never dial.
        var servers = ManualServerPair()
        let before = ImapAuthQuestion(typed(servers))
        servers.imap.typePort("12993")
        #expect(ImapAuthQuestion(typed(servers)) != before)
    }

    @Test func aChangedSecurityAsksTheServerAgain() {
        var servers = ManualServerPair()
        let before = ImapAuthQuestion(typed(servers))
        servers.imap.choose(.startTls)
        #expect(ImapAuthQuestion(typed(servers)) != before)
    }

    @Test func theOutgoingServerAndCalendarAreNotPartOfTheQuestion() {
        // The probe reads neither, so typing them must not send another one.
        let servers = ManualServerPair()
        #expect(
            ImapAuthQuestion(typed(servers, smtpHost: "smtp.example.com", caldavURL: "https://dav.example.com"))
                == ImapAuthQuestion(typed(servers))
        )
    }
}
