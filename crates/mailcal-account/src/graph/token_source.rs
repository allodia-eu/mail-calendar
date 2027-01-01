//! The shared, self-refreshing source of Microsoft Graph access tokens for one account.
//!
//! Graph access tokens live ~1 hour, far shorter than an app session, so every folder
//! provider shares one [`GraphTokenSource`] that mints a fresh access token (refreshing
//! from the stored refresh token when the cached one is stale) on demand, and reports a
//! rotated refresh token to the host via [`TokenSink`] to be re-persisted in the OS keystore.
//!
//! It is the account's [`CredentialSource`](engine_provider::CredentialSource) too: one `Arc` per
//! account, which every adapter of the account asks for the token it presents (`credential`).
//!
//! It used to own the account's **concurrency gate** too, and that was wrong in a way worth
//! remembering: the semaphore was a field here, so two cores for one account meant two
//! ceilings of four against a mailbox that allows four in total. The bound now lives where
//! every request passes: the engine's `RequestGate`, built per account in
//! [`crate::throttle`]. The number is stated by the adapter rather than by this host.

use std::sync::{Arc, Weak, atomic::AtomicBool};

use engine_core::ids::AccountId;
use engine_provider::CredentialSubject;
use mailcal_oauth::OAuthClient;
use time::{Duration, OffsetDateTime};

use crate::{AccountError, MicrosoftConfig};

mod credential;
mod failure;
mod grant_store;
mod refresh;
mod refresh_state;
mod retry;
mod shared;
mod sink;

pub use grant_store::{SignInRecord, SignInStore};
pub use refresh_state::RefreshStates;
pub use shared::{SignInCredential, SignInNumber};
pub use sink::{RefusedGrant, TokenSink};

/// Refresh the access token this long **before** it actually expires, so a token never
/// dies mid-request.
const REFRESH_SKEW: Duration = Duration::minutes(5);

/// How long after a token was minted in place of a refused one the next may be. A server that
/// refuses the replacement too refuses what the grant brings, and each more costs a refresh, which
/// a rotating issuer answers with a new refresh token.
const REPLACE_EVERY: Duration = Duration::minutes(10);

/// A shared, self-refreshing source of Graph access tokens for one account.
pub struct GraphTokenSource {
    oauth: OAuthClient,
    pub(super) account: AccountId,
    /// The account id, as the engine keys what is authenticated.
    subject: CredentialSubject,
    /// The name the account signs in as, which IMAP and SMTP SASL present beside the token.
    username: String,
    /// Which provider family this source serves (`graph` / `google` / `jmap`): the shared
    /// type is provider-neutral, and a refresh log line that cannot say *whose* token it is
    /// answers half the question. Safe to log: it names the protocol and nothing else.
    pub(super) provider: &'static str,
    pub(super) sink: Option<Arc<dyn TokenSink>>,
    /// The sign-in's token state and its refresh single-flight; **shared with every other token
    /// source for this sign-in in this process**, not owned.
    ///
    /// Owning it was the bug. Without the single-flight, every provider that found the access
    /// token stale posted its own refresh with the *same* refresh token; a server that rotates
    /// then sees a **replay**, and one that ratchets; Fastmail answers `invalid_grant;
    /// ratchet or client_id mismatch`; revokes the entire grant. Owning the single-flight
    /// fixed that within one core and left it wide open between two, which a host produces
    /// routinely (see [`shared`]). Sharing the state closes both with the same mechanism.
    credential: SignInCredential,
    /// Whether this source saw the refresh token refused, for good or for now, and has not told
    /// the sink of a renewal since.
    refused: AtomicBool,
    /// Whether a task is trying a refused refresh token again (`retry`), so there is one.
    retrying: AtomicBool,
    /// This source, for that task: it ends with the account's last use of the source.
    me: Weak<Self>,
}

impl core::fmt::Debug for GraphTokenSource {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // Never surface a token, or the account id and sign-in name, which are addresses.
        f.debug_struct("GraphTokenSource")
            .field("account", &crate::account_log_handle(self.account.as_str()))
            .finish_non_exhaustive()
    }
}

impl GraphTokenSource {
    /// Builds a token source for `config`, minting access tokens from its stored refresh
    /// token. `sink` (optional) receives a rotated refresh token for re-persistence.
    /// `credential` is the sign-in's when another source already refreshes it, which this one
    /// then shares; `None` makes one from the config.
    ///
    /// # Errors
    ///
    /// Returns [`AccountError::Graph`] if the OAuth HTTP client cannot be built.
    pub fn new(
        config: &MicrosoftConfig,
        account: AccountId,
        sink: Option<Arc<dyn TokenSink>>,
        credential: Option<SignInCredential>,
    ) -> Result<Arc<Self>, AccountError> {
        let oauth = OAuthClient::new(config.provider_config())
            .map_err(|err| AccountError::Graph(err.to_string()))?;
        Ok(Self::from_parts(
            oauth,
            account,
            &config.email,
            credential
                .unwrap_or_else(|| SignInCredential::new(config.refresh_token.expose().to_owned())),
            sink,
            "graph",
        ))
    }

