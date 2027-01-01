// The browser this host opens for a sign-in the core holds (docs/waiting.md,
// docs/provider-oauth.md rule 13): the platform's auth session, which reuses the person's own
// browser sign-ins, or for a sign-in that returns to a loopback port (Google on the Mac, Zoom
// everywhere) the default browser on the Mac and the auth session on iOS and iPadOS, with the
// port taking the redirect. It reports once how the browser ended, unless the core no longer
// holds the attempt and this host closed it.

#if os(macOS)
import AppKit
#else
import UIKit
#endif
import AuthenticationServices
import Foundation
import MailcalBindings

@MainActor
final class SignInBrowser: NSObject, ASWebAuthenticationPresentationContextProviding {
    /// The core's attempt this browser is for.
    let attempt: UInt64
    /// It was opened. Each attempt opens one browser, whatever becomes of it.
    private(set) var opened = false
    private var session: ASWebAuthenticationSession?
    private var ended: (@MainActor (SignInBrowserEnd) -> Void)?
    /// It reported how it ended, or was closed: nothing more is said.
    private var done = false
    /// The loopback bound for the sign-in before it was asked for, and its address.
    private let loopback: (redirect: String, flow: LoopbackFlow)?

    init(attempt: UInt64, loopback: (redirect: String, flow: LoopbackFlow)? = nil) {
        self.attempt = attempt
        self.loopback = loopback
    }

    /// Opens `url`, waiting for a return to `redirect`; `ended` hears how the browser ended.
    func open(
        url: String, redirect: String?, ended: @escaping @MainActor (SignInBrowserEnd) -> Void
    ) {
        opened = true
        self.ended = ended
        guard let parsed = URL(string: url),
              let listener = AccountSignInRules.listener(
                  redirect: redirect, loopback: loopback?.redirect)
        else {
            logBrowserSignIn("account", "nothing here can wait for this sign-in's browser")
            finish(.notOpened)
            return
        }
        switch listener {
        case let .session(scheme): present(parsed, scheme: scheme, returns: true)
        // Nothing returns to the app's own scheme: only the person closes the session.
        case .server: present(parsed, scheme: Brand.appID, returns: false)
        case .loopback: openLoopback(parsed)
        }
    }

    /// The core no longer waits on this browser: it closes, saying nothing.
    func close() {
        guard !done else { return }
        done = true
        logBrowserSignIn("account", "the sign-in no longer waits on the browser; closing it")
        session?.cancel()
        session = nil
        loopback?.flow.cancel()
    }

    private func finish(_ end: SignInBrowserEnd) {
        guard !done else { return }
        done = true
        // A session showing a loopback sign-in's page closes once the port has the redirect, and
        // the port stops waiting once the session has closed. Either reports to `done`, so neither
        // says anything more.
        if let loopback {
            session?.cancel()
            loopback.flow.cancel()
        }
        session = nil
        ended?(end)
    }

    private func present(_ url: URL, scheme: String, returns: Bool) {
        let session = ASWebAuthenticationSession(
            url: url, callback: .customScheme(scheme)
        ) { @Sendable callbackURL, error in
            let closedByPerson = (error as? ASWebAuthenticationSessionError)?.code == .canceledLogin
            let callback = callbackURL?.absoluteString
            Task { @MainActor in
                self.sessionEnded(
                    callback: callback, closedByPerson: closedByPerson, returns: returns)
            }
        }
        session.presentationContextProvider = self
        // Not ephemeral: the browser's own sign-in with the provider is what spares the password.
        session.prefersEphemeralWebBrowserSession = false
        self.session = session
        logBrowserSignIn("account", "opening the browser")
        guard session.start() else {
            logBrowserSignIn("account", "the browser did not open")
            finish(.notOpened)
            return
        }
    }

    private func sessionEnded(callback: String?, closedByPerson: Bool, returns: Bool) {
        // A session this host closed still reports its end; it is not the person's.
        guard !done else { return }
        if let callback, returns {
            logBrowserSignIn("account", "the browser came back with the redirect")
            finish(.redirected(callbackUrl: callback))
        } else if closedByPerson || callback != nil {
            logBrowserSignIn("account", "the browser was closed")
            finish(.closed)
        } else {
            logBrowserSignIn("account", "the browser could not be shown")
            finish(.notOpened)
        }
    }

    /// Opens `url` for a sign-in whose redirect the loopback port takes: in the default browser
    /// on the Mac, and on iOS and iPadOS in the auth session, where the app stays in the
    /// foreground under the sheet so the port can answer. Nothing returns to the session's scheme,
    /// so only the person or the port's redirect closes it.
    private func openLoopback(_ url: URL) {
        guard let flow = loopback?.flow else {
            finish(.notOpened)
            return
        }
        Task { [weak self] in
            do {
                #if os(macOS)
                let callback = try await flow.authorize(authorizationURL: url.absoluteString)
                #else
                let callback = try await flow.awaitRedirect {
                    self?.present(url, scheme: Brand.appID, returns: false)
                }
                #endif
                self?.finish(.redirected(callbackUrl: callback))
            } catch GoogleSignInError.cancelled {
                self?.finish(.closed)
            } catch {
                self?.finish(.notOpened)
            }
        }
    }

    func presentationAnchor(for _: ASWebAuthenticationSession) -> ASPresentationAnchor {
        #if os(macOS)
        return NSApp.keyWindow ?? NSApp.windows.first ?? ASPresentationAnchor()
        #else
        let keyWindow = UIApplication.shared.connectedScenes
            .compactMap { $0 as? UIWindowScene }
            .flatMap(\.windows)
            .first { $0.isKeyWindow }
        return keyWindow ?? ASPresentationAnchor()
        #endif
    }
}
