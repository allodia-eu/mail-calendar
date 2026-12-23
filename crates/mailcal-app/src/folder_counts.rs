//! How many messages the shown folders hold, counted after their rows are shown and kept until
//! their mail changes.
//!
//! The store counts a folder by walking all of it, so a list never waits for a count: it is drawn
//! with what is known ([`Known`]), and the count that follows it draws the list again only where
//! it changes what the list says. A count taken before the folder's last change still stands, as
//! [`Known::Stale`], until the next one replaces it: dropping it would take the total and the
//! notice off the screen for a moment at every sync.

use std::{collections::HashMap, sync::Mutex};

use engine_api::{AccountId, Mailbox, MailboxCounts, MailboxId};
use mailcal_viewmodel::{FolderCounts, HeldCount, ListFilter, server_holds_more};

/// What is known of a number the store has to walk a folder for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Known<T> {
    /// Never counted.
    Unknown,
    /// Counted, and the mail has changed since.
    Stale(T),
    /// Counted, and nothing has changed since.
    Current(T),
}

impl<T> Known<T> {
    /// The number as last counted.
    pub(crate) fn last(self) -> Option<T> {
        match self {
            Self::Unknown => None,
            Self::Stale(value) | Self::Current(value) => Some(value),
        }
    }

    pub(crate) fn is_current(&self) -> bool {
        matches!(self, Self::Current(_))
    }
}

/// One folder's count, with what the server said it held at that moment. The two are only ever
/// compared as a pair: a later server count against an earlier count of the device's would claim
/// older mail for every message that has just arrived.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FolderCount {
    pub(crate) held: MailboxCounts,
    server_unread: Option<u32>,
    server_total: Option<u32>,
}

impl FolderCount {
    /// `held`, beside what the server says of `listed`: nothing, for a folder counted only for
    /// its total.
    pub(crate) fn of(listed: Option<&Mailbox>, held: MailboxCounts) -> Self {
        Self {
            held,
            server_unread: listed.and_then(|mailbox| mailbox.unread_count),
            server_total: listed.and_then(|mailbox| mailbox.total_count),
        }
    }
}

/// Whether the server holds more of `mailbox` than the device does, beside the folder's rows.
pub(crate) fn holds_more(mailbox: &Mailbox, known: Known<FolderCount>) -> bool {
    let compared = match known {
        Known::Unknown => return false,
        Known::Stale(count) => count,
        Known::Current(count) => FolderCount::of(Some(mailbox), count.held),
    };
    let capped = |count: usize| u32::try_from(count).unwrap_or(u32::MAX);
    server_holds_more(
        false,
        FolderCounts {
            server_unread: compared.server_unread,
            server_total: compared.server_total,
            held: Some(HeldCount {
                unread: capped(compared.held.unread),
                total: capped(compared.held.total),
            }),
        },
    )
}

/// A list narrowed by a filter, which has a count of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FilteredList {
    pub(crate) accounts: Vec<AccountId>,
    /// `None` for the whole accounts.
    pub(crate) mailboxes: Option<Vec<(AccountId, MailboxId)>>,
    pub(crate) filter: ListFilter,
}

/// The mail a count is about to walk, as it was then: handed back with the count, it tells
/// whether anything changed meanwhile.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Seen(u64);

/// One kept count and how often the mail it counts has changed.
#[derive(Debug)]
struct Kept<T> {
    changes: u64,
    /// The change that made every earlier count meaningless, not merely out of date.
    forgotten: u64,
    counted: Option<(Seen, T)>,
}

impl<T> Default for Kept<T> {
    fn default() -> Self {
        Self {
            changes: 0,
            forgotten: 0,
            counted: None,
        }
    }
}

impl<T: Copy> Kept<T> {
    fn known(&self) -> Known<T> {
        match self.counted {
            None => Known::Unknown,
            Some((seen, value)) if seen.0 == self.changes => Known::Current(value),
            Some((_, value)) => Known::Stale(value),
        }
    }

    fn changed(&mut self) {
        self.changes += 1;
    }

    fn forget(&mut self) {
        self.changed();
        self.forgotten = self.changes;
        self.counted = None;
    }

    fn keep(&mut self, seen: Seen, value: T) {
        if seen.0 >= self.forgotten {
            self.counted = Some((seen, value));
        }
    }
}

#[derive(Debug, Default)]
struct Counts {
    folders: HashMap<(AccountId, MailboxId), Kept<FolderCount>>,
    /// One filtered list at a time: a filter goes when another list shows.
    filtered: Option<(FilteredList, Kept<usize>)>,
}

