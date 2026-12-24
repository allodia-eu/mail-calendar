//! What a folder's list says about itself: why it is empty, and that the server holds older mail.
//! Split from the parent module for the 500-line limit.

use engine_api::{AccountId, Mailbox, Provider};
use mailcal_account::SyncDepth;
use mailcal_rules::MoreOnServer;
use mailcal_viewmodel::{EmptyReason, MailboxListSnapshot};

use crate::{App, folder_counts::holds_more, sync_settings::can_fetch_further_back};

impl<P: Provider> App<P> {
    /// Says what a folder list leaves out: why it has no rows, and whether the server holds
    /// older mail than the device does (`docs/folder-pane.md`, rules 20 and 36).
    ///
    /// Reads no count: a list with rows carries the notice only on the word of an earlier one.
    /// Returns the folder to count for it once the rows are shown, and whether it is carried now.
    pub(super) async fn explain_list(
        &self,
        snapshot: &mut MailboxListSnapshot,
        selected: Option<&AccountId>,
        folder: Option<&str>,
        accounts: &[AccountId],
        folders: &[Mailbox],
    ) -> Option<(AccountId, Mailbox, bool)> {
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
            return None;
        }
        // A level of the tree holds no mail at any depth, so offering the depth setting there
        // would claim older mail is waiting on the server.
        let container = folder.is_some_and(|key| {
            folders
                .iter()
                .any(|mailbox| mailbox.id.key().as_str() == key && !mailbox.selectable)
        });
        let bounded = self.bounded_folder(selected, folder, folders);
        let mut uncounted = None;
        if let Some((account, mailbox, months)) = bounded {
            self.folder_counts.pair_folder(account, mailbox);
            let known = self.folder_counts.folder(account, &mailbox.id);
            if empty || holds_more(mailbox, known) {
                snapshot.more_on_server = Some(MoreOnServer {
                    account: account.as_str().to_owned(),
                    folder: mailbox.id.key().as_str().to_owned(),
                    months,
                    can_fetch_older: can_fetch_further_back(mailbox),
                    fetching: self.fetching_folder(account, mailbox.id.key().as_str()),
                });
            }
            // The device's own count answers only beside rows, and only a server that reports a
            // count of its own.
            let compared = mailbox.unread_count.is_some() || mailbox.total_count.is_some();
            if !empty && compared {
                let shown = snapshot.more_on_server.is_some();
                uncounted = Some((account.clone(), mailbox.clone(), shown));
            }
        }
        if !empty {
            return uncounted;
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
        None
    }

    /// Whether `folder` of `account` is being fetched further back right now.
    fn fetching_folder(&self, account: &AccountId, folder: &str) -> bool {
        self.sync_settings
            .lock()
            .expect("sync-settings mutex poisoned")
            .is_fetching(account.as_str(), folder)
    }

    /// The one selectable folder on screen, where it is held to a bounded window, with the months
    /// it is held to: the only list whose folder may have older mail on the server.
    ///
    /// An account's all-mail view and the unified inbox have no one folder to hold further back,
    /// and a folder held in full has nothing older to fetch. See
    /// [`mailcal_rules::server_holds_more`] for what decides whether it does.
    fn bounded_folder<'a>(
        &self,
        selected: Option<&'a AccountId>,
        folder: Option<&str>,
        folders: &'a [Mailbox],
    ) -> Option<(&'a AccountId, &'a Mailbox, u16)> {
        let (account, key) = (selected?, folder?);
        let mailbox = folders
            .iter()
            .find(|mailbox| mailbox.id.key().as_str() == key && mailbox.selectable)?;
        match self.effective_folder_depth(account.as_str(), key) {
            SyncDepth::Months(months) => Some((account, mailbox, months)),
            SyncDepth::AllTime => None,
        }
    }
}
