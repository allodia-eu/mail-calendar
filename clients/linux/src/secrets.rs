//! Per-account configuration storage in Secret Service (or oo7's Flatpak backend).

use std::sync::Arc;

use mailcal_bindings::{AccountCredentialStore, CredentialStoreError};

use crate::{
    secret_encoding,
    secret_items::{ItemName, KeyringItems, SecretItems},
};

/// What [`SecretStore::load`] read.
#[derive(Debug, Default)]
pub(crate) struct StoredAccounts {
    /// Every stored config, for the core to open or leave out.
    pub(crate) configs: Vec<String>,
    /// The accounts whose config a plain-text keyring cut short, beyond recovery.
    pub(crate) cut_short: Vec<String>,
    /// Whether an account is stored that the core cannot open and that is not beyond recovery, so
    /// a launch without accounts is not a first run.
    pub(crate) keeps_unread: bool,
    /// What went wrong without stopping the read, for the diagnostic log once there is one.
    pub(crate) problems: Vec<String>,
}

/// One secure item per account plus an ordered account-id index.
///
/// **The items are the accounts; the index is only their order.** Only an item that is not there
/// means nothing is stored. A keyring that does not answer is an error, and no index is ever
/// written from a failed read: that would drop every account it did not name.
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

impl AccountCredentialStore for SecretSink {
    fn persist(&self, account_id: String, config_toml: String) -> Result<(), CredentialStoreError> {
        // The message carries the store's reason, never the config or the token itself.
        self.store
            .save(&account_id, &config_toml)
            .map_err(CredentialStoreError::Store)
    }

