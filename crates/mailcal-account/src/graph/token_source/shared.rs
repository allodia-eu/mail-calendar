//! One credential state per account **per process**, however many cores exist.
//!
//! # The hazard this closes
//!
//! [`super::GraphTokenSource`] serializes refreshes so that many folder providers share one, and
//! that works because they share one *source*. It stops working the moment there are two sources
//! for the same account, because two sources are two single-flights.
//!
//! Two sources happen. A host can construct the core more than once in one process: on Android a
//! one-time `MailSyncWorker` and the periodic one can overlap, and `MailcalApplication.liveCore` is
//! a `WeakReference`, so a background worker may fail to find a warm core and build a cold one
//! beside it. Each core reads the same refresh token out of the host's store and builds its own
//! source.
//!
//! Measured on a device, two cold cores 6 ms apart:
//!
//! ```text
//! 10:58:26.473  oauth: jmap [acct:05f4]: refreshed in 307ms; ... the server ROTATED the refresh token
//! 10:58:26.641  oauth: jmap [acct:05f4]: refreshed in 302ms; ... the server ROTATED the refresh token
//! ```
//!
//! Two rotations of one grant, 168 ms apart, from two independent refreshers. Both presented the
//! same stored token, so the second was a **replay** of one the first had already superseded;
//! which on a ratcheting authorization server revokes the grant outright.
//!
//! # Why a lock is not the fix
//!
//! The obvious answer is a process-wide mutex per account, so the second refresh waits. It does not
//! work: when the second source acquires the lock, its *own* `TokenState` still holds the token it
//! read at boot. The first refresh advanced a different core's state and the host's store, not this
//! one's. So the second source dutifully waits its turn and then presents the spent token anyway.
//!
//! What has to be shared is not the lock but the **state**: the current refresh token, the cached
//! access token, the remembered failure, and the single-flight that guards them. Share those and
//! everything already built works across cores unchanged: the second source finds a valid cached
//! access token and never refreshes at all.
//!
//! # Who shares, and who does not
//!
//! The state belongs to a **sign-in**, not to an account id: a [`SignInCredential`] is made once
//! for each sign-in and handed to every source that refreshes it. A host that builds a second core
//! over the same stored accounts gives that core's source the credential the first one uses; a new
//! sign-in gets a credential of its own, so a repaired account does not go on refreshing with the
//! grant it was repaired from, and a sign-in that is only being tried never displaces the one in
//! use.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
};

use time::OffsetDateTime;

use super::failure::RefreshFailure;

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

/// One sign-in's tokens and the single-flight that guards their refresh, shared by every token
/// source for that sign-in in this process.
#[derive(Clone)]
pub struct SignInCredential(Arc<SharedCredential>);

impl core::fmt::Debug for SignInCredential {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // Never a token.
        f.debug_tuple("SignInCredential")
            .field(&self.0.number)
            .finish()
    }
}

impl SignInCredential {
    /// The credential of a sign-in whose refresh token is `refresh_token`. Nothing is minted yet.
    #[must_use]
    pub fn new(refresh_token: String) -> Self {
        Self(Arc::new(SharedCredential {
            number: SignInNumber::next(),
            state: Mutex::new(TokenState {
                access_token: String::new(),
                refresh_token,
                // Already "expired", so the first use always refreshes.
                expires_at: OffsetDateTime::UNIX_EPOCH,
                last_failure: None,
                replaced_at: None,
                attempts: 0,
            }),
            refreshing: tokio::sync::Mutex::new(()),
        }))
    }

    /// Has the next refresh present `refresh_token`: the one the server gave for the token this
    /// was made with, when that is known to be spent.
    pub fn present(&self, refresh_token: String) {
        self.0
            .state
            .lock()
            .expect("token state mutex poisoned")
            .refresh_token = refresh_token;
    }

    /// Which sign-in this is.
    #[must_use]
    pub fn number(&self) -> SignInNumber {
        self.0.number
    }

    pub(super) fn state(&self) -> &Mutex<TokenState> {
        &self.0.state
    }

    pub(super) fn refreshing(&self) -> &tokio::sync::Mutex<()> {
        &self.0.refreshing
    }
}

/// What a [`SignInCredential`] shares.
struct SharedCredential {
    number: SignInNumber,
    state: Mutex<TokenState>,
    /// Serializes the **refresh** so only one is ever in flight for this account; across cores,
    /// not merely across the folder providers of one core. Async, because it is deliberately
    /// held across the network round trip, which is the whole point (`state` never is).
    refreshing: tokio::sync::Mutex<()>,
}

/// The mutable token state, guarded so many concurrent folder syncs (and now many cores) share
/// one refresh.
pub(super) struct TokenState {
    pub(super) access_token: String,
    pub(super) refresh_token: String,
    pub(super) expires_at: OffsetDateTime,
    /// The most recent **failed** refresh, so callers queued behind it take its outcome instead of
    /// posting their own request with the same refresh token. Cleared by the next success.
    pub(super) last_failure: Option<RefreshFailure>,
    /// When the last access token was minted in place of one a server refused
    /// (`GraphTokenSource::access_token_replacing`).
    pub(super) replaced_at: Option<OffsetDateTime>,
    /// How many refresh requests have been posted for this credential. Only ever read to make a
    /// log line tell the truth about *why* there is no cached token, and now genuinely
    /// process-wide, which is what that line always claimed.
    pub(super) attempts: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sign_in_has_a_number_of_its_own() {
        let first = SignInCredential::new("a".to_owned());
        let second = SignInCredential::new("a".to_owned());
        assert!(first.number() < second.number());
        assert_eq!(first.clone().number(), first.number());
    }

    /// A second source given the first one's credential presents the token it rotated to.
    #[test]
    fn a_shared_credential_holds_the_token_it_was_last_given() {
        let first = SignInCredential::new("original".to_owned());
        let second = first.clone();
        first.state().lock().expect("state poisoned").refresh_token = "rotated-once".to_owned();
        assert_eq!(
            second.state().lock().expect("state poisoned").refresh_token,
            "rotated-once",
        );
    }

    #[test]
    fn its_debug_shows_no_token() {
        let shown = format!("{:?}", SignInCredential::new("s3cret".to_owned()));
        assert!(!shown.contains("s3cret"), "{shown}");
    }
}
