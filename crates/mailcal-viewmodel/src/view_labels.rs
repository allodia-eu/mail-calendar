//! Fills the labels of a projected mailbox list (`docs/labels.md`, "Showing").
//!
//! The projection in `view_rows` is pure over the engine's rows and knows no account's label
//! list. The app builds an [`AccountLabels`] per account once for a snapshot and hands them here
//! with the messages the snapshot was projected from; every row, conversation message and
//! conversation summary then carries its labels as looks.

use std::{
    collections::{BTreeSet, HashMap},
    sync::Arc,
};

use engine_core::mail::LabelId;

use crate::{
    label_rows::{AccountLabels, RowLabels},
    list_rows::SnapshotRow,
    view::{AccountMessage, MailboxListSnapshot},
};

/// Gives every row of `snapshot` its labels, from `books` (an account's id to its labels).
///
/// A message of an account with no book carries none. A conversation carries the labels of any of
/// its messages, once each.
pub fn attach_labels<S: std::hash::BuildHasher>(
    snapshot: &mut MailboxListSnapshot,
    messages: &[AccountMessage],
    books: &HashMap<String, Arc<AccountLabels>, S>,
) {
    if books.is_empty() {
        return;
    }
    let by_key: HashMap<(&str, &str), &AccountMessage> = messages
        .iter()
        .map(|message| ((message.account(), message.key()), message))
        .collect();
    let ids_of = |account: &str, key: &str| -> Vec<LabelId> {
        let (Some(book), Some(message)) = (books.get(account), by_key.get(&(account, key))) else {
            return Vec::new();
        };
        message.row.labels(book.label_mailboxes())
    };
    for row in &mut snapshot.rows {
        match row {
            SnapshotRow::Flat(flat) => {
                if let Some(book) = books.get(&flat.account) {
                    flat.labels = RowLabels::of(book.looks_of(&ids_of(&flat.account, &flat.key)));
                }
            }
            SnapshotRow::Thread(thread) => {
                let Some(book) = books.get(&thread.account) else {
                    continue;
                };
                let mut all = BTreeSet::new();
                for message in &mut thread.messages {
                    let ids = ids_of(&message.account, &message.key);
                    message.labels = RowLabels::of(book.looks_of(&ids));
                    all.extend(ids);
                }
                let all: Vec<LabelId> = all.into_iter().collect();
                thread.labels = RowLabels::of(book.looks_of(&all));
            }
        }
    }
}

#[cfg(test)]
#[path = "view_labels_tests.rs"]
mod tests;
