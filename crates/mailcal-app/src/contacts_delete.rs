//! Deleting one source card of a person (`docs/contacts.md` §3).
//!
//! A part of [`crate::contacts_write`], whose rules it keeps: a write names a card, never a
//! person, and goes only through an adapter connected now that writes to a book the card is in.
//! The person disappears when its last card does; until then it stays, holding the cards that
//! were not named.

use std::time::Instant;

use engine_api::{AccountId, ApiError, Provider};

use crate::{App, ContactWriteStatus, helpers::generated_idempotency};

impl<P: Provider> App<P> {
    /// Deletes the card `card` of `account`, found among `person`'s cards, then refreshes the list.
    ///
    /// Refused without sending anything when the card is not one of the person's, its account is
    /// gone, or nothing connected now can write it. The core never sends a delete twice: one whose
    /// answer was lost settles as [`ContactWriteStatus::DeleteUnconfirmed`] for the next sync to
    /// decide.
    pub(crate) async fn delete_contact(&self, person: String, account: String, card: String) {
        self.set_contact_write_status(ContactWriteStatus::Deleting);
        let Some(base) = self.stored_card(&person, &account, &card).await else {
            log::warn!("delete_contact: no such card in that account, nothing was deleted");
            self.set_contact_write_status(ContactWriteStatus::NotDeleted);
            return;
        };
        let Ok(account) = AccountId::try_from(account.as_str()) else {
            log::warn!("delete_contact: the host passed an id that is not an account id");
            self.set_contact_write_status(ContactWriteStatus::NotDeleted);
            return;
        };
        let Some(handle) = self.account_handle(&account).await else {
            log::warn!("delete_contact: the card's account is no longer configured");
            self.set_contact_write_status(ContactWriteStatus::NotDeleted);
            return;
        };
        let Some(provider) = self.card_adapter(&handle, &base) else {
            log::warn!("delete_contact: the card's book has no writable adapter connected");
            self.set_contact_write_status(ContactWriteStatus::NotDeleted);
            return;
        };
        let started = Instant::now();
        let status = match self
            .engine
            .delete_contact(provider, &account, &generated_idempotency(), &base)
            .await
        {
            Ok(delete) => {
                log::info!(
                    "delete_contact: deleted for [{}] in {}ms",
                    mailcal_account::account_log_handle(account.as_str()),
                    started.elapsed().as_millis(),
                );
                // The delete landed. A reconcile that failed leaves the card listed until the
                // next sync, which is what "could not confirm" says; the same rule a save keeps.
                match super::settle(delete.reconciled) {
                    ContactWriteStatus::Unconfirmed => ContactWriteStatus::DeleteUnconfirmed,
                    _ => ContactWriteStatus::Deleted,
                }
            }
            Err(error) => {
                log::warn!(
                    "delete_contact: failed for [{}] in {}ms: {error}",
                    mailcal_account::account_log_handle(account.as_str()),
                    started.elapsed().as_millis(),
                );
                delete_status(&error)
            }
        };
        self.rebuild_contacts().await;
        self.set_contact_write_status(status);
    }
}

/// The contact status a failed delete settles: one that may have landed is unconfirmed, never
/// sent again.
fn delete_status(error: &ApiError) -> ContactWriteStatus {
    if error.may_have_applied() {
        ContactWriteStatus::DeleteUnconfirmed
    } else {
        ContactWriteStatus::NotDeleted
    }
}
