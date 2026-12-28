//! A measurement: what handing a client the mail list costs, whole and as a window with changes.
//!
//! Everything a call hands over is worked out before the first one, so a call costs its copy out
//! of the core, its conversion and its crossing, which is what `MailcalApp::mailbox_list` costs.

use std::{path::Path, sync::Arc, time::Instant};

use mailcal_rules::SnapshotRow as AppSnapshotRow;
use mailcal_viewmodel::{Changes, MailboxListSnapshot as AppSnapshot, Window};

use crate::{ListChanges, ListWindow, MailboxListSnapshot, MailcalError};

/// The messages of the generator's one very long conversation, near the top of its list.
const LONG: u32 = 90;
/// The row whose flag changes in [`CrossingCase::OneFlag`].
const FLAGGED_ROW: usize = 10;

/// Which list, and which change to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum CrossingCase {
    /// 100 rows, and one sync of 17 new and 8 changed messages.
    Sync,
    /// 100 rows, and one of them flagged.
    OneFlag,
    /// 500 rows, and the same sync.
    SyncOf500,
    /// 100 rows without the conversation of 90 messages, and the same sync.
    SyncWithoutLong,
}

/// The lists of every [`CrossingCase`], ready to be handed over.
#[derive(uniffi::Object)]
pub struct ListCrossing {
    before: AppSnapshot,
    after: AppSnapshot,
}

/// One case's two lists and what lies between them.
#[derive(uniffi::Object)]
pub struct ListCrossingCase {
    before: Window,
    after: AppSnapshot,
    without_rows: AppSnapshot,
    changes: Changes,
}

#[uniffi::export]
impl ListCrossing {
    /// Seeds a mailbox in the empty directory `dir` and takes its list before and after a sync.
    /// Blocks for as long as that takes.
    #[uniffi::constructor]
    pub fn new(dir: String) -> Result<Arc<Self>, MailcalError> {
        let day = time::OffsetDateTime::now_utc().date().to_string();
        let (before, after) = mailcal_bench::lists_around_a_sync(Path::new(&dir), &day)
            .map_err(|failure| MailcalError::Config(failure.to_string()))?;
        Ok(Arc::new(Self { before, after }))
    }

    /// The lists of the case `which`: a name of C's own would not compile in the Swift header.
    pub fn prepare(&self, which: CrossingCase) -> Arc<ListCrossingCase> {
        let count = if which == CrossingCase::SyncOf500 {
            500
        } else {
            100
        };
        let window = |list: &AppSnapshot| {
            let rows = list
                .rows
                .iter()
                .filter(|row| which != CrossingCase::SyncWithoutLong || messages_of(row) < LONG);
            rows.take(count).cloned().collect::<Vec<_>>()
        };
        let before = window(&self.before);
        let mut after = self.after.clone();
        after.rows = if which == CrossingCase::OneFlag {
            let mut rows = before.clone();
            flag(&mut rows[FLAGGED_ROW]);
            rows
        } else {
            window(&self.after)
        };
        let before = Window {
            revision: 1,
            rows: before,
        };
        let changes = before.changes_to(&window_of(&after));
        Arc::new(ListCrossingCase {
            before,
            without_rows: AppSnapshot {
                rows: Vec::new(),
                ..after.clone()
            },
            after,
            changes,
        })
    }
}

#[uniffi::export]
impl ListCrossingCase {
    /// The window a client holds when the changes arrive.
    pub fn held(&self) -> ListWindow {
        self.before.clone().into()
    }

    /// The whole snapshot after the change, as `MailcalApp::mailbox_list` hands it over.
    pub fn whole(&self) -> MailboxListSnapshot {
        self.after.clone().into()
    }

    /// [`whole`](Self::whole) with no rows: the share of the folder pane and the list's own facts.
    pub fn whole_without_rows(&self) -> MailboxListSnapshot {
        self.without_rows.clone().into()
    }

    /// The window after the change.
    pub fn window(&self) -> ListWindow {
        window_of(&self.after).into()
    }

    /// What turns the window before the change into the one after it.
    pub fn changes(&self) -> ListChanges {
        self.changes.clone().into()
    }

    /// How long the core takes to work the changes out, in nanoseconds: no part of
    /// [`changes`](Self::changes), and never on the thread that draws.
    pub fn diff_nanos(&self) -> u64 {
        let after = window_of(&self.after);
        let start = Instant::now();
        std::hint::black_box(self.before.changes_to(&after));
        u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX)
    }
}

fn window_of(list: &AppSnapshot) -> Window {
    Window {
        revision: 2,
        rows: list.rows.clone(),
    }
}

fn messages_of(row: &AppSnapshotRow) -> u32 {
    match row {
        AppSnapshotRow::Flat(_) => 1,
        AppSnapshotRow::Thread(row) => row.message_count,
    }
}

fn flag(row: &mut AppSnapshotRow) {
    match row {
        AppSnapshotRow::Flat(row) => row.flagged = !row.flagged,
        AppSnapshotRow::Thread(row) => {
            row.flagged = !row.flagged;
            row.messages[0].flagged = row.flagged;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_case_hands_over_the_rows_and_the_changes_it_says() {
        let dir = tempfile::tempdir().expect("a directory");
        let lists = ListCrossing::new(dir.path().display().to_string()).expect("the lists");
        for (name, case, rows) in [
            ("sync", CrossingCase::Sync, 100),
            ("one flag", CrossingCase::OneFlag, 100),
            ("500 rows", CrossingCase::SyncOf500, 500),
            ("without the long one", CrossingCase::SyncWithoutLong, 100),
        ] {
            let ready = lists.prepare(case);
            let longest = |rows: &[AppSnapshotRow]| rows.iter().map(messages_of).max();
            let long = longest(&ready.before.rows).max(longest(&ready.after.rows));
            assert_eq!(long >= Some(LONG), case != CrossingCase::SyncWithoutLong);
            assert_eq!(ready.held().rows.len(), rows, "{name}");
            assert_eq!(ready.whole().rows.len(), rows, "{name}");
            assert_eq!(ready.window().rows.len(), rows, "{name}");
            assert!(!ready.whole().account_folders.is_empty(), "{name}");
            assert!(ready.whole_without_rows().rows.is_empty(), "{name}");
            let changes = ready.changes();
            println!(
                "{name}: {} ops over {rows} rows of {} messages",
                changes.ops.len(),
                ready.after.rows.iter().map(messages_of).sum::<u32>()
            );
            if case == CrossingCase::OneFlag {
                assert_eq!(changes.ops.len(), 1);
            } else {
                assert!((10..60).contains(&changes.ops.len()), "{name}");
            }
        }
    }
}
