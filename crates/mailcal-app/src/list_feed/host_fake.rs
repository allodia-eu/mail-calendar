//! A host of the feed for tests: it holds the rows it was handed and does to them what it is told,
//! as a client does.

use std::{sync::OnceLock, time::Duration};

use engine_api::Engine;
use engine_core::mail::Message;
use mailcal_rules::SnapshotRow;
use mailcal_viewmodel::{EmptyReason, RowOp, as_drawn};

use super::{FeedUpdate, FolderPane, ListFeed, ListFeedMode, ListName, ListUpdate, Seen};
use crate::{
    Account, App,
    tests_fakes::{FakeProvider, app_on},
};

/// `message`, received in `minute` of the day before yesterday and what follows it: mail as recent
/// as every sync depth keeps.
pub(crate) fn at(mut message: Message, minute: usize) -> Message {
    static DAY: OnceLock<String> = OnceLock::new();
    let day = DAY.get_or_init(|| {
        let day = time::OffsetDateTime::now_utc() - time::Duration::days(2);
        day.date().to_string()
    });
    let received = format!("{day}T{:02}:{:02}:00Z", minute / 60, minute % 60);
    message.received_at = Some(received.parse().unwrap());
    message
}

/// An app over `engine` whose feed runs in `mode`.
pub(crate) fn feeding(
    engine: Engine,
    accounts: Vec<Account<FakeProvider>>,
    mode: ListFeedMode,
) -> App<FakeProvider> {
    let mut app = app_on(engine, accounts, &std::sync::Arc::default());
    app.list_feed = Box::new(ListFeed::watching(&app.engine, mode));
    app
}

/// [`feeding`] in memory, for a host to draw from.
pub(crate) fn drawn(accounts: Vec<Account<FakeProvider>>) -> App<FakeProvider> {
    let engine = Engine::open_in_memory().unwrap();
    feeding(engine, accounts, ListFeedMode::Drawn)
}

/// What a client holds.
#[derive(Default)]
pub(crate) struct Host {
    pub(crate) seen: Seen,
    /// `None` while the list is drawn elsewhere.
    pub(crate) rows: Option<Vec<SnapshotRow>>,
    pub(crate) name: ListName,
    pub(crate) more: bool,
    pub(crate) empty_reason: Option<EmptyReason>,
    pub(crate) pane: FolderPane,
    /// Every update of the list since the last [`follow`](Self::follow) began.
    pub(crate) told: Vec<ListUpdate>,
}

impl Host {
    /// Takes updates until none comes.
    pub(crate) async fn follow(&mut self, app: &App<FakeProvider>) {
        self.told.clear();
        while let Ok(update) =
            tokio::time::timeout(Duration::from_secs(5), app.list_feed_next(self.seen)).await
        {
            self.take(update.expect("the feed is drawn from"));
        }
        // What the changes led to is what a host that starts now is given.
        let anew = app.list_feed.out().current().map(|(rows, more)| {
            assert_eq!(self.more, more);
            rows.iter().map(as_drawn).collect::<Vec<_>>()
        });
        let held = self.rows.as_ref();
        assert_eq!(held.map(|rows| rows.iter().map(as_drawn).collect()), anew);
    }

    fn take(&mut self, update: FeedUpdate) {
        self.name = update.name;
        self.more = update.more;
        self.empty_reason = update.empty_reason;
        if let Some(pane) = update.pane {
            self.seen.pane = Some(pane.revision);
            self.pane = pane;
        }
        let Some(list) = update.list else { return };
        self.told.push(list.clone());
        match list {
            ListUpdate::Elsewhere { revision } => {
                self.rows = None;
                self.seen.list = Some(revision);
            }
            ListUpdate::Window(window) => {
                self.rows = Some(window.rows);
                self.seen.list = Some(window.revision);
            }
            ListUpdate::Changes(changes) => {
                assert_eq!(Some(changes.base), self.seen.list, "of the window held");
                let rows = self.rows.as_mut().expect("changes follow a window");
                for op in changes.ops {
                    match op {
                        RowOp::Remove { at } => drop(rows.remove(at)),
                        RowOp::Insert { at, row } => rows.insert(at, row),
                        RowOp::Replace { at, row } => rows[at] = row,
                    }
                }
                self.seen.list = Some(changes.revision);
            }
        }
    }

    /// The rows by name: a message by its key, a conversation by its id and its size.
    pub(crate) fn names(&self) -> Vec<String> {
        self.rows.iter().flatten().map(name).collect()
    }

    /// How many rows the updates of the last [`follow`](Self::follow) touched, and whether all of
    /// them were changes rather than a whole window.
    pub(crate) fn touched(&self) -> Option<usize> {
        let ops = self.told.iter().map(|update| match update {
            ListUpdate::Changes(changes) => Some(changes.ops.len()),
            _ => None,
        });
        ops.sum()
    }
}

pub(crate) fn name(row: &SnapshotRow) -> String {
    match row {
        SnapshotRow::Flat(row) => row.key.clone(),
        SnapshotRow::Thread(row) => format!("{}({})", row.thread_id, row.message_count),
    }
}

pub(crate) fn key(key: &str) -> engine_api::ProviderKey {
    engine_api::ProviderKey::new(key).unwrap()
}
