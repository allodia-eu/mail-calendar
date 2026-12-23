//! How many rows a list says there are, and the counts that follow a list's rows.
//!
//! A folder larger than the load window hands the build a full window, whose rows say nothing of
//! how many there are beyond them. A flat list then reports the store's own count of the folder
//! (of each account's inbox, in the unified view; of what the filter keeps, in a filtered list),
//! which is taken **after** the rows are shown and kept in
//! [`FolderCountStore`](crate::folder_counts::FolderCountStore). A threaded list counts
//! conversations, which the store has no count of. Whatever is not counted is still said to be
//! there: a list that reported exactly its own rows would never be asked for more.

use std::time::Instant;

use engine_api::{AccountId, Mailbox, MailboxId, Provider, SyncScope};
use mailcal_viewmodel::{ListFilter, MailboxListSnapshot, ViewMode};

use crate::{
    App,
    folder_counts::{FilteredList, FolderCount, Known, holds_more},
    sync_unbound::scope_folder,
};

/// The count a list's total comes from.
#[derive(Debug)]
pub(crate) enum TotalOf {
    /// Every message filed in these mailboxes.
    Folders(Vec<(AccountId, MailboxId)>),
    /// What a filter keeps.
    Filtered(FilteredList),
}

impl TotalOf {
    /// What counts the rows of a list of `accounts` and `mailboxes` (`None`: the whole accounts),
    /// or `None` where nothing does: conversations, and an account's all-mail.
    pub(crate) fn listed(
        accounts: &[AccountId],
        mailboxes: Option<Vec<(AccountId, MailboxId)>>,
        filter: Option<ListFilter>,
        mode: ViewMode,
    ) -> Option<Self> {
        if mode != ViewMode::Flat {
            return None;
        }
        match filter {
            Some(filter) => Some(Self::Filtered(FilteredList {
                accounts: accounts.to_vec(),
                mailboxes,
                filter,
            })),
            None => mailboxes.map(Self::Folders),
        }
    }
}

/// The total of a list that drew `rows` of the `built` ones its load made. `cut` says the load
/// filled its window, so the store may hold more; `counted` is the last count of them, if any.
///
/// While `cut` holds the total is at least one more than the rows, whatever an earlier count
/// said: a client asks for the next page only while it has fewer rows than the total.
pub(crate) fn total(built: usize, rows: usize, cut: bool, counted: Option<usize>) -> usize {
    if cut {
        built.max(rows + 1).max(counted.unwrap_or(0))
    } else {
        built
    }
}

/// What a list left uncounted when it was built, to be counted once it is shown.
#[derive(Debug, Default)]
pub(crate) struct Uncounted {
    /// The folder whose "older mail" notice needs a count, and whether the list carries it now.
    pub(super) notice: Option<(AccountId, Mailbox, bool)>,
    pub(super) total: Option<UncountedTotal>,
}

/// The total of a list whose load was cut, as it was drawn.
#[derive(Debug)]
pub(crate) struct UncountedTotal {
    of: TotalOf,
    /// The rows the load made, and those of them that were drawn.
    built: usize,
    rows: usize,
    /// The total the list says now.
    shown: usize,
}

impl<P: Provider> App<P> {
    /// A sync committed to, or finished, `scope`: what was counted of its folder, or of every
    /// folder of an account that syncs as one, is out of date. Also when the commit names no
    /// message, since a change of state alone (read elsewhere, moved on the server) names none.
    pub(crate) fn note_mail_commit(&self, scope: &SyncScope) {
        self.folder_counts
            .mail_changed(scope.account(), scope_folder(scope));
    }

    /// The last count of what `of` names, whether or not its mail has changed since. `None` until
    /// every part of it has been counted once.
    pub(crate) fn last_count(&self, of: &TotalOf) -> Option<usize> {
        match of {
            TotalOf::Folders(mailboxes) => mailboxes
                .iter()
                .map(|(account, mailbox)| {
                    let count = self.folder_counts.folder(account, mailbox).last()?;
                    Some(count.held.total)
                })
                .sum(),
            TotalOf::Filtered(list) => self.folder_counts.filtered(list).last(),
        }
    }

