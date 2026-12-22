//! What a token source tells its host about the account's sign-in.

use async_trait::async_trait;
use engine_core::ids::AccountId;
use mailcal_oauth::GrantedScopes;

/// A host sink for a **rotated** refresh token: Microsoft may return a new refresh token
/// on each refresh and eventually invalidate the old one, so the host must overwrite the
/// stored config in its OS keystore. Implemented by the bindings over the platform secure
/// store; `None` (tests, or a host that hasn't wired it) keeps the rotation in memory only.
///
/// `held` is the refresh token this sink last had for the sign-in the answer belongs to: the one
/// its source was built with, then each one reported here. An answer can arrive after a new
/// sign-in replaced that one, and must then change nothing. It is not always the token that was
/// presented: a source that shares its credential with another core's presents tokens only that
/// core's sink was told of.
#[async_trait]
pub trait TokenSink: Send + Sync {
    /// Reports that `account`'s refresh token `held` was rotated to `new_refresh_token`; the
    /// host re-serializes and re-persists that account's config.
    async fn refresh_token_rotated(&self, account: &AccountId, held: &str, new_refresh_token: &str);

    /// Reports the scope set a refresh response named for `account`, on every refresh that
    /// named one, after the rotation the same response brought. The host records it over the
    /// stored set when the two differ: the response is what the provider grants now, and consent
    /// withdrawn since the last one shows up nowhere else.
    async fn scopes_granted(&self, account: &AccountId, held: &str, granted: &GrantedScopes);

    /// Reports that the provider refused `account`'s stored refresh token: it will not mint a
    /// token again, and only a fresh sign-in helps.
    async fn sign_in_refused(&self, _account: &AccountId, _held: &str) {}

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
