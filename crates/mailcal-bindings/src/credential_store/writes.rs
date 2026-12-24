//! The one caller of the host's store: every write and erase of an account's credential, made
//! under a lock of that account's own.
//!
//! A refresh can rotate an account's token at any moment, so a document serialised before a write
//! may already carry a spent one by the time it lands, and then goes over the newer document. So
//! a write takes an account's **id**, and serialises what is in memory under the account's lock.
//!
//! The lock is the account's in the whole process, and so is what is serialised: two cores over
//! one data directory store the same entry
//! ([`StoredAccounts`](crate::account_registry::StoredAccounts), which has the lock order). A
//! change to several accounts is made in memory first, and each is stored after it. No request is
//! awaited under a lock, and nothing is signalled to the host.

use std::sync::{Arc, atomic::AtomicBool};

use mailcal_account::SignInNumber;

use super::{AccountCredentialStore, CredentialStoreError};
use crate::{
    MailcalError, SharedRegistry,
    account_registry::{Documents, Encoded, Gone, Registered},
    under_way::Count,
};

/// See the module's own words.
pub(crate) struct CredentialWrites {
    store: Arc<dyn AccountCredentialStore>,
    registry: SharedRegistry,
    /// The attempts somebody waits for, one at a time.
    pub(super) attempt: Count,
    /// Whether whoever waited for the store last had no answer from it in time.
    pub(super) given_up: AtomicBool,
    #[cfg(test)]
    pub(crate) clock: super::held_store::Clock,
}

