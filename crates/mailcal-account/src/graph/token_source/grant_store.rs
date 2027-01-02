//! Where the engine keeps one sign-in's grant: the ports of `engine-oauth`, over what each part of
//! a grant is kept in.
//!
//! | Part | Where |
//! |---|---|
//! | Refresh token | the account's document, through the [`TokenSink`] |
//! | Access token and its times | memory |
//! | Requests sent, refusals, waits | [`RefreshStates`] |

use std::{
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
    time::Duration,
};

use async_trait::async_trait;
use engine_core::ids::AccountId;
use engine_oauth::{
    Change, Clock, Decide, GrantId, GrantRecord, GrantStore, Held, PortError, RefreshGuard,
    Timestamp,
};
use engine_provider::Secret;
use serde_json::{Map, Value};

use super::{
    GrantStanding, SignInNumber, TokenSink,
    refresh_state::{RefreshState, RefreshStates},
};
use crate::account_log_handle;

/// How long after it was issued a refused access token is not replaced: the engine's own pause.
const ALMOST_NEW: Duration = Duration::from_mins(2);

/// One sign-in's record as it is now, and the right to refresh it: one for every source of that
/// sign-in in this process, whichever core each belongs to.
///
/// It is the [`RefreshGuard`] of its sign-in. That shuts out the sources of this process and no
/// other process: no host has a lock, or a way to read its store again, that two could share.
pub(super) struct SignInRecord {
    sign_in: SignInNumber,
    clock: Arc<dyn Clock>,
    /// The account that has this sign-in; unset while it is only being tried.
    kept: OnceLock<Kept>,
    /// What the engine last stored; `None` once signed out.
    bytes: Mutex<Option<Vec<u8>>>,
    /// Held for the length of a refresh.
    refreshing: Arc<tokio::sync::Mutex<()>>,
}

/// Whose a sign-in is, and where what is known about renewing it goes: nowhere, without a data
/// directory.
struct Kept {
    account: AccountId,
    states: Option<Arc<RefreshStates>>,
}

impl core::fmt::Debug for SignInRecord {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // Never a token, or the account id, which is an address.
        f.debug_struct("SignInRecord")
            .field("sign_in", &self.sign_in)
            .finish_non_exhaustive()
    }
}

impl SignInRecord {
    /// The record of the sign-in `sign_in`, whose refresh token is `refresh_token`, with the
    /// access token `issued` beside it just now and when that expires, if one was.
    pub(super) fn new(
        sign_in: SignInNumber,
        refresh_token: &Secret,
        issued: Option<(&Secret, Timestamp)>,
        clock: Arc<dyn Clock>,
    ) -> Arc<Self> {
        let bytes = issued.map_or_else(
            || plain(refresh_token),
            |issued| with_access(refresh_token, issued, clock.now()),
        );
        Arc::new(Self {
            sign_in,
            clock,
            kept: OnceLock::new(),
            bytes: Mutex::new(Some(bytes)),
            refreshing: Arc::default(),
        })
    }

    pub(super) const fn number(&self) -> SignInNumber {
        self.sign_in
    }

    pub(super) const fn clock(&self) -> &Arc<dyn Clock> {
        &self.clock
    }

    /// Whether an account has this sign-in, or had it, rather than somebody trying it now.
    pub(super) fn is_kept(&self) -> bool {
        self.kept.get().is_some()
    }

    /// See [`SignInCredential::restored`](super::SignInCredential::restored).
    pub(super) fn restored(&self, states: Option<&Arc<RefreshStates>>, account: &AccountId) {
        if !self.keep(states, account) {
            return;
        }
        let Some(states) = states else { return };
        states.keep(account, self.sign_in);
        let mut bytes = self.bytes();
        let Some(token) = bytes.as_deref().and_then(|it| Parts::of(it).ok()) else {
            return;
        };
        let known = states.known(account, &token.token);
        // State the engine cannot read is no state.
        if let Some(with_state) = extended(bytes.as_deref(), |members| known.add_to(members)) {
            *bytes = Some(with_state);
        }
    }

    /// See [`SignInCredential::signed_in`](super::SignInCredential::signed_in).
    pub(super) fn signed_in(&self, states: Option<&Arc<RefreshStates>>, account: &AccountId) {
        if !self.keep(states, account) {
            return;
        }
        if let Some(Err(err)) = states.map(|states| states.signed_in(account, self.sign_in)) {
            // What is left describes a token this sign-in does not have, or a grant that has just
            // been given again: the next write replaces it.
            log::warn!(
                "oauth: [{}] what was noted about the sign-in before this one could not be \
                 removed ({err})",
                account_log_handle(account.as_str()),
            );
        }
    }

    /// Whether this made it the sign-in of `account`, rather than finding it so.
    fn keep(&self, states: Option<&Arc<RefreshStates>>, account: &AccountId) -> bool {
        let kept = Kept {
            account: account.clone(),
            states: states.cloned(),
        };
        self.kept.set(kept).is_ok()
    }

