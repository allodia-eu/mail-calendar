// Google (Gmail + Google Calendar) OAuth sign-in for the shared Apple client, the sibling of
// MicrosoftOAuth.swift. The Rust core owns the OAuth state machine (PKCE, token exchange,
// refresh), the client registration (injected at build time) and the token lifecycle; this host
// owns only the browser half, opening the authorization URL and capturing the redirect. The two
// Apple platforms use **different Google client types**, per Google's guidance: iOS/iPadOS an
// **iOS** client whose reversed-client-id custom scheme is captured by
// `ASWebAuthenticationSession` (`GoogleSignIn`); macOS a **Desktop** client whose
// `http://127.0.0.1:<port>/` loopback redirect is captured by a one-shot `NWListener`
// (`LoopbackFlow`, the sibling of Windows' `GoogleLoopback`), because Google deprecated the
// loopback redirect for the iOS client type and a desktop app cannot use the iOS custom-scheme
// flow. Both hand the captured callback URL straight back to the core (`completeGoogleLogin`).
// Google grants Gmail + Calendar scopes together at connect, so there is no separate
// calendar-reauth case (unlike Microsoft's reconnect-for-calendar).

#if os(macOS)
import AppKit
#else
import AuthenticationServices
import UIKit
#endif
import Foundation
import MailcalBindings

/// A failure in the browser half of the flow.
enum GoogleSignInError: LocalizedError {
    case badURL
    case cancelled
    case couldNotStart

    var errorDescription: String? {
        switch self {
        case .badURL: return "The Google sign-in URL was invalid."
        case .cancelled: return "Google sign-in was cancelled."
        case .couldNotStart: return "Could not start Google sign-in."
        }
    }
}

/// The host's browser half of a Google sign-in, abstracted over the two platform flows so the model
/// drives both identically: ask for the redirect URI, hand it to the core's `begin_google_login`,
/// open the returned authorization URL, and await the callback URL. iOS/iPadOS implement this with
/// `ASWebAuthenticationSession` (`GoogleSignIn`); macOS with a loopback listener
/// (`LoopbackFlow`).
@MainActor
protocol GoogleBrowserFlow: AnyObject {
    /// The redirect URI to pass to `begin_google_login`. iOS returns the static custom scheme;
    /// macOS starts its loopback listener and returns `http://127.0.0.1:<port>/`.
    func redirectURI() async throws -> String

    /// Opens `authorizationURL` in the browser and returns the full callback URL it is redirected
    /// to (carrying the `code` + `state` query). Throws `GoogleSignInError.cancelled` on user
    /// dismissal.
    func authorize(authorizationURL: String) async throws -> String
}

/// The platform's browser-half implementation: `ASWebAuthenticationSession` on iOS/iPadOS, a
/// loopback listener on macOS.
@MainActor
func makeGoogleBrowserFlow() -> GoogleBrowserFlow {
    #if os(macOS)
    LoopbackFlow(route: "google")
    #else
    GoogleSignIn()
    #endif
}

#if !os(macOS)
/// iOS/iPadOS: drives one `ASWebAuthenticationSession` sign-in, opens the authorization URL in the
/// system browser and resolves with the redirect callback URL the browser returns to our custom
/// scheme. Retained by the model for the flow's duration.
@MainActor
final class GoogleSignIn: NSObject, GoogleBrowserFlow, ASWebAuthenticationPresentationContextProviding {
    private var session: ASWebAuthenticationSession?

    /// The redirect this build's Google **iOS** client is registered for: the client id with its
    /// dotted components reversed, plus an arbitrary-but-required path, derived by the core from
    /// the injected client id so the two cannot drift. `nil` when the build carries no Google
    /// registration, the setup wizard then never offers the route, so reaching here would be a
    /// wiring bug rather than something a user can do.
    private static var registeredRedirectURI: String? { oauthRoutes().googleRedirectUri }

    /// The scheme part of the redirect (everything before `:/`), which
    /// ASWebAuthenticationSession watches for to know the flow is done.
    private static var callbackScheme: String? {
        registeredRedirectURI.map { String($0.prefix { $0 != ":" }) }
    }

    /// The iOS custom-scheme redirect is fixed config, no async work needed.
    func redirectURI() async throws -> String {
        guard let uri = Self.registeredRedirectURI else { throw GoogleSignInError.couldNotStart }
        return uri
    }

    /// Opens `authorizationURL` and awaits the redirect, returning the full callback URL.
    /// Throws on user cancel or a session error.
    func authorize(authorizationURL: String) async throws -> String {
        guard let url = URL(string: authorizationURL) else {
            throw GoogleSignInError.badURL
        }
        guard let scheme = Self.callbackScheme else {
            throw GoogleSignInError.couldNotStart
        }
        return try await withCheckedThrowingContinuation { continuation in
            let session = ASWebAuthenticationSession(
                url: url,
                callback: .customScheme(scheme)
            ) { @Sendable callbackURL, error in
                if let callbackURL {
                    logBrowserSignIn("google", "the browser came back with the redirect")
                    continuation.resume(returning: callbackURL.absoluteString)
                } else {
                    // A user dismissing the browser surfaces as `.canceledLogin`; normalise it
                    // to our `.cancelled` so the model can quietly reset without showing an error.
                    let cancelled = (error as? ASWebAuthenticationSessionError)?.code == .canceledLogin
                    let ending: Error = error ?? GoogleSignInError.cancelled
                    logBrowserSignIn(
                        "google",
                        cancelled
                            ? "the browser was closed before the redirect"
                            : "the browser ended without a redirect (\(ending))")
                    continuation.resume(
                        throwing: cancelled ? GoogleSignInError.cancelled : ending)
                }
            }
            session.presentationContextProvider = self
            // NOT ephemeral: we want the browser's existing Google session, so a signed-in user
            // skips re-entering their password (the whole UX win).
            session.prefersEphemeralWebBrowserSession = false
            self.session = session
            logBrowserSignIn("google", "opening the browser")
            if !session.start() {
                logBrowserSignIn("google", "the browser did not open")
                continuation.resume(throwing: GoogleSignInError.couldNotStart)
            }
        }
    }

    func presentationAnchor(for _: ASWebAuthenticationSession) -> ASPresentationAnchor {
        let keyWindow = UIApplication.shared.connectedScenes
            .compactMap { $0 as? UIWindowScene }
            .flatMap(\.windows)
            .first { $0.isKeyWindow }
        return keyWindow ?? ASPresentationAnchor()
    }
}
#endif

#if os(macOS)
/// macOS: Google's Desktop client returns to a loopback port (`LoopbackFlow`), opened in the
/// person's default browser, which reuses their signed-in Google session.
extension LoopbackFlow: GoogleBrowserFlow {
    /// Opens the authorization URL in the default browser and awaits the loopback redirect.
    func authorize(authorizationURL: String) async throws -> String {
        guard let url = URL(string: authorizationURL) else { throw GoogleSignInError.badURL }
        return try await awaitRedirect {
            // The user's default browser, reuses their existing Google session (the UX win) and is
            // where Google redirects to our loopback address on success.
            logBrowserSignIn(route, "opening the browser")
            if !NSWorkspace.shared.open(url) {
                logBrowserSignIn(route, "the browser did not open")
                fail(GoogleSignInError.couldNotStart)
            }
        }
    }
}
#endif
