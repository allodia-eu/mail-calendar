//! The contacts pane's address books (`docs/contacts-pane.md`) as the Linux client draws them:
//! the core's groups, in the core's order, held as values a render can compare.
//!
//! Nothing here filters, groups or orders a book: which books are listed, under which account, in
//! which order and which one is chosen all arrive decided in `ContactsSnapshot::address_books`.

use mailcal_bindings::AddressBookGroup;

use crate::l10n;

/// One account's address books, under its address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BookGroup {
    pub(crate) account: String,
    pub(crate) address: String,
    pub(crate) expanded: bool,
    pub(crate) books: Vec<Book>,
}

/// One address book row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Book {
    pub(crate) account: String,
    pub(crate) id: String,
    /// The name drawn: the server's, or `contacts_address_book` where it gave none.
    pub(crate) name: String,
    pub(crate) can_write: bool,
    /// Whether the list is narrowed to this book.
    pub(crate) selected: bool,
}

impl Book {
    /// The book's account and id, which is what `ContactsIntent::SelectAddressBook` names.
    pub(crate) fn key(&self) -> (String, String) {
        (self.account.clone(), self.id.clone())
    }
}

/// What the pane asks of the app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BookInput {
    /// Narrow the list to one book, by account and book id; `None` is All contacts.
    Choose(Option<(String, String)>),
    /// Open or shut one account's group.
    Expand { account: String, expanded: bool },
}

pub(crate) fn project(groups: &[AddressBookGroup]) -> Vec<BookGroup> {
    groups
        .iter()
        .map(|group| BookGroup {
            account: group.account.clone(),
            address: group.address.clone(),
            expanded: group.expanded,
            books: group
                .books
                .iter()
                .map(|book| Book {
                    account: book.account.clone(),
                    id: book.id.clone(),
                    name: if book.name.is_empty() {
                        l10n::contacts_address_book().to_owned()
                    } else {
                        book.name.clone()
                    },
                    can_write: book.can_write,
                    selected: book.selected,
                })
                .collect(),
        })
        .collect()
}

/// The book the core narrowed the list to, if any. Looked for in every group, shut ones too: a
/// group shut over its chosen book still narrows the list, and the title must still say so.
pub(crate) fn chosen(groups: &[BookGroup]) -> Option<&Book> {
    groups
        .iter()
        .flat_map(|group| &group.books)
        .find(|book| book.selected)
}
