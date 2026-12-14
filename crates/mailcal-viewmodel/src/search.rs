//! What a mail search covers and the order it shows what it found ([`docs/search.md`], rules 1
//! to 4 and 6): which accounts are searched, which of an account's folders count, and newest first.
//!
//! The scope decides two separate things, and they are easy to conflate: **which accounts**
//! are searched, and **which of an account's folders** count. The default, the current mailbox,
//! is the open account minus its Trash; "all mailboxes" is every account minus each one's Trash;
//! the current folder (and its subfolders) mirrors whatever the mailbox list was showing: one
//! folder of one account, that account's whole mailbox, or (in the unified view) every
//! account's Inbox.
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

/// Which folders an active search covers, narrowest first.
///
/// Trash is left out of the two mailbox-wide scopes: a message the user threw away is not what
/// they are looking for, and a deleted copy beside the live one is noise. It stays reachable:
/// open it and search [`CurrentFolder`](Self::CurrentFolder).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "snake_case")
)]
pub enum SearchScope {
    /// Only what the mailbox list was showing: the selected folder, the open account's whole
    /// mailbox, or (in the unified view) every account's Inbox. Mirrors the list exactly, so
    /// searching *inside* Trash finds trashed mail.
    CurrentFolder,
    /// [`CurrentFolder`](Self::CurrentFolder) and every folder inside it, however deep.
    Subfolders,
    /// The open account, every folder but its Trash; every account in the unified view, which
    /// shows them all. The default.
    #[default]
    CurrentMailbox,
    /// Every account, every folder but each one's Trash.
    AllMailboxes,
}

/// The scopes a client offers beside the search field, and the one in force.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchScopeMenu {
    /// What the person can choose, narrowest first.
    pub offered: Vec<SearchScope>,
    /// The scope in force, always one of `offered`.
    pub chosen: SearchScope,
}

/// The scope menu while the list shows one account (`account_open`) or the unified view.
///
/// The unified view shows every account, so its current mailbox is all of them: it offers no
/// [`CurrentMailbox`](SearchScope::CurrentMailbox), and that scope reads as
/// [`AllMailboxes`](SearchScope::AllMailboxes) there.
#[must_use]
pub fn search_scope_menu(scope: SearchScope, account_open: bool) -> SearchScopeMenu {
    if account_open {
        return SearchScopeMenu {
            offered: vec![
                SearchScope::CurrentFolder,
                SearchScope::Subfolders,
                SearchScope::CurrentMailbox,
                SearchScope::AllMailboxes,
            ],
            chosen: scope,
        };
    }
    SearchScopeMenu {
        offered: vec![
            SearchScope::CurrentFolder,
            SearchScope::Subfolders,
            SearchScope::AllMailboxes,
        ],
        chosen: match scope {
            SearchScope::CurrentMailbox => SearchScope::AllMailboxes,
            other => other,
        },
    }
}

/// Which of one account's matched messages the active scope keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HitFilter {
    /// Everything except the account's Trash (`None` when it has no trash folder, in which
    /// case nothing is excluded).
    ExceptTrash(Option<String>),
    /// Only the messages filed in one of these folder keys.
    Within(Vec<String>),
    /// Everything the account holds, Trash included; what the current folder means when the
    /// account's own all-mail view is showing.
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
        let except_trash = || Self::ExceptTrash(role_key(folders, &MailboxRole::Trash));
        let deep = scope == SearchScope::Subfolders;
        match (scope, selected_account) {
            (SearchScope::AllMailboxes, _) | (SearchScope::CurrentMailbox, None) => {
                Some(except_trash())
            }
            (_, Some(selected)) if selected != account => None,
            (SearchScope::CurrentMailbox, Some(_)) => Some(except_trash()),
            // One account is open: its selected folder, or its whole mailbox when the
            // account's all-mail view is showing.
            (_, Some(_)) => Some(selected_folder.map_or(Self::Everything, |folder| {
                Self::Within(folder_tree(folders, folder, deep))
            })),
            // The unified view: the current folder is the set of inboxes on screen. An account
            // with no Inbox role shows nothing there, so it searches nothing here.
            (_, None) => role_key(folders, &MailboxRole::Inbox)
                .map(|inbox| Self::Within(folder_tree(folders, &inbox, deep))),
        }
    }

    /// Whether this filter keeps a message filed in `folders` (their keys).
    pub fn keeps<'k>(&self, folders: impl IntoIterator<Item = &'k str>) -> bool {
        let mut folders = folders.into_iter();
        match self {
            Self::ExceptTrash(trash) => trash
                .as_deref()
                .is_none_or(|key| !folders.any(|folder| folder == key)),
            Self::Within(keys) => folders.any(|folder| keys.iter().any(|key| key == folder)),
            Self::Everything => true,
        }
    }
}

/// `root`, and with `deep` every folder inside it at any depth, by key.
fn folder_tree(folders: &[Mailbox], root: &str, deep: bool) -> Vec<String> {
    let mut tree = vec![root.to_owned()];
    if !deep {
        return tree;
    }
    // Each pass adds the children of what the last one added; a cycle a server reported cannot
    // loop, since a key already in the tree is not added twice.
    let mut next = 0;
    while next < tree.len() {
        let parent = tree[next].clone();
        next += 1;
        for folder in folders {
            let key = folder.id.key().as_str();
            if folder
                .parent
                .as_ref()
                .is_some_and(|id| id.key().as_str() == parent)
                && !tree.iter().any(|known| known == key)
            {
                tree.push(key.to_owned());
            }
        }
    }
    tree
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
