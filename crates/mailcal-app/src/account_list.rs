//! The live account list, and what a UI thread may read of it without waiting on its lock.
//!
//! The list itself sits behind an await-safe `RwLock`, which a reader holding it across a network
//! round trip keeps from a writer, and a writer queued behind that reader keeps from every later
//! reader. A screen drawn on a UI thread cannot wait on that (`docs/waiting.md` rule 4), so every
//! write leaves a copy of what such a screen reads, the order and which accounts have a live
//! mailbox or calendar, behind a lock nothing holds across an `.await`.

use std::{
    ops::{Deref, DerefMut},
    sync::{Arc, Mutex},
};

use engine_api::{AccountId, MeetingService};
use tokio::sync::{RwLock, RwLockReadGuard, RwLockWriteGuard};

use super::Account;
use crate::calendar_ops::unanswered_meetings::UnansweredMeetings;

/// One account as the copy keeps it.
#[derive(Debug, Clone)]
struct Listed {
    id: AccountId,
    connected: Connected,
    /// Whether it is used for mail, connected or not: what sends mail under its address.
    uses_mail: bool,
    /// Its address.
    email: String,
}

/// What of an account is connected: each a provider to ask.
#[derive(Debug, Clone, Copy)]
#[allow(clippy::struct_field_names)] // The parts of an account, not a repeated prefix.
struct Connected {
    mailbox: bool,
    calendar: bool,
    contacts: bool,
}

/// An account used for video meetings alone, a Zoom account (`docs/conferencing.md` rule 17): no
/// mailbox, calendar or address book, so none of the list's readers sees it.
#[derive(Clone)]
pub(crate) struct MeetingAccount {
    pub(crate) id: AccountId,
    /// What a person reads it by.
    pub(crate) address: String,
    pub(crate) meetings: Arc<dyn MeetingService>,
}

/// The accounts the app drives, in the order the host stored them.
pub(crate) struct AccountList<P> {
    live: RwLock<Vec<Arc<Account<P>>>>,
    listed: Mutex<Vec<Listed>>,
    /// The accounts used for video meetings alone, in the order they were connected. Held apart,
    /// behind a lock nothing holds across an `.await`.
    meeting_only: Mutex<Vec<MeetingAccount>>,
    /// The meetings asked of any of them, or of an account here, that were not made.
    pub(crate) unanswered_meetings: UnansweredMeetings,
}

impl<P> AccountList<P> {
    pub(crate) fn new(accounts: Vec<Arc<Account<P>>>) -> Self {
        let listed = Mutex::new(listed(&accounts));
        Self {
            live: RwLock::new(accounts),
            listed,
            meeting_only: Mutex::default(),
            unanswered_meetings: UnansweredMeetings::default(),
        }
    }

    /// The accounts used for video meetings alone.
    pub(crate) fn meeting_only(&self) -> Vec<MeetingAccount> {
        self.meetings_held().clone()
    }

    /// Adds `account`, in the place of one with its id.
    pub(crate) fn connect_meeting_only(&self, account: MeetingAccount) {
        let mut held = self.meetings_held();
        match held.iter_mut().find(|held| held.id == account.id) {
            Some(slot) => *slot = account,
            None => held.push(account),
        }
    }

    /// Takes the account `id` out; whether it was there.
    pub(crate) fn disconnect_meeting_only(&self, id: &AccountId) -> bool {
        let mut held = self.meetings_held();
        let before = held.len();
        held.retain(|account| account.id != *id);
        held.len() != before
    }

    fn meetings_held(&self) -> std::sync::MutexGuard<'_, Vec<MeetingAccount>> {
        self.meeting_only.lock().expect("meeting accounts poisoned")
    }

    pub(crate) async fn read(&self) -> RwLockReadGuard<'_, Vec<Arc<Account<P>>>> {
        self.live.read().await
    }

    pub(crate) fn try_read(
        &self,
    ) -> Result<RwLockReadGuard<'_, Vec<Arc<Account<P>>>>, tokio::sync::TryLockError> {
        self.live.try_read()
    }

    /// The list to change; the copy follows it when the guard is dropped.
    pub(crate) async fn write(&self) -> ListWriteGuard<'_, P> {
        ListWriteGuard {
            guard: self.live.write().await,
            listed: &self.listed,
        }
    }

    /// Every account's id, in order, as the last change to the list left it. Never waits on the
    /// list's lock.
    pub(crate) fn ids(&self) -> Vec<AccountId> {
        self.copy().iter().map(|listed| listed.id.clone()).collect()
    }

    /// Whether `id` has a connected mailbox, as the last change to the list left it. Never waits
    /// on the list's lock.
    pub(crate) fn has_mailbox(&self, id: &AccountId) -> bool {
        self.copy()
            .iter()
            .any(|listed| listed.id == *id && listed.connected.mailbox)
    }

    /// Whether `id` has a connected calendar, as the last change to the list left it. Never waits
    /// on the list's lock.
    pub(crate) fn has_calendar(&self, id: &AccountId) -> bool {
        self.copy()
            .iter()
            .any(|listed| listed.id == *id && listed.connected.calendar)
    }

    /// Whether `id` has a connected address book, as the last change to the list left it. Never
    /// waits on the list's lock.
    pub(crate) fn has_contacts(&self, id: &AccountId) -> bool {
        self.copy()
            .iter()
            .any(|listed| listed.id == *id && listed.connected.contacts)
    }

    /// Every account used for mail, by id and address, in order, as the last change to the list
    /// left it. Never waits on the list's lock.
    pub(crate) fn senders(&self) -> Vec<(AccountId, String)> {
        self.copy()
            .iter()
            .filter(|listed| listed.uses_mail)
            .map(|listed| (listed.id.clone(), listed.email.clone()))
            .collect()
    }

    fn copy(&self) -> std::sync::MutexGuard<'_, Vec<Listed>> {
        self.listed.lock().expect("account list copy poisoned")
    }
}

fn listed<P>(accounts: &[Arc<Account<P>>]) -> Vec<Listed> {
    accounts
        .iter()
        .map(|account| Listed {
            id: account.id.clone(),
            connected: Connected {
                mailbox: !account.providers.is_empty(),
                calendar: account.calendar_provider.is_some(),
                contacts: !account.contact_providers.is_empty(),
            },
            uses_mail: account.uses_mail,
            email: account.identity.email.clone(),
        })
        .collect()
}

/// The list held for a change: written through as the `Vec` it guards, and copied for the
/// readers that may not wait when it is let go.
pub(crate) struct ListWriteGuard<'a, P> {
    guard: RwLockWriteGuard<'a, Vec<Arc<Account<P>>>>,
    listed: &'a Mutex<Vec<Listed>>,
}

impl<P> Deref for ListWriteGuard<'_, P> {
    type Target = Vec<Arc<Account<P>>>;

    fn deref(&self) -> &Self::Target {
        &self.guard
    }
}

impl<P> DerefMut for ListWriteGuard<'_, P> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.guard
    }
}

impl<P> Drop for ListWriteGuard<'_, P> {
    fn drop(&mut self) {
        // Copied while the list is still held, so two changes cannot leave their copies in the
        // other order.
        let copy = listed(&self.guard);
        *self
            .listed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = copy;
    }
}
