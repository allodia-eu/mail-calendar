//! The list feed as a client reaches it: one waiting call, and the ways to end the wait.
//!
//! An integration test because the feed is chosen by the environment as a core starts, and this
//! process is the only one that may ask for it. The futures are polled as a client polls them, on
//! a thread that belongs to no runtime.

use std::{
    future::Future,
    pin::pin,
    sync::{Arc, Once},
    task::{Context, Poll, Wake},
    thread::{self, Thread},
    time::{Duration, Instant},
};

use mailcal_bindings::{
    Intent, ListFeed, ListFeedSeen, ListFeedUpdate, ListName, ListOp, ListUpdate, LogLevel, Logger,
    MailcalApp, Observer, SnapshotRow, Surface,
};

struct Silent;

impl Logger for Silent {
    fn log(&self, _level: LogLevel, _target: String, _message: String) {}
}

impl Observer for Silent {
    fn surface_changed(&self, _surface: Surface) {}
}

/// Longer than anything here takes, and far shorter than a wait that nothing ends.
const PROMPT: Duration = Duration::from_secs(10);

/// How long nothing changes once the sample mail is in.
const QUIET: Duration = Duration::from_secs(1);

/// The sample mailbox, empty until it syncs, in a core whose list is drawn from the feed.
fn core() -> Arc<MailcalApp> {
    static DRAWN: Once = Once::new();
    // SAFETY: every test begins here, so nothing else in this process reads the environment yet.
    DRAWN.call_once(|| unsafe { std::env::set_var("MAILCAL_LIST_FEED", "drawn") });
    MailcalApp::new_demo(
        Box::new(Silent),
        Box::new(Silent),
        LogLevel::Error,
        "Etc/UTC".to_owned(),
    )
}

/// What a client holds, and what it does with an update.
#[derive(Default)]
struct Client {
    seen: ListFeedSeen,
    rows: Vec<SnapshotRow>,
}

impl Client {
    /// Waits for one update and takes it in.
    fn next(&mut self, feed: &ListFeed) -> ListFeedUpdate {
        let update = answer(feed, self.seen).expect("the feed goes on");
        if let Some(pane) = &update.pane {
            self.seen.pane = Some(pane.revision);
        }
        match update.list.clone() {
            None => {}
            Some(ListUpdate::Elsewhere { revision }) => {
                self.rows.clear();
                self.seen.list = Some(revision);
            }
            Some(ListUpdate::Window { revision, rows }) => {
                self.rows = rows;
                self.seen.list = Some(revision);
            }
            Some(ListUpdate::Changes {
                base,
                revision,
                ops,
            }) => {
                assert_eq!(Some(base), self.seen.list, "for the rows held");
                for op in ops {
                    match op {
                        ListOp::Remove { at } => drop(self.rows.remove(at as usize)),
                        ListOp::Insert { at, row } => self.rows.insert(at as usize, row),
                        ListOp::Replace { at, row } => self.rows[at as usize] = row,
                    }
                }
                self.seen.list = Some(revision);
            }
        }
        update
    }

    /// Syncs the sample mail and takes updates in until nothing has changed for a while.
    fn sync(&mut self, app: &MailcalApp, feed: &ListFeed) {
        app.dispatch(Intent::RefreshMail);
        while self.rows.is_empty() || within(QUIET, feed, self.seen).is_some() {
            self.next(feed);
        }
    }
}

/// Wakes the thread that polls.
struct Unpark(Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// What one call answers within `time`, or `None` when it is still waiting then. The call is then
/// dropped, as a cancelled coroutine drops it.
fn within(time: Duration, feed: &ListFeed, seen: ListFeedSeen) -> Option<Option<ListFeedUpdate>> {
    let waker = Arc::new(Unpark(thread::current())).into();
    let mut call = pin!(feed.next(seen));
    let until = Instant::now() + time;
    loop {
        if let Poll::Ready(update) = call.as_mut().poll(&mut Context::from_waker(&waker)) {
            return Some(update);
        }
        let left = until.checked_duration_since(Instant::now())?;
        thread::park_timeout(left);
    }
}

/// What one call answers. It does answer.
fn answer(feed: &ListFeed, seen: ListFeedSeen) -> Option<ListFeedUpdate> {
    within(PROMPT, feed, seen).expect("the wait ends")
}

fn of(row: &SnapshotRow) -> (String, String) {
    match row {
        SnapshotRow::Flat { row } => (row.account.clone(), row.key.clone()),
        SnapshotRow::Thread { row } => (row.account.clone(), row.latest_key.clone()),
    }
}

/// The rows by name.
fn names(rows: &[SnapshotRow]) -> Vec<(String, String)> {
    rows.iter().map(of).collect()
}

/// What the snapshot says is selected.
fn selected(app: &MailcalApp) -> ListName {
    let list = app.mailbox_list();
    ListName {
        selected_account: list.selected_account,
        selected: list.selected,
        showing_outbox: list.showing_outbox,
        mode: list.mode,
    }
}

/// Asks for more rows and takes the answer in: no row follows, so it is a revision without ops.
fn ask_for_more(app: &MailcalApp, client: &mut Client, feed: &ListFeed) {
    app.dispatch(Intent::ShowMore);
    // An earlier wait that was left behind would take the answer now.
    thread::sleep(Duration::from_millis(300));
    let update = client.next(feed);
    let Some(ListUpdate::Changes { ops, .. }) = update.list else {
        panic!("not a change to the window held");
    };
    assert!(ops.is_empty());
    assert!(!update.more);
}

/// Ends a wait with `end`, from another thread, once it is under way.
fn ended_by(feed: &ListFeed, seen: ListFeedSeen, end: impl FnOnce() + Send) {
    thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(300));
            end();
        });
        assert!(answer(feed, seen).is_none(), "the feed ended");
    });
}