    /// Sets the total of `snapshot`, just built from a load that was `cut` or not, and returns
    /// what has to be counted for it.
    pub(super) fn set_total(
        &self,
        snapshot: &mut MailboxListSnapshot,
        cut: bool,
        of: Option<TotalOf>,
    ) -> Option<UncountedTotal> {
        let (built, rows) = (snapshot.total, snapshot.rows.len());
        let counted = of.as_ref().and_then(|of| self.last_count(of));
        snapshot.total = total(built, rows, cut, counted);
        of.filter(|_| cut).map(|of| UncountedTotal {
            of,
            built,
            rows,
            shown: snapshot.total,
        })
    }

    /// Counts what `uncounted` names and no kept count still answers, and returns whether the
    /// list would now say something else. Reads the store once per folder that changed.
    pub(super) async fn count_after_rows(&self, uncounted: &Uncounted) -> bool {
        {
            let _turn = self.folder_counts.turn.lock().await;
            let start = Instant::now();
            let mut walked = 0usize;
            if let Some((account, mailbox, _)) = &uncounted.notice {
                walked += usize::from(self.count_folder(account, &mailbox.id, Some(mailbox)).await);
            }
            match uncounted.total.as_ref().map(|total| &total.of) {
                Some(TotalOf::Folders(mailboxes)) => {
                    for (account, mailbox) in mailboxes {
                        walked += usize::from(self.count_folder(account, mailbox, None).await);
                    }
                }
                Some(TotalOf::Filtered(list)) => {
                    walked += usize::from(self.count_filtered(list).await);
                }
                None => {}
            }
            if walked > 0 {
                log::debug!(
                    "counted {walked} shown folder(s) in {}ms",
                    start.elapsed().as_millis()
                );
            }
        }
        let notice_moved = uncounted
            .notice
            .as_ref()
            .is_some_and(|(account, mailbox, shown)| {
                holds_more(mailbox, self.folder_counts.folder(account, &mailbox.id)) != *shown
            });
        let total_moved = uncounted.total.as_ref().is_some_and(|drawn| {
            total(drawn.built, drawn.rows, true, self.last_count(&drawn.of)) != drawn.shown
        });
        notice_moved || total_moved
    }

    /// Counts one folder unless its kept count still stands. `listed` is its row in the folder
    /// list, where a notice is to compare the two. A failed read keeps nothing, so the list goes
    /// on saying what it said.
    async fn count_folder(
        &self,
        account: &AccountId,
        id: &MailboxId,
        listed: Option<&Mailbox>,
    ) -> bool {
        if let Known::Current(count) = self.folder_counts.folder(account, id) {
            if let Some(listed) = listed {
                let count = FolderCount::of(Some(listed), count.held);
                self.folder_counts.pair_folder(account, id, count);
            }
            return false;
        }
        let seen = self.folder_counts.look_at_folder(account, id);
        match self.engine.mailbox_counts_of(account, id).await {
            Ok(held) => {
                let count = FolderCount::of(listed, held);
                self.folder_counts.keep_folder(account, id, seen, count);
                true
            }
            Err(err) => {
                log::warn!("a shown folder could not be counted: {err}");
                false
            }
        }
    }

    async fn count_filtered(&self, list: &FilteredList) -> bool {
        if self.folder_counts.filtered(list).is_current() {
            return false;
        }
        let seen = self.folder_counts.look_at_filtered(list);
        let counted = self
            .count_listed(&list.accounts, list.mailboxes.as_deref(), list.filter)
            .await;
        if let Some(counted) = counted {
            self.folder_counts.keep_filtered(list, seen, counted);
        }
        counted.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::total;

    #[test]
    fn a_load_that_was_not_cut_is_all_there_is() {
        assert_eq!(total(17, 17, false, None), 17);
        assert_eq!(total(17, 17, false, Some(900)), 17, "an old count is over");
        assert_eq!(total(0, 0, false, None), 0);
    }

    #[test]
    fn a_cut_load_always_says_there_is_more_until_it_is_counted() {
        assert_eq!(total(17, 17, true, None), 18);
        assert_eq!(total(430, 100, true, None), 430);
    }

    #[test]
    fn a_count_replaces_the_guess_and_never_goes_below_the_rows_read() {
        assert_eq!(total(500, 100, true, Some(600)), 600);
        assert_eq!(total(500, 100, true, Some(90)), 500);
        assert_eq!(
            total(17, 17, true, Some(17)),
            18,
            "an old count ends no list"
        );
    }
}
