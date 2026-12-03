//! Asking a connected account which stores its sign-in opens besides its own
//! (`docs/shared-mailboxes.md`). Nothing here is kept: the answer is the server's, read when
//! Settings asks.
//!
//! Each use is asked of the provider that serves it, its mailbox for mail, its calendar for
//! calendars and its address book for contacts, because each provider reports the stores it can
//! open: an IMAP sign-in's CalDAV half finds calendar homes its IMAP half knows nothing of, and a
//! Microsoft calendar is checked by a calendar probe, not an Inbox one. What they answer is one
//! list: a store several report under one handle, a JMAP account, a Microsoft address or a DAV
//! principal, is one store holding what each found. Each store's
//! [`SharedAccount::domains`] says what it holds of what was asked, which is what switching it on
//! opens.

use engine_api::{
    AccountId, ApiError, ContactsProvider, FailureClass, Provider, SharedAccount, SharedAccounts,
    StoreDomains, SyncError,
};
use mailcal_account::{SharedUse, SharedUses};

use crate::App;

/// What an account's sign-in can say about the stores it opens besides its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SharedStoreOffer {
    /// None of the providers asked is connected, so there is nothing to ask yet.
    NotConnected,
    /// The servers list them. A server that lists them for one of the uses asked but did not
    /// answer leaves that use in `unanswered`: what it would have listed is not among `stores`,
    /// and is not known to be gone.
    Listed {
        /// What the servers that answered listed.
        stores: Vec<SharedAccount>,
        /// The uses whose server lists them and did not answer.
        unanswered: SharedUses,
    },
    /// The servers list none, but answer for an address the person types.
    ByAddress,
    /// The servers have no way to open one.
    Unsupported,
}

/// What the servers said of an address the person typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SharedStoreLookup {
    /// A store the sign-in opens.
    Found(SharedAccount),
    /// Nothing the sign-in can open answers to it, or it is not an address. The server will not
    /// say which of "no such store" and "not shared with you" it is.
    NotOpenable,
    /// None of the providers asked is connected, so there is nothing to ask yet.
    NotConnected,
}

impl<P: Provider> App<P> {
    /// Which of `uses` `account` has a live provider for, to ask which stores it opens: what
    /// [`App::shared_store_offer`] answers [`SharedStoreOffer::NotConnected`] without. Never waits
    /// on the account list's lock, so a UI thread may ask it.
    pub fn live_shared_uses(&self, account: &AccountId, uses: SharedUses) -> SharedUses {
        uses.iter()
            .filter(|kind| match kind {
                SharedUse::Mail => self.accounts.has_mailbox(account),
                SharedUse::Calendar => self.accounts.has_calendar(account),
                SharedUse::Contacts => self.accounts.has_contacts(account),
            })
            .collect()
    }

    /// Which stores `account`'s sign-in opens besides its own that hold any of `uses`, asked of
    /// its live provider for each.
    ///
    /// A server that lists them outranks one that answers by address, which outranks one that
    /// has no way: the list is what can be drawn, and an address field beside it would offer
    /// what the list already holds.
    ///
    /// One server not answering does not hide what another listed: the list is drawn with its
    /// use marked unanswered.
    ///
    /// # Errors
    ///
    /// Returns the engine's error when a server was asked and did not answer, and no other
    /// listed any.
    pub async fn shared_store_offer(
        &self,
        account: &AccountId,
        uses: SharedUses,
    ) -> Result<SharedStoreOffer, ApiError> {
        let Some(handle) = self.account_handle(account).await else {
            return Ok(SharedStoreOffer::NotConnected);
        };
        let (mut listed, mut by_address, mut connected) = (None, false, false);
        let (mut unanswered, mut failed) = (SharedUses::default(), None);
        for kind in uses.iter() {
            let Some(provider) = asked_of(&handle, kind) else {
                continue;
            };
            connected = true;
            match provider.shared_accounts() {
                SharedAccounts::Unsupported => {}
                SharedAccounts::ByAddress => by_address = true,
                SharedAccounts::Enumerable => match self.list_of(provider).await {
                    Ok(found) => {
                        let all = listed.get_or_insert_with(Vec::new);
                        for store in found {
                            merge(all, store, kind);
                        }
                    }
                    Err(err) => {
                        unanswered = unanswered.with(kind);
                        failed.get_or_insert(err);
                    }
                },
            }
        }
        Ok(match (listed, failed) {
            (Some(stores), _) => SharedStoreOffer::Listed { stores, unanswered },
            (None, Some(err)) => return Err(err),
            (None, None) if by_address => SharedStoreOffer::ByAddress,
            (None, None) if connected => SharedStoreOffer::Unsupported,
            (None, None) => SharedStoreOffer::NotConnected,
        })
    }