    fn delete(&self, account_id: String) -> Result<(), CredentialStoreError> {
        self.store
            .remove(&account_id)
            .map_err(CredentialStoreError::Store)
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
    pub(crate) fn open() -> Result<Self, String> {
        KeyringItems::open(None).map(Self::over)
    }

    /// Opens the keyring on a **debug** namespace, keyed by the dev account's own name.
    ///
    /// Items written here carry a `namespace` attribute no real item has, so the two sets cannot
    /// see each other in either direction: a harness sign-in is kept across launches, and the
    /// developer's own accounts are neither read nor written by a run that connects a fixture.
    #[cfg(debug_assertions)]
    pub(crate) fn open_dev(namespace: &str) -> Result<Self, String> {
        KeyringItems::open(Some(namespace.to_owned())).map(Self::over)
    }

    pub(crate) fn over(items: impl SecretItems + 'static) -> Self {
        Self {
            items: Box::new(items),
            index_lock: std::sync::Mutex::default(),
        }
    }

    #[cfg(any(test, debug_assertions))]
    pub(crate) fn configs(&self) -> Result<Vec<String>, String> {
        self.load().map(|stored| stored.configs)
    }

    /// Every stored config in index order, and the ids of those a plain-text keyring cut short.
    ///
    /// An error is a keyring that cannot say what is stored, or that gives up none of it. An item
    /// that cannot be read or decoded beside one that can is handed on as an empty config: the core
    /// leaves out and logs that one account, and the rest still load. An id whose item is gone is
    /// skipped.
    pub(crate) fn load(&self) -> Result<StoredAccounts, String> {
        let mut stored = StoredAccounts::default();
        let mut refused = None;
        let mut answered = false;
        for id in self.ids(&mut stored.problems)? {
            let raw = match self.items.read(ItemName::Account(&id)) {
                Ok(Some(raw)) => {
                    answered = true;
                    raw
                }
                Ok(None) => continue,
                Err(error) => {
                    stored
                        .problems
                        .push(format!("a stored account could not be read ({error})"));
                    stored.keeps_unread = true;
                    stored.configs.push(String::new());
                    refused = Some(error);
                    continue;
                }
            };
            let cut_short = secret_encoding::is_cut_short(&raw);
            let config = secret_encoding::decode_config(raw);
            if !mailcal_bindings::stored_account_is_readable(config.clone()) {
                // Removed only when the core itself would leave it out, not on the bytes alone.
                if cut_short {
                    stored.cut_short.push(id);
                } else if !mailcal_bindings::is_reserved_config(config.clone()) {
                    stored.keeps_unread = true;
                }
            }
            stored.configs.push(config);
        }
        match refused {
            Some(error) if !answered => Err(error),
            _ => Ok(stored),
        }
    }

    /// Removes the accounts [`Self::load`] found cut short, after the launch that reported them.
    ///
    /// Their rest is gone for good, so keeping them would only report the same loss at every
    /// launch.
    pub(crate) fn forget_cut_short(&self, ids: &[String]) -> Result<(), String> {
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

    /// Stores `config` under `account_id`, in place of the one there.
    ///
    /// Replacing an account's config never touches the index, so a rotated token is kept whatever
    /// state the index is in. A new account whose index entry cannot be written is taken back out,
    /// because the core tells the person that a refused add stored nothing.
    pub(crate) fn save(&self, account_id: &str, config: &str) -> Result<(), String> {
        let _index = self.lock_index();
        let item = ItemName::Account(account_id);
        let known = match self.items.account_ids() {
            Ok(stored) => stored.iter().any(|id| id == account_id),
            // Listing is not the only way to know it: the index names every account it can.
            Err(error) => match self.items.read(ItemName::Index)?.map(decode_index) {
                Some(Ok(index)) if index.iter().any(|id| id == account_id) => true,
                _ => return Err(error),
            },
        };
        self.items
            .write(item, &secret_encoding::encode(config.as_bytes()))?;
        if known {
            return Ok(());
        }
        let indexed = self.rewrite_index(|ids| {
            ids.retain(|id| id != account_id);
            ids.push(account_id.to_owned());
        });
        if indexed.is_err() {
            // The add is reported as failed either way, with the reason that failed it.
            let _ = self.items.delete(item);
        }
        indexed
    }

    /// Removes account `account_id`, and its id from the index.
    ///
    /// An index that cannot be read or written then keeps an id with no item, which
    /// [`Self::load`] skips: the account is gone all the same, so that is no failure to report.
    pub(crate) fn remove(&self, account_id: &str) -> Result<(), String> {
        let _index = self.lock_index();
        self.items.delete(ItemName::Account(account_id))?;
        if let Err(error) = self.rewrite_index(|ids| ids.retain(|id| id != account_id)) {
            log::warn!("secrets: a removed account is still in the list of accounts ({error})");
        }
        Ok(())
    }

    /// Every stored account's id: the index's, in its order, then any item it does not name, oldest
    /// first, so an index that is lost, damaged or short loses no account.
    fn ids(&self, problems: &mut Vec<String>) -> Result<Vec<String>, String> {
        let index = match self.items.read(ItemName::Index)?.map(decode_index) {
            Some(Ok(index)) => Some(index),
            Some(Err(error)) => {
                problems.push(format!("the list of accounts is damaged ({error})"));
                None
            }
            None => None,
        };
        match (self.items.account_ids(), index) {
            (Ok(stored), index) => {
                let mut ids = index.unwrap_or_default();
                for id in stored {
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
                Ok(ids)
            }
            (Err(error), Some(index)) => {
                problems.push(format!("the stored accounts could not be listed ({error})"));
                Ok(index)
            }
            // With no index either, nothing stored and everything lost look the same.
            (Err(error), None) => Err(error),
        }
    }

    fn rewrite_index(&self, change: impl FnOnce(&mut Vec<String>)) -> Result<(), String> {
        let mut problems = Vec::new();
        let ids = self.ids(&mut problems);
        for problem in problems {
            log::warn!("secrets: {problem}");
        }
        let mut ids = ids?;
        change(&mut ids);
        let raw = serde_json::to_vec(&ids).map_err(|error| error.to_string())?;
        self.items
            .write(ItemName::Index, &secret_encoding::encode(&raw))
    }
}

fn decode_index(raw: Vec<u8>) -> Result<Vec<String>, String> {
    serde_json::from_slice(&secret_encoding::decode(raw)?).map_err(|error| error.to_string())
}

#[cfg(test)]
#[path = "secrets_tests.rs"]
mod tests;
