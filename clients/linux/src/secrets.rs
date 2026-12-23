//! Per-account configuration storage in Secret Service (or oo7's Flatpak backend).

use std::sync::Arc;

use mailcal_bindings::{AccountCredentialStore, CredentialStoreError};

use crate::{
    secret_encoding,
    secret_items::{
        ItemName, KeyringError, KeyringItems, Listed, OpenFailure, SecretItems, Stored,
    },
};

/// What [`SecretStore::load`] read.
#[derive(Debug, Default)]
pub(crate) struct StoredAccounts {
    /// Every stored config, for the core to open or leave out.
    pub(crate) configs: Vec<String>,
    /// The accounts whose config a plain-text keyring cut short, beyond recovery.
    pub(crate) cut_short: Vec<String>,
    /// What went wrong without stopping the read, for the diagnostic log once there is one.
    pub(crate) problems: Vec<String>,
}

/// One secure item per account plus an ordered account-id index.
///
/// **The items are the accounts; the index is only their order.** Only an item that is not there
/// means nothing is stored. A keyring that does not answer is an error, and an index never stands
/// in for the list of items, since the core purges what it holds for an account it is not given
/// (`docs/boot-sequence.md`).
pub(crate) struct SecretStore {
    items: Box<dyn SecretItems>,
    /// See [`Self::lock_index`].
    index_lock: std::sync::Mutex<()>,
}

/// Writes an account's credential through the same encrypted per-account item the store reads
/// from, for every family; the core keys on the account id and never branches on the provider.
#[derive(Debug)]
pub(crate) struct SecretSink {
    store: Arc<SecretStore>,
}

impl SecretSink {
    pub(crate) fn new(store: Arc<SecretStore>) -> Self {
        Self { store }
    }
}

impl From<KeyringError> for CredentialStoreError {
    fn from(error: KeyringError) -> Self {
        match error {
            KeyringError::Declined(reason) => Self::Declined(reason),
            KeyringError::Failed(reason) => Self::Store(reason),
        }
    }
}

impl AccountCredentialStore for SecretSink {
    fn persist(&self, account_id: String, config_toml: String) -> Result<(), CredentialStoreError> {
        // The message carries the store's reason, never the config or the token itself.
        self.store
            .save(&account_id, &config_toml)
            .map_err(CredentialStoreError::from)
    }

    fn delete(&self, account_id: String) -> Result<(), CredentialStoreError> {
        self.store
            .remove(&account_id)
            .map_err(CredentialStoreError::from)
    }
}

impl std::fmt::Debug for SecretStore {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SecretStore")
            .finish_non_exhaustive()
    }
}

impl SecretStore {
    /// Opens the native keyring on the real accounts.
    ///
    /// A failure is surfaced because falling back to plaintext would violate the account-storage
    /// contract.
    pub(crate) fn open() -> Result<Self, OpenFailure> {
        KeyringItems::open(None).map(Self::over)
    }

    /// Opens the keyring on a **debug** namespace, keyed by the dev account's own name.
    ///
    /// Items written here carry a `namespace` attribute no real item has, so the two sets cannot
    /// see each other in either direction: a harness sign-in is kept across launches, and the
    /// developer's own accounts are neither read nor written by a run that connects a fixture.
    #[cfg(debug_assertions)]
    pub(crate) fn open_dev(namespace: &str) -> Result<Self, OpenFailure> {
        KeyringItems::open(Some(namespace.to_owned())).map(Self::over)
    }

    pub(crate) fn over(items: impl SecretItems + 'static) -> Self {
        Self {
            items: Box::new(items),
            index_lock: std::sync::Mutex::default(),
        }
    }

    #[cfg(any(test, debug_assertions))]
    pub(crate) fn configs(&self) -> Result<Vec<String>, KeyringError> {
        self.load().map(|stored| stored.configs)
    }

    /// Every stored config in index order, and the ids of those a plain-text keyring cut short.
    ///
    /// An error is a keyring that cannot say what is stored, or that refused what may be a mail
    /// account and gave up none that the core can read. An account that was refused beside one it
    /// can read, and one that is damaged, is handed on as it is or empty: the core leaves out and
    /// logs that one account, and purges nothing beside it. With only damaged ones the app opens
    /// on account setup. An id whose item is gone is skipped.
    ///
    /// When the accounts cannot be listed, those the index names are read one by one, and one is
    /// handed on as refused whatever they give: the index may name fewer than there are.
    pub(crate) fn load(&self) -> Result<StoredAccounts, KeyringError> {
        let mut stored = StoredAccounts::default();
        let mut refused = None;
        // Asked twice, so that a failure in passing leaves no account out.
        let listed = self
            .items
            .account_ids()
            .or_else(|_| self.items.account_ids())
            .unwrap_or_else(|error| {
                stored
                    .problems
                    .push(format!("the stored accounts could not be listed ({error})"));
                refused = Some(error);
                Listed::default()
            });
        let one_is_unread = refused.is_some() || listed.damaged;
        let order = self.index(&mut stored.problems).unwrap_or_else(|error| {
            stored.problems.push(format!(
                "the order of the accounts could not be read ({error})"
            ));
            Vec::new()
        });
        let mut reads_a_mail_account = false;
        for id in ordered(order, listed.ids) {
            let raw = match self.items.read(ItemName::Account(&id)) {
                Ok(Stored::Value(raw)) => raw,
                Ok(Stored::Nothing) => continue,
                Ok(Stored::Damaged) => {
                    stored
                        .problems
                        .push("a stored account is damaged and could not be decrypted".to_owned());
                    stored.configs.push(String::new());
                    continue;
                }
                Err(error) => {
                    stored
                        .problems
                        .push(format!("a stored account could not be read ({error})"));
                    stored.configs.push(String::new());
                    if !mailcal_bindings::is_reserved_id(&id) {
                        refused = Some(error);
                    }
                    continue;
                }
            };
            let cut_short = secret_encoding::is_cut_short(&raw);
            let config = secret_encoding::decode_config(raw);
            if mailcal_bindings::stored_account_is_readable(config.clone()) {
                reads_a_mail_account |= !mailcal_bindings::is_reserved_config(config.clone());
            } else if cut_short {
                // Removed only when the core itself would leave it out, not on the bytes alone.
                stored.cut_short.push(id);
            }
            stored.configs.push(config);
        }
        if one_is_unread && !stored.configs.iter().any(String::is_empty) {
            stored.configs.push(String::new());
        }
        match refused {
            Some(error) if !reads_a_mail_account => Err(error),
            _ => Ok(stored),
        }
    }

