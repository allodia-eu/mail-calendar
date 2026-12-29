//! The part of a list the feed holds, and what a change does to it.
//!
//! No store and no waiting: the reads are [`read`](super::read)'s.

use std::{collections::HashSet, sync::Arc};

use engine_api::{
    AccountId, MailListChanges, MailListEntry, MailListPage, MailListRow, MailPlace, MailboxId,
    ProviderKey,
};

use crate::snapshot::{Asked, InView};

/// One entry of a list: a conversation, or a message by itself in a list of messages.
#[derive(Debug)]
pub(super) struct Entry {
    pub(super) place: MailPlace,
    pub(super) members: Vec<Arc<MailListRow>>,
}

/// One list as far as it was read.
pub(super) struct Held {
    pub(super) asked: Asked,
    pub(super) in_view: InView,
    /// The folders the list is made of, at most one an account.
    pub(super) mailboxes: Vec<(AccountId, MailboxId)>,
    /// Whether its first page was read.
    pub(super) begun: bool,
    entries: Vec<Entry>,
    /// Where what is held stops: at the last entry **of the last page read**, whatever became of
    /// that entry, or at the last row [`cut`](Self::cut) kept. The next page follows it, and what
    /// stands below it comes with its page.
    end: Option<MailPlace>,
    pub(super) more: bool,
    /// The rows a host asked for: never more are shown.
    pub(super) wanted: usize,
}

impl Held {
    /// A list nothing was read of yet.
    pub(super) fn new(
        asked: Asked,
        in_view: InView,
        mailboxes: Vec<(AccountId, MailboxId)>,
    ) -> Self {
        Self {
            asked,
            in_view,
            mailboxes,
            begun: false,
            entries: Vec::new(),
            end: None,
            more: true,
            wanted: 0,
        }
    }

    /// The entries, in order.
    pub(super) fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Where the next page begins.
    pub(super) fn end(&self) -> Option<&MailPlace> {
        self.end.as_ref()
    }

    /// Puts `page`, read from the top, in the place of everything held.
    pub(super) fn restart(&mut self, page: MailListPage) {
        self.begun = true;
        self.entries.clear();
        self.end = None;
        self.append(page);
    }

    /// Adds the page that follows [`end`](Self::end).
    pub(super) fn append(&mut self, page: MailListPage) {
        self.more = page.more;
        if let Some(last) = page.entries.last() {
            self.end = Some(last.place.clone());
        }
        // One that moved down since it was read is on a later page again: the later answer stands.
        self.put(page.entries);
    }

    /// Lets go of the rows past [`wanted`](Self::wanted), which come back with the next page.
    pub(super) fn cut(&mut self) {
        if self.entries.len() > self.wanted {
            self.entries.truncate(self.wanted);
            self.end = self.entries.last().map(|entry| entry.place.clone());
            self.more = true;
        }
    }

    /// `keys`, and every other message of the entries that hold one of them: what the engine has
    /// to be asked about for the answer to say what became of those entries.
    pub(super) fn with_neighbours(
        &self,
        account: &AccountId,
        keys: Vec<ProviderKey>,
    ) -> Vec<ProviderKey> {
        let mut asked: HashSet<ProviderKey> = keys.into_iter().collect();
        for entry in self.entries.iter().filter(|e| e.place.account == *account) {
            if entry.members.iter().any(|m| asked.contains(&m.mail.key)) {
                asked.extend(entry.members.iter().map(|m| m.mail.key.clone()));
            }
        }
        asked.into_iter().collect()
    }

    /// Takes in what became of some conversations of `account`.
    pub(super) fn apply(&mut self, account: &AccountId, changes: MailListChanges) {
        let gone: HashSet<ProviderKey> = changes.gone.into_iter().collect();
        self.entries.retain(|entry| {
            entry.place.account != *account
                || !entry.members.iter().all(|m| gone.contains(&m.mail.key))
        });
        self.put(changes.current);
    }

    /// Puts `current` where they belong, each in the place of every entry it shares a message
    /// with. One below the last page read is not added while more pages follow.
    fn put(&mut self, current: Vec<MailListEntry>) {
        let named: HashSet<(&AccountId, &ProviderKey)> = current
            .iter()
            .flat_map(|one| &one.members)
            .map(|member| (&member.account, &member.mail.key))
            .collect();
        self.entries.retain(|entry| {
            !entry
                .members
                .iter()
                .any(|m| named.contains(&(&m.account, &m.mail.key)))
        });
        for one in current {
            if self.beyond(&one.place) {
                continue;
            }
            let entry = self.entry(one);
            let at = self.entries.partition_point(|e| e.place > entry.place);
            self.entries.insert(at, entry);
        }
    }

    /// Whether `place` is on a page that was not read yet.
    fn beyond(&self, place: &MailPlace) -> bool {
        self.more && self.end.as_ref().is_some_and(|end| place < end)
    }

    /// A message can be read twice under one key, once per scope that holds it: the copy in view
    /// is kept.
    fn entry(&self, one: MailListEntry) -> Entry {
        let mut members = one.members;
        members.sort_by_key(|member| !self.in_view.holds(member));
        let mut seen = HashSet::new();
        members.retain(|member| seen.insert(member.mail.key.clone()));
        Entry {
            place: one.place,
            members: members.into_iter().map(Arc::new).collect(),
        }
    }
}
