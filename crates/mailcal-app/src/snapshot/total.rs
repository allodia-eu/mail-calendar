//! How many rows a list says there are, and the counts that follow a list's rows.
//!
//! A folder larger than the load window hands the build a full window, whose rows say nothing of
//! how many there are beyond them. A flat list then reports the store's own count of the folder
//! (of each account's inbox, in the unified view; of what the filter keeps, in a filtered list),
//! which is taken **after** the rows are shown ([`count`](super::count)) and kept in
//! [`FolderCountStore`](crate::folder_counts::FolderCountStore). A threaded list counts
//! conversations, which the store has no count of. Whatever is not counted is still said to be
//! there: a list that reported exactly its own rows would never be asked for more. It is not said
//! to be a count, though: [`Total::exact`] is what lets a client show the number.

use engine_api::{AccountId, MailboxId, Provider, SyncScope};
use mailcal_rules::ListFilter;
use mailcal_viewmodel::{MailboxListSnapshot, ViewMode};

use crate::{App, folder_counts::FilteredList, sync_unbound::scope_folder};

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

/// How many rows a list has in all, and whether that was counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Total {
    pub(crate) rows: usize,
    /// Everything was read, or counted. Else `rows` only says that there are more. A count the
    /// mail has moved past since still is one: like the rows, it follows with the next rebuild.
    pub(crate) exact: bool,
}

/// The total of a list that drew `rows` of the `built` ones its load made. `cut` says the load
/// filled its window, so the store may hold more; `counted` is the last count of them, if any.
///
/// While `cut` holds the total is at least one more than the rows, whatever an earlier count
/// said: a client asks for the next page only while it has fewer rows than the total.
pub(crate) fn total(built: usize, rows: usize, cut: bool, counted: Option<usize>) -> Total {
    if !cut {
        return Total {
            rows: built,
            exact: true,
        };
    }
    let least = built.max(rows + 1);
    let rows = counted.map_or(least, |counted| counted.max(least));
    Total {
        rows,
        exact: counted == Some(rows),
    }
}

/// The total of a list whose load was cut, as it was drawn.
#[derive(Debug)]
pub(crate) struct UncountedTotal {
    pub(super) of: TotalOf,
    /// The rows the load made, and those of them that were drawn.
    built: usize,
    rows: usize,
    /// The total the list says now.
    shown: Total,
}

impl UncountedTotal {
    /// Whether the list would say something else with `counted` as the last count.
    pub(super) fn moved(&self, counted: Option<usize>) -> bool {
        total(self.built, self.rows, true, counted) != self.shown
    }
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
        let shown = total(built, rows, cut, counted);
        (snapshot.total, snapshot.total_is_exact) = (shown.rows, shown.exact);
        of.filter(|_| cut).map(|of| UncountedTotal {
            of,
            built,
            rows,
            shown,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Total, total};

    fn exactly(rows: usize) -> Total {
        Total { rows, exact: true }
    }

    fn at_least(rows: usize) -> Total {
        Total { rows, exact: false }
    }

    #[test]
    fn a_load_that_was_not_cut_is_all_there_is() {
        assert_eq!(total(17, 17, false, None), exactly(17));
        assert_eq!(
            total(17, 17, false, Some(900)),
            exactly(17),
            "an old count is over"
        );
        assert_eq!(total(0, 0, false, None), exactly(0));
    }

    #[test]
    fn a_cut_load_says_there_is_more_and_no_number_until_it_is_counted() {
        assert_eq!(total(17, 17, true, None), at_least(18));
        assert_eq!(total(430, 100, true, None), at_least(430));
    }

    #[test]
    fn a_count_replaces_the_guess_and_never_goes_below_the_rows_read() {
        assert_eq!(total(500, 100, true, Some(600)), exactly(600));
        assert_eq!(total(500, 100, true, Some(500)), exactly(500));
        assert_eq!(total(500, 100, true, Some(90)), at_least(500));
        assert_eq!(
            total(17, 17, true, Some(17)),
            at_least(18),
            "an old count ends no list"
        );
    }
}
