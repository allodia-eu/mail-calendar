//! Minting an access token: the single-flight refresh, and the remembered failure every caller
//! queued behind it takes instead of asking again.

use mailcal_oauth::{GrantedScopes, TokenRequestReach};
use time::{Duration, OffsetDateTime};

use super::{
    GraphTokenSource, REFRESH_SKEW,
    failure::{FailureKind, MAYBE_PROCESSED_COOLDOWN, NOT_SENT_COOLDOWN, RefreshFailure},
    sink::RefusedGrant,
};
use crate::AccountError;

impl GraphTokenSource {
    /// The cached access token, when it is still comfortably valid at `now`. Never holds the
    /// lock across an `await`.
    fn cached(&self, now: OffsetDateTime) -> Option<String> {
        let state = self
            .credential
            .state()
            .lock()
            .expect("token state mutex poisoned");
        (!state.access_token.is_empty() && now + REFRESH_SKEW < state.expires_at)
            .then(|| state.access_token.clone())
    }

    /// The remembered outcome of a recent failed refresh, when it is still inside its
    /// cool-down: `(reach, message, seconds still to wait)`.
    ///
    /// This is the counterpart of [`GraphTokenSource::cached`] for the failure path, and the
    /// reason it exists is that it was missing. Serializing the refresh made concurrent
    /// callers share a *success*; on a failure each waiter in turn acquired the lock, found
    /// no cached token, and posted its own refresh presenting the **same** refresh token. One
    /// failure therefore became one request per waiting provider, and if the first request
    /// did reach the server, every one after it was a replay of a spent token, which is what
    /// a ratcheting server revokes the grant over.
    pub(super) fn recent_failure(
        &self,
        now: OffsetDateTime,
    ) -> Option<(FailureKind, String, Duration)> {
        let state = self
            .credential
            .state()
            .lock()
            .expect("token state mutex poisoned");
        let failure = state.last_failure.as_ref()?;
        let until = failure.at + failure.kind.cooldown();
        (failure.at <= now && now < until)
            .then(|| (failure.kind, failure.message.clone(), until - now))
    }

    /// Remembers a failed refresh so the callers behind it take this outcome rather than
    /// re-presenting the same refresh token.
    fn note_failure(&self, at: OffsetDateTime, kind: FailureKind, message: String) {
        let mut state = self
            .credential
            .state()
            .lock()
            .expect("token state mutex poisoned");
        state.last_failure = Some(RefreshFailure { at, kind, message });
    }

    /// Test-only: how the last refresh failed, and how long it suppresses further attempts.
    #[cfg(test)]
    pub(super) fn last_failure(&self) -> Option<(FailureKind, i64)> {
        let state = self
            .credential
            .state()
            .lock()
            .expect("token state mutex poisoned");
        state
            .last_failure
            .as_ref()
            .map(|failure| (failure.kind, failure.kind.cooldown().whole_seconds()))
    }

    /// Test-only: backdates the remembered failure, so a cool-down can be driven past its
    /// end without a test sleeping through it.
    #[cfg(test)]
    pub(super) fn backdate_failure(&self, by: Duration) {
        let mut state = self
            .credential
            .state()
            .lock()
            .expect("token state mutex poisoned");
        if let Some(failure) = state.last_failure.as_mut() {
            failure.at -= by;
        }
    }

