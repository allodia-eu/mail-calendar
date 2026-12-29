//! Comparing the feed's rows with those of the list on screen.
//!
//! What a client can see of each row is compared, and only counts are kept. Two lists that are both
//! right can still differ, and each such case is named here and counted apart, so that what is
//! left is a fault in one of them:
//!
//! - **Equal dates.** The list on screen puts them in ascending order of account and key, the
//!   engine in descending order. The feed's rows are put in the other order before the comparison.
//! - **How far each was read.** The lists end at different rows, so the rows from the date where
//!   the shorter one stops are not compared. This covers long conversations: the one list reads a
//!   number of messages, the other a number of conversations. Totals are not compared, since the
//!   feed knows only whether more follow.
//! - **A removal under way.** The list on screen hides a message in every folder, until the store
//!   files it elsewhere or the app restarts; the feed hides it in the folder it leaves, until a
//!   sync has shown the removal. A differing row of a conversation with such a message is counted
//!   under this name.

use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
};

use engine_api::{Provider, QueuedRemoval};
use mailcal_rules::SnapshotRow;
use mailcal_viewmodel::{RowOp, ViewMode, row_identity, row_ops};

use super::held::Entry;
use crate::{App, snapshot::Asked};

/// `(account, key)` of messages.
type Messages = HashSet<(String, String)>;

/// A list that reached the screen and is to be compared.
#[derive(Debug)]
pub(super) struct Unchecked {
    asked: Asked,
    /// How many changes were reported when its build began: any more, and the two lists read
    /// different mail.
    told: u64,
}

/// What the comparisons so far came to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Checked {
    /// The lists compared.
    pub(crate) lists: usize,
    /// The lists not compared, because mail changed or another list opened meanwhile.
    pub(crate) overtaken: usize,
    /// What their rows came to.
    pub(crate) rows: Compared,
}

/// What comparing rows came to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Compared {
    /// The rows that are the same and in the same place.
    pub(crate) agree: usize,
    /// The rows that are not, and nothing explains it.
    pub(crate) differ: usize,
    /// The rows that are not, for a removal under way.
    pub(crate) removal: usize,
    /// The rows that moved to undo the other order of equal dates.
    pub(crate) tied: usize,
}

/// A row of the feed, with what places it.
struct Placed<'a> {
    row: &'a SnapshotRow,
    date: Option<engine_api::UtcDateTime>,
    /// What the list on screen breaks equal dates on.
    tie: (String, String),
}

impl<P: Provider> App<P> {
    /// Leaves the list `asked` names, which just reached the screen, to be compared by
    /// [`check_list`](Self::check_list). `told` is how many changes were reported when its build
    /// began.
    pub(crate) fn leave_unchecked(&self, asked: &Asked, told: u64) {
        if !self.list_feed.shadows() || !self.feeds(asked) {
            return;
        }
        let asked = asked.clone();
        let earlier = self
            .list_feed
            .unchecked()
            .replace(Unchecked { asked, told });
        if earlier.is_some() {
            self.note_check(None);
        }
    }

    /// Compares the list on screen with the feed's, if that is still to be done.
    pub(crate) async fn check_list(&self) {
        let Some(Unchecked { asked, told }) = self.list_feed.unchecked().take() else {
            return;
        };
        let asked = &asked;
        if !self.catch_up().await {
            return self.note_check(None);
        }
        let following = self.list_feed.following.lock().await;
        let mut under_way = self.pending_hidden_keys();
        for (account, _) in following.list.iter().flat_map(|held| &held.mailboxes) {
            let Ok(queued) = self.engine.queued_removals(account).await else {
                return self.note_check(None);
            };
            let key = |one: QueuedRemoval| (account.as_str().into(), one.message.as_str().into());
            under_way.extend(queued.into_iter().map(key));
        }
        let compared = following.list.as_ref().and_then(|held| {
            let mut shown = self.mailbox_list.get();
            if held.asked != *asked || !self.still_asked(asked) || self.list_feed.told() != told {
                return None;
            }
            let out = self.list_feed.out();
            let (rows, more) = out.current()?;
            // A photo can arrive between the two: both get those known now.
            let mut rows = rows.to_vec();
            self.attach_photos(&mut rows);
            self.attach_photos(&mut shown.rows);
            let feed = rows
                .iter()
                .zip(held.entries())
                .map(|(row, Entry { place, members })| {
                    let thread = members[0].mail.thread_id.as_ref();
                    let tie = match thread.filter(|_| asked.mode == ViewMode::Threaded) {
                        Some(thread) => thread.as_str().to_owned(),
                        None => members[0].mail.key.as_str().to_owned(),
                    };
                    Placed {
                        row,
                        date: place.date,
                        tie: (place.account.as_str().to_owned(), tie),
                    }
                });
            let cut = !shown.total_is_exact || shown.total > shown.rows.len();
            Some(compare(
                (&shown.rows, cut),
                (feed.collect(), more),
                &under_way,
            ))
        });
        self.note_check(compared);
    }