/// Every count kept this session, and the turn-taking of those that are being taken.
#[derive(Debug, Default)]
pub(crate) struct FolderCountStore {
    counts: Mutex<Counts>,
    /// Held while counting, so two rebuilds of one folder walk it once: the second finds the
    /// first one's answer.
    pub(crate) turn: tokio::sync::Mutex<()>,
}

impl FolderCountStore {
    fn counts(&self) -> std::sync::MutexGuard<'_, Counts> {
        self.counts.lock().expect("folder-counts mutex poisoned")
    }

    pub(crate) fn folder(&self, account: &AccountId, mailbox: &MailboxId) -> Known<FolderCount> {
        self.counts()
            .folders
            .get(&(account.clone(), mailbox.clone()))
            .map_or(Known::Unknown, Kept::known)
    }

    pub(crate) fn filtered(&self, list: &FilteredList) -> Known<usize> {
        self.counts()
            .filtered
            .as_ref()
            .filter(|(kept, _)| kept == list)
            .map_or(Known::Unknown, |(_, count)| count.known())
    }

    /// Call before reading the store, and hand the answer to [`keep_folder`](Self::keep_folder).
    pub(crate) fn look_at_folder(&self, account: &AccountId, mailbox: &MailboxId) -> Seen {
        let mut counts = self.counts();
        let kept = counts
            .folders
            .entry((account.clone(), mailbox.clone()))
            .or_default();
        Seen(kept.changes)
    }

    pub(crate) fn keep_folder(
        &self,
        account: &AccountId,
        mailbox: &MailboxId,
        seen: Seen,
        count: FolderCount,
    ) {
        let key = (account.clone(), mailbox.clone());
        if let Some(kept) = self.counts().folders.get_mut(&key) {
            kept.keep(seen, count);
        }
    }

    /// Puts `count`'s server half beside a count that still stands and holds the same: that one
    /// may have been taken for a total, without it, or before the server's own last changed.
    pub(crate) fn pair_folder(&self, account: &AccountId, mailbox: &MailboxId, count: FolderCount) {
        let key = (account.clone(), mailbox.clone());
        if let Some(kept) = self.counts().folders.get_mut(&key)
            && let Known::Current(standing) = kept.known()
            && standing.held == count.held
        {
            kept.keep(Seen(kept.changes), count);
        }
    }

    /// As [`look_at_folder`](Self::look_at_folder), for a filtered list.
    pub(crate) fn look_at_filtered(&self, list: &FilteredList) -> Seen {
        let mut counts = self.counts();
        match &counts.filtered {
            Some((kept, count)) if kept == list => Seen(count.changes),
            _ => {
                counts.filtered = Some((list.clone(), Kept::default()));
                Seen(0)
            }
        }
    }

    pub(crate) fn keep_filtered(&self, list: &FilteredList, seen: Seen, count: usize) {
        if let Some((kept, value)) = &mut self.counts().filtered
            && kept == list
        {
            value.keep(seen, count);
        }
    }

    /// The mail of `account` changed: in `folder`, or in any of its folders for `None`.
    pub(crate) fn mail_changed(&self, account: &AccountId, folder: Option<&MailboxId>) {
        let mut counts = self.counts();
        for ((owner, mailbox), kept) in &mut counts.folders {
            if owner == account && folder.is_none_or(|folder| same_folder(folder, mailbox)) {
                kept.changed();
            }
        }
        if let Some((list, kept)) = &mut counts.filtered
            && list.accounts.contains(account)
        {
            kept.changed();
        }
    }

    /// Mail changed, and nothing says whose.
    pub(crate) fn all_mail_changed(&self) {
        let mut counts = self.counts();
        counts.folders.values_mut().for_each(Kept::changed);
        if let Some((_, kept)) = &mut counts.filtered {
            kept.changed();
        }
    }

    /// The mail of `account` (of every account for `None`) was cleared from the store: a count of
    /// what it held says nothing about what a later sync brings.
    pub(crate) fn mail_cleared(&self, account: Option<&AccountId>) {
        let mut counts = self.counts();
        for ((owner, _), kept) in &mut counts.folders {
            if account.is_none_or(|account| account == owner) {
                kept.forget();
            }
        }
        if let Some((list, kept)) = &mut counts.filtered
            && account.is_none_or(|account| list.accounts.contains(account))
        {
            kept.forget();
        }
    }
}

/// IMAP binds the inbox by its reserved name, whatever case the listed folder spells it in.
fn same_folder(scope: &MailboxId, listed: &MailboxId) -> bool {
    let (scope, listed) = (scope.as_str(), listed.as_str());
    scope == listed || (scope.eq_ignore_ascii_case("INBOX") && listed.eq_ignore_ascii_case("INBOX"))
}

#[cfg(test)]
#[path = "folder_counts_tests.rs"]
mod tests;
