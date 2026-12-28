//! The timed cells. What each starts and stops on is in the crate's `README.md`; the two move
//! together.

use std::{
    path::Path,
    sync::{
        Arc, Mutex, OnceLock, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

use engine_api::{EmailAddress, TimeZoneId};
use mailcal_app::{Account, App, AppObserver, FolderRef, Intent, Surface, Telemetry, TimeZoneInit};
use mailcal_rules::SnapshotRow;
use mailcal_viewmodel::MailboxListSnapshot;
use serde::Serialize;

use crate::{
    allocations::Allocations,
    change::{Change, NEWEST_ARRIVAL},
    counts::Counts,
    mailbox::{INBOX, OWNER, SENT},
    memory::Memory,
    server::Server,
    store::{ACCOUNT, Failure, account, open},
};

mod crossing;
pub use crossing::lists_around_a_sync;

/// One thing a run does and times.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cell {
    /// Start-up on an existing store, to the unified inbox.
    Launch,
    /// Opening the inbox folder from another one.
    Open,
    /// One page further, with this many pages held.
    Page(usize),
    /// A change landing with five pages held.
    Land,
    /// Paging while the list says there is more, as a client does. Not timed.
    ReachClient,
    /// Paging until [`PATIENCE`] pages in a row add nothing, whatever the list says. Not timed.
    ReachAll,
}

impl Cell {
    /// Every cell by name.
    pub(crate) const ALL: [(&'static str, Self); 8] = [
        ("launch", Self::Launch),
        ("open", Self::Open),
        ("page-1", Self::Page(1)),
        ("page-4", Self::Page(4)),
        ("page-5", Self::Page(5)),
        ("land", Self::Land),
        ("reach-client", Self::ReachClient),
        ("reach-all", Self::ReachAll),
    ];

    pub(crate) fn named(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, cell)| *cell)
    }
}

/// Rows in a page.
pub(crate) const PAGE: usize = 100;

/// Pages in a row that add nothing before the list is taken to have ended. The app reads four
/// messages for each row it may show and rounds that up to a multiple of 2,000. A core that reads
/// no further than that does so once in five pages: ten pages are two such reads, in case all the
/// first one brings belongs to conversations already listed.
const PATIENCE: usize = 10;

/// Pages after which a list that still grows is a failure: more than any mailbox paged here holds.
const MOST_STEPS: usize = 500;

/// Pages a change lands on.
const LAND_PAGES: usize = 5;

/// What one run measured and what the list showed at its end.
#[derive(Debug, Serialize)]
pub(crate) struct Run {
    /// To the first list that shows what the cell waits for, in microseconds; `None` when a page
    /// added no rows, or nothing was timed.
    pub(crate) first_us: Option<u64>,
    /// Rows in that first list.
    pub(crate) first_rows: Option<usize>,
    /// To the end of all the work the cell started, in microseconds.
    pub(crate) settled_us: Option<u64>,
    /// Allocations up to the first list and up to the end; `None` in a build that does not count.
    pub(crate) first_allocations: Option<Allocations>,
    /// See [`Self::first_allocations`].
    pub(crate) settled_allocations: Option<Allocations>,
    /// Requests the server answered between the start and the end.
    pub(crate) server_calls: usize,
    /// Rows in the list.
    pub(crate) rows: usize,
    /// Pages asked for up to the last that added rows; `None` where the cell does not page to an
    /// end.
    pub(crate) steps: Option<usize>,
    /// Rows the list says there are.
    pub(crate) total: usize,
    /// A digest of what the rows are, to tell two lists apart.
    pub(crate) digest: String,
    /// The same digest of the first list, and of as many rows from the top of the list at the end:
    /// equal when the first list was already right.
    pub(crate) first_digest: Option<String>,
    /// See [`Self::first_digest`].
    pub(crate) settled_top_digest: Option<String>,
    /// What the process held at the end.
    #[serde(flatten)]
    pub(crate) memory: Memory,
}

/// A list pulled the moment it was announced, as a client pulls it.
struct Pull {
    at: Instant,
    allocated: Allocations,
    rows: usize,
    arrived: bool,
    /// The list itself, while the clock runs, unless an earlier one is the first list if this one
    /// is.
    list: Option<MailboxListSnapshot>,
}

