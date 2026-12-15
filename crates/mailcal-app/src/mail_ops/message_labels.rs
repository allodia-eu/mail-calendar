//! Putting labels on messages and taking them off (`docs/labels.md`, "Applying"), for a message,
//! a selection and an agent, and the picker that chooses them.
//!
//! One write path: [`MailEdit::set_labels`] builds an edit per axis a label lives on, every edit is
//! queued (which shows it in the store), the list is redrawn once and the edits are sent. A
//! conversation row applies to each of its messages, as a move does. There is no undo.

use std::collections::BTreeSet;

use engine_api::{AccountId, LabelChange, LabelId, MailEdit, MailListRow, Provider, ProviderKey};
use mailcal_viewmodel::{LabelPicker, NewLabel, check_new_label, label_picker};

use super::{
    WriteRefresh,
    bulk::{by_account, deduplicated},
};
use crate::{
    App,
    helpers::generated_idempotency,
    reference::{MessageRef, RowRef},
};

impl<P: Provider> App<P> {
    /// Puts the labels in `add` on every message `rows` stand for and takes those in `remove` off
    /// them, account by account. A conversation row reaches every message on it. A label of
    /// another axis than the account keeps its labels on is left out, and a label in both sets is
    /// removed.
    pub(crate) async fn set_labels(
        &self,
        rows: Vec<RowRef>,
        add: BTreeSet<LabelId>,
        remove: BTreeSet<LabelId>,
    ) {
        for (account, rows) in by_account(rows) {
            let Some((add, remove)) = self.applicable(&account, &add, &remove).await else {
                continue;
            };
            let keys = self.label_targets(&rows).await;
            let edits: Vec<MailEdit> = keys
                .iter()
                .flat_map(|key| MailEdit::set_labels(key, &add, &remove))
                .collect();
            self.queue_show_send(&account, edits).await;
            self.refresh_open_labels(&account, &keys).await;
        }
    }

    /// Labels on one message, for the agent adapter: applied without the account-wide re-sync
    /// when `refresh` defers it. Returns whether every edit applied.
    pub(crate) async fn set_message_labels(
        &self,
        message: MessageRef,
        add: &BTreeSet<LabelId>,
        remove: &BTreeSet<LabelId>,
        refresh: WriteRefresh,
    ) -> bool {
        let Some((add, remove)) = self.applicable(&message.account, add, remove).await else {
            return false;
        };
        let mut applied = true;
        for edit in MailEdit::set_labels(&message.key, &add, &remove) {
            applied &= self.apply_edit(&message.account, edit, refresh).await;
        }
        self.refresh_open_labels(&message.account, std::slice::from_ref(&message.key))
            .await;
        applied
    }

    /// `add` and `remove` narrowed to the labels `account` keeps: its own axis. `None` where the
    /// account offers no labels or nothing is left to do.
    pub(super) async fn applicable(
        &self,
        account: &AccountId,
        add: &BTreeSet<LabelId>,
        remove: &BTreeSet<LabelId>,
    ) -> Option<(BTreeSet<LabelId>, BTreeSet<LabelId>)> {
        let book = self.label_book(account).await?;
        let axis = book.support().axis;
        let keep = |ids: &BTreeSet<LabelId>| -> BTreeSet<LabelId> {
            ids.iter().filter(|id| id.axis() == axis).cloned().collect()
        };
        let (add, remove) = (keep(add), keep(remove));
        (!add.is_empty() || !remove.is_empty()).then_some((add, remove))
    }

    /// The messages `rows` stand for, for a label: a message row is itself, a conversation row
    /// every message on it.
    async fn label_targets(&self, rows: &[RowRef]) -> Vec<ProviderKey> {
        let mut keys = Vec::new();
        for row in rows {
            match row {
                RowRef::Message(message) => keys.push(message.key.clone()),
                RowRef::Thread(thread) => keys.extend(
                    self.thread_members(thread)
                        .await
                        .into_iter()
                        .map(|member| member.mail.key),
                ),
            }
        }
        deduplicated(keys)
    }

