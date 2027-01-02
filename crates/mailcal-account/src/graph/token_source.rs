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
//! When a token is renewed, and how often, is the engine's to decide ([`Grant`]); what each part of
//! the sign-in is kept in, and what the host hears, is decided here.

use std::sync::{Arc, Weak, atomic::AtomicBool};

use engine_core::ids::AccountId;
use engine_oauth::{
    AddressPolicy, Grant, GrantId, Ports, RefreshGuard, Timestamp, TokenClient, TokenEndpoint,
};
use engine_provider::{CredentialSubject, Secret};
use mailcal_oauth::OAuthProviderConfig;
use time::OffsetDateTime;

use self::{
    grant_store::SignInStore,
    host::{Host, Reports},
};
use crate::{AccountError, MicrosoftConfig};

mod credential;
mod grant_store;
mod host;
mod refresh;
mod refresh_state;
mod retry;
mod shared;
mod sink;

pub use refresh_state::RefreshStates;
pub use shared::{GrantStanding, SignInCredential, SignInNumber};
pub use sink::TokenSink;

/// A shared, self-refreshing source of Graph access tokens for one account.
pub struct GraphTokenSource {
    /// The engine's refresh over `credential`.
    grant: Grant,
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
    /// The sign-in's tokens and the right to refresh them, shared with every other token source
    /// for this sign-in in this process ([`shared`]).
    credential: SignInCredential,
    /// What the host hears of each attempt.
    host: Arc<Host>,
    /// Whether the first request of a launch was made, or was not needed.
    started: AtomicBool,
    /// Whether a task is asking for a token again (`retry`), so there is one.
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
        Self::from_parts(
            &config.provider_config(),
            account,
            &config.email,
            credential
                .unwrap_or_else(|| SignInCredential::new(config.refresh_token.expose().to_owned())),
            sink,
            "graph",
        )
        .map_err(AccountError::Graph)
    }

    /// Builds a token source over the client registration and endpoints of `oauth`. `username` is
    /// the name the account signs in as.
    ///
    /// # Errors
    ///
    /// Why no client can be made for that token endpoint, in words that hold no secret.
    pub(crate) fn from_parts(
        oauth: &OAuthProviderConfig,
        account: AccountId,
        username: &str,
        credential: SignInCredential,
        sink: Option<Arc<dyn TokenSink>>,
        provider: &'static str,
    ) -> Result<Arc<Self>, String> {
        let mut endpoint = TokenEndpoint::new(&oauth.token_endpoint, oauth.client_id.as_str())
            .map_err(|err| err.to_string())?;
        if let Some(secret) = &oauth.client_secret {
            endpoint = endpoint.with_client_secret(Secret::new(secret.clone()));
        }
        if let Some(resource) = &oauth.resource {
            endpoint = endpoint.with_resource(resource.clone());
        }
        let tls = crate::tls::tls_with(&[]).map_err(|err| err.to_string())?;
        let client = TokenClient::new(tls, crate::user_agent(), AddressPolicy::Any);

        let host = Host::new(account.clone(), provider, credential.clone(), sink.clone());
        let record = credential.record();
        let store = SignInStore::new(Arc::clone(record), account.clone(), sink.clone());
        let ports = Ports::new(Arc::new(store), Arc::clone(record) as Arc<dyn RefreshGuard>)
            .with_clock(Arc::clone(record.clock()))
            .with_observer(Arc::new(Reports(Arc::clone(&host))));
        // The store holds one grant, so the engine needs no name that says whose it is.
        let grant = Grant::new(GrantId::new("sign-in"), endpoint, client, ports);
        Ok(Arc::new_cyclic(|me| Self {
            grant,
            subject: CredentialSubject::new(account.as_str()),
            username: username.to_owned(),
            account,
            provider,
            sink,
            credential,
            host,
            started: AtomicBool::new(false),
            retrying: AtomicBool::new(false),
            me: me.clone(),
        }))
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

    /// Seeds the access token and its expiry; used right after the sign-in code exchange, whose
    /// fresh access token would otherwise be discarded and immediately re-refreshed on the first
    /// sync. What was known about renewing the sign-in goes: a person who has just signed in does
    /// not wait out a refusal from before.
    pub fn seed_access_token(&self, access_token: String, expires_at: OffsetDateTime) {
        let expires_at = u64::try_from(expires_at.unix_timestamp()).unwrap_or_default();
        let expires_at = Timestamp::from_unix(expires_at);
        self.credential
            .record()
            .seed(&Secret::new(access_token), expires_at);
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