/// Pulls the list on every signal, on the thread that signals.
#[derive(Default)]
struct Client {
    app: OnceLock<Weak<App<Server>>>,
    pulls: Mutex<Vec<Pull>>,
    /// Whether the clock runs. Lists kept before it would stay in the heap the run reports.
    timing: AtomicBool,
}

impl AppObserver for Client {
    fn surface_changed(&self, surface: Surface) {
        if surface != Surface::MailboxList {
            return;
        }
        let Some(app) = self.app.get().and_then(Weak::upgrade) else {
            return;
        };
        let list = app.mailbox_list();
        let (at, allocated) = (Instant::now(), Allocations::so_far());
        let rows = list.rows.len();
        let arrived = list.rows.iter().any(|row| id_of(row) == NEWEST_ARRIVAL);
        let mut pulls = self.pulls.lock().expect("pulls");
        // Keeping every list would charge an app that signals often for memory of the bench's.
        let passed_over = pulls
            .iter()
            .any(|earlier| earlier.rows >= rows && earlier.arrived >= arrived);
        pulls.push(Pull {
            at,
            allocated,
            rows,
            arrived,
            list: (self.timing.load(Ordering::SeqCst) && !passed_over).then_some(list),
        });
    }
}

/// The running core with one account, and the client in front of it.
struct Running {
    app: Arc<App<Server>>,
    counts: Counts,
    client: Arc<Client>,
    server: Server,
}

/// The start of a timed interval.
struct Start {
    at: Instant,
    allocated: Allocations,
    calls: usize,
}

impl Running {
    /// What a client's start-up does up to its first list: open the store, put back what the last
    /// run left unfinished, and build the list from the store. `timed` when the clock runs already.
    async fn launch(dir: &Path, timed: bool) -> Result<Self, Failure> {
        let engine = open(dir)?;
        engine.abandon_sync_leases().await?;
        let client = Arc::new(Client::default());
        client.timing.store(timed, Ordering::SeqCst);
        let server = Server::default();
        let mut identity = EmailAddress::new(OWNER);
        identity.name = Some("Owner".to_owned());
        let app = Arc::new(App::new(
            engine,
            vec![Account {
                id: account(),
                providers: Arc::from([server.clone()]),
                calendar_provider: None,
                contact_providers: Vec::new(),
                meetings: None,
                identity,
                uses_mail: true,
                dialled: true,
            }],
            TimeZoneInit {
                device_zone: TimeZoneId::utc(),
                prefs_path: None,
            },
            None,
            Arc::clone(&client) as Arc<dyn AppObserver>,
            Telemetry::off(),
        ));
        let _ = client.app.set(Arc::downgrade(&app));
        let counts = Counts::beside(&app);
        app.recover_outbox().await;
        app.prime_snapshot().await;
        Ok(Self {
            app,
            counts,
            client,
            server,
        })
    }

    async fn select(&self, folder: &str) -> Result<(), Failure> {
        let folder = FolderRef::from_parts(ACCOUNT, folder.to_owned()).ok_or("a folder")?;
        self.app.dispatch(Intent::SelectFolder { folder }).await;
        Ok(())
    }

    /// Opens the inbox folder and holds `pages` pages of it.
    async fn hold(&self, pages: usize) -> Result<(), Failure> {
        self.select(INBOX).await?;
        for _ in 1..pages {
            self.app.dispatch(Intent::ShowMore).await;
        }
        self.counts.taken().await
    }

    /// Pages through the inbox while `more` says so, until `patience` steps in a row add no rows.
    async fn reach(
        &self,
        patience: usize,
        more: impl Fn(&MailboxListSnapshot) -> bool,
    ) -> Result<Run, Failure> {
        self.hold(1).await?;
        let mut rows = self.app.mailbox_list().rows.len();
        let (mut asked, mut steps) = (0, 0);
        while asked - steps < patience && more(&self.app.mailbox_list()) {
            if asked == MOST_STEPS {
                return Err(format!("the list still grew after {asked} pages").into());
            }
            self.app.dispatch(Intent::ShowMore).await;
            self.counts.taken().await?;
            asked += 1;
            let now = self.app.mailbox_list().rows.len();
            if now > rows {
                (rows, steps) = (now, asked);
            }
        }
        Ok(Run {
            steps: Some(steps),
            ..self.shown()
        })
    }

