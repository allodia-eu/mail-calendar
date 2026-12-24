//! The labels of every account, kept for the snapshot that draws them (`docs/labels.md`,
//! "Showing").
//!
//! A list row, a conversation and an open message carry label ids, and a client draws looks. The
//! looks of one account come from one read of its list and what this device keeps, so they are
//! built once per account and kept in [`App::label_books`] rather than per row or per snapshot.
//! A kept book is dropped whenever the list cache is ([`App::drop_list_rows`]): after a
//! mail sync pass, after an edit the store applied itself (a label put on a message among them),
//! and after a change to the account's label list or to what this device keeps for it.

use std::{collections::HashMap, sync::Arc};

use engine_api::{AccountId, LabelMailboxes, Provider};
use mailcal_rules::{AccountLabels, labels::LabelLook};
use mailcal_viewmodel::{AccountMessage, AccountRow, MailboxListSnapshot};

use crate::App;

/// What is known of one account's labels: its book, or that it offers none.
pub(crate) type Book = Option<Arc<AccountLabels>>;

impl<P: Provider> App<P> {
    /// `account`'s labels as its rows draw them, or `None` where it offers none or is not
    /// connected yet. Built from the store and the preferences, then kept.
    pub(crate) async fn label_book(&self, account: &AccountId) -> Book {
        if let Some(kept) = self.kept_label_book(account) {
            return kept;
        }
        let generation = self.label_books_generation();
        let book = self.build_label_book(account).await;
        // Not kept when the cache was dropped while it was being read: the answer may be older
        // than the change that dropped it.
        if generation == self.label_books_generation() {
            self.label_books
                .lock()
                .expect("label-books mutex poisoned")
                .1
                .insert(account.clone(), book.clone());
        }
        book
    }

    async fn build_label_book(&self, account: &AccountId) -> Book {
        let book = self.read_label_book(account).await;
        self.label_offers
            .lock()
            .expect("label-offers mutex poisoned")
            .insert(account.clone(), book.as_ref().map(|book| book.listed()));
        book
    }

    async fn read_label_book(&self, account: &AccountId) -> Book {
        let support = self.label_support(account).await?;
        let labels = self
            .merged_labels(account, &support)
            .await
            .unwrap_or_default();
        let mailboxes = self.engine.mailboxes(account).await.unwrap_or_default();
        Some(Arc::new(
            AccountLabels::new(
                &labels,
                support,
                self.local_labels(account),
                LabelMailboxes::of(&mailboxes),
            )
            .hiding(mailcal_account::is_own_keyword),
        ))
    }

    pub(crate) fn kept_label_book(&self, account: &AccountId) -> Option<Book> {
        self.label_books
            .lock()
            .expect("label-books mutex poisoned")
            .1
            .get(account)
            .cloned()
    }

    fn label_books_generation(&self) -> u64 {
        self.label_books
            .lock()
            .expect("label-books mutex poisoned")
            .0
    }

    /// Forgets every kept book, so the next snapshot reads the lists again.
    pub(crate) fn drop_label_books(&self) {
        let mut kept = self.label_books.lock().expect("label-books mutex poisoned");
        kept.0 = kept.0.wrapping_add(1);
        kept.1.clear();
    }

    /// Whether `account` offers labels, as last found: what puts Labels on a row menu, the
    /// command bar and the reading overflow (`docs/labels.md`). Read from memory, so a menu asks on
    /// its UI thread; `false` for an account not asked about yet, which the next snapshot settles.
    #[must_use]
    pub fn labels_offered(&self, account: &str) -> bool {
        self.offered_labels(account).is_some()
    }

    /// The labels `account` lists, in its order, where it offers labels, as last found: what the
    /// row menu's Labels submenu lists (`docs/row-actions.md`, rule 11). Read from memory, as
    /// [`labels_offered`](Self::labels_offered) is.
    #[must_use]
    pub fn offered_labels(&self, account: &str) -> Option<Vec<LabelLook>> {
        self.label_offers
            .lock()
            .expect("label-offers mutex poisoned")
            .iter()
            .find(|(id, _)| id.as_str() == account)
            .and_then(|(_, listed)| listed.clone())
    }

    /// The books of the accounts in `rows`, by account id; an account with none is left out.
    pub(crate) async fn label_books_of(
        &self,
        rows: &[AccountRow],
    ) -> HashMap<String, Arc<AccountLabels>> {
        let mut books = HashMap::new();
        for row in rows {
            let Ok(account) = AccountId::try_from(row.id.as_str()) else {
                continue;
            };
            if let Some(book) = self.label_book(&account).await {
                books.insert(row.id.clone(), book);
            }
        }
        books
    }

    /// The kept books of the accounts in `rows`, for the live path, which cannot read the store.
    /// `None` where an account offers labels and its book is not kept: its rows cannot be drawn
    /// with their labels from memory.
    pub(crate) fn kept_label_books_of(
        &self,
        rows: &[AccountRow],
    ) -> Option<HashMap<String, Arc<AccountLabels>>> {
        let mut books = HashMap::new();
        for row in rows {
            let Ok(account) = AccountId::try_from(row.id.as_str()) else {
                continue;
            };
            match self.kept_label_book(&account) {
                Some(Some(book)) => {
                    books.insert(row.id.clone(), book);
                }
                None if self.labels_offered(&row.id) => return None,
                Some(None) | None => {}
            }
        }
        Some(books)
    }

    /// Gives the rows of `snapshot`, projected from `messages`, the labels they carry.
    pub(crate) async fn attach_message_labels(
        &self,
        snapshot: &mut MailboxListSnapshot,
        messages: &[AccountMessage],
        accounts: &[AccountRow],
    ) {
        let books = self.label_books_of(accounts).await;
        mailcal_viewmodel::attach_labels(snapshot, messages, &books);
    }
}

#[cfg(test)]
#[path = "label_books_tests.rs"]
mod tests;
