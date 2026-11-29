//! One folder held further back than its account's sync depth: the per-folder half of "fetch
//! older messages" (`docs/folder-pane.md`, rule 36).
//!
//! The account's depth stays what the user set. A folder's own depth only deepens it: the
//! account's mail syncs under [`MailboxWindows`](engine_api::MailboxWindows) that name the folder
//! beside the account's window, so a deeper pass fetches that folder's older mail and no other's,
//! and a prune after the account's depth is lowered keeps what the folder's window admits.

use engine_api::{AccountId, Mailbox, MailboxId, MailboxRole, Provider};
use mailcal_account::SyncDepth;
use mailcal_viewmodel::{EmptyReason, MailboxListSnapshot, MoreOnServer, server_holds_more};

use super::SyncSettingsState;
use crate::{App, reference::FolderRef};

/// Whether the engine can hold `mailbox` further back than its account.
///
/// Gmail's synthetic home for archived mail (`ALL_MAIL`, presented as the Archive) is no label,
/// and Gmail deepens a mailbox by its label, so a deeper window on it fetches nothing. This is a
/// stopgap: the engine should say, per mailbox, whether it can be fetched further back, and this
/// check goes when it does. It matches the engine's own id and role, so no other provider's
/// folder is caught unless it is literally called `ALL_MAIL` and carries the Archive role.
pub(crate) fn can_fetch_further_back(mailbox: &Mailbox) -> bool {
    !(mailbox.id.key().as_str() == "ALL_MAIL" && mailbox.role == Some(MailboxRole::Archive))
}

impl SyncSettingsState {
    /// The depth `folder` is held to beyond its account, if the user held it further back.
    pub(crate) fn folder_override(&self, account: &str, folder: &str) -> Option<SyncDepth> {
        self.deeper.folder_depth(account, folder)
    }

    /// Every folder of `account` held further back, with how far.
    pub(crate) fn folder_overrides(&self, account: &str) -> Vec<(String, SyncDepth)> {
        self.deeper
            .deeper_folders
            .get(account)
            .into_iter()
            .flatten()
            .map(|(folder, depth)| (folder.clone(), *depth))
            .collect()
    }

    /// Forgets every folder of `account`, for an account the store no longer holds.
    pub(crate) fn forget_account_folders(&mut self, account: &str) {
        if self.deeper.remove_account_folder_depths(account) {
            self.persist();
        }
    }

    /// Whether `folder` is being fetched further back right now.
    pub(crate) fn is_fetching(&self, account: &str, folder: &str) -> bool {
        self.fetching
            .contains(&(account.to_owned(), folder.to_owned()))
    }

    /// Holds `folder` back to `depth` and persists it.
    /// Holds `folder` back to `depth` and marks it as being fetched, unless that changes nothing.
    pub(crate) fn start_fetch(&mut self, account: &str, folder: &str, depth: SyncDepth) -> bool {
        let changed = self.set_folder_override(account, folder, depth);
        if changed {
            self.fetching
                .insert((account.to_owned(), folder.to_owned()));
        }
        changed
    }

    /// Marks the fetch of `folder` as over.
    pub(crate) fn end_fetch(&mut self, account: &str, folder: &str) {
        self.fetching
            .remove(&(account.to_owned(), folder.to_owned()));
    }

    pub(crate) fn set_folder_override(
        &mut self,
        account: &str,
        folder: &str,
        depth: SyncDepth,
    ) -> bool {
        let changed = self.deeper.set_folder_depth(account, folder, depth);
        if changed {
            self.persist();
        }
        changed
    }

    /// Lets the folders `depth` now reaches follow their account again, and persists.
    pub(crate) fn drop_reached_overrides(&mut self, account: &str, depth: SyncDepth) -> bool {
        let changed = self.deeper.drop_folder_depths_within(account, depth);
        if changed {
            self.persist();
        }
        changed
    }

