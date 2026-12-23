//! What a token source tells its host about the account's sign-in.

use async_trait::async_trait;
use engine_core::ids::AccountId;
use mailcal_oauth::GrantedScopes;
use time::Duration;

use super::SignInNumber;

/// What the host makes of a refresh token the provider refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefusedGrant {
    /// Whether the person is to sign in again. Until they are, the account waits to connect, as
    /// it does for a server that does not answer.
    pub ask: bool,
    /// How long the token endpoint is left alone before the same token is tried again.
    pub next_try: Duration,
}

impl RefusedGrant {
    /// For a sign-in the person is making as it is refused: they are told now, and nothing is
    /// counted.
    pub const NOW: Self = Self {
        ask: true,
        next_try: Duration::minutes(10),
    };
}

/// A host sink for a **rotated** refresh token: Microsoft may return a new refresh token
/// on each refresh and eventually invalidate the old one, so the host must overwrite the
/// stored config in its OS keystore. Implemented by the bindings over the platform secure
/// store; `None` (tests, or a host that hasn't wired it) keeps the rotation in memory only.
///
/// `sign_in` names the sign-in the answer belongs to. An answer can arrive after a new sign-in
/// replaced that one, and must then change nothing.
#[async_trait]
pub trait TokenSink: Send + Sync {
    /// Reports that `account`'s refresh token was rotated to `new_refresh_token`; the
    /// host re-serializes and re-persists that account's config.
    async fn refresh_token_rotated(
        &self,
        account: &AccountId,
        sign_in: SignInNumber,
        new_refresh_token: &str,
    );

    /// Reports the scope set a refresh response named for `account`, on every refresh that
    /// named one, after the rotation the same response brought. The host records it over the
    /// stored set when the two differ: the response is what the provider grants now, and consent
    /// withdrawn since the last one shows up nowhere else.
    async fn scopes_granted(
        &self,
        account: &AccountId,
        sign_in: SignInNumber,
        granted: &GrantedScopes,
    );

    /// Reports that the provider refused `account`'s stored refresh token, once per request it
    /// refused. The host decides whether that is enough to ask the person to sign in again.
    async fn sign_in_refused(&self, _account: &AccountId, _sign_in: SignInNumber) -> RefusedGrant {
        RefusedGrant::NOW
    }

    /// Reports that the person has to sign in to `account` again, as the host decided: once each
    /// time the source tries the refused token by itself, so a host is told that heard of the
    /// refusal from no request of its own.
    async fn sign_in_needed(&self, _account: &AccountId, _sign_in: SignInNumber) {}

    /// Reports that `account`'s sign-in was renewed, on every refresh that worked and after what
    /// else that refresh brought. `was_refused` says whether this source had seen it refused
    /// since the last one, or told that it is not taken for now.
    async fn sign_in_renewed(
        &self,
        _account: &AccountId,
        _sign_in: SignInNumber,
        _was_refused: bool,
    ) {
    }

    /// Reports who `account` belongs to, once Graph was asked
    /// ([`GraphTokenSource::detect_affiliation`](super::GraphTokenSource::detect_affiliation)).
    /// The host stores it with the account, whichever sign-in it has by then.
    async fn affiliation_found(
        &self,
        _account: &AccountId,
        _affiliation: &engine_api::Affiliation,
    ) {
    }
}
