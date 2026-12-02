//! What the contacts list is narrowed to, and the pane of address books a desktop draws beside it
//! (`docs/contacts-pane.md`).
//!
//! The search text and the chosen address book are session state: a launch opens on every
//! contact. Which account groups are shut is a preference, persisted like the calendar pane's.

use std::collections::BTreeSet;

use engine_api::Provider;
use mailcal_account::Preferences;
use mailcal_viewmodel::{AccountBooks, AddressBookGroup, AddressBookRef, contacts_pane};

use crate::{App, Surface, preferences_file::PreferencesFile};

/// The contacts list's narrowing and the pane's shut groups.
pub(crate) struct ContactsView {
    query: String,
    selected: Option<AddressBookRef>,
    /// Boxed: the app is held by value in many futures.
    prefs: Box<Preferences>,
    file: PreferencesFile,
}

impl ContactsView {
    pub(crate) fn new(file: PreferencesFile) -> Self {
        Self {
            query: String::new(),
            selected: None,
            prefs: Box::new(file.load()),
            file,
        }
    }

    /// The active search text.
    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    pub(crate) fn set_query(&mut self, query: String) {
        self.query = query;
    }

    /// The address book the list is narrowed to, or `None` for every contact.
    pub(crate) const fn selected(&self) -> Option<&AddressBookRef> {
        self.selected.as_ref()
    }

    pub(crate) fn select(&mut self, book: Option<AddressBookRef>) {
        self.selected = book;
    }

    fn expanded(&self, account: &str) -> bool {
        self.prefs.contact_group_expanded(account)
    }

    /// Records whether `account`'s group is open, and persists it. Returns whether anything
    /// changed.
    fn set_expanded(&mut self, account: &str, expanded: bool) -> bool {
        if self.expanded(account) == expanded {
            return false;
        }
        self.prefs.set_contact_group_expanded(account, expanded);
        self.persist();
        true
    }

    /// Forgets a removed account's shut group, so a re-add opens showing its books.
    fn remove_account(&mut self, account: &str) {
        if self.prefs.remove_contact_group(account) {
            self.persist();
        }
    }

    /// Writes the shut groups back; only that field, so a sibling preference written meanwhile
    /// is not clobbered by this in-memory copy.
    fn persist(&self) {
        let collapsed = self.prefs.collapsed_contact_groups.clone();
        self.file.edit(move |on_disk| {
            on_disk.collapsed_contact_groups.clone_from(&collapsed);
        });
    }
}

impl<P: Provider> App<P> {
    /// Every account's address books as the pane lists them, in the account order. `holding` is
    /// the books that hold anybody the list would show.
    ///
    /// A selection naming a book the pane no longer lists (its account removed, the book gone
    /// from the server) is dropped here, so the list falls back to every contact rather than
    /// narrowing to something the person can no longer see.
    pub(crate) async fn address_book_groups(
        &self,
        holding: &BTreeSet<AddressBookRef>,
    ) -> Vec<AddressBookGroup> {
        let mut accounts = Vec::new();
        for account in self.account_handles().await {
            let books = self
                .engine
                .address_books(&account.id)
                .await
                .unwrap_or_else(|error| {
                    log::warn!("contacts pane: address-book read failed: {error}");
                    Vec::new()
                });
            if books.is_empty() {
                continue;
            }
            // What the connected adapters will accept, the authority `contact_targets` uses: a
            // book stored as writable is read-only while nothing connected writes to it.
            let writable = self
                .engine
                .contact_destinations(
                    self.connected_contacts(&account)
                        .iter()
                        .map(std::convert::AsRef::as_ref),
                )
                .into_iter()
                .map(|destination| destination.address_book)
                .collect();
            accounts.push(AccountBooks {
                expanded: self.contacts_view().expanded(account.id.as_str()),
                account: account.id.as_str().to_owned(),
                address: account.identity.email.clone(),
                books,
                writable,
            });
        }
        let mut view = self.contacts_view();
        let groups = contacts_pane::groups(accounts, holding, view.selected());
        if view
            .selected()
            .is_some_and(|book| !contacts_pane::lists(&groups, book))
        {
            log::info!("contacts pane: the chosen address book is gone; showing every contact");
            view.select(None);
        }
        groups
    }

    /// Narrows the list to one address book, or to every contact for `None`, and rebuilds.
    pub(crate) async fn select_address_book(&self, book: Option<AddressBookRef>) {
        self.contacts_view().select(book);
        self.contacts_generation
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.rebuild_contacts().await;
    }

    /// Opens or shuts one account's group in the contacts pane, and persists it. Redraws from
    /// the snapshot already held: nothing about the books changed.
    pub fn set_address_book_group_expanded(&self, account: &str, expanded: bool) {
        if !self.contacts_view().set_expanded(account, expanded) {
            return;
        }
        let mut snapshot = self.contacts.lock().expect("contacts mutex poisoned");
        for group in &mut snapshot.address_books {
            if group.account == account {
                group.expanded = expanded;
            }
        }
        drop(snapshot);
        self.observer.surface_changed(Surface::Contacts);
    }

    /// Forgets a removed account's shut group in the contacts pane.
    pub(crate) fn remove_account_contact_group(&self, account: &str) {
        self.contacts_view().remove_account(account);
    }

    pub(crate) fn contacts_view(&self) -> std::sync::MutexGuard<'_, ContactsView> {
        self.contacts_view
            .lock()
            .expect("contacts view mutex poisoned")
    }
}
