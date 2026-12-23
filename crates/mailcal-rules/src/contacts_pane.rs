//! The contacts pane on a desktop: every account's address books under its address, and which one
//! the list beside it is narrowed to (`docs/contacts-pane.md`).
//!
//! A pure projection: the app hands in each account's discovered books, which of them an adapter
//! can write to now, and which hold anybody the list would show; this decides which books are
//! listed, in what order, and which is selected.

use std::collections::BTreeSet;

use engine_core::{
    contact::{AddressBook, ContactSourceClass},
    ids::AddressBookId,
};

use crate::contacts::sort_key;

/// One address book, named by its account and its provider id.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AddressBookRef {
    /// The account holding the book.
    pub account: String,
    /// The book's provider id, unique within its account.
    pub address_book: String,
}

/// One account's address books, as the pane draws them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddressBookGroup {
    /// The account's id.
    pub account: String,
    /// The account's address: the heading a person reads.
    pub address: String,
    /// Whether the group shows its books; open until the person shuts it.
    pub expanded: bool,
    /// Its books: the account's default first, then by name.
    pub books: Vec<AddressBookRow>,
}

/// One address book in the pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddressBookRow {
    /// The account holding the book.
    pub account: String,
    /// The book's provider id, passed back to select it.
    pub id: String,
    /// The server's name for the book, empty when it gave none; the client words that case.
    pub name: String,
    /// Whether a new contact can be saved into it now.
    pub can_write: bool,
    /// Whether the list is narrowed to this book.
    pub selected: bool,
}

/// What the pane is built from for one account.
#[derive(Debug, Clone)]
pub struct AccountBooks {
    /// The account's id.
    pub account: String,
    /// The account's address.
    pub address: String,
    /// Whether its group is open.
    pub expanded: bool,
    /// Every book its last sync discovered.
    pub books: Vec<AddressBook>,
    /// The books an adapter connected to the account writes to.
    pub writable: BTreeSet<AddressBookId>,
}

/// The pane's groups, in the order `accounts` is given.
///
/// A book is listed when it holds personal contacts (the class the list shows) and either holds
/// somebody the list would show (`holding`) or can be written, so a new, empty book is there to
/// pick while a read-only book with nobody in it (a provider's container of groups) is not. An
/// account with no listed book has no group.
#[must_use]
pub fn groups(
    accounts: Vec<AccountBooks>,
    holding: &BTreeSet<AddressBookRef>,
    selected: Option<&AddressBookRef>,
) -> Vec<AddressBookGroup> {
    accounts
        .into_iter()
        .filter_map(|account| {
            let mut books: Vec<&AddressBook> = account
                .books
                .iter()
                .filter(|book| book.source_class == ContactSourceClass::Personal)
                .filter(|book| {
                    account.writable.contains(&book.id)
                        || holding.contains(&AddressBookRef {
                            account: account.account.clone(),
                            address_book: book.id.as_str().to_owned(),
                        })
                })
                .collect();
            if books.is_empty() {
                return None;
            }
            books.sort_by(|left, right| {
                right
                    .is_default
                    .cmp(&left.is_default)
                    .then_with(|| sort_key(&left.name).cmp(&sort_key(&right.name)))
                    .then_with(|| left.id.cmp(&right.id))
            });
            let rows = books
                .into_iter()
                .map(|book| AddressBookRow {
                    selected: selected.is_some_and(|chosen| {
                        chosen.account == account.account && chosen.address_book == book.id.as_str()
                    }),
                    account: account.account.clone(),
                    id: book.id.as_str().to_owned(),
                    name: book.name.clone(),
                    can_write: account.writable.contains(&book.id),
                })
                .collect();
            Some(AddressBookGroup {
                account: account.account,
                address: account.address,
                expanded: account.expanded,
                books: rows,
            })
        })
        .collect()
}

/// Whether `groups` lists `book`: a selection of a book that is no longer listed falls back to
/// every contact.
#[must_use]
pub fn lists(groups: &[AddressBookGroup], book: &AddressBookRef) -> bool {
    groups
        .iter()
        .flat_map(|group| &group.books)
        .any(|row| row.account == book.account && row.id == book.address_book)
}

#[cfg(test)]
#[path = "contacts_pane_tests.rs"]
mod tests;