    /// Removes the accounts [`Self::load`] found cut short, after the launch that reported them.
    ///
    /// Their rest is gone for good, so keeping them would only report the same loss at every
    /// launch.
    pub(crate) fn forget_cut_short(&self, ids: &[String]) -> Result<(), KeyringError> {
        let _index = self.lock_index();
        for id in ids {
            self.items.delete(ItemName::Account(id))?;
        }
        self.rewrite_index(|kept| kept.retain(|id| !ids.contains(id)))
    }

    /// Held across every read-modify-write of the index: the core saves and removes accounts from
    /// its own threads while boot may be removing others.
    fn lock_index(&self) -> std::sync::MutexGuard<'_, ()> {
        self.index_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Stores `config` under `account_id`, in place of the one there. An error is an item that was
    /// not stored.
    ///
    /// Replacing an account's config never touches the index. A new account the index cannot name
    /// is found from its item, after those it does name, so that is no failure to report.
    pub(crate) fn save(&self, account_id: &str, config: &str) -> Result<(), KeyringError> {
        let _index = self.lock_index();
        let known = self
            .items
            .account_ids()
            .is_ok_and(|listed| listed.ids.iter().any(|id| id == account_id));
        let name = |ids: &mut Vec<String>| {
            if !ids.iter().any(|id| id == account_id) {
                ids.push(account_id.to_owned());
            }
        };
        self.items.write(
            ItemName::Account(account_id),
            &secret_encoding::encode(config.as_bytes()),
        )?;
        if !known && let Err(error) = self.rewrite_index(name) {
            log::warn!("secrets: an account was stored but not its place in the order ({error})");
        }
        Ok(())
    }

    /// Removes account `account_id`, and its id from the index.
    ///
    /// An index that cannot be read or written then keeps an id with no item, which
    /// [`Self::load`] skips: the account is gone all the same, so that is no failure to report.
    pub(crate) fn remove(&self, account_id: &str) -> Result<(), KeyringError> {
        let _index = self.lock_index();
        self.items.delete(ItemName::Account(account_id))?;
        if let Err(error) = self.rewrite_index(|ids| ids.retain(|id| id != account_id)) {
            log::warn!("secrets: an account was removed but not its place in the order ({error})");
        }
        Ok(())
    }

    /// The ids in the order they were added; empty when there is no index, or a damaged one.
    fn index(&self, problems: &mut Vec<String>) -> Result<Vec<String>, KeyringError> {
        let read = match self.items.read(ItemName::Index)? {
            Stored::Nothing => return Ok(Vec::new()),
            Stored::Damaged => Err("it could not be decrypted".to_owned()),
            Stored::Value(raw) => decode_index(raw),
        };
        Ok(read.unwrap_or_else(|error| {
            problems.push(format!("the order of the accounts is damaged ({error})"));
            Vec::new()
        }))
    }

    /// Writes the index anew from the items and the order it had, with `change` made to it. Items
    /// that cannot be listed add nothing to it, and one that cannot be read is left as it is.
    fn rewrite_index(&self, change: impl FnOnce(&mut Vec<String>)) -> Result<(), KeyringError> {
        let listed = self.items.account_ids().unwrap_or_default().ids;
        let mut problems = Vec::new();
        let mut ids = ordered(self.index(&mut problems)?, listed);
        for problem in problems {
            log::warn!("secrets: {problem}");
        }
        change(&mut ids);
        let raw =
            serde_json::to_vec(&ids).map_err(|error| KeyringError::Failed(error.to_string()))?;
        self.items
            .write(ItemName::Index, &secret_encoding::encode(&raw))
    }
}

/// `index`, then every listed id it does not name, oldest first, so an index that is lost, damaged
/// or short loses no account.
fn ordered(mut index: Vec<String>, listed: Vec<String>) -> Vec<String> {
    for id in listed {
        if !index.contains(&id) {
            index.push(id);
        }
    }
    index
}

fn decode_index(raw: Vec<u8>) -> Result<Vec<String>, String> {
    serde_json::from_slice(&secret_encoding::decode(raw)?).map_err(|error| error.to_string())
}

#[cfg(test)]
#[path = "secrets_tests.rs"]
mod tests;