    /// Returns a valid access token, refreshing (and caching) it when the current one is
    /// missing or within `REFRESH_SKEW` of expiry. A refresh that rotates the refresh
    /// token updates the cache and notifies the [`TokenSink`](super::TokenSink).
    ///
    /// **Exactly one refresh runs at a time per account**, and every other caller waits for it
    /// and takes its result; its *failure* as readily as its success. That is not an
    /// optimisation: see the `refreshing` field: a second refresh with the same refresh token
    /// is a *replay*, and a ratcheting authorization server answers it by revoking the grant.
    /// Sharing only the success is not enough, because a failure leaves nothing cached and each
    /// waiter would go on to present that same token itself.
    ///
    /// # Errors
    ///
    /// Returns [`AccountError::SigninRejected`] if the refresh token was refused and the host asks
    /// the person to sign in again ([`TokenSink::sign_in_refused`]), or [`AccountError::Graph`]
    /// when it was refused and they are not asked, or not renewed for any other reason.
    ///
    /// [`TokenSink::sign_in_refused`]: super::TokenSink::sign_in_refused
    pub async fn access_token(&self) -> Result<String, AccountError> {
        // Fast path: a cached token still comfortably valid, taken without serializing.
        if let Some(token) = self.cached(OffsetDateTime::now_utc()) {
            return Ok(token);
        }
        // Only one refresh at a time. Whoever waited here may find the winner already cached a
        // fresh token, in which case there is nothing left to do; re-check *after* acquiring,
        // or every waiter would go on to post the replay this lock exists to prevent.
        let _refreshing = self.credential.refreshing().lock().await;
        let now = OffsetDateTime::now_utc();
        if let Some(token) = self.cached(now) {
            log::debug!("graph: another caller refreshed while we waited; using its token");
            return Ok(token);
        }
        // …and if the refresh we queued behind *failed*, take its failure. Posting our own
        // would present the same refresh token again, which is a replay whenever that request
        // reached the server. See `Self::recent_failure`.
        if let Some((kind, message, remaining)) = self.recent_failure(now) {
            log::debug!(
                "oauth: {} [{}]: a recent refresh already failed {}, so this caller takes that \
                 outcome instead of re-presenting the same refresh token; the next attempt is in \
                 {}s: {message}",
                self.provider,
                crate::account_log_handle(self.account.as_str()),
                kind.describe(),
                remaining.whole_seconds(),
            );
            if let FailureKind::Refused(_) = kind {
                self.try_again_after(remaining);
            }
            return Err(kind.error(&message));
        }
        let (refresh_token, had_token, attempts) = {
            let mut state = self
                .credential
                .state()
                .lock()
                .expect("token state mutex poisoned");
            state.attempts += 1;
            (
                state.refresh_token.clone(),
                !state.access_token.is_empty(),
                state.attempts,
            )
        };
        // INFO, not DEBUG. Token refresh is the single most consequential thing this app does
        // that a user can neither see nor trigger, and it was invisible in a support log at the
        // shipping level: a production account died of a refresh defect and the whole log
        // contained no line about a refresh ever happening. Every field here is a fact about the
        // protocol, never an address or a token, so it is safe under docs/logging.md.
        let provider = self.provider;
        // Which account this is. Several accounts refresh concurrently on a real device, so
        // without a handle these lines interleave into an unreadable stream; three identical
        // rotation lines read the same whether that was three accounts once or one account three
        // times, and those are a healthy launch and a refresh loop. Never the account id: see
        // `crate::log_handle`.
        let account_handle = crate::account_log_handle(self.account.as_str());
        // The third arm is not cosmetic. A *failed* refresh leaves `access_token` empty, so
        // every later attempt used to report "first use in this process", which reads as a
        // fresh, healthy launch. On a real log that turned one account retrying into what
        // looked like several token sources for one account, and sent an investigation after a
        // duplicate-source bug that does not exist.
        log::info!(
            "oauth: {provider} [{account_handle}]: refreshing the access token ({})",
            if had_token {
                "the cached one is within the expiry skew".to_owned()
            } else if attempts == 1 {
                "none cached; first use in this process".to_owned()
            } else {
                format!(
                    "still none cached; {} earlier attempt(s) in this process failed",
                    attempts - 1
                )
            },
        );
        let started = std::time::Instant::now();
        let tokens = match self.oauth.refresh(&refresh_token, now).await {
            Ok(tokens) => tokens,
            // The one answer that is about the grant itself, and still no proof that it is over:
            // the host counts these and says whether the person is asked. Everything else,
            // a refused scope included, is a refresh that did not work this time.
            Err(err) if err.refuses_the_grant() => {
                let refused = match self.sink.as_ref() {
                    Some(sink) => sink.sign_in_refused(&self.account, self.sign_in()).await,
                    None => RefusedGrant::NOW,
                };
                log::warn!(
                    "oauth: {provider} [{account_handle}]: the server REFUSED the stored refresh \
                     token after {}ms; {}, and the next try is in {}m: {err}",
                    started.elapsed().as_millis(),
                    if refused.ask {
                        "the account has to be signed in to again"
                    } else {
                        "the account waits, since a refusal can pass"
                    },
                    refused.next_try.whole_minutes(),
                );
                // Remembered like any other failure: every provider on the account is queued
                // behind this one.
                let kind = FailureKind::Refused(refused);
                self.note_failure(now, kind, err.to_string());
                self.try_again_after(refused.next_try);
                return Err(kind.error(&err.to_string()));
            }
            Err(err) => {
                // Two very different failures used to share this arm and this sentence. The
                // question that separates them is whether the server could have *processed*
                // the request; because if it did, it consumed the refresh token we presented
                // and the replacement was in the answer we never got. Re-presenting the old
                // one is then a replay, and a ratcheting server revokes the grant over it.
                let reach = err.reach();
                match reach {
                    TokenRequestReach::NotSent => log::warn!(
                        "oauth: {provider} [{account_handle}]: the token refresh could not leave this \
                         device after {}ms, so no server saw the refresh token and it is still \
                         good, not retrying for {}s: {err}",
                        started.elapsed().as_millis(),
                        NOT_SENT_COOLDOWN.whole_seconds(),
                    ),
                    // The line support should read first after a mysteriously dead account.
                    TokenRequestReach::MaybeProcessed => log::warn!(
                        "oauth: {provider} [{account_handle}]: the token refresh MAY have reached the \
                         server after {}ms; if it did, the refresh token we presented is spent \
                         and its replacement was lost with the response. Holding off {}s rather \
                         than re-presenting it, because a replay is what revokes a grant: {err}",
                        started.elapsed().as_millis(),
                        MAYBE_PROCESSED_COOLDOWN.whole_seconds(),
                    ),
                }
                self.note_failure(now, FailureKind::Unanswered(reach), err.to_string());
                // The server said it takes the token later, so it is offered it later.
                if err.is_temporary() {
                    self.try_again_after(MAYBE_PROCESSED_COOLDOWN);
                }
                return Err(AccountError::Graph(format!("token refresh: {err}")));
            }
        };
        let access = tokens.access_token.expose().to_owned();
        let rotated = tokens
            .refresh_token
            .as_ref()
            .map(|secret| secret.expose().to_owned());
        {
            let mut state = self
                .credential
                .state()
                .lock()
                .expect("token state mutex poisoned");
            state.access_token.clone_from(&access);
            state.expires_at = tokens.expires_at;
            state.last_failure = None;
            if let Some(new_refresh) = &rotated {
                state.refresh_token.clone_from(new_refresh);
            }
        }
        // Persist a rotated refresh token so the next launch uses the current one. Reported
        // even with no sink wired, because "the server rotated and nobody stored it" is the
        // single most consequential thing that can happen here and it used to be silent: the
        // account works for the rest of the session on the token just minted, then fails at the
        // next launch with a `invalid_grant` that names nothing.
        log::info!(
            "oauth: {provider} [{account_handle}]: refreshed in {}ms; the access token is valid for {} \
             more minute(s), and the server {}",
            started.elapsed().as_millis(),
            (tokens.expires_at - OffsetDateTime::now_utc()).whole_minutes(),
            if rotated.is_some() {
                "ROTATED the refresh token"
            } else {
                "kept the same refresh token"
            },
        );
        match (self.sink.as_ref(), rotated.as_ref()) {
            (Some(sink), Some(new_refresh)) => {
                log::info!(
                    "oauth: [{account_handle}] the server rotated this account's refresh token; \
                     handing it to the host to re-persist",
                );
                sink.refresh_token_rotated(&self.account, self.sign_in(), new_refresh)
                    .await;
            }
            (None, Some(_)) => log::warn!(
                "oauth: [{account_handle}] the server rotated this account's refresh token but NO token \
                 sink is wired, so the new token is held in memory only: this account will fail \
                 to authenticate after the next restart",
            ),
            (_, None) => {}
        }
        if let (Some(sink), Some(granted)) = (
            self.sink.as_ref(),
            GrantedScopes::from_refresh(&tokens.scope),
        ) {
            sink.scopes_granted(&self.account, self.sign_in(), &granted)
                .await;
        }
        self.tell_renewed().await;
        Ok(access)
    }
}