    /// Builds a token source from an already-constructed [`OAuthClient`]: the seam
    /// offline tests use to point the refresh at a mock token endpoint. `username` is the name
    /// the account signs in as.
    #[must_use]
    pub fn from_parts(
        oauth: OAuthClient,
        account: AccountId,
        username: &str,
        credential: SignInCredential,
        sink: Option<Arc<dyn TokenSink>>,
        provider: &'static str,
    ) -> Arc<Self> {
        Arc::new_cyclic(|me| Self {
            oauth,
            subject: CredentialSubject::new(account.as_str()),
            username: username.to_owned(),
            account,
            provider,
            sink,
            credential,
            refused: AtomicBool::new(false),
            retrying: AtomicBool::new(false),
            me: me.clone(),
        })
    }

    /// The throttling config every provider built from this source must use: the shared
    /// policy, gated on **this account's** ceiling.
    ///
    /// Here rather than at each call site because getting the account wrong is the entire
    /// failure mode (`crate::throttle`), and this type is the one thing every one of an
    /// account's OAuth providers already shares. Two sources for one account resolve to the
    /// same gate, which is what the semaphore that used to live here could not do.
    ///
    /// `pub` so the gated live suite can assert the account's ceiling was narrowed, rather
    /// than infer it from a server that happened not to complain.
    pub fn retry(&self) -> engine_api::RetryConfig {
        crate::throttle::account_retry(&self.account)
    }

    /// Which sign-in this source refreshes.
    #[must_use]
    pub fn sign_in(&self) -> SignInNumber {
        self.credential.number()
    }

    /// What another source for the same sign-in shares with this one.
    #[must_use]
    pub fn sign_in_credential(&self) -> SignInCredential {
        self.credential.clone()
    }

    /// Seeds the cached access token + expiry; used right after the sign-in code
    /// exchange, whose fresh access token would otherwise be discarded and immediately
    /// re-refreshed on the first sync.
    pub fn seed_access_token(&self, access_token: String, expires_at: OffsetDateTime) {
        let mut state = self
            .credential
            .state()
            .lock()
            .expect("token state mutex poisoned");
        state.access_token = access_token;
        state.expires_at = expires_at;
        // A freshly signed-in account must not inherit a cool-down from the credential it
        // replaced.
        state.last_failure = None;
        state.replaced_at = None;
    }

    /// A valid access token other than `refused`, which a server has just turned down.
    ///
    /// The cached token is dropped when it is still the refused one, so this refreshes even
    /// before the token's stated expiry. Callers renewing the same refused token share one
    /// refresh: the first replaces it, and the rest find the replacement cached. When `refused` is
    /// still the current token within `REPLACE_EVERY` of the last replacement, it is answered
    /// again, unrefreshed.
    ///
    /// # Errors
    ///
    /// As [`access_token`](Self::access_token).
    pub(crate) async fn access_token_replacing(
        &self,
        refused: &str,
    ) -> Result<String, AccountError> {
        {
            let mut state = self
                .credential
                .state()
                .lock()
                .expect("token state mutex poisoned");
            if state.access_token == refused {
                let now = OffsetDateTime::now_utc();
                if state
                    .replaced_at
                    .is_some_and(|at| at <= now && now < at + REPLACE_EVERY)
                {
                    log::info!(
                        "oauth: {} [{}]: a server refused an access token that was renewed for \
                         it less than {} minutes ago; not renewing it again yet",
                        self.provider,
                        crate::account_log_handle(self.account.as_str()),
                        REPLACE_EVERY.whole_minutes(),
                    );
                    return Ok(refused.to_owned());
                }
                state.access_token.clear();
                state.replaced_at = Some(now);
            }
        }
        self.access_token().await
    }

    /// Test-only: backdates the last replacement, so the pause after it can be driven past its end.
    #[cfg(test)]
    fn backdate_replacement(&self, by: Duration) {
        let mut state = self
            .credential
            .state()
            .lock()
            .expect("token state mutex poisoned");
        if let Some(at) = state.replaced_at.as_mut() {
            *at -= by;
        }
    }
}

/// Test-only helpers shared by this module's tests and the sibling provider tests: the mock
/// token endpoints (including the **ratcheting** one that reproduces a replay-detecting server)
/// and a [`GraphTokenSource`] pointed at them. Its own file, because the mock servers grew past
/// the point where they belonged in the middle of the production type.
#[cfg(test)]
pub(crate) mod test_support;

#[cfg(test)]
mod refusal_tests;
#[cfg(test)]
mod tests;
