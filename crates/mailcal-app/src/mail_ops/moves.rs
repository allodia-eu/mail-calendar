//! Which edit moves a message: out of the place it is shown in, leaving its labels alone
//! (`docs/labels.md`, "Moves keep labels").
//!
//! A move that names its source takes the message out of that folder only. On Gmail a label
//! beside the folder is then kept, as Gmail's own Archive keeps it; a move that names none would
//! take the message out of every label it carries. A move to Trash names none: the message is
//! thrown away, so it leaves every folder, and Gmail keeps its labels in Trash all the same.

use std::collections::HashMap;

use engine_api::{AccountId, MailEdit, Mailbox, MailboxId, Provider, ProviderKey};
use mailcal_rules::move_source;

use crate::App;

impl<P: Provider> App<P> {
    /// The folder the list shows of `account`, or `None` when it shows a whole account or the
    /// unified inboxes.
    pub(super) fn folder_in_view(&self, account: &AccountId) -> Option<String> {
        let scope = self.scope.lock().expect("scope mutex poisoned");
        scope
            .account()
            .filter(|shown| *shown == account)
            .and_then(|_| scope.folder().map(str::to_owned))
    }

    /// The edits that move `keys` of `account` to `destination`, each out of the place it is
    /// filed in ([`move_source`]): the folder in view, else the Inbox, else the first place.
    ///
    /// A message the store has no filing for, or one filed in no place (a Gmail message under
    /// labels alone), is moved with [`MailEdit::move_to`]: nothing says what it leaves, so it
    /// leaves everything. So is a move to Trash.
    pub(super) async fn move_edits(
        &self,
        account: &AccountId,
        mailboxes: &[Mailbox],
        keys: &[ProviderKey],
        destination: &MailboxId,
    ) -> Vec<MailEdit> {
        let shown = self.folder_in_view(account);
        let filed: HashMap<String, Vec<MailboxId>> = self
            .engine
            .mail_by_keys(account, keys)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|row| (row.mail.key.as_str().to_owned(), row.mailboxes))
            .collect();
        keys.iter()
            .map(|key| {
                let filed = filed.get(key.as_str()).map_or(&[][..], Vec::as_slice);
                moving(key, mailboxes, filed, shown.as_deref(), destination)
            })
            .collect()
    }
}

/// The edit that moves `key`, filed in `filed`, to `destination` while the list shows the folder
/// `shown`.
pub(super) fn moving(
    key: &ProviderKey,
    mailboxes: &[Mailbox],
    filed: &[MailboxId],
    shown: Option<&str>,
    destination: &MailboxId,
) -> MailEdit {
    match move_source(mailboxes, filed, shown, destination) {
        Some(source) => MailEdit::move_from(key.clone(), source, destination.clone()),
        None => MailEdit::move_to(key.clone(), destination.clone()),
    }
}
