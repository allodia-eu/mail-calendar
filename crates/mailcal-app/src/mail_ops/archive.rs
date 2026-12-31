//! Archiving a selection made in a list the feed draws.
//!
//! The selection is turned into messages once, from two reads however many rows it has: every
//! conversation's members in one, the messages selected by themselves in the other. What arrives
//! after that is not archived, for the person never saw it. The edits are then queued together,
//! which is what takes the rows off the list ([`list_feed`](crate::list_feed)), and sent one after
//! another; what became of one says nothing of the next. Nothing here hides a row or puts one
//! back: a refused edit leaves the queue, and its message is in its folder again.

use std::collections::{HashMap, HashSet};

use engine_api::{AccountId, MailEdit, MailListRow, MailboxRole, Provider, ProviderKey};
use mailcal_rules::{ConversationMessage, conversation_moves, move_target};
use mailcal_viewmodel::conversation_message;

use super::{moves::moving, write::WriteEnd};
use crate::{App, reference::RowRef};

/// What became of each message a selection archived.
pub(crate) type Archived = Vec<(ProviderKey, WriteEnd)>;

impl<P: Provider> App<P> {
    /// Archives `rows`, all of `account`, and returns what became of each message that had to
    /// move. One that is in Archive already, or that the store no longer has, is not among them.
    pub(crate) async fn archive_from_feed(&self, account: &AccountId, rows: &[RowRef]) -> Archived {
        let edits = self.archive_edits(account, rows).await;
        let mut queued = Vec::with_capacity(edits.len());
        for edit in edits {
            let op = self.queue_edit(account, &edit).await;
            queued.push((op, edit));
        }
        let mut ends = Vec::with_capacity(queued.len());
        for (op, edit) in queued {
            let end = match op {
                Some(op) => self.send_edit(account, op, &edit).await,
                None => WriteEnd::Refused,
            };
            ends.push((edit.target().clone(), end));
        }
        if ends.is_empty() {
            return ends;
        }
        let ended = |end| ends.iter().filter(|(_, ended)| *ended == end).count();
        log::info!(
            "archive[a{}]: {} message(s): {} made, {} waiting, {} unconfirmed, {} refused",
            self.account_ordinal(account).await,
            ends.len(),
            ended(WriteEnd::Made),
            ended(WriteEnd::Waits),
            ended(WriteEnd::Unconfirmed),
            ended(WriteEnd::Refused),
        );
        self.refresh_after_write(account).await;
        ends
    }

    /// The edits that archive `rows`, one a message.
    ///
    /// A message selected by itself moves wherever it is, out of Sent too; of a conversation, the
    /// members [`conversation_moves`] names.
    async fn archive_edits(&self, account: &AccountId, rows: &[RowRef]) -> Vec<MailEdit> {
        let mailboxes = self.engine.mailboxes(account).await.unwrap_or_default();
        let Some(archive) = move_target(&mailboxes, &MailboxRole::Archive) else {
            log::warn!(
                "archive[a{}]: the account has no Archive folder; nothing is moved",
                self.account_ordinal(account).await,
            );
            return Vec::new();
        };
        let places = self.places_of(account, &mailboxes).await;
        let stored = self.selected(account, rows).await;

        let mut taken = HashSet::new();
        let mut edits = Vec::new();
        let shown = self.folder_in_view(account);
        for row in rows {
            let moves: Vec<ProviderKey> = match row {
                RowRef::Message(message) => vec![message.key.clone()],
                RowRef::Thread(thread) => {
                    let members: Vec<ConversationMessage> = stored
                        .thread(&thread.thread_id)
                        .map(conversation_message)
                        .collect();
                    conversation_moves(&members, &places, Some(&archive.id))
                }
            };
            for key in moves {
                let Some(message) = stored.messages.get(&key) else {
                    continue;
                };
                let filed = message.mailboxes.iter().map(|id| id.key().as_str());
                if places.settled_in(filed, &archive.id) || !taken.insert(key.clone()) {
                    continue;
                }
                let filed = &message.mailboxes;
                edits.push(moving(
                    &key,
                    &mailboxes,
                    filed,
                    shown.as_deref(),
                    &archive.id,
                ));
            }
        }
        edits
    }

    /// What the store holds of `rows`, in two reads.
    async fn selected(&self, account: &AccountId, rows: &[RowRef]) -> Selected {
        let threads = rows.iter().filter_map(|row| match row {
            RowRef::Thread(thread) => Some(thread.thread_id.as_str()),
            RowRef::Message(_) => None,
        });
        let threads: HashSet<&str> = threads.collect();
        let members = self
            .engine
            .mail_on_threads(std::slice::from_ref(account), threads.iter().copied())
            .await
            .unwrap_or_default();
        let mut selected = Selected::default();
        for member in members {
            selected.add(member);
        }
        // A message the server never threaded is a conversation under its own key, which the
        // thread read knows nothing of.
        let unthreaded = (threads.into_iter())
            .filter(|id| !selected.threads.contains_key(*id))
            .filter_map(|id| ProviderKey::new(id).ok());
        let single = rows.iter().filter_map(|row| match row {
            RowRef::Message(message) => Some(message.key.clone()),
            RowRef::Thread(_) => None,
        });
        let keys: Vec<ProviderKey> = unthreaded
            .chain(single)
            .filter(|key| !selected.messages.contains_key(key))
            .collect();
        let alone = self.engine.mail_by_keys(account, &keys).await;
        for message in alone.unwrap_or_default() {
            selected.add(message);
        }
        selected
    }
}

/// The stored messages a selection is about.
#[derive(Default)]
struct Selected {
    messages: HashMap<ProviderKey, MailListRow>,
    /// The messages of each conversation, by its id, in the order they were read.
    threads: HashMap<String, Vec<ProviderKey>>,
}

impl Selected {
    fn add(&mut self, message: MailListRow) {
        let key = message.mail.key.clone();
        let thread = message.mail.thread_id.as_ref();
        let thread = thread.map_or_else(|| key.as_str().to_owned(), |id| id.as_str().to_owned());
        if self.messages.insert(key.clone(), message).is_none() {
            self.threads.entry(thread).or_default().push(key);
        }
    }

    fn thread(&self, id: &str) -> impl Iterator<Item = &MailListRow> {
        let keys = self.threads.get(id).into_iter().flatten();
        keys.filter_map(|key| self.messages.get(key))
    }
}

#[cfg(test)]
#[path = "archive_tests.rs"]
mod tests;
