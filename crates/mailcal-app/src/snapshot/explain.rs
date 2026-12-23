//! What a folder's list says about itself: why it is empty, and that the server holds older mail.
//! Split from the parent module for the 500-line limit.

use engine_api::{AccountId, Mailbox, Provider};
use mailcal_account::SyncDepth;
use mailcal_viewmodel::{
    EmptyReason, FolderCounts, MailboxListSnapshot, MoreOnServer, server_holds_more,
};

use crate::{App, sync_settings::can_fetch_further_back};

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
        // The device's own counts are read only for a list with rows, and only when the server
        // reports a count to compare them with. This folder's alone: counting every folder of the
        // account walked all its mail on each switch, whatever the folder's size.
        let (local_unread, local_total) =
            if list_is_empty || (mailbox.unread_count.is_none() && mailbox.total_count.is_none()) {
                (0, 0)
            } else {
                self.engine
                    .mailbox_counts_of(account, &mailbox.id)
                    .await
                    .map_or((0, 0), |counts| {
                        (
                            u32::try_from(counts.unread).unwrap_or(u32::MAX),
                            u32::try_from(counts.total).unwrap_or(u32::MAX),
                        )
                    })
            };
        let counts = FolderCounts {
            server_unread: mailbox.unread_count,
            server_total: mailbox.total_count,
            local_unread,
            local_total,
        };
        server_holds_more(list_is_empty, counts).then(|| MoreOnServer {
            account: account.as_str().to_owned(),
            folder: key.to_owned(),
            months,
            can_fetch_older: can_fetch_further_back(mailbox),
            fetching: self.fetching_folder(account, key),
        })
    }
}
