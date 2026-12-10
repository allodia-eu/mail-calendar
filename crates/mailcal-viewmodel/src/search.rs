//! What a mail search covers and the order it shows what it found ([`docs/search.md`], rules 1
//! to 4 and 6): which accounts are searched, which of an account's folders count, and newest first.
//!
//! The scope decides two separate things, and they are easy to conflate: **which accounts**
//! are searched, and **which of an account's folders** count. "All folders" searches every
//! account minus each one's Trash; "current folder" mirrors whatever the mailbox list was
//! showing: one folder of one account, that account's whole mailbox, or (in the unified view)
//! every account's Inbox.
//!
//! Over `engine-core` types alone, so every host decides it here: one that searches its own
//! store, and one that asks a server and has no store at all. The account is whatever a host
//! names one by.
//!
//! [`docs/search.md`]: https://github.com/allodia-eu/mail-calendar/blob/main/docs/search.md

use std::cmp::{Ordering, Reverse};

use engine_core::{
    mail::{Mailbox, MailboxRole},
    time::UtcDateTime,
};

/// How many result rows a search shows, across every account. Search results have no "show
/// more".
pub const SEARCH_LIMIT: usize = 100;

/// Which folders an active search covers.
///
/// Search answers "where is that message", so it looks **everywhere** by default; every
/// account, every folder, and offers narrowing as a filter, the way Outlook does. The one
/// folder left out of the default is Trash: a message the user threw away is not what they
/// are looking for, and a deleted copy sitting beside the live one is noise. Trash is still
/// reachable; open it and search [`CurrentFolder`](Self::CurrentFolder).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "snake_case")
)]
pub enum SearchScope {
    /// Every account, every folder, except each account's Trash. The default.
    #[default]
    AllFolders,
    /// Only what the mailbox list was showing when the search started: the selected folder,
    /// or (in the unified view) every account's Inbox. Mirrors the list exactly, so
    /// searching *inside* Trash (or an account's all-mail view) finds trashed mail.
    CurrentFolder,
}

/// Which of one account's matched messages the active scope keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HitFilter {
    /// Everything except the account's Trash (`None` when it has no trash folder, in which
    /// case nothing is excluded).
    ExceptTrash(Option<String>),
    /// Only the messages filed in this folder key.
    Only(String),
    /// Everything the account holds, Trash included; what "current folder" means when the
    /// account's own all-mail view is showing, and the only way to search trashed mail.
    Everything,
}

impl HitFilter {
    /// The filter for one account under `scope`, or `None` when the account is outside the
    /// scope entirely and should not be searched at all.
    pub fn for_scope<A: PartialEq>(
        scope: SearchScope,
        account: &A,
        folders: &[Mailbox],
        selected_account: Option<&A>,
        selected_folder: Option<&str>,
    ) -> Option<Self> {
        match scope {
            SearchScope::AllFolders => {
                Some(Self::ExceptTrash(role_key(folders, &MailboxRole::Trash)))
            }
            SearchScope::CurrentFolder => match selected_account {
                // One account is open: only it contributes, narrowed to the selected folder;
                // or its whole mailbox when the account's all-mail view is showing.
                Some(selected) if selected == account => Some(
                    selected_folder
                        .map_or(Self::Everything, |folder| Self::Only(folder.to_owned())),
                ),
                Some(_) => None,
                // The unified view: "current folder" is the set of inboxes on screen. An
                // account with no Inbox role shows nothing there, so it searches nothing here.
                None => role_key(folders, &MailboxRole::Inbox).map(Self::Only),
            },
        }
    }

    /// Whether this filter keeps a message filed in `folders` (their keys).
    pub fn keeps<'k>(&self, folders: impl IntoIterator<Item = &'k str>) -> bool {
        let mut folders = folders.into_iter();
        match self {
            Self::ExceptTrash(trash) => trash
                .as_deref()
                .is_none_or(|key| !folders.any(|folder| folder == key)),
            Self::Only(key) => folders.any(|folder| folder == key),
            Self::Everything => true,
        }
    }
}

/// The accounts the active `scope` searches, each paired with the filter its hits must pass.
///
/// One list for every question about a search's reach: the search itself iterates it, and
/// whatever a host says about what was searched (how far back it looked) is folded over the
/// same accounts, so "which accounts does a search cover" has one answer and not two.
pub fn searched<'a, A: PartialEq>(
    scope: SearchScope,
    selected_account: Option<&A>,
    selected_folder: Option<&str>,
    mailboxes: &'a [(A, Vec<Mailbox>)],
) -> Vec<(&'a A, HitFilter)> {
    mailboxes
        .iter()
        .filter_map(|(id, folders)| {
            HitFilter::for_scope(scope, id, folders, selected_account, selected_folder)
                .map(|filter| (id, filter))
        })
        .collect()
}

/// The order of two results: the newer first, never by relevance (rule 1), then by `key`, so
/// the sequence is total and the same on every rebuild. A result without a date goes last.
pub fn search_order<K: Ord>(
    (at, key): (Option<UtcDateTime>, K),
    (other_at, other_key): (Option<UtcDateTime>, K),
) -> Ordering {
    // `None` sorts below every date, so reversed it comes after them all.
    Reverse(at)
        .cmp(&Reverse(other_at))
        .then_with(|| key.cmp(&other_key))
}

/// The key of the folder `folders` tags with `role`, or `None`.
pub fn role_key(folders: &[Mailbox], role: &MailboxRole) -> Option<String> {
    folders
        .iter()
        .find(|mailbox| mailbox.role.as_ref() == Some(role))
        .map(|mailbox| mailbox.id.key().as_str().to_owned())
}

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;
