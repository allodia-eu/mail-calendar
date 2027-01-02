//! What is known about renewing each account's sign-in, kept across launches in one file: that a
//! request went out, refusals, waits (`docs/credential-record.md`, "The state file").
//!
//! The file holds no token. Each entry names the refresh token it describes by a fingerprint, and
//! says nothing about any other. Losing the file costs a renewal or a wait, never a sign-in.

use std::{
    collections::{BTreeMap, HashMap},
    fmt::Write as _,
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use engine_core::ids::AccountId;
use engine_provider::Secret;
use ring::digest::{SHA256, digest};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::SignInNumber;
use crate::{
    Refusals,
    preferences::{replace_file, replace_file_flushed},
};

/// The file's name, in the app data directory.
const FILE_NAME: &str = "sign-in-refresh.json";

/// Set while a request that presented the refresh token has no known answer.
const SENDING: &str = "sending";
/// How often the grant was refused since it last worked, and when.
const REFUSALS: &str = "refusals";
/// When a request was answered after one that was not. The next waits two minutes.
const RECOVERED_AT: &str = "recovered_at";
/// Since when the issuer has answered with errors that are not about the grant.
const FAILING_SINCE: &str = "failing_since";
/// Set once the engine would ask the person to sign in again.
const NOTICE: &str = "notice";
/// Set once the refusals were enough to ask the person, until the grant is renewed: the engine
/// forgets the count after a week. This app's own member, which the engine carries along.
const ASKED: &str = "asked";

/// The members of a grant's record that are stored here. Every other one is a secret, describes
/// the access token, which is in memory only, or means nothing in another process.
const STORED: [&str; 7] = [
    SENDING,
    REFUSALS,
    RECOVERED_AT,
    "not_before",
    FAILING_SINCE,
    NOTICE,
    ASKED,
];

/// The refresh state of every account of one data directory.
///
/// There is one for each directory in a process, whichever core asks. An account's entry is
/// written by one sign-in alone, the one it was last [kept](Self::keep) for. One that is only being
/// tried, that was replaced, or whose account was removed changes nothing here.
#[derive(Debug)]
pub struct RefreshStates {
    path: PathBuf,
    /// Held around every read, change and write of the file.
    writers: Mutex<HashMap<AccountId, SignInNumber>>,
}

/// Those of each data directory, for the life of the process. They hold no secret.
static DIRECTORIES: Mutex<BTreeMap<PathBuf, Arc<RefreshStates>>> = Mutex::new(BTreeMap::new());

impl RefreshStates {
    /// Those of `data_dir`.
    #[must_use]
    pub fn of(data_dir: &Path) -> Arc<Self> {
        // A directory that is not there yet has no canonical name, and would get a second owner
        // once it is. If it cannot be made, the first write says so.
        let _ = fs::create_dir_all(data_dir);
        let dir = data_dir
            .canonicalize()
            .unwrap_or_else(|_| data_dir.to_path_buf());
        let mut directories = DIRECTORIES.lock().unwrap_or_else(PoisonError::into_inner);
        let states = directories.entry(dir).or_insert_with_key(|dir| {
            Arc::new(Self {
                path: dir.join(FILE_NAME),
                writers: Mutex::default(),
            })
        });
        Arc::clone(states)
    }

    /// Has `sign_in`, the one stored for `account`, write its entry from now on.
    pub fn keep(&self, account: &AccountId, sign_in: SignInNumber) {
        self.writers().insert(account.clone(), sign_in);
    }

    /// As [`keep`](Self::keep), for a person who has signed in anew: removes what was known about
    /// the sign-in before it.
    ///
    /// # Errors
    ///
    /// The file could not be written. `sign_in` is kept, and the entry left behind describes a
    /// token that it does not have.
    pub fn signed_in(&self, account: &AccountId, sign_in: SignInNumber) -> io::Result<()> {
        let mut writers = self.writers();
        writers.insert(account.clone(), sign_in);
        self.change(account, None)
    }

    /// Removes the entry of `account`, which was removed. Nothing writes one for it until a sign-in
    /// is kept again.
    ///
    /// # Errors
    ///
    /// The file could not be written, and still has the entry.
    pub fn forget(&self, account: &AccountId) -> io::Result<()> {
        let mut writers = self.writers();
        writers.remove(account);
        self.change(account, None)
    }

    /// What is known about `token`, the refresh token `account` has: nothing, when the entry there
    /// describes another.
    pub(super) fn known(&self, account: &AccountId, token: &Secret) -> RefreshState {
        let _reading = self.writers();
        self.read()
            .0
            .remove(account)
            .filter(|entry| entry.token_sha256 == Fingerprint::of(token))
            .map_or_default(|entry| entry.state)
    }

    /// Stores `state` as what is known about `token`. Does nothing when `sign_in` is not the one
    /// kept for `account`.
    pub(super) fn store(
        &self,
        account: &AccountId,
        sign_in: SignInNumber,
        token: &Secret,
        state: RefreshState,
    ) -> io::Result<()> {
        let writers = self.writers();
        if writers.get(account) != Some(&sign_in) {
            return Ok(());
        }
        let entry = (!state.0.is_empty()).then(|| Entry {
            token_sha256: Fingerprint::of(token),
            state,
        });
        self.change(account, entry)
    }

    /// Makes `entry` the one of `account`. The caller holds the lock.
    fn change(&self, account: &AccountId, entry: Option<Entry>) -> io::Result<()> {
        let mut entries = self.read();
        if entries.0.get(account) == entry.as_ref() {
            return Ok(());
        }
        let goes_out = entry
            .as_ref()
            .is_some_and(|entry| entry.state.0.contains_key(SENDING));
        match entry {
            Some(entry) => entries.0.insert(account.clone(), entry),
            None => entries.0.remove(account),
        };
        let body = serde_json::to_string(&entries)?;
        // The token goes out once this returns. Any other state lost to a power failure costs a
        // wait.
        if goes_out {
            replace_file_flushed(&self.path, &body)
        } else {
            replace_file(&self.path, &body)
        }
    }

    /// Every entry. A file that is missing or cannot be read says nothing about any account.
    fn read(&self) -> Entries {
        let body = match fs::read(&self.path) {
            Ok(body) => body,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Entries::default(),
            Err(err) => {
                log::warn!("oauth: what was noted about renewing sign-ins cannot be read ({err})");
                return Entries::default();
            }
        };
        // The parser's own words can quote an account's address.
        serde_json::from_slice(&body).unwrap_or_else(|_| {
            log::warn!("oauth: what was noted about renewing sign-ins is damaged; starting anew");
            Entries::default()
        })
    }

    fn writers(&self) -> MutexGuard<'_, HashMap<AccountId, SignInNumber>> {
        self.writers.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(feature = "test-support")]
impl RefreshStates {
    /// Notes that the provider refused `account`'s refresh token `token` `count` times, the first
    /// at `first` and the last at `last`, in seconds since the Unix epoch.
    ///
    /// # Panics
    ///
    /// The file could not be written.
    pub fn refused_before(
        &self,
        account: &AccountId,
        token: &Secret,
        count: u32,
        times: (i64, i64),
    ) {
        let (first, last) = times;
        let refusals = serde_json::json!({ "count": count, "first": first, "last": last });
        let entry = Entry {
            token_sha256: Fingerprint::of(token),
            state: RefreshState([(REFUSALS.to_owned(), refusals)].into_iter().collect()),
        };
        let _writing = self.writers();
        self.change(account, Some(entry)).expect("stored");
    }
}

/// The file.
#[derive(Default, Serialize, Deserialize)]
#[serde(transparent)]
struct Entries(BTreeMap<AccountId, Entry>);

#[derive(PartialEq, Serialize, Deserialize)]
struct Entry {
    token_sha256: Fingerprint,
    state: RefreshState,
}

/// Which refresh token an entry describes: its SHA-256, in hexadecimal. A refresh token is long
/// and random, so it cannot be guessed from this.
#[derive(PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
struct Fingerprint(String);

impl Fingerprint {
    fn of(token: &Secret) -> Self {
        let mut hex = String::new();
        for byte in digest(&SHA256, token.expose().as_bytes()).as_ref() {
            write!(hex, "{byte:02x}").expect("writing to a string never fails");
        }
        Self(hex)
    }
}

/// The part of a grant's record that is stored here, as the engine wrote it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub(super) struct RefreshState(Map<String, Value>);

impl RefreshState {
    /// That of the record with these `members`.
    pub(super) fn of(members: &Map<String, Value>) -> Self {
        let stored = STORED.into_iter().filter_map(|name| {
            let value = members.get(name)?;
            Some((name.to_owned(), value.clone()))
        });
        Self(stored.collect())
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether the issuer answered the last request with an error. A request that is out, or that
    /// it asked to have later, says nothing of the kind.
    pub(super) fn was_turned_down(&self) -> bool {
        [REFUSALS, FAILING_SINCE, NOTICE]
            .into_iter()
            .any(|name| self.0.contains_key(name))
    }

    /// The refusals of the grant.
    pub(super) fn refusals(&self) -> Refusals {
        let number = |name: &str| self.0.get(REFUSALS)?.get(name)?.as_i64();
        Refusals {
            count: number("count").map_or(0, |count| count.try_into().unwrap_or(u32::MAX)),
            first_at: number("first").unwrap_or_default(),
            last_at: number("last").unwrap_or_default(),
        }
    }

    /// Whether the person is to be asked to sign in again, for refusals of the grant alone.
    pub(super) fn asks(&self) -> bool {
        self.0.contains_key(ASKED) || self.refusals().are_enough()
    }

    /// Marks it as asking if it does, or if `before`, which it follows, did and the grant was not
    /// renewed in between.
    pub(super) fn go_on_from(&mut self, before: &Self) {
        if self.was_turned_down() && (self.asks() || before.asks()) {
            self.0.insert(ASKED.to_owned(), true.into());
        } else {
            self.0.remove(ASKED);
        }
    }

    /// Has the `members` of its record say whether it asks.
    pub(super) fn mark(&self, members: &mut Map<String, Value>) {
        members.remove(ASKED);
        members.extend(
            self.0
                .get_key_value(ASKED)
                .map(|(k, v)| (k.clone(), v.clone())),
        );
    }

    /// Adds it to the `members` of a record. What is not stored here is not taken from the file
    /// either.
    pub(super) fn add_to(&self, members: &mut Map<String, Value>) {
        members.extend(Self::of(&self.0).0);
    }
}

#[cfg(test)]
#[path = "refresh_state_tests.rs"]
mod tests;