impl CredentialWrites {
    pub(crate) fn new(
        store: Arc<dyn AccountCredentialStore>,
        registry: &SharedRegistry,
    ) -> Arc<Self> {
        Arc::new(Self {
            store,
            registry: Arc::clone(registry),
            attempt: Count::default(),
            given_up: AtomicBool::new(false),
            #[cfg(test)]
            clock: super::held_store::Clock::default(),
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

    /// [`Self::store_account`] while the account's sign-in is `sign_in`: nothing is stored when it
    /// has another by now, or is still being tried with that one.
    ///
    /// # Errors
    ///
    /// As [`Self::store_account`].
    pub(crate) fn store_sign_in(
        &self,
        id: &str,
        sign_in: SignInNumber,
    ) -> Result<bool, MailcalError> {
        self.store(id, || self.registry.sign_in_to_store(id, sign_in))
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
        self.changing(id, || self.persist(id, document()))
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
        self.changing(id, || {
            self.write(id, &document).map_err(not_stored)?;
            self.documents().stored(id, &document);
            Ok(adopt())
        })
    }

    /// Stores the account `registered` is and makes it the one its id has. When that fails, the
    /// account and what is stored for it are as they were.
    ///
    /// # Errors
    ///
    /// [`KeepError`]: whether the store refused it, or there was nothing left to keep.
    pub(crate) fn keep(&self, registered: &Registered) -> Result<(), KeepError> {
        let id = registered.id();
        self.changing(id, || {
            let document = self
                .registry
                .replacement_to_store(registered)
                .map_err(KeepError::Gone)?
                .map_err(|err| KeepError::Store(MailcalError::Config(err)))?;
            if let Err(err) = self.write(id, &document) {
                // What this write left behind is not known, so the store is told again what the
                // account goes back to. The refusal above is the one reported. With no account to
                // go back to nothing is erased: the store may hold one the launch could not read.
                // One a person declined left nothing, and telling the store would ask them again.
                if !err.is_declined() {
                    let _ = self.persist(id, self.registry.to_store(id));
                }
                return Err(KeepError::Store(not_stored(err)));
            }
            self.documents().stored(id, &document);
            self.registry.keep(registered);
            Ok(())
        })
    }

    /// Erases what is stored for `id` if `still` says it is what was meant, then runs `after`, all
    /// under `id`'s lock. When the store refused the delete the account stays in use: `after` is
    /// not run, and what is still to be stored of it stays so.
    ///
    /// # Errors
    ///
    /// Returns [`MailcalError::Connect`] when the host's store refused the delete.
    pub(crate) fn erase_if(
        &self,
        id: &str,
        still: impl FnOnce() -> bool,
        after: impl FnOnce(),
    ) -> Result<(), MailcalError> {
        self.changing(id, || {
            if still() {
                self.erase_stored(id).map_err(not_stored)?;
                after();
            }
            Ok(())
        })
    }

    /// Erases what is stored for `id`, then runs `after` with whether that worked, both under
    /// `id`'s lock: what `after` takes out of memory is gone before any later write looks for it.
    /// An erase the store refused is made again ([`Self::keep_trying`]), so this is for an account
    /// that is given up either way.
    ///
    /// # Errors
    ///
    /// Returns [`MailcalError::Connect`] when the host's store refused the delete.
    pub(crate) fn erase(&self, id: &str, after: impl FnOnce(bool)) -> Result<(), MailcalError> {
        self.changing(id, || {
            let erased = self.delete(id);
            after(erased.is_ok());
            erased
        })
    }

    /// Erases what is stored for the account `id`, which has left the registry. One added again and
    /// kept since is left alone: what is stored is its own. One still being tried has stored
    /// nothing yet.
    ///
    /// # Errors
    ///
    /// As [`Self::erase`].
    pub(crate) fn erase_account(&self, id: &str) -> Result<(), MailcalError> {
        self.changing(id, || {
            if self.registry.to_store(id).is_some() {
                return Ok(());
            }
            self.delete(id)
        })
    }

    /// Stores `document`. It is what the account has to be opened from next whether or not the
    /// store took it, so it is noted either way, and offered again when it was refused
    /// ([`Self::keep_trying`]). One the store still has, after a person declined a change to it, is
    /// not written again.
    fn persist(&self, id: &str, document: Option<Encoded>) -> Result<bool, MailcalError> {
        let Some(document) = document else {
            return Ok(false);
        };
        let document = document.map_err(MailcalError::Config)?;
        self.documents().supersede(id, &document);
        // A person declined a change that has been undone since, so there is nothing to ask about.
        if self.documents().is_undone(id) {
            self.documents().settle(id);
            return Ok(true);
        }
        if let Err(err) = self.write(id, &document) {
            self.documents().refuse(id, err.is_declined());
            return Err(not_stored(err));
        }
        self.documents().taken(id);
        Ok(true)
    }

    pub(super) fn write(&self, id: &str, document: &str) -> Result<(), CredentialStoreError> {
        self.store.persist(id.to_owned(), document.to_owned())
    }

    /// Erases `id`, which is gone whether or not the store erased it: a refused document would
    /// bring it back, so none is offered any more, and a refused erase is made again.
    fn delete(&self, id: &str) -> Result<(), MailcalError> {
        self.erase_stored(id).map_err(|err| {
            self.documents().settle(id);
            self.documents().refuse_erase(id, err.is_declined());
            not_stored(err)
        })
    }

    pub(super) fn erase_stored(&self, id: &str) -> Result<(), CredentialStoreError> {
        self.store.delete(id.to_owned())?;
        self.documents().erased(id);
        Ok(())
    }

    pub(crate) fn documents(&self) -> &Arc<Documents> {
        self.registry.accounts().documents()
    }

    /// Runs `change`, a write or an erase of `id`, under its lock. It counts as under way from
    /// before it has the lock, for whoever closes the app meanwhile. While the last document of
    /// `id` is one a person declined, `change` offers the store that account, so a Retry pressed
    /// meanwhile asks nobody a second time.
    pub(super) fn changing<T>(&self, id: &str, change: impl FnOnce() -> T) -> T {
        let _under_way = self.documents().begin_change();
        self.registry.accounts().writing(id, || {
            let _offering = self.documents().begin_write(id);
            change()
        })
    }
}

#[expect(clippy::needless_pass_by_value, reason = "it is used as a function")]
fn not_stored(err: CredentialStoreError) -> MailcalError {
    MailcalError::Connect(err.to_string())
}

/// Why an account that connected was not kept.
#[derive(Debug)]
pub(crate) enum KeepError {
    /// Nothing was stored for it: it was removed, or signed in again, meanwhile.
    Gone(Gone),
    /// The host's store did not take it, or its config could not be serialised.
    Store(MailcalError),
}

impl From<KeepError> for MailcalError {
    fn from(err: KeepError) -> Self {
        match err {
            KeepError::Gone(Gone::Removed) => {
                Self::Config("the account was removed while it connected".to_owned())
            }
            KeepError::Gone(Gone::Superseded) => {
                Self::Config("the account was signed in again while it connected".to_owned())
            }
            KeepError::Store(err) => err,
        }
    }
}