    /// The picker over `rows`: each of the account's labels with whether the messages carry it.
    /// `None` where the rows span accounts, or the account offers no labels.
    pub async fn label_picker(&self, rows: &[RowRef]) -> Option<LabelPicker> {
        let account = rows.first()?.account().clone();
        if rows.iter().any(|row| row.account() != &account) {
            return None;
        }
        let book = self.label_book(&account).await?;
        let keys = self.label_targets(rows).await;
        let stored = self
            .engine
            .mail_by_keys(&account, &keys)
            .await
            .unwrap_or_default();
        let carried: Vec<Vec<LabelId>> = stored
            .iter()
            .map(|row| row.labels(book.label_mailboxes()))
            .collect();
        let in_use: Vec<LabelId> = carried.iter().flatten().cloned().collect();
        let text: Vec<Vec<String>> = carried
            .iter()
            .map(|ids| ids.iter().map(ToString::to_string).collect())
            .collect();
        Some(label_picker(
            account.as_str(),
            &book.listed(),
            &book.looks_of(&in_use),
            &text,
            book.support().max_name_len,
        ))
    }

    /// What a name typed into the picker's New label means on `account`.
    pub async fn check_new_label(&self, account: &AccountId, name: &str) -> Option<NewLabel> {
        let book = self.label_book(account).await?;
        Some(check_new_label(
            name,
            book.support().max_name_len,
            &book.listed(),
        ))
    }

    /// Makes a label called `name` on the rows' account and puts it on every message they stand
    /// for. A name an existing label has is that label, applied. A refused name changes nothing.
    pub(crate) async fn new_label_on(&self, rows: Vec<RowRef>, name: String) {
        let Some(first) = rows.first() else { return };
        let account = first.account().clone();
        if rows.iter().any(|row| row.account() != &account) {
            return;
        }
        let Some(check) = self.check_new_label(&account, &name).await else {
            return;
        };
        let id = match check {
            NewLabel::Existing(id) => id.parse::<LabelId>().ok(),
            NewLabel::Create(name) => self.create_label(&account, &name).await,
            NewLabel::Refused(_) => None,
        };
        if let Some(id) = id {
            self.set_labels(rows, BTreeSet::from([id]), BTreeSet::new())
                .await;
        }
    }

    /// Creates the label `name` on `account` and returns its id, or `None` when the account
    /// refused it. Where the account keeps no names (IMAP, JMAP) this device keeps the one given.
    async fn create_label(&self, account: &AccountId, name: &str) -> Option<LabelId> {
        let handle = self.account_handle(account).await?;
        let provider = crate::settings_accounts::connection(Some(&handle)).ok()?;
        let change = LabelChange::Create {
            name: name.to_owned(),
            colour: None,
        };
        let outcome = self
            .engine
            .edit_label(provider, account, &generated_idempotency(), &change)
            .await;
        let id = match outcome {
            Ok(outcome) => outcome.label?,
            Err(err) => {
                log::warn!("labels: a new label was refused: {err}");
                return None;
            }
        };
        self.drop_label_books();
        let support = self.label_support(account).await?;
        if support.rename == engine_api::LabelRename::OnDevice {
            self.set_local_label_name(account, &id.to_string(), name);
        }
        Some(id)
    }

    /// The labels `message` carries, as the header of its open view draws them.
    pub(crate) async fn message_labels(
        &self,
        account: &AccountId,
        message: &engine_api::Message,
    ) -> Vec<mailcal_viewmodel::labels::LabelLook> {
        let Some(book) = self.label_book(account).await else {
            return Vec::new();
        };
        let ids = book.label_mailboxes().labels_of(
            &message.keywords,
            message.mailboxes.iter(),
            &message.categories,
        );
        book.looks_of(&ids)
    }

    /// Gives the readers showing one of `keys` the labels it has now.
    pub(crate) async fn refresh_open_labels(&self, account: &AccountId, keys: &[ProviderKey]) {
        let Some(book) = self.label_book(account).await else {
            return;
        };
        let stored: Vec<MailListRow> = self
            .engine
            .mail_by_keys(account, keys)
            .await
            .unwrap_or_default();
        for row in stored {
            let looks = book.looks_of(&row.labels(book.label_mailboxes()));
            self.reading.update_where(
                |held| held.key == row.mail.key.as_str(),
                |held| held.labels.clone_from(&looks),
            );
        }
    }
}

#[cfg(test)]
#[path = "message_labels_tests.rs"]
mod tests;