    /// Has the next refresh present `refresh_token`. What was known is about the one before it.
    pub(super) fn present(&self, refresh_token: &Secret) {
        *self.bytes() = Some(plain(refresh_token));
    }

    /// Has the grant be as if `access_token` had been issued beside its refresh token just now.
    #[cfg(feature = "test-support")]
    pub(super) fn seed(&self, access_token: &Secret, expires_at: Timestamp) {
        let mut bytes = self.bytes();
        let Some(parts) = bytes.as_deref().and_then(|it| Parts::of(it).ok()) else {
            return;
        };
        let issued = (access_token, expires_at);
        *bytes = Some(with_access(&parts.token, issued, self.clock.now()));
        let _ = self.note(&parts.token, RefreshState::default());
    }

    /// How the grant stands now.
    pub(super) fn standing(&self) -> GrantStanding {
        let Some(members) = self.members() else {
            return GrantStanding::Renews;
        };
        let state = RefreshState::of(&members);
        if self.access_works(&members) || !state.was_turned_down() {
            GrantStanding::Renews
        } else if state.asks() {
            // Not whenever the engine would ask: it does for a day of other errors too, which no
            // new sign-in may mend, and from then on at the first refusal.
            GrantStanding::Over
        } else {
            GrantStanding::Waits
        }
    }

    /// Whether `token` is the access token there is, and was issued under [`ALMOST_NEW`] ago.
    pub(super) fn is_almost_new(&self, token: &Secret) -> bool {
        self.members().is_some_and(|members| {
            let issued = members.get("obtained_at").and_then(Value::as_u64);
            let age = issued.and_then(|at| {
                let now = self.clock.now();
                now.since(Timestamp::from_unix(at))
            });
            members.get("access_token").and_then(Value::as_str) == Some(token.expose())
                && age.is_some_and(|age| age < ALMOST_NEW)
        })
    }

    /// Whether the provider refused the grant and has not renewed it since.
    pub(super) fn was_refused(&self) -> bool {
        self.members()
            .is_some_and(|members| !RefreshState::of(&members).refusals().is_empty())
    }

    /// Whether anything is known about renewing it: what it waits for passes by itself.
    pub(super) fn is_waiting(&self) -> bool {
        self.members()
            .is_some_and(|members| !RefreshState::of(&members).is_empty())
    }

    /// How long the access token is still good for.
    pub(super) fn access_left(&self) -> Option<Duration> {
        let expires_at = self.members()?.get("expires_at")?.as_u64()?;
        Timestamp::from_unix(expires_at).since(self.clock.now())
    }

    fn access_works(&self, members: &Map<String, Value>) -> bool {
        let now = self.clock.now().as_unix();
        let time = |name: &str| members.get(name).and_then(Value::as_u64);
        let refused = members.get("access_refused") == Some(&Value::Bool(true));
        !refused
            && time("obtained_at").is_some_and(|at| at <= now)
            && time("expires_at").is_some_and(|at| now < at)
    }

    fn members(&self) -> Option<Map<String, Value>> {
        members_of(self.bytes().as_deref()?).ok()
    }

    fn bytes(&self) -> MutexGuard<'_, Option<Vec<u8>>> {
        self.bytes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Puts `next` in the place of `seen`, its state in the file first. Answers `false`, with
    /// nothing changed, when `seen` is no longer what is there.
    fn put(&self, seen: Option<&[u8]>, next: Vec<u8>, parts: Parts) -> Result<bool, PortError> {
        let mut bytes = self.bytes();
        if bytes.as_deref() != seen {
            return Ok(false);
        }
        let Parts { token, state } = parts;
        if let Err(err) = self.note(&token, state) {
            let same_token = seen
                .and_then(|seen| Parts::of(seen).ok())
                .is_some_and(|before| before.token.expose() == token.expose());
            if same_token {
                return Err(PortError::new(format_args!(
                    "what is known about the sign-in could not be stored ({err})"
                )));
            }
            // The file describes the token before this one, so it says nothing. The new one is
            // with the host and must not be held back for that.
            log::warn!(
                "oauth: [{}] the sign-in was renewed, but the time of it could not be noted \
                 ({err})",
                self.log_handle(),
            );
        }
        *bytes = Some(next);
        Ok(true)
    }

    /// Notes `state` as what is known about `token`, for an account that has this sign-in.
    fn note(&self, token: &Secret, state: RefreshState) -> std::io::Result<()> {
        match self.kept.get() {
            Some(Kept {
                account,
                states: Some(states),
            }) => states.store(account, self.sign_in, token, state),
            _ => Ok(()),
        }
    }

    fn log_handle(&self) -> String {
        let kept = self.kept.get();
        kept.map_or_else(String::new, |kept| {
            account_log_handle(kept.account.as_str())
        })
    }
}

#[async_trait]
impl RefreshGuard for SignInRecord {
    async fn acquire(&self, _id: &GrantId) -> Result<Held, PortError> {
        let refreshing = Arc::clone(&self.refreshing).lock_owned().await;
        Ok(Held::new(refreshing))
    }
}

