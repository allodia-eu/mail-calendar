//! The stored config an account's sign-in is switched, or repeated, from, and the code exchange
//! every sign-in at a provider ends in.

use mailcal_account::{AccountConfig, JmapAccountConfig, Secret, SignInCredential};
use mailcal_oauth::{OAuthClient, TokenSet};

use super::AccountRegistry;
use crate::{ConnectedAccount, MailcalError};

/// The config of an account whose sign-in Settings can switch: a standards account or a JMAP
/// one. Microsoft and Google sign in only through their own consent.
pub(crate) enum SignInConfig {
    Imap(Box<AccountConfig>),
    Jmap(Box<JmapAccountConfig>),
}

impl AccountRegistry {
    /// Checks the redirect a sign-in came back with and exchanges its code: the refresh token, and
    /// everything the server answered. `route` starts the log lines.
    ///
    /// Every mail, calendar and meeting account's sign-in goes through here, and what it was issued
    /// is kept for [`credential_of`](Self::credential_of). The config a route makes of it holds the
    /// refresh token alone and may pass through the host, so the access token cannot travel in it.
    ///
    /// # Errors
    ///
    /// Returns [`MailcalError::StaleSignIn`] for another sign-in's redirect, and
    /// [`MailcalError::Connect`] when the person cancelled, the exchange failed, or the server
    /// issued no refresh token: the account would stop within the hour.
    pub(crate) async fn exchange_code(
        &self,
        route: &'static str,
        client: &OAuthClient,
        callback_url: &str,
        (state, verifier): (&str, &str),
    ) -> Result<(Secret, TokenSet), MailcalError> {
        let now = time::OffsetDateTime::now_utc();
        let tokens = client
            .complete(callback_url, state, verifier, now)
            .await
            .map_err(|err| {
                // The server's own machine-readable reason: `invalid_grant` is a stale or replayed
                // code, `invalid_target` a missing or wrong resource.
                log::warn!("{route}: token exchange FAILED; {err}");
                crate::error::exchange_error(&err)
            })?;
        let (Some(refresh_token), Some(credential)) =
            (&tokens.refresh_token, SignInCredential::issued(&tokens))
        else {
            log::warn!(
                "{route}: exchange succeeded but the server issued NO refresh token; granted \
                 scope(s): [{}]",
                tokens.scope,
            );
            return Err(MailcalError::Connect(
                "the server issued no refresh token (offline access was requested)".to_owned(),
            ));
        };
        log::info!(
            "{route}: sign-in complete; access token valid until {}, granted scope(s): [{}]",
            tokens.expires_at,
            tokens.scope,
        );
        let refresh_token = Secret::new(refresh_token.expose().to_owned());
        let mut issued = self.issued.lock().expect("issued sign-ins mutex poisoned");
        // Some providers give the same refresh token again.
        issued.retain(|(token, _)| token.expose() != refresh_token.expose());
        issued.push((refresh_token.clone(), credential));
        drop(issued);
        Ok((refresh_token, tokens))
    }

    /// The credential an account given `refresh_token` signs in with: the one that token's sign-in
    /// was [issued](Self::exchange_code), once, and otherwise one that has yet to mint anything.
    pub(crate) fn credential_of(&self, refresh_token: &Secret) -> SignInCredential {
        let mut issued = self.issued.lock().expect("issued sign-ins mutex poisoned");
        issued
            .iter()
            .position(|(token, _)| token.expose() == refresh_token.expose())
            .map_or_else(
                || SignInCredential::stored(refresh_token.expose().to_owned()),
                |at| issued.swap_remove(at).1,
            )
    }

    /// `id`'s config, cloned out from under the lock, when its sign-in is one Settings can
    /// switch; `None` for an unknown account and for Microsoft and Google.
    pub(crate) fn sign_in_config(&self, id: &str) -> Option<SignInConfig> {
        match self.entries().get(id)? {
            ConnectedAccount::Imap { config, .. } => {
                Some(SignInConfig::Imap(Box::new(config.clone())))
            }
            ConnectedAccount::Jmap { config, .. } => {
                Some(SignInConfig::Jmap(Box::new(config.clone())))
            }
            ConnectedAccount::Microsoft { .. } | ConnectedAccount::Google { .. } => None,
        }
    }

    /// Records the autoconfig issuer the sign-in options found for `id`, or that there is none.
    pub(crate) fn remember_sign_in_issuer(&self, id: &str, issuer: Option<String>) {
        self.sign_in_issuers
            .lock()
            .expect("sign-in issuers mutex poisoned")
            .insert(id.to_owned(), issuer);
    }

    /// The autoconfig issuer recorded for `id`: `None` when nothing has looked yet, and
    /// `Some(None)` when it looked and found none.
    pub(crate) fn sign_in_issuer(&self, id: &str) -> Option<Option<String>> {
        self.sign_in_issuers
            .lock()
            .expect("sign-in issuers mutex poisoned")
            .get(id)
            .cloned()
    }

    /// Forgets what was asked about `id`'s servers, for an account registered again or removed:
    /// its calendar users and its sign-in issuer.
    pub(super) fn forget_answers(&self, id: &str) {
        self.forget_calendar_users(id);
        self.sign_in_issuers
            .lock()
            .expect("sign-in issuers mutex poisoned")
            .remove(id);
    }
}
