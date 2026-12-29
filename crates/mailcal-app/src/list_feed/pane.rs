//! The folder pane, kept beside the list by the same changes.

use engine_api::{AccountId, Provider};
use mailcal_rules::AccountFolderRow;
use mailcal_viewmodel::{AccountRow, MailboxListSnapshot, unified_unread};

use super::Following;
use crate::App;

/// What the folder pane draws of the accounts (`docs/folder-pane.md`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderPane {
    /// Which state of the pane this is.
    pub revision: u64,
    /// The accounts, in order, with the state of each tree.
    pub accounts: Vec<AccountRow>,
    /// Each account's folders, with the unread count its server gives.
    pub account_folders: Vec<AccountFolderRow>,
    /// Whether the All Accounts group is open.
    pub unified_expanded: bool,
    /// The unread messages of every Inbox together.
    pub unified_unread: u32,
}

impl FolderPane {
    /// `next` as the state after this one: under this one's revision when nothing changed.
    pub(super) fn followed_by(self, mut next: Self) -> Self {
        next.revision = self.revision;
        if next == self {
            return self;
        }
        next.revision += 1;
        next
    }
}

impl<P: Provider> App<P> {
    /// The pane as it is now: the folders of the accounts `following.news` names are read again,
    /// and of every account when something else than a message changed.
    pub(super) async fn follow_pane(
        &self,
        following: &mut Following,
        accounts: &[AccountRow],
    ) -> FolderPane {
        let news = &following.news;
        let mut folders = Vec::with_capacity(accounts.len());
        for row in accounts {
            let Ok(account) = AccountId::try_from(row.id.as_str()) else {
                continue;
            };
            let changed = news.redraw || news.accounts().any(|named| *named == account);
            let held = following
                .folders
                .iter()
                .find(|held| held.account_id == row.id)
                .filter(|_| !changed);
            folders.push(match held {
                Some(held) => held.clone(),
                None => self.account_folders(&account).await,
            });
        }
        following.folders.clone_from(&folders);
        let mut drawn = MailboxListSnapshot {
            accounts: accounts.to_vec(),
            unified_unread: unified_unread(&folders),
            account_folders: folders,
            ..Default::default()
        };
        self.restamp_expansion(&mut drawn);
        FolderPane {
            revision: 1,
            accounts: drawn.accounts,
            account_folders: drawn.account_folders,
            unified_expanded: drawn.unified_expanded,
            unified_unread: drawn.unified_unread,
        }
    }
}