    /// Forgets every folder of `account` that `listed` no longer has, and persists.
    fn drop_unlisted_overrides(&mut self, account: &str, listed: &[Mailbox]) {
        let gone: Vec<String> = self
            .folder_overrides(account)
            .into_iter()
            .map(|(folder, _)| folder)
            .filter(|folder| {
                !listed
                    .iter()
                    .any(|mailbox| mailbox.id.key().as_str() == folder)
            })
            .collect();
        let mut changed = false;
        for folder in gone {
            changed |= self.deeper.remove_folder_depth(account, &folder);
        }
        if changed {
            self.persist();
        }
    }
}

impl<P: Provider> App<P> {
    /// How far back `folder` of `account` is held: its account's depth, or its own when the
    /// user held it further back.
    pub(crate) fn effective_folder_depth(&self, account: &str, folder: &str) -> SyncDepth {
        let account_depth = self.effective_sync_depth(account);
        let held = self
            .sync_settings
            .lock()
            .expect("sync-settings mutex poisoned")
            .folder_override(account, folder);
        held.map_or(account_depth, |held| account_depth.wider(held))
    }

    /// The folders of `account` held further back than the account, as the windows they sync
    /// under: the ones [`mailbox_windows_for`](Self::mailbox_windows_for) deepens.
    pub(crate) fn deeper_folder_windows(&self, account: &AccountId) -> Vec<(MailboxId, SyncDepth)> {
        let overrides = self
            .sync_settings
            .lock()
            .expect("sync-settings mutex poisoned")
            .folder_overrides(account.as_str());
        overrides
            .into_iter()
            .filter_map(|(folder, depth)| Some((MailboxId::try_from(folder.as_str()).ok()?, depth)))
            .collect()
    }

    /// Holds one folder one step further back and syncs that folder under it: the folder's
    /// own depth moves to the next option of the sync-depth picker beyond what it is held to
    /// now (all mail after the last), and the account's depth is left alone.
    ///
    /// Deepening is a widening the engine's next sync starts by itself, so no cursor is cleared
    /// and only the folder's older mail is fetched. The account is not synced: its other folders
    /// stay as they are. A folder that is already held in full, or an
    /// account that is not listed, changes nothing.
    pub async fn fetch_older_in_folder(&self, folder: &FolderRef) {
        let account = &folder.account;
        if self.account_handle(account).await.is_none() {
            return;
        }
        let listed = self.engine.mailboxes(account).await.unwrap_or_default();
        let fetchable = listed
            .iter()
            .find(|mailbox| mailbox.id.key().as_str() == folder.key)
            .is_some_and(can_fetch_further_back);
        if !fetchable {
            return;
        }
        let now = self.effective_folder_depth(account.as_str(), &folder.key);
        if !now.is_bounded() {
            return;
        }
        // One press at a time: a second one while the first still syncs would step past a depth
        // nobody has seen the result of. Set and checked under one lock.
        let started = {
            let mut settings = self
                .sync_settings
                .lock()
                .expect("sync-settings mutex poisoned");
            !settings.is_fetching(account.as_str(), &folder.key)
                && settings.start_fetch(account.as_str(), &folder.key, now.next_step())
        };
        if !started {
            return;
        }
        let acct = self.account_ordinal(account).await;
        log::info!("folder-depth[a{acct}]: holding a folder further back; syncing that folder");
        self.rebuild_snapshot().await;
        // The folder alone, under the windows its deeper depth is part of
        // (`sync_tuning_for`). Waiting out a sync that holds it: the press must not be dropped
        // because the account's pass was in the folder, and that pass may have read the server
        // under the old window.
        let fetched = self
            .resync_folder(account, &folder.key, "folder-depth", true)
            .await;
        self.sync_settings
            .lock()
            .expect("sync-settings mutex poisoned")
            .end_fetch(account.as_str(), &folder.key);
        self.rebuild_snapshot().await;
        // As after a push for one folder: warm what arrived, and skip the pass when nothing did.
        if fetched {
            self.prefetch_account_bodies(account).await;
        }
    }

    /// Forgets the further-back depth of every folder the account no longer lists, so a deleted
    /// folder, or one an IMAP rename re-keyed, leaves nothing behind. Reads the folder list only
    /// for an account that holds a folder further back.
    pub(crate) async fn forget_unlisted_folder_depths(&self, account: &AccountId) {
        if self.deeper_folder_windows(account).is_empty() {
            return;
        }
        let listed = self.engine.mailboxes(account).await.unwrap_or_default();
        // An empty list is a store that has not read the folders yet, not an account with none.
        if listed.is_empty() {
            return;
        }
        self.sync_settings
            .lock()
            .expect("sync-settings mutex poisoned")
            .drop_unlisted_overrides(account.as_str(), &listed);
    }
}