/// The [`GrantStore`] of one source: the record it shares, and the host its core reports to. It
/// holds the one sign-in, so it does not look at the id it is asked for.
///
/// It promises less than the port asks in one case. A host's store may refuse the new refresh
/// token, and [`TokenSink`] does not say so: `replace` then succeeds with the token in memory,
/// and the host's store is offered it again. Until that works, a process that ends loses it.
pub(super) struct SignInStore {
    record: Arc<SignInRecord>,
    account: AccountId,
    sink: Option<Arc<dyn TokenSink>>,
}

impl core::fmt::Debug for SignInStore {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_tuple("SignInStore").field(&self.record).finish()
    }
}

impl SignInStore {
    /// Keeps `record`, and hands each new refresh token to `sink` as `account`'s.
    pub(super) fn new(
        record: Arc<SignInRecord>,
        account: AccountId,
        sink: Option<Arc<dyn TokenSink>>,
    ) -> Self {
        Self {
            record,
            account,
            sink,
        }
    }
}

#[async_trait]
impl GrantStore for SignInStore {
    async fn read(&self, _id: &GrantId) -> Result<Option<Vec<u8>>, PortError> {
        Ok(self.record.bytes().clone())
    }

    async fn replace(&self, _id: &GrantId, decide: &Decide<'_>) -> Result<(), PortError> {
        loop {
            let seen = self.record.bytes().clone();
            let Change::Write(next) = decide(seen.as_deref()) else {
                return Ok(());
            };
            let mut parts = Parts::of(&next)?;
            let before = seen.as_deref().map(Parts::of).transpose()?;
            if let Some(before) = &before {
                parts.state.go_on_from(&before.state);
            }
            // A record the engine could not read back stays as the engine wrote it.
            let marked = extended(Some(&next), |members| parts.state.mark(members));
            let next = marked.unwrap_or(next);
            let rotated = before.is_none_or(|it| it.token.expose() != parts.token.expose());
            // The host first: a process that ends after this leaves state for the old token, which
            // is dropped. Memory last: a caller that gives up here asks again, and the host is then
            // told again.
            if rotated && let Some(sink) = &self.sink {
                let sign_in = self.record.sign_in;
                sink.refresh_token_rotated(&self.account, sign_in, parts.token.expose())
                    .await;
            }
            if self.record.put(seen.as_deref(), next, parts)? {
                return Ok(());
            }
        }
    }

    /// The account's document is erased by whoever removes the account.
    async fn erase(&self, _id: &GrantId) -> Result<(), PortError> {
        let mut bytes = self.record.bytes();
        if let Some(stored) = bytes.as_deref() {
            let token = Parts::of(stored)?.token;
            let noted = self.record.note(&token, RefreshState::default());
            noted.map_err(PortError::new)?;
        }
        *bytes = None;
        Ok(())
    }
}

/// What of a record is stored outside memory.
struct Parts {
    token: Secret,
    state: RefreshState,
}

impl Parts {
    fn of(record: &[u8]) -> Result<Self, PortError> {
        let members = members_of(record)?;
        let token = members.get("refresh_token").and_then(Value::as_str);
        let token = token.ok_or_else(|| PortError::new("a sign-in without a refresh token"))?;
        Ok(Self {
            token: Secret::new(token),
            state: RefreshState::of(&members),
        })
    }
}

/// The record of a grant of which nothing is known but its `refresh_token`.
fn plain(refresh_token: &Secret) -> Vec<u8> {
    GrantRecord::new(Some(refresh_token), None).to_bytes()
}

/// The record of a grant that was given `refresh_token` and the access token `issued`, with when
/// that expires, at `now`.
fn with_access(refresh_token: &Secret, issued: (&Secret, Timestamp), now: Timestamp) -> Vec<u8> {
    let plain = plain(refresh_token);
    let (access_token, expires_at) = issued;
    let with_access = extended(Some(&plain), |members| {
        members.insert("access_token".to_owned(), access_token.expose().into());
        members.insert("obtained_at".to_owned(), now.as_unix().into());
        members.insert("expires_at".to_owned(), expires_at.as_unix().into());
    });
    // A token the engine would not store, an empty one for instance, is none.
    with_access.unwrap_or(plain)
}

/// `record` with what `change` makes of its members, when the engine can read that.
fn extended(
    record: Option<&[u8]>,
    change: impl FnOnce(&mut Map<String, Value>),
) -> Option<Vec<u8>> {
    let mut members = members_of(record?).ok()?;
    change(&mut members);
    let record = GrantRecord::read(&serde_json::to_vec(&members).ok()?).ok()?;
    Some(record.to_bytes())
}

/// The members of `record`. The error holds nothing of it.
fn members_of(record: &[u8]) -> Result<Map<String, Value>, PortError> {
    serde_json::from_slice(record).map_err(|_| PortError::new("the record is not an object"))
}

#[cfg(test)]
#[path = "grant_store_tests.rs"]
mod tests;