    fn note_check(&self, compared: Option<Compared>) {
        let mut checked = self.list_feed.checked.lock().expect("check mutex poisoned");
        let Some(rows) = compared else {
            checked.overtaken += 1;
            return;
        };
        checked.lists += 1;
        checked.rows.agree += rows.agree;
        checked.rows.differ += rows.differ;
        checked.rows.removal += rows.removal;
        checked.rows.tied += rows.tied;
        let level = if rows.differ == 0 {
            log::Level::Info
        } else {
            log::Level::Warn
        };
        log::log!(
            level,
            "mail list check: {} row(s) agree, {} differ, {} differ because a message is being \
             moved; {} were in another order for equal dates. Since the start: {} list(s) \
             compared, {} row(s) differ, {} list(s) changed too soon to compare",
            rows.agree,
            rows.differ,
            rows.removal,
            rows.tied,
            checked.lists,
            checked.rows.differ,
            checked.overtaken,
        );
    }

    /// What the comparisons so far came to.
    #[cfg(test)]
    pub(crate) fn checked(&self) -> Checked {
        *self.list_feed.checked.lock().unwrap()
    }
}

/// Compares the rows on `screen` with those of the `feed`, each with whether its list goes on.
fn compare(
    (screen, cut): (&[SnapshotRow], bool),
    (mut feed, more): (Vec<Placed<'_>>, bool),
    under_way: &Messages,
) -> Compared {
    // A conversation is in one list with the message and in the other without it, as another kind
    // of row when one message is left.
    let beside: Messages = (screen.iter())
        .chain(feed.iter().map(|placed| placed.row))
        .filter(|row| messages_of(row).any(|message| under_way.contains(&message)))
        .flat_map(messages_of)
        .collect();
    let before: HashMap<_, _> = (feed.iter().map(|placed| row_identity(placed.row)))
        .zip(0_usize..)
        .collect();
    feed.sort_by(|a, b| (Reverse(a.date), &a.tie).cmp(&(Reverse(b.date), &b.tie)));
    let tied = (feed.iter().enumerate())
        .filter(|(at, placed)| before[&row_identity(placed.row)] != *at)
        .count();

    // The date from which one of the two may lack rows the other has. A list that goes on and
    // shows nothing says nothing.
    let mut ends = Vec::new();
    for (goes_on, last) in [
        (cut, screen.last()),
        (more, feed.last().map(|placed| placed.row)),
    ] {
        match last {
            Some(last) if goes_on => ends.push(date_of(last)),
            None if goes_on => return Compared::default(),
            _ => {}
        }
    }
    let end = ends.into_iter().max();
    let reached = |row: &&SnapshotRow| end.is_none_or(|end| date_of(row) > end);
    let screen: Vec<SnapshotRow> = screen.iter().filter(reached).cloned().collect();
    let feed: Vec<SnapshotRow> = (feed.iter().map(|placed| placed.row))
        .filter(reached)
        .cloned()
        .collect();

    let ops = row_ops(&screen, &feed);
    // Removals come first and count from the bottom, so their positions are the screen's own. A
    // row that moved is removed and inserted, and is one difference.
    let differing: HashMap<_, _> = ops
        .iter()
        .map(|op| match op {
            RowOp::Remove { at } => &screen[*at],
            RowOp::Insert { row, .. } | RowOp::Replace { row, .. } => row,
        })
        .map(|row| (row_identity(row), row))
        .collect();
    let removal = (differing.values())
        .filter(|row| messages_of(row).any(|message| beside.contains(&message)))
        .count();
    let agree = (feed.iter())
        .filter(|row| !differing.contains_key(&row_identity(row)))
        .count();
    Compared {
        agree,
        differ: differing.len() - removal,
        removal,
        tied,
    }
}

/// The row's date as it is drawn: comparable as text, and empty for a message without one, which
/// every list puts last.
fn date_of(row: &SnapshotRow) -> &str {
    match row {
        SnapshotRow::Flat(row) => &row.date,
        SnapshotRow::Thread(row) => &row.latest_date,
    }
}

fn messages_of(row: &SnapshotRow) -> Box<dyn Iterator<Item = (String, String)> + '_> {
    match row {
        SnapshotRow::Flat(row) => Box::new(std::iter::once((row.account.clone(), row.key.clone()))),
        SnapshotRow::Thread(row) => {
            let messages = row.messages.iter();
            Box::new(messages.map(|one| (one.account.clone(), one.key.clone())))
        }
    }
}

#[cfg(test)]
#[path = "check_tests.rs"]
mod tests;
