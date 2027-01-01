//! Where the engine keeps one sign-in's grant: the ports of `engine-oauth`, over what each part of
//! a grant is kept in.
//!
//! | Part | Where |
//! |---|---|
//! | Refresh token | the account's document, through the [`TokenSink`] |
//! | Access token and its times | memory |
//! | Requests sent, refusals, waits | [`RefreshStates`] |

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use engine_core::ids::AccountId;
use engine_oauth::{
    Change, Decide, GrantId, GrantRecord, GrantStore, Held, PortError, RefreshGuard,
};
use engine_provider::Secret;
use serde_json::{Map, Value};

use super::{
    SignInNumber, TokenSink,
    refresh_state::{RefreshState, RefreshStates},
};
use crate::account_log_handle;

/// One sign-in's record as it is now, and the right to refresh it: one for every source of that
/// sign-in in this process, whichever core each belongs to.
///
/// It is the [`RefreshGuard`] of its sign-in. That shuts out the sources of this process and no
/// other process: no host has a lock, or a way to read its store again, that two could share.
pub struct SignInRecord {
    account: AccountId,
    sign_in: SignInNumber,
    states: Arc<RefreshStates>,
    /// What the engine last stored; `None` once signed out.
    bytes: Mutex<Option<Vec<u8>>>,
    /// Held for the length of a refresh.
    refreshing: Arc<tokio::sync::Mutex<()>>,
}

impl core::fmt::Debug for SignInRecord {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // Never a token, or the account id, which is an address.
        f.debug_struct("SignInRecord")
            .field("account", &account_log_handle(self.account.as_str()))
            .field("sign_in", &self.sign_in)
            .finish_non_exhaustive()
    }
}

impl SignInRecord {
    /// The record of the sign-in `sign_in` of `account`, whose refresh token is `refresh_token`,
    /// with what `states` knows about that token.
    #[must_use]
    pub fn new(
        states: Arc<RefreshStates>,
        account: AccountId,
        sign_in: SignInNumber,
        refresh_token: &Secret,
    ) -> Arc<Self> {
        let known = states.known(&account, refresh_token);
        let plain = GrantRecord::new(Some(refresh_token), None).to_bytes();
        // State the engine cannot read is no state.
        let bytes = members_of(&plain)
            .ok()
            .and_then(|mut members| {
                known.add_to(&mut members);
                GrantRecord::read(&serde_json::to_vec(&members).ok()?).ok()
            })
            .map_or(plain, |record| record.to_bytes());
        Arc::new(Self {
            account,
            sign_in,
            states,
            bytes: Mutex::new(Some(bytes)),
            refreshing: Arc::default(),
        })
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
        let stored = self
            .states
            .store(&self.account, self.sign_in, &token, state);
        if let Err(err) = stored {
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
                account_log_handle(self.account.as_str()),
            );
        }
        *bytes = Some(next);
        Ok(true)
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
pub struct SignInStore {
    record: Arc<SignInRecord>,
    sink: Option<Arc<dyn TokenSink>>,
}

impl core::fmt::Debug for SignInStore {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_tuple("SignInStore").field(&self.record).finish()
    }
}

impl SignInStore {
    /// Keeps `record`, and hands each new refresh token to `sink`.
    #[must_use]
    pub fn new(record: Arc<SignInRecord>, sink: Option<Arc<dyn TokenSink>>) -> Self {
        Self { record, sink }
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
            let parts = Parts::of(&next)?;
            let before = seen.as_deref().map(Parts::of).transpose()?;
            let rotated = before.is_none_or(|it| it.token.expose() != parts.token.expose());
            // The host first: a process that ends after this leaves state for the old token, which
            // is dropped. Memory last: a caller that gives up here asks again, and the host is then
            // told again.
            if rotated && let Some(sink) = &self.sink {
                let (account, sign_in) = (&self.record.account, self.record.sign_in);
                sink.refresh_token_rotated(account, sign_in, parts.token.expose())
                    .await;
            }
            if self.record.put(seen.as_deref(), next, parts)? {
                return Ok(());
            }
        }
    }

    /// The account's document is erased by whoever removes the account.
    async fn erase(&self, _id: &GrantId) -> Result<(), PortError> {
        let record = &self.record;
        let mut bytes = record.bytes();
        if let Some(stored) = bytes.as_deref() {
            let token = Parts::of(stored)?.token;
            let nothing = RefreshState::default();
            record
                .states
                .store(&record.account, record.sign_in, &token, nothing)
                .map_err(PortError::new)?;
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

/// The members of `record`. The error holds nothing of it.
fn members_of(record: &[u8]) -> Result<Map<String, Value>, PortError> {
    serde_json::from_slice(record).map_err(|_| PortError::new("the record is not an object"))
}

#[cfg(test)]
#[path = "grant_store_tests.rs"]
mod tests;