    /// Forgets the lists pulled so far and starts the clock.
    fn start(&self) -> Start {
        self.client.pulls.lock().expect("pulls").clear();
        self.client.timing.store(true, Ordering::SeqCst);
        Start {
            calls: self.server.calls(),
            allocated: Allocations::so_far(),
            at: Instant::now(),
        }
    }

    /// Stops the clock, once the counts beside the lists are taken too. The first list is the first
    /// pulled since `start` that `shows` accepts, given the rows there are now that the work is
    /// over: a list still being filled is not it.
    async fn stop(
        &self,
        start: &Start,
        shows: impl Fn(&Pull, usize) -> bool,
    ) -> Result<Run, Failure> {
        self.counts.taken().await?;
        let (at, allocated) = (Instant::now(), Allocations::so_far());
        let server_calls = self.server.calls() - start.calls;
        // The clock has stopped: from here on the bench may take its time.
        let (end, settled) = self.shown_list();
        let pulls = self.client.pulls.lock().expect("pulls");
        let first = pulls.iter().find(|pull| shows(pull, end.rows));
        let first_list = first.and_then(|pull| pull.list.as_ref());
        let counted =
            |reading: Allocations| Allocations::COUNTED.then(|| reading.since(start.allocated));
        Ok(Run {
            first_us: first.map(|pull| micros(start.at, pull.at)),
            first_rows: first.map(|pull| pull.rows),
            settled_us: Some(micros(start.at, at)),
            first_allocations: first.and_then(|pull| counted(pull.allocated)),
            settled_allocations: counted(allocated),
            server_calls,
            first_digest: first_list.map(|list| digest(&list.rows)),
            settled_top_digest: first_list
                .map(|list| digest(&settled.rows[..settled.rows.len().min(list.rows.len())])),
            ..end
        })
    }

    /// What the list shows now, with nothing timed.
    fn shown(&self) -> Run {
        self.shown_list().0
    }

    /// [`shown`](Self::shown), with the list itself.
    fn shown_list(&self) -> (Run, MailboxListSnapshot) {
        let memory = Memory::now();
        let list = self.app.mailbox_list();
        let run = Run {
            first_us: None,
            first_rows: None,
            settled_us: None,
            first_allocations: None,
            settled_allocations: None,
            server_calls: 0,
            rows: list.rows.len(),
            steps: None,
            total: list.total,
            digest: digest(&list.rows),
            first_digest: None,
            settled_top_digest: None,
            memory,
        };
        (run, list)
    }
}

/// Whether `pull` holds a full page, or all the rows there are.
fn full_page(pull: &Pull, end: usize) -> bool {
    pull.rows > 0 && pull.rows >= end.min(PAGE)
}

/// Runs `cell` once over the store in `dir`. `change` makes what [`Cell::Land`] brings; no other
/// cell calls it, as what it builds would count towards the memory of each.
pub(crate) async fn run(
    dir: &Path,
    cell: Cell,
    change: impl FnOnce() -> Result<Change, Failure>,
) -> Result<Run, Failure> {
    let (at, allocated) = (Instant::now(), Allocations::so_far());
    let running = Running::launch(dir, cell == Cell::Launch).await?;
    let done = match cell {
        Cell::Launch => {
            let calls = 0;
            let start = Start {
                at,
                allocated,
                calls,
            };
            running.stop(&start, full_page).await?
        }
        Cell::Open => {
            // From another folder: from the unified inbox of one account, the rows are the ones
            // already in memory.
            running.select(SENT).await?;
            running.counts.taken().await?;
            let start = running.start();
            running.select(INBOX).await?;
            running.stop(&start, full_page).await?
        }
        Cell::Page(held) => {
            running.hold(held).await?;
            let before = running.app.mailbox_list().rows.len();
            let start = running.start();
            running.app.dispatch(Intent::ShowMore).await;
            let run = running
                .stop(&start, |pull, end| {
                    pull.rows > before && pull.rows >= end.min(before + PAGE)
                })
                .await?;
            if run.first_rows.is_none() && run.rows <= before {
                // No more rows: an answer, and not one to time.
                return Ok(run);
            }
            run
        }
        Cell::Land => {
            let change = change()?;
            running.hold(LAND_PAGES).await?;
            let before = running.app.mailbox_list().rows.len();
            running.server.bring(change.delivered(), Vec::new());
            let start = running.start();
            running.app.dispatch(Intent::RefreshMail).await;
            running
                .stop(&start, |pull, end| {
                    pull.arrived && pull.rows >= end.min(before)
                })
                .await?
        }
        Cell::ReachClient => return running.reach(1, |list| list.rows.len() < list.total).await,
        Cell::ReachAll => return running.reach(PATIENCE, |_| true).await,
    };
    if done.first_rows.is_none() {
        let pulls = running.client.pulls.lock().expect("pulls").len();
        let rows = done.rows;
        return Err(format!(
            "none of {pulls} lists showed what the run waited for; rows at the end: {rows}"
        )
        .into());
    }
    Ok(done)
}