    /// The store at `address`, asked of `account`'s live provider for each of `uses`; found when
    /// any of them opens it, holding what each that did found. One provider's failure does not
    /// hide what another found: a grant from before shared calendars opens a mailbox whose
    /// calendar its calendar probe is refused.
    ///
    /// # Errors
    ///
    /// Returns the engine's error when no provider found the store and one did not answer, or
    /// refused the sign-in.
    pub async fn resolve_shared_store(
        &self,
        account: &AccountId,
        uses: SharedUses,
        address: &str,
    ) -> Result<SharedStoreLookup, ApiError> {
        let Some(handle) = self.account_handle(account).await else {
            return Ok(SharedStoreLookup::NotConnected);
        };
        let (mut found, mut connected, mut failed) = (Vec::new(), false, None);
        for kind in uses.iter() {
            let Some(provider) = asked_of(&handle, kind) else {
                continue;
            };
            connected = true;
            match self.resolve_of(provider, address).await {
                Ok(store) => merge(&mut found, store, kind),
                Err(ApiError::InvalidInput(_)) => {}
                Err(ApiError::Sync(SyncError::Provider(err)))
                    if err.class() == FailureClass::Permanent => {}
                Err(err) => {
                    failed.get_or_insert(err);
                }
            }
        }
        // Each provider that opens it answers under the address it was asked, so one handle.
        Ok(match (found.into_iter().next(), failed) {
            (Some(store), _) => SharedStoreLookup::Found(store),
            (None, Some(err)) => return Err(err),
            (None, None) if connected => SharedStoreLookup::NotOpenable,
            (None, None) => SharedStoreLookup::NotConnected,
        })
    }

    async fn list_of(&self, asked: Asked<'_, P>) -> Result<Vec<SharedAccount>, ApiError> {
        match asked {
            Asked::Own(provider) => self.engine.list_shared_accounts(provider).await,
            Asked::Contacts(provider) => self.engine.list_shared_accounts(provider).await,
        }
    }

    async fn resolve_of(
        &self,
        asked: Asked<'_, P>,
        address: &str,
    ) -> Result<SharedAccount, ApiError> {
        match asked {
            Asked::Own(provider) => self.engine.resolve_shared_account(provider, address).await,
            Asked::Contacts(provider) => {
                self.engine.resolve_shared_account(provider, address).await
            }
        }
    }
}

/// The provider a use is asked of: the account's own type for mail and calendars, a contacts
/// adapter for address books.
enum Asked<'a, P> {
    Own(&'a P),
    // The box is what implements `Provider`, which the engine's listing takes sized.
    #[allow(clippy::borrowed_box)]
    Contacts(&'a Box<dyn ContactsProvider>),
}

// By hand: a derive would ask `P: Copy`, and only the references are copied.
impl<P> Clone for Asked<'_, P> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<P> Copy for Asked<'_, P> {}

impl<P: Provider> Asked<'_, P> {
    fn shared_accounts(self) -> SharedAccounts {
        match self {
            Self::Own(provider) => provider.connection_info(),
            Self::Contacts(provider) => provider.connection_info(),
        }
        .capabilities
        .shared_accounts()
    }
}

/// The provider `account` is asked of for `kind`: its mailbox for mail, its calendar for
/// calendars, its first address book for contacts (every one of a sign-in's address books
/// answers for the same credential).
fn asked_of<P>(account: &crate::Account<P>, kind: SharedUse) -> Option<Asked<'_, P>> {
    match kind {
        SharedUse::Mail => account.providers.first().map(Asked::Own),
        SharedUse::Calendar => account.calendar_provider.as_ref().map(Asked::Own),
        SharedUse::Contacts => account.contact_providers.first().map(Asked::Contacts),
    }
}

/// Adds `store`, reported by the provider asked for `kind`, to `into`: `kind` joined to what the
/// store already there under its handle holds, or a store of its own holding `kind` alone. A
/// provider reports whatever it serves of a store, and only `kind` was asked of this one. A store
/// that does not hold `kind` is not one this provider opens for it: a server lists every store the
/// sign-in opens, a colleague's calendar among them, and one without mail is no mailbox.
fn merge(into: &mut Vec<SharedAccount>, mut store: SharedAccount, kind: SharedUse) {
    let asked = StoreDomains::of(kind.domain());
    if !store.domains.contains(kind.domain()) {
        return;
    }
    if let Some(kept) = into.iter_mut().find(|kept| kept.handle == store.handle) {
        kept.domains = kept.domains.union(asked);
    } else {
        store.domains = asked;
        into.push(store);
    }
}

#[cfg(test)]
#[path = "shared_stores_tests.rs"]
mod tests;
