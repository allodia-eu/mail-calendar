//! What the folder pane shows beside the message list: each account's folder tree, its
//! expansion at publish time, and the Outbox.
//!
//! Split from [`snapshot`](crate::snapshot), which assembles the list itself. These three
//! are the pane's own, and the pane is drawn in every view mode (`docs/folder-pane.md`,
//! rule 1), so they run on every rebuild regardless of what the list is showing.

use engine_api::{AccountId, Provider};
use mailcal_rules::{AccountFolderRow, FolderRow, mark_label_folders, stamp_folder_actions};
use mailcal_viewmodel::{
    AccountRow, MailboxListSnapshot, QueuedRow, queued_rows, with_folder_changes,
};

use crate::App;

impl<P: Provider> App<P> {
    /// Re-reads each account's folder-tree expansion **at publish time**, overwriting whatever
    /// the projection captured when it began.
    ///
    /// A rebuild spans several `await`s (store reads per account), so one that started before the
    /// user's chevron finishes after it and would publish the expansion as it was *then*;
    /// springing the tree back open a beat after they shut it. During a sync, when rebuilds are
    /// frequent, that is most of the time. The same shape as the contacts-search generation
    /// counter: the pass that started earlier must not win by finishing later.
    ///
    /// Cheap enough to do unconditionally; it is an in-memory set lookup per account, and the
    /// alternative (a generation counter over the whole snapshot) would pay for a race this state
    /// is the only writer of.
    pub(crate) fn restamp_expansion(&self, snapshot: &mut MailboxListSnapshot) {
        // One lock for the whole pane rather than one per row: a large account is fifty-odd
        // folders, and every one of them is stamped on every rebuild.
        let pane = self.folder_pane.lock().expect("folder-pane mutex poisoned");
        for row in &mut snapshot.accounts {
            row.expanded = pane.expanded(&row.id);
        }
        // The All Accounts group is one more tree in the same pane, and the projection never
        // sets it, so this is also where it is filled in at all.
        snapshot.unified_expanded = pane.unified();
        snapshot.folder_notice = pane.notice();
        // And the folder trees inside each account, which are the same thing one level down.
        for account in &mut snapshot.account_folders {
            pane.stamp_folders(&account.account_id, &mut account.folders);
        }
        // `folders` is the selected account's own list. It is not the pane's source (rule 1),
        // but it carries the same rows, and a row that disagreed with its twin in the pane
        // would be a second answer to one question.
        if let Some(account) = snapshot.selected_account.clone() {
            pane.stamp_folders(&account, &mut snapshot.folders);
        }
    }

    /// Fetches every account's sorted folder list in `account_rows` order: for the
    /// navigation drawer, which shows all accounts simultaneously.
    pub(crate) async fn all_account_folders(
        &self,
        account_rows: &[AccountRow],
    ) -> Vec<AccountFolderRow> {
        let mut out = Vec::with_capacity(account_rows.len());
        for row in account_rows {
            let Ok(id) = AccountId::try_from(row.id.as_str()) else {
                continue;
            };
            out.push(self.account_folders(&id).await);
        }
        out
    }

    /// One account's folder tree as the pane draws it: what the server has, with what is still
    /// queued drawn over it (`docs/folder-pane.md`, "Changing the tree"), each row stamped with
    /// what it offers.
    pub(crate) async fn account_folders(&self, account: &AccountId) -> AccountFolderRow {
        let stored = self.engine.mailboxes(account).await.unwrap_or_default();
        let queued = self.queued_folder_changes(account).await;
        let (mailboxes, pending) = with_folder_changes(&stored, &queued);
        let manages_folders = self.manages_folders(account).await;
        let mut folders = mailcal_rules::sorted_folder_rows(&mailboxes);
        stamp_folder_actions(&mut folders, manages_folders, &pending);
        if self.folders_are_labels(account).await == Some(true) {
            mark_label_folders(&mut folders, &mailboxes);
        }
        AccountFolderRow {
            account_id: account.as_str().to_owned(),
            manages_folders,
            folders,
        }
    }

    /// Whether `account`'s folders are its labels (Gmail's), which deleting removes from the mail
    /// and leaves the mail itself (`docs/folder-pane.md`, rule 26). `None` while the account is
    /// not connected: the store does not say.
    pub(crate) async fn folders_are_labels(&self, account: &AccountId) -> Option<bool> {
        let handle = self.account_handle(account).await?;
        let provider = crate::settings_accounts::connection(Some(&handle)).ok()?;
        let support = self.engine.label_support(provider, account);
        Some(support.is_some_and(|support| support.axis == engine_api::LabelAxis::Mailbox))
    }

    /// Whether `account`'s provider can change its folder tree.
    async fn manages_folders(&self, account: &AccountId) -> bool {
        self.account_handle(account).await.is_some_and(|acct| {
            acct.providers
                .first()
                .is_some_and(|provider| provider.connection_info().capabilities.mailbox_writes())
        })
    }

    /// Every account's queued sends, oldest first within each account.
    ///
    /// One store read per account, on the same pass that reads their folders, because the
    /// pane's Outbox row carries a count and a count nobody refreshed is worse than none.
    /// Accounts are visited in `account_rows` order, so the list is stable between rebuilds
    /// and a row does not jump while the user is reaching for it.
    ///
    /// A failure to read one account's queue yields nothing for that account rather than
    /// failing the rebuild: the rest of the pane is still true, and the next rebuild tries
    /// again.
    pub(crate) async fn all_queued_sends(&self, account_rows: &[AccountRow]) -> Vec<QueuedRow> {
        let mut out = Vec::new();
        for row in account_rows {
            let Ok(id) = AccountId::try_from(row.id.as_str()) else {
                continue;
            };
            let queued = self.engine.outbox(&id).await.unwrap_or_default();
            out.extend(queued_rows(&row.id, &queued));
        }
        out
    }

    /// Republishes the snapshot when `account`'s stored folder tree is not the one the pane
    /// draws: called once a pass has read the folder list, so a new account's folders are on
    /// screen while its mail is still downloading.
    ///
    /// A sync's mid-pass republishes carry the pane over from the last full rebuild, so without
    /// this the folders the pass has just stored wait for the pass to end. Only the tree is
    /// compared: an unread count that moved is the end-of-pass rebuild's to draw, and every
    /// background pass would otherwise rebuild twice.
    pub(crate) async fn redraw_if_folders_moved(&self, account: &AccountId) {
        let stored = self.account_folders(account).await;
        let same = self.mailbox_list.read(|shown| {
            shown
                .account_folders
                .iter()
                .find(|row| row.account_id == stored.account_id)
                .is_some_and(|row| tree(&row.folders).eq(tree(&stored.folders)))
        });
        if !same {
            self.rebuild_snapshot().await;
        }
    }
}

/// What a folder tree is, apart from what changes inside a folder: each row's key, name and
/// parent, in order.
fn tree(rows: &[FolderRow]) -> impl Iterator<Item = (&str, &str, Option<&str>)> {
    rows.iter()
        .map(|row| (row.key.as_str(), row.name.as_str(), row.parent.as_deref()))
}

#[cfg(test)]
#[path = "tests_folder_pane_live.rs"]
mod tests;
