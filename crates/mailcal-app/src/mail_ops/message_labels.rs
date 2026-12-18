//! Putting labels on messages and taking them off (`docs/labels.md`, "Applying"), for a message,
//! a selection and an agent, and the picker that chooses them.
//!
//! One write path: [`MailEdit::set_labels`] builds an edit per axis a label lives on, every edit is
//! queued (which shows it in the store), the list and the open messages are redrawn once and the
//! edits are sent. A conversation row applies to each of its messages, as a move does. There is no
//! undo.

use std::collections::BTreeSet;

use engine_api::{
    AccountId, LabelAxis, LabelId, MailEdit, MailListRow, Provider, ProviderKey, keyword_for_label,
};
use mailcal_viewmodel::{LabelPicker, NewLabel, label_picker, labels_page::LabelsResult};

use super::{
    WriteRefresh,
    bulk::{by_account, deduplicated},
};
use crate::{
    App,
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
            let Some(queued) = self.queue_show(&account, edits).await else {
                continue;
            };
            // An open message's header shows the change as its row does, before the server
            // answers, and again after: a refusal the store took back is gone from both.
            self.refresh_open_labels(&account, &keys).await;
            self.send_queued(&account, &queued).await;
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

    /// `add` and `remove` narrowed to the labels `account` keeps. `None` where the account offers
    /// no labels or nothing is left to do.
    ///
    /// An id is kept only when it is a label of the account: a keyword a person applies as a tag,
    /// a mailbox its list of labels holds (never Inbox or Trash, which are places), or a
    /// category its list holds (one a message carries already may also be taken off). Categories
    /// that differ only in case are one, and a label in both sets is removed.
    pub(super) async fn applicable(
        &self,
        account: &AccountId,
        add: &BTreeSet<LabelId>,
        remove: &BTreeSet<LabelId>,
    ) -> Option<(BTreeSet<LabelId>, BTreeSet<LabelId>)> {
        let book = self.label_book(account).await?;
        let axis = book.support().axis;
        let listed: BTreeSet<String> = book.listed().into_iter().map(|look| look.id).collect();
        let keep = |ids: &BTreeSet<LabelId>, removing: bool| -> BTreeSet<LabelId> {
            let mut seen = BTreeSet::new();
            ids.iter()
                .filter(|id| id.axis() == axis)
                .filter(|id| match id {
                    LabelId::Keyword(_) => {
                        id.is_applicable() && !mailcal_account::is_own_keyword(id)
                    }
                    LabelId::Mailbox(_) => listed.contains(&id.to_string()),
                    LabelId::Category(_) => removing || listed.contains(&id.to_string()),
                })
                .filter(|id| seen.insert(case_folded(id)))
                .cloned()
                .collect()
        };
        let (mut add, remove) = (keep(add, false), keep(remove, true));
        let removed: BTreeSet<String> = remove.iter().map(case_folded).collect();
        add.retain(|id| !removed.contains(&case_folded(id)));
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

    /// What a name typed into the picker's New label means on `account`, from the labels already
    /// read: no wait, so a UI thread may ask while the person types. `None` where the account's
    /// labels are not held (it offers none, or the list is being drawn again): ask again after
    /// the next snapshot.
    #[must_use]
    pub fn check_new_label_held(&self, account: &AccountId, name: &str) -> Option<NewLabel> {
        let book = self.kept_label_book(account)??;
        Some(crate::labels_page::check::check_new_among(
            book.support(),
            &book.listed(),
            name,
        ))
    }

    /// What a name typed into the picker's New label means on `account`, reading the labels from
    /// the store when they are not held.
    pub async fn check_new_label(&self, account: &AccountId, name: &str) -> Option<NewLabel> {
        let book = self.label_book(account).await?;
        Some(crate::labels_page::check::check_new_among(
            book.support(),
            &book.listed(),
            name,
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
            NewLabel::Refused(problem) => {
                self.refuse_label_name(problem);
                None
            }
        };
        if let Some(id) = id {
            self.set_labels(rows, BTreeSet::from([id]), BTreeSet::new())
                .await;
        }
    }

    /// Creates the label `name` as Settings → Labels does, whose outcome (done, waiting for the
    /// account, or what refused it) is the page's, and returns the id to put on the rows. A label
    /// the account made is found in its list by name. One the account has yet to make (it does not
    /// answer) is put on the rows now only where its id is known up front, a keyword's; elsewhere
    /// it is not, and the outcome says the change is made when the account answers.
    async fn create_label(&self, account: &AccountId, name: &str) -> Option<LabelId> {
        match self.make_label(account, name).await {
            LabelsResult::Done => self
                .label_looks(account)
                .await
                .ok()?
                .into_iter()
                .find(|look| look.name == name)
                .and_then(|look| look.id.parse().ok()),
            LabelsResult::Queued => {
                let support = self.label_support(account).await?;
                (support.axis == LabelAxis::Keyword)
                    .then(|| keyword_for_label(name).ok().map(LabelId::Keyword))
                    .flatten()
            }
            _ => None,
        }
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
                |held| held.account == account.as_str() && held.key == row.mail.key.as_str(),
                |held| held.labels.clone_from(&looks),
            );
        }
    }
}

/// The id as text, in lower case where the axis ignores case (a category).
fn case_folded(id: &LabelId) -> String {
    match id {
        LabelId::Category(_) => id.to_string().to_lowercase(),
        _ => id.to_string(),
    }
}

#[cfg(test)]
#[path = "message_labels_tests.rs"]
mod tests;