impl<P: Provider> App<P> {
    /// Says what a folder list leaves out: why it has no rows, and whether the server holds
    /// older mail than the device does (`docs/folder-pane.md`, rules 20 and 36).
    pub(crate) async fn explain_list(
        &self,
        snapshot: &mut MailboxListSnapshot,
        selected: Option<&AccountId>,
        folder: Option<&str>,
        accounts: &[AccountId],
        folders: &[Mailbox],
    ) {
        let empty = snapshot.total == 0;
        // Only once the folder has actually been looked at: a list published while its first
        // download is still to come, or still running for a new account, has no rows yet either,
        // and "this folder is empty" is not something we know there. A folder being fetched
        // further back has been looked at (its notice is what the press came from), and the sync
        // that runs for it must not take the notice away.
        let fetching = selected
            .zip(folder)
            .is_some_and(|(account, key)| self.fetching_folder(account, key));
        let looked_at = !empty
            || fetching
            || (!self.awaiting_download(accounts)
                && !self.list_download_pending(selected, folder).await);
        if !looked_at {
            return;
        }
        // A level of the tree holds no mail at any depth, so offering the depth setting there
        // would claim older mail is waiting on the server.
        let container = folder.is_some_and(|key| {
            folders
                .iter()
                .any(|mailbox| mailbox.id.key().as_str() == key && !mailbox.selectable)
        });
        snapshot.more_on_server = self.more_on_server(selected, folder, empty, folders).await;
        if !empty {
            return;
        }
        snapshot.empty_reason = if container {
            Some(EmptyReason::NoMail)
        } else if let (Some(account), Some(key)) = (selected, folder) {
            // A folder is empty as far as it is held back, which is further than its account
            // when the user held it so.
            Some(match self.effective_folder_depth(account.as_str(), key) {
                SyncDepth::AllTime => EmptyReason::NoMail,
                SyncDepth::Months(months) => EmptyReason::OutsideSyncDepth(months),
            })
        } else {
            self.empty_reason(accounts)
        };
    }

    /// Whether `folder` of `account` is being fetched further back right now.
    fn fetching_folder(&self, account: &AccountId, folder: &str) -> bool {
        self.sync_settings
            .lock()
            .expect("sync-settings mutex poisoned")
            .is_fetching(account.as_str(), folder)
    }

    /// Whether the folder on screen has older mail on the server, and how far back it is held.
    ///
    /// Only for a list of one selectable folder held to a bounded window: an account's all-mail
    /// view and the unified inbox have no one folder to hold further back, and a folder held in
    /// full has nothing older to fetch. See [`mailcal_viewmodel::server_holds_more`] for what
    /// decides it.
    pub(crate) async fn more_on_server(
        &self,
        selected: Option<&AccountId>,
        folder: Option<&str>,
        list_is_empty: bool,
        folders: &[Mailbox],
    ) -> Option<MoreOnServer> {
        let (account, key) = (selected?, folder?);
        let mailbox = folders
            .iter()
            .find(|mailbox| mailbox.id.key().as_str() == key && mailbox.selectable)?;
        let SyncDepth::Months(months) = self.effective_folder_depth(account.as_str(), key) else {
            return None;
        };
        let local_unread = if list_is_empty || mailbox.unread_count.is_none() {
            0
        } else {
            let counts = self
                .engine
                .mailbox_counts(account)
                .await
                .unwrap_or_default();
            counts
                .get(&mailbox.id)
                .map_or(0, |counts| u32::try_from(counts.unread).unwrap_or(u32::MAX))
        };
        server_holds_more(list_is_empty, mailbox.unread_count, local_unread).then(|| MoreOnServer {
            account: account.as_str().to_owned(),
            folder: key.to_owned(),
            months,
            can_fetch_older: can_fetch_further_back(mailbox),
            fetching: self.fetching_folder(account, key),
        })
    }
}
