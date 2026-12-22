//! The one caller of the host's store: every write and erase of an account's credential, made
//! under a lock of that account's own.
//!
//! A refresh can rotate an account's token at any moment, so a document serialised before a write
//! may already carry a spent one by the time it lands, and then goes over the newer document. So
//! a write takes an account's **id**, and serialises what is in memory under the account's lock.
//!
//! **Lock order**: an account's lock here, then the lock of what is in memory (the registry's, the
//! Allodia account's, a Zoom sink's), never the other way round, and never two accounts' locks at
//! once. A change to several accounts is made in memory first, and each is stored after it. No
//! request is awaited under either, and nothing is signalled to the host.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
};

use super::AccountCredentialStore;
use crate::{
    MailcalError, SharedRegistry,
    account_registry::{Encoded, Registered},
};

/// See the module's own words.
pub(crate) struct CredentialWrites {
    store: Arc<dyn AccountCredentialStore>,
    registry: SharedRegistry,
    accounts: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

impl CredentialWrites {
    pub(crate) fn new(
        store: Arc<dyn AccountCredentialStore>,
        registry: &SharedRegistry,
    ) -> Arc<Self> {
        Arc::new(Self {
            store,
            registry: Arc::clone(registry),
            accounts: Mutex::default(),
        })
    }

    /// The accounts whose entries [`Self::store_account`] stores.
    pub(crate) const fn registry(&self) -> &SharedRegistry {
        &self.registry
    }

    /// Stores `id` as the registry holds it, and answers whether there was anything to store: an
    /// account that is not registered is not written, so a late write cannot bring back a removed
    /// one.
    ///
    /// # Errors
    ///
    /// Returns [`MailcalError::Config`] for an entry that could not be serialised and
    /// [`MailcalError::Connect`] when the host's store refused it.
    pub(crate) fn store_account(&self, id: &str) -> Result<bool, MailcalError> {
        self.store(id, || self.registry.to_store(id))
    }

    /// Stores what `document` answers, run under `id`'s lock; nothing for `None`.
    ///
    /// # Errors
    ///
    /// As [`Self::store_account`].
    pub(crate) fn store(
        &self,
        id: &str,
        document: impl FnOnce() -> Option<Encoded>,
    ) -> Result<bool, MailcalError> {
        self.locked(id, || self.persist(id, document()))
    }

    /// Stores `document`, a sign-in that replaces what `id` had, and then runs `adopt` to take it
    /// into memory, both under `id`'s lock. `adopt` is not run when the store refused it.
    ///
    /// # Errors
    ///
    /// Returns [`MailcalError::Connect`] when the host's store refused it.
    pub(crate) fn store_new<T>(
        &self,
        id: &str,
        document: String,
        adopt: impl FnOnce() -> T,
    ) -> Result<T, MailcalError> {
        self.locked(id, || {
            self.persist(id, Some(Ok(document)))?;
            Ok(adopt())
        })
    }

    /// Stores the entry `registered` wrote and lets go of the one it displaced. When that fails,
    /// the account is as [`Self::give_up`] leaves it.
    ///
    /// # Errors
    ///
    /// As [`Self::store_account`], and [`MailcalError::Config`] when the account was removed
    /// while the replacement connected.
    pub(crate) fn keep(&self, registered: &Registered) -> Result<(), MailcalError> {
        self.locked(registered.id(), || {
            let document = self.registry.replacement_to_store(registered);
            match self.persist(registered.id(), document) {
                Ok(true) => {
                    self.registry.keep(registered);
                    Ok(())
                }
                Ok(false) => Err(MailcalError::Config(
                    "the account was removed while it connected".to_owned(),
                )),
                Err(err) => {
                    // What this write left behind is not known, so the store is told again what
                    // the account goes back to. The refusal above is the one reported.
                    let _ = self.put_back(registered);
                    Err(err)
                }
            }
        })
    }

    /// Puts back the entry `registered` displaced and stores it, since a setting or a token may
    /// have changed meanwhile; an account that is new is only forgotten.
    ///
    /// # Errors
    ///
    /// As [`Self::store_account`]. The entry is back in memory either way.
    pub(crate) fn give_up(&self, registered: &Registered) -> Result<bool, MailcalError> {
        self.locked(registered.id(), || self.put_back(registered))
    }

    /// Erases what is stored for `id`, then runs `after` with whether that worked, both under
    /// `id`'s lock: what `after` takes out of memory is gone before any later write looks for it.
    ///
    /// # Errors
    ///
    /// Returns [`MailcalError::Connect`] when the host's store refused the delete.
    pub(crate) fn erase(&self, id: &str, after: impl FnOnce(bool)) -> Result<(), MailcalError> {
        self.locked(id, || {
            let erased = self.delete(id);
            after(erased.is_ok());
            erased
        })
    }

    /// Erases what is stored for the account `id`, which has left the registry. One added again
    /// since is left alone: what is stored is its own.
    ///
    /// # Errors
    ///
    /// As [`Self::erase`].
    pub(crate) fn erase_account(&self, id: &str) -> Result<(), MailcalError> {
        self.locked(id, || {
            if self.registry.to_store(id).is_some() {
                return Ok(());
            }
            self.delete(id)
        })
    }

    fn put_back(&self, registered: &Registered) -> Result<bool, MailcalError> {
        self.registry.give_up(registered);
        self.persist(registered.id(), self.registry.to_store(registered.id()))
    }

    fn persist(&self, id: &str, document: Option<Encoded>) -> Result<bool, MailcalError> {
        let Some(document) = document else {
            return Ok(false);
        };
        self.store
            .persist(id.to_owned(), document.map_err(MailcalError::Config)?)
            .map_err(|err| MailcalError::Connect(err.to_string()))?;
        Ok(true)
    }

    fn delete(&self, id: &str) -> Result<(), MailcalError> {
        self.store
            .delete(id.to_owned())
            .map_err(|err| MailcalError::Connect(err.to_string()))
    }

    /// Runs `write` under `id`'s lock. A write that panicked left nothing half done in here, so
    /// the next one goes ahead.
    fn locked<T>(&self, id: &str, write: impl FnOnce() -> T) -> T {
        let account = Arc::clone(
            self.accounts
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(id.to_owned())
                .or_default(),
        );
        let _writing = account.lock().unwrap_or_else(PoisonError::into_inner);
        write()
    }
}
