//! The timed cells. What each starts and stops on is in the crate's `README.md`; the two move
//! together.

use std::{
    path::Path,
    sync::{Arc, Mutex, OnceLock, Weak},
    time::Instant,
};

use engine_api::{EmailAddress, TimeZoneId};
use mailcal_app::{Account, App, AppObserver, FolderRef, Intent, Surface, Telemetry, TimeZoneInit};
use mailcal_viewmodel::{MailboxListSnapshot, SnapshotRow};
use serde::Serialize;

use crate::{
    allocations::Allocations,
    change::{Change, NEWEST_ARRIVAL},
    mailbox::{INBOX, OWNER, SENT},
    server::Server,
    store::{ACCOUNT, Failure, account, open},
};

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
    /// Paging until the list stops growing. Not timed.
    Reach,
}

impl Cell {
    /// Every cell by name.
    pub(crate) const ALL: [(&'static str, Self); 6] = [
        ("launch", Self::Launch),
        ("open", Self::Open),
        ("page-1", Self::Page(1)),
        ("page-4", Self::Page(4)),
        ("land", Self::Land),
        ("reach", Self::Reach),
    ];

    pub(crate) fn named(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, cell)| *cell)
    }
}

/// Pages a change lands on.
const LAND_PAGES: usize = 5;

/// What one run measured and what the list showed at its end.
#[derive(Debug, Serialize)]
pub(crate) struct Run {
    /// To the first list that shows what the cell waits for, in microseconds.
    pub(crate) first_us: Option<u64>,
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
    /// Rows the list says there are.
    pub(crate) total: usize,
    /// A digest of what the rows are, to tell two lists apart.
    pub(crate) digest: String,
    /// Peak resident memory in KiB, where the system tells a process its own.
    pub(crate) peak_kib: Option<u64>,
}

/// A list pulled the moment it was announced, as a client pulls it.
struct Pull {
    at: Instant,
    allocated: Allocations,
    rows: usize,
    arrived: bool,
}

/// Pulls the list on every signal, on the thread that signals.
#[derive(Default)]
struct Client {
    app: OnceLock<Weak<App<Server>>>,
    pulls: Mutex<Vec<Pull>>,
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
        self.pulls.lock().expect("pulls").push(Pull {
            at,
            allocated,
            rows: list.rows.len(),
            arrived: list.rows.iter().any(|row| id_of(row) == NEWEST_ARRIVAL),
        });
    }
}

/// The running core with one account, and the client in front of it.
struct Running {
    app: Arc<App<Server>>,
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
    /// run left unfinished, and build the list from the store.
    async fn launch(dir: &Path) -> Result<Self, Failure> {
        let engine = open(dir)?;
        engine.abandon_sync_leases().await?;
        let client = Arc::new(Client::default());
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
        app.recover_outbox().await;
        app.prime_snapshot().await;
        Ok(Self {
            app,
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
        Ok(())
    }

    /// Forgets the lists pulled so far and starts the clock.
    fn start(&self) -> Start {
        self.client.pulls.lock().expect("pulls").clear();
        Start {
            calls: self.server.calls(),
            allocated: Allocations::so_far(),
            at: Instant::now(),
        }
    }

    /// Stops the clock; the first list is the first pulled since `start` that `shows` accepts.
    fn stop(&self, start: &Start, shows: impl Fn(&Pull) -> bool) -> Result<Run, Failure> {
        let (at, allocated) = (Instant::now(), Allocations::so_far());
        let pulls = self.client.pulls.lock().expect("pulls");
        let first = pulls.iter().find(|pull| shows(pull)).ok_or_else(|| {
            let held = pulls.last().map(|pull| pull.rows);
            let pulls = pulls.len();
            format!("none of {pulls} lists showed what the run waited for; rows: {held:?}")
        })?;
        let counted =
            |reading: Allocations| Allocations::COUNTED.then(|| reading.since(start.allocated));
        Ok(Run {
            first_us: Some(micros(start.at, first.at)),
            settled_us: Some(micros(start.at, at)),
            first_allocations: counted(first.allocated),
            settled_allocations: counted(allocated),
            server_calls: self.server.calls() - start.calls,
            ..self.shown()
        })
    }

    /// What the list shows now, with nothing timed.
    fn shown(&self) -> Run {
        let peak_kib = peak_kib();
        let list = self.app.mailbox_list();
        Run {
            first_us: None,
            settled_us: None,
            first_allocations: None,
            settled_allocations: None,
            server_calls: 0,
            rows: list.rows.len(),
            total: list.total,
            digest: digest(&list),
            peak_kib,
        }
    }
}

/// Runs `cell` once over the store in `dir`; `change` is what [`Cell::Land`] brings.
pub(crate) async fn run(dir: &Path, cell: Cell, change: &Change) -> Result<Run, Failure> {
    if cell == Cell::Launch {
        let (at, allocated) = (Instant::now(), Allocations::so_far());
        let running = Running::launch(dir).await?;
        let start = Start {
            at,
            allocated,
            calls: 0,
        };
        return running.stop(&start, |pull| pull.rows > 0);
    }
    let running = Running::launch(dir).await?;
    match cell {
        Cell::Launch => unreachable!("timed above"),
        Cell::Open => {
            // From another folder: from the unified inbox of one account, the rows are the ones
            // already in memory.
            running.select(SENT).await?;
            let start = running.start();
            running.select(INBOX).await?;
            running.stop(&start, |pull| pull.rows > 0)
        }
        Cell::Page(held) => {
            running.hold(held).await?;
            let before = running.shown().rows;
            let start = running.start();
            running.app.dispatch(Intent::ShowMore).await;
            running.stop(&start, |pull| pull.rows > before)
        }
        Cell::Land => {
            running.hold(LAND_PAGES).await?;
            running.server.bring(change.delivered(), Vec::new());
            let start = running.start();
            running.app.dispatch(Intent::RefreshMail).await;
            running.stop(&start, |pull| pull.arrived)
        }
        Cell::Reach => {
            running.hold(1).await?;
            let mut rows = 0;
            while running.shown().rows > rows {
                rows = running.shown().rows;
                running.app.dispatch(Intent::ShowMore).await;
            }
            Ok(running.shown())
        }
    }
}

/// Takes `change` back, so the next run starts from the mailbox as it was seeded. By a sync of the
/// app's own, whose window is then the one the store remembers.
pub(crate) async fn restore(dir: &Path, change: &Change) -> Result<(), Failure> {
    let running = Running::launch(dir).await?;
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
fn digest(list: &MailboxListSnapshot) -> String {
    let mut hash = 0xCBF2_9CE4_8422_2325_u64;
    let mut add = |text: &str| {
        for byte in text.bytes().chain([0]) {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3);
        }
    };
    for row in &list.rows {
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

/// This process's peak resident memory, on Linux and Android. Elsewhere the runner asks the
/// system: a parent cannot do that on Linux, where a child's peak starts at its parent's.
fn peak_kib() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find_map(|l| l.strip_prefix("VmHWM:"))?;
    line.trim().strip_suffix("kB")?.trim().parse().ok()
}
