//! Asking the engine for an access token, and what its answer means to a caller.
//!
//! The engine decides when a token is renewed, when the same refresh token is presented again, and
//! when a person would be asked (`docs/provider-oauth.md` rules 5 and 12).

use std::sync::atomic::Ordering;

use engine_oauth::{AccessToken, GrantError};
use engine_provider::Secret;

use super::{GrantStanding, GraphTokenSource};
use crate::AccountError;

impl GraphTokenSource {
    /// An access token to present now. One that works is answered at once, and in the last quarter
    /// of its life the next is fetched behind the caller's back.
    ///
    /// However many callers there are, and however many sources of one sign-in, one request is out
    /// at a time and all take its result.
    ///
    /// # Errors
    ///
    /// Returns [`AccountError::SigninRejected`] if the person is to sign in again: the provider
    /// refused the grant often enough, or refused one that somebody is signing in with now.
    /// [`AccountError::Graph`] for any other reason there is no token, which passes by itself.
    pub async fn access_token(&self) -> Result<String, AccountError> {
        let answer = if self.started.load(Ordering::SeqCst) {
            self.grant.access_token().await
        } else {
            // A launch that finds the person asked already has a renewal to withdraw it with.
            if self.credential.standing() != GrantStanding::Renews {
                self.host.had_none.store(true, Ordering::SeqCst);
            }
            self.grant.access_token_at_start().await
        };
        // A launch without a network has not had its try yet.
        if !matches!(answer, Err(GrantError::Unreachable(_))) {
            self.started.store(true, Ordering::SeqCst);
        }
        self.host.tell().await;
        answer
            .map(|token| exposed(&token))
            .map_err(|err| self.without_a_token(&err))
    }

    /// An access token other than `refused`, which a server has just turned down; `None` when there
    /// is none to be had for it: it is under two minutes old, or the provider gave it again.
    ///
    /// # Errors
    ///
    /// As [`access_token`](Self::access_token).
    pub(super) async fn access_token_replacing(
        &self,
        refused: &Secret,
    ) -> Result<Option<String>, AccountError> {
        let answer = self.grant.access_token_refused(refused).await;
        self.host.tell().await;
        match answer {
            Ok(token) => Ok(Some(exposed(&token)).filter(|token| token != refused.expose())),
            // The server refuses what the grant brings, which is that server's to answer for. With
            // a renewal that did not work in between, it is the provider's.
            Err(GrantError::Waiting { .. }) if !self.credential.record().has_tried_in_vain() => {
                log::info!(
                    "oauth: {} [{}]: a server refused an access token that is almost new; not \
                     renewing it again yet",
                    self.host.provider,
                    crate::account_log_handle(self.account.as_str()),
                );
                Ok(None)
            }
            Err(err) => Err(self.without_a_token(&err)),
        }
    }

    /// Waits for a renewal under way, and until the host has heard of it. For a process or a
    /// runtime about to end, which may wait no longer than it has time for: a request that is cut
    /// off is noted, and made again at the next launch.
    pub async fn finish(&self) {
        if let Err(err) = self.grant.finish().await {
            log::error!(
                "oauth: {} [{}]: the last answer about this account's sign-in could not be stored \
                 ({err})",
                self.host.provider,
                crate::account_log_handle(self.account.as_str()),
            );
        }
        self.host.tell().await;
    }

    /// What `err` means to a caller, and has the sign-in tried again by itself where that helps.
    fn without_a_token(&self, err: &GrantError) -> AccountError {
        let record = self.credential.record();
        let passes = match err {
            // Nothing else is wrong than that a server refuses a new token, or that there is no
            // network: whoever dials again asks again.
            GrantError::Waiting { .. } | GrantError::Unreachable(_) => record.is_waiting(),
            GrantError::SignedOut | GrantError::NotRenewable | GrantError::Record(_) => false,
            _ => true,
        };
        if passes {
            self.host.had_none.store(true, Ordering::SeqCst);
            self.try_again_after(err);
        }
        let message = format!("token refresh: {err}");
        match err {
            GrantError::SignedOut | GrantError::NotRenewable | GrantError::Record(_) => {
                AccountError::SigninRejected(message)
            }
            _ => match self.credential.standing() {
                GrantStanding::Over => AccountError::SigninRejected(message),
                // Whoever is signing in is told now.
                GrantStanding::Waits if !record.is_kept() && record.was_refused() => {
                    AccountError::SigninRejected(message)
                }
                GrantStanding::Waits | GrantStanding::Renews => AccountError::Graph(message),
            },
        }
    }
}

fn exposed(token: &AccessToken) -> String {
    token.secret().expose().to_owned()
}