#[test]
fn a_client_starts_with_a_window_and_a_change_is_ops_on_it() {
    let app = core();
    let feed = app.list_feed().expect("this core offers the feed");
    let mut client = Client::default();
    let first = client.next(&feed);
    assert!(matches!(first.list, Some(ListUpdate::Window { rows, .. }) if rows.is_empty()));
    assert!(first.pane.is_some_and(|pane| pane.accounts.len() == 1));

    app.dispatch(Intent::RefreshMail);
    while client.rows.is_empty() {
        let update = client.next(&feed);
        assert!(!matches!(update.list, Some(ListUpdate::Window { .. })));
    }
    client.sync(&app, &feed);
    assert_eq!(names(&client.rows), names(&app.mailbox_list().rows));
}

#[test]
fn a_client_that_holds_nothing_or_something_else_gets_a_window() {
    let app = core();
    let feed = app.list_feed().expect("this core offers the feed");
    let mut client = Client::default();
    client.sync(&app, &feed);
    let held = client.seen.list.expect("a list is held");
    for list in [None, Some(held - 1), Some(held + 1)] {
        let seen = ListFeedSeen {
            list,
            ..client.seen
        };
        let update = answer(&feed, seen).expect("the feed goes on");
        let Some(ListUpdate::Window { revision, rows }) = update.list else {
            panic!("not a window for {list:?}");
        };
        assert_eq!((revision, rows.len()), (held, client.rows.len()));
        assert!(update.pane.is_none(), "the pane held is right");
    }
}

#[test]
fn a_wait_that_is_dropped_takes_no_change_from_the_next_one() {
    let app = core();
    let feed = app.list_feed().expect("this core offers the feed");
    let mut client = Client::default();
    client.sync(&app, &feed);
    assert!(within(QUIET, &feed, client.seen).is_none());
    ask_for_more(&app, &mut client, &feed);
}

#[test]
fn stopping_ends_the_wait_at_once_and_for_good() {
    let app = core();
    let feed = app.list_feed().expect("this core offers the feed");
    let mut client = Client::default();
    client.sync(&app, &feed);
    ended_by(&feed, client.seen, || feed.stop());
    assert!(answer(&feed, ListFeedSeen::default()).is_none());

    // The next one takes up where this one was.
    let feed = app.list_feed().expect("this core offers the feed");
    ask_for_more(&app, &mut client, &feed);
}

#[test]
fn the_end_of_the_core_ends_the_wait() {
    let app = core();
    let feed = app.list_feed().expect("this core offers the feed");
    let mut client = Client::default();
    client.sync(&app, &feed);
    ended_by(&feed, client.seen, move || drop(app));
    assert!(answer(&feed, client.seen).is_none());
}

#[test]
fn an_update_names_its_list_and_says_why_that_is_empty() {
    let app = core();
    let feed = app.list_feed().expect("this core offers the feed");
    let mut client = Client::default();
    client.sync(&app, &feed);
    let list = app.mailbox_list();
    let account = list.accounts[0].id.clone();
    let filled = list.account_folders[0].folders[0].key.clone();
    // No folder has the second key, so its list is empty.
    for (key, empty) in [(filled, false), ("nowhere".to_owned(), true)] {
        app.dispatch(Intent::SelectFolder {
            account: account.clone(),
            key: key.clone(),
        });
        let update = client.next(&feed);
        assert!(matches!(update.list, Some(ListUpdate::Window { .. })));
        assert_eq!(update.name.selected_account.as_ref(), Some(&account));
        assert_eq!(update.name.selected, Some(key));
        // The snapshot follows on its own.
        thread::sleep(QUIET);
        let update = answer(&feed, ListFeedSeen::default()).expect("the feed goes on");
        assert_eq!(update.name, selected(&app));
        assert_eq!(update.empty_reason, app.mailbox_list().empty_reason);
        assert_eq!(update.empty_reason.is_some(), empty);
        client = Client::default();
        client.next(&feed);
    }
}

#[test]
fn the_pane_loses_an_account_that_is_removed() {
    let app = core();
    let feed = app.list_feed().expect("this core offers the feed");
    let mut client = Client::default();
    client.sync(&app, &feed);
    let before = client.seen.pane;
    let account = app.mailbox_list().accounts[0].id.clone();
    // The sample mailbox has no credential to erase, which it says; the account is gone.
    drop(app.remove_account(account));
    let pane = loop {
        if let Some(pane) = client.next(&feed).pane
            && pane.accounts.is_empty()
        {
            break pane;
        }
    };
    assert!(Some(pane.revision) > before);
}
