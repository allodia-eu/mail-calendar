// Signing in to Microsoft 365 through the browser.

import MailcalBindings

extension MailboxModel {
    /// Runs the Microsoft 365 sign-in: asks the core for the authorization URL, opens it in
    /// the browser (ASWebAuthenticationSession, reusing the browser's Microsoft session),
    /// then completes the flow (token exchange + connect) and stores the returned config in
    /// the Keychain. A cancel or failure surfaces as `setupError` and keeps the form up.
    /// `uses` is what the person chose; the sign-in asks Microsoft for those alone
    /// (`docs/accounts.md` rule 10), and `nil` asks for everything.
    func signInWithMicrosoft(loginHint: String? = nil, uses: [AccountCapability]? = nil) {
        guard let app else {
            setupError = L10n.app_unavailable()
            return
        }
        setupExistingAccount = nil
        do {
            let start = try beginMicrosoftLogin(
                tenant: MicrosoftOAuthConfig.tenant,
                redirectUri: MicrosoftOAuthConfig.redirectURI,
                // The address the user is connecting (from autodetection), so Microsoft targets
                // that account instead of a different signed-in one; nil ⇒ the account picker.
                loginHint: loginHint.flatMap { $0.isEmpty ? nil : $0 },
                capabilities: uses
            )
            let signIn = MicrosoftSignIn()
            microsoftSignIn = signIn
            self.microsoftSigningIn = true
            Task { @MainActor in
                defer {
                    self.microsoftSignIn = nil
                    self.microsoftSigningIn = false
                }
                do {
                    // ASWebAuthenticationSession must start on the main actor.
                    let callbackURL = try await signIn.authorize(
                        authorizationURL: start.authorizationUrl)
                    // The token exchange + folder connect + first mailbox sync are blocking
                    // and can take a while (Graph isn't date-windowed yet), so run them OFF
                    // the main thread, otherwise the whole UI freezes ("not responding")
                    // for the duration. Hop back to the main actor for the UI + Keychain.
                    let added = try await Task.detached(priority: .userInitiated) {
                        try app.completeMicrosoftLogin(
                            pending: start.pending, callbackUrl: callbackURL)
                    }.value
                    self.accountWasAdded(added)
                } catch MicrosoftSignInError.cancelled {
                    // The user dismissed the browser, not an error; the defer resets the spinner.
                } catch {
                    self.setupError = coreMessage(error)
                }
            }
        } catch {
            setupError = coreMessage(error)
        }
    }
}
