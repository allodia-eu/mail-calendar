//! One credential state per sign-in **per process**, however many cores exist.
//!
//! A host can construct the core more than once in one process: a background pass still under way
//! when the app opens. Each core reads the same refresh token out of the host's store and builds a
//! [`GraphTokenSource`](super::GraphTokenSource) of its own. Two sources with a state of their own
//! each would present that token twice, and a server that rotates it may end the grant over the
//! second. A lock between them is not enough: the one that waited would still present the token it
//! read at boot. So what they share is the record itself, and the right to refresh it.
//!
//! The state belongs to a **sign-in**, not to an account id: a [`SignInCredential`] is made once
//! for each sign-in and handed to every source that refreshes it. A new sign-in gets a credential
//! of its own, so a repaired account does not go on refreshing with the grant it was repaired
//! from, and a sign-in that is only being tried never displaces the one in use.

use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use engine_core::ids::AccountId;
use engine_oauth::{Clock, SystemClock, Timestamp};
use engine_provider::Secret;
use mailcal_oauth::TokenSet;

use super::{grant_store::SignInRecord, refresh_state::RefreshStates};

/// Names one sign-in of one account for as long as the process runs, whichever tokens it is given
/// meanwhile. A later sign-in has a higher number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SignInNumber(u64);

impl SignInNumber {
    /// A number no sign-in of this process has had.
    #[must_use]
    pub fn next() -> Self {
        static LAST: AtomicU64 = AtomicU64::new(0);
        Self(LAST.fetch_add(1, Ordering::Relaxed) + 1)
    }
}

/// How an account's grant stands, as far as the provider's answers to a renewal say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrantStanding {
    /// It has an access token that works, or nothing says that it cannot get one.
    Renews,
    /// It has none, and the provider last refused to renew it or could not. It is tried again, and
    /// nobody is asked anything.
    Waits,
    /// It has none, and the provider refused the grant often enough, over long enough, to ask the
    /// person to sign in again. It is still tried, and a renewal ends this.
    Over,
}

/// One sign-in's tokens and the right to refresh them, shared by every token source for that
/// sign-in in this process.
#[derive(Clone)]
pub struct SignInCredential(Arc<SignInRecord>);

impl core::fmt::Debug for SignInCredential {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // Never a token.
        f.debug_tuple("SignInCredential")
            .field(&self.number())
            .finish()
    }
}

impl SignInCredential {
    /// The credential of a sign-in of which only the refresh token is kept, as an account is
    /// stored. Nothing is minted yet, and it is only being tried until an account
    /// [has](Self::restored) [it](Self::signed_in).
    #[must_use]
    pub fn stored(refresh_token: String) -> Self {
        Self::stored_on(Arc::new(SystemClock), refresh_token)
    }

    /// The credential of a sign-in a person has just completed, from the `tokens` its code
    /// exchange returned: their access token is presented until it is about to expire, and only
    /// then is another asked for. Tried until an account has it, as a [stored](Self::stored) one.
    /// `None` without a refresh token, which leaves nothing to renew the sign-in with.
    #[must_use]
    pub fn issued(tokens: &TokenSet) -> Option<Self> {
        Self::issued_on(Arc::new(SystemClock), tokens)
    }

    pub(super) fn stored_on(clock: Arc<dyn Clock>, refresh_token: String) -> Self {
        let refresh_token = Secret::new(refresh_token);
        Self(SignInRecord::new(
            SignInNumber::next(),
            &refresh_token,
            None,
            clock,
        ))
    }

    pub(super) fn issued_on(clock: Arc<dyn Clock>, tokens: &TokenSet) -> Option<Self> {
        let refresh_token = Secret::new(tokens.refresh_token.as_ref()?.expose());
        let access_token = Secret::new(tokens.access_token.expose());
        let expires_at = u64::try_from(tokens.expires_at.unix_timestamp()).unwrap_or_default();
        Some(Self(SignInRecord::new(
            SignInNumber::next(),
            &refresh_token,
            Some((&access_token, Timestamp::from_unix(expires_at))),
            clock,
        )))
    }

    /// Makes this the sign-in `account` was stored with, going on from what `states` knows about
    /// it. Called before anything asks for a token: what a refresh learns is noted only from here
    /// on. Without `states` it is kept in memory. Does nothing to a sign-in an account has already.
    pub fn restored(&self, states: Option<&Arc<RefreshStates>>, account: &AccountId) {
        self.0.restored(states, account);
    }

    /// As [`restored`](Self::restored), for a person who has signed in anew: what was known about
    /// the sign-in before this one is forgotten.
    pub fn signed_in(&self, states: Option<&Arc<RefreshStates>>, account: &AccountId) {
        self.0.signed_in(states, account);
    }

    /// Has the next refresh present `refresh_token`: the one the server gave for the token this
    /// was made with, when that is known to be spent.
    pub fn present(&self, refresh_token: String) {
        self.0.present(&Secret::new(refresh_token));
    }

    /// Which sign-in this is.
    #[must_use]
    pub fn number(&self) -> SignInNumber {
        self.0.number()
    }

    /// How the grant stands now. Asks nobody.
    #[must_use]
    pub fn standing(&self) -> GrantStanding {
        self.0.standing()
    }

    pub(super) const fn record(&self) -> &Arc<SignInRecord> {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sign_in_has_a_number_of_its_own() {
        let first = SignInCredential::stored("a".to_owned());
        let second = SignInCredential::stored("a".to_owned());
        assert!(first.number() < second.number());
        assert_eq!(first.clone().number(), first.number());
    }

    #[test]
    fn its_debug_shows_no_token() {
        let shown = format!("{:?}", SignInCredential::stored("s3cret".to_owned()));
        assert!(!shown.contains("s3cret"), "{shown}");
    }
}