/// Takes `change` back, so the next run starts from the mailbox as it was seeded. By a sync of the
/// app's own, whose window is then the one the store remembers.
pub(crate) async fn restore(dir: &Path, change: &Change) -> Result<(), Failure> {
    let running = Running::launch(dir, false).await?;
    let (before, gone) = change.undone();
    running.server.bring(before, gone);
    running.app.dispatch(Intent::RefreshMail).await;
    let list = running.app.mailbox_list();
    if list.rows.is_empty() || list.rows.iter().any(|row| id_of(row) == NEWEST_ARRIVAL) {
        return Err("the change is still in the store".into());
    }
    Ok(())
}

fn micros(from: Instant, to: Instant) -> u64 {
    u64::try_from(to.duration_since(from).as_micros()).unwrap_or(u64::MAX)
}

/// A message's key for a row of one message, which a conversation of one is too, else the
/// conversation's id.
fn id_of(row: &SnapshotRow) -> &str {
    match row {
        SnapshotRow::Flat(row) => &row.key,
        SnapshotRow::Thread(row) => &row.thread_id,
    }
}

/// FNV-1a over what identifies each row and what a change to it moves. Not the whole row, so a
/// core that adds a field to one still compares equal.
fn digest(rows: &[SnapshotRow]) -> String {
    let mut hash = 0xCBF2_9CE4_8422_2325_u64;
    let mut add = |text: &str| {
        for byte in text.bytes().chain([0]) {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3);
        }
    };
    for row in rows {
        add(id_of(row));
        add(&match row {
            SnapshotRow::Flat(row) => format!("{} {}", row.unread, row.flagged),
            SnapshotRow::Thread(row) => {
                format!("{} {} {}", row.message_count, row.unread_count, row.flagged)
            }
        });
    }
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::{Client, INBOX, Running, full_page};
    use crate::{shape::Shape, store::seed_shape};

    #[tokio::test(flavor = "multi_thread")]
    async fn a_full_page_of_the_wrong_rows_is_told_from_the_settled_list() {
        let dir = tempfile::tempdir().expect("a directory");
        let day = time::OffsetDateTime::now_utc().date().to_string();
        seed_shape(dir.path(), "small", Shape::inbox_of(500), true, &day)
            .await
            .expect("a seeded store");
        let running = Running::launch(dir.path(), false).await.expect("a launch");
        let start = running.start();
        running.select(INBOX).await.expect("a folder");
        let right = running.stop(&start, full_page).await.expect("a run");
        assert!(right.first_digest.is_some());
        assert_eq!(right.first_digest, right.settled_top_digest);

        let spoil = |client: &Client| {
            let mut pulls = client.pulls.lock().expect("pulls");
            let list = pulls[0].list.as_mut().expect("the first list is kept");
            list.rows.swap(0, 1);
        };
        spoil(&running.client);
        let wrong = running.stop(&start, full_page).await.expect("a run");
        assert_eq!(wrong.first_rows, right.first_rows);
        assert_ne!(wrong.first_digest, wrong.settled_top_digest);
    }
}
