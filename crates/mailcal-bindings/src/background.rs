//! The per-account background sync runtime: standing push watches (an IMAP `IDLE` connection per
//! watched folder, one JMAP `EventSource` stream per account) and periodic poll timers, driven
//! off the bindings' tokio runtime.
//!
//! This is the *runtime* half of the synchronisation-behaviour feature; the *configuration*
//! (which account pushes vs. polls, which folders) lives in the product core's
//! `sync_settings` state machine. The manager reads the core's [`SyncSettingsSnapshot`] to
//! decide what to run: under push, what its [`PushScope`] says (one watch task per subscribed
//! folder, or one for the account) plus a full pass every [`PUSH_FULL_PASS_MINUTES`]; under poll,
//! one timer per account. It lives here, not in the core, because opening a watch (and polling)
//! needs the account credentials (the [`SharedRegistry`] registry) and the runtime the bindings
//! own: the core stays generic over `Provider` and credential-free.
//!
//! Cancellation is by aborting the per-account [`JoinHandle`]s: a settings change re-applies
//! the account (abort + respawn), and process teardown drops the runtime (which aborts every
//! task). The host loop follows the engine's prescription (`engine_provider::Watch`): sync
//! once before trusting a watch, sync on each `Changed`, reconnect with backoff on error.

use std::{
    collections::HashMap,
    hash::{Hash, Hasher},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use engine_api::{AccountId, Provider};
use mailcal_app::App;
use mailcal_viewmodel::{AccountSyncRow, PushScope, SyncStrategyKind};
use tokio::{runtime::Handle, sync::watch, task::JoinHandle};

use crate::SharedRegistry;

/// The app type every account shares (providers boxed behind the trait).
type SharedApp = Arc<App<Box<dyn Provider>>>;

/// How often an account that receives push also runs a full pass, in minutes.
///
/// An IMAP watch covers only the folder it names, and an account watches four at most, so without
/// this every other folder (and the unread count beside it) would be as current as the pass at
/// launch or at the last reconnect: for a desktop left running, days. A JMAP stream hears the
/// whole account, so there it covers a wake-up that never came. The shortest interval an account
/// that polls can choose, which is also Android's floor for periodic work.
const PUSH_FULL_PASS_MINUTES: u16 = mailcal_account::POLL_INTERVALS[0];

/// The first reconnect delay after a dropped/failed watch; doubled each further failure up
/// to [`RECONNECT_BACKOFF_MAX`]. Small so a healthy connection that blips recovers quickly.
const RECONNECT_BACKOFF_BASE: Duration = Duration::from_secs(2);

/// The ceiling on the exponential reconnect backoff, so a server that stays down settles into
/// a calm once-a-minute retry rather than the old fixed 15s busy-loop.
const RECONNECT_BACKOFF_MAX: Duration = Duration::from_secs(60);

/// The largest power the base is doubled by (2^5 = 32× ⇒ 64s, clamped to the max). Keeps the
/// shift well clear of overflow regardless of how long an outage lasts.
const BACKOFF_MAX_EXP: u32 = 5;

/// How long a watch must stay connected before we treat it as **healthy** and clear the backoff.
/// A drop after this counts as a transient blip (reconnect promptly); a drop sooner is a flapping
/// server (a proxy that accepts the login then kills IDLE at once); keep escalating so we don't
/// re-dial it every couple of seconds.
const HEALTHY_WATCH_UPTIME: Duration = Duration::from_secs(30);

/// Capped exponential reconnect backoff with a small per-watch offset. The exponential curve
/// stops a flapping server or a long outage from busy-looping; the deterministic per-watch
/// offset staggers many folders so they don't all reconnect in the same instant (a thundering
/// herd on the server and the local resolver). Reset on every successful connect.
struct Backoff {
    attempt: u32,
    offset: Duration,
}

impl Backoff {
    /// Seeds the per-watch offset from `seed` (the folder key), so each folder staggers
    /// differently but deterministically (stable logs, unit-testable).
    fn new(seed: &str) -> Self {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        seed.hash(&mut hasher);
        Self {
            attempt: 0,
            offset: Duration::from_millis(hasher.finish() % 1000),
        }
    }

    /// Clears the backoff after a successful connect, so the next drop retries promptly.
    fn reset(&mut self) {
        self.attempt = 0;
    }

    /// The next delay; `base · 2^attempt` capped at [`RECONNECT_BACKOFF_MAX`], plus the
    /// per-watch offset, and advances the attempt counter (saturating at the cap).
    fn next_delay(&mut self) -> Duration {
        let exp = self.attempt.min(BACKOFF_MAX_EXP);
        let capped = RECONNECT_BACKOFF_BASE
            .saturating_mul(1 << exp)
            .min(RECONNECT_BACKOFF_MAX);
        self.attempt = self.attempt.saturating_add(1);
        capped + self.offset
    }
}

/// Waits until the device is online, returning immediately if it already is. Used before each
/// connect attempt so the watch loop doesn't hammer a dead network while the device is
/// offline (the every-15s DNS-failure storm) and resumes the instant connectivity returns. A
/// closed channel (the app shutting down) falls through so the caller exits naturally.
async fn await_online(online: &mut watch::Receiver<bool>) {
    let _ = online.wait_for(|&online| online).await;
}

/// Owns the live background tasks (push watches + poll timers), keyed by account id, and
/// (re)spawns them from the current settings snapshot.
pub(crate) struct BackgroundManager {
    app: SharedApp,
    registry: SharedRegistry,
    handle: Handle,
    /// The running tasks per account; aborted and replaced on each [`apply`](Self::apply).
    tasks: Mutex<HashMap<String, Vec<JoinHandle<()>>>>,
}

impl BackgroundManager {
    /// Builds a manager over the shared app, the account-config registry (for watcher
    /// credentials), and the runtime handle it spawns tasks on.
    pub(crate) fn new(app: SharedApp, registry: SharedRegistry, handle: Handle) -> Self {
        Self {
            app,
            registry,
            handle,
            tasks: Mutex::new(HashMap::new()),
        }
    }

    /// (Re)applies one account's background work: aborts whatever is running for it, then
    /// spawns watches and a full-pass timer (push) or a poll timer per the `row`. `None` (the
    /// account has no settings row; e.g. it was removed) just stops it.
    pub(crate) fn apply(&self, account_id: &str, row: Option<&AccountSyncRow>) {
        self.stop(account_id);
        let Some(row) = row else {
            return;
        };
        let mut handles = Vec::new();
        match row.strategy {
            SyncStrategyKind::Push => {
                // What to watch is the core's decision ([`PushScope`]): a connection per subscribed
                // folder, or one stream for the account.
                let targets: Vec<WatchTarget> = match row.push_scope {
                    PushScope::PerFolder { .. } => row
                        .folders
                        .iter()
                        .filter(|folder| folder.subscribed)
                        .map(|folder| WatchTarget::Folder(folder.key.clone()))
                        .collect(),
                    PushScope::Account => vec![WatchTarget::Account],
                    PushScope::None => Vec::new(),
                };
                for target in targets {
                    handles.push(self.handle.spawn(watch_loop(
                        Arc::clone(&self.app),
                        Arc::clone(&self.registry),
                        account_id.to_owned(),
                        target,
                    )));
                }
                // Every folder the watches do not name, on the same loop a polling account runs.
                handles.push(self.handle.spawn(poll_loop(
                    Arc::clone(&self.app),
                    account_id.to_owned(),
                    PUSH_FULL_PASS_MINUTES,
                )));
            }
            SyncStrategyKind::Poll => {
                handles.push(self.handle.spawn(poll_loop(
                    Arc::clone(&self.app),
                    account_id.to_owned(),
                    row.poll_interval_mins,
                )));
            }
        }
        if !handles.is_empty() {
            self.tasks
                .lock()
                .expect("background-tasks mutex poisoned")
                .insert(account_id.to_owned(), handles);
        }
    }

    /// [`apply`](Self::apply) with the account's row from the settings in effect now.
    pub(crate) async fn apply_current(&self, account_id: &str) {
        let snapshot = self.app.sync_settings().await;
        let row = snapshot
            .accounts
            .iter()
            .find(|row| row.account_id == account_id);
        self.apply(account_id, row);
    }

    /// How many tasks run for one account: a watch task per watch the account's push scope names
    /// and the full-pass timer, or one poll timer.
    #[cfg(test)]
    pub(crate) fn task_count(&self, account_id: &str) -> usize {
        self.tasks
            .lock()
            .expect("background-tasks mutex poisoned")
            .get(account_id)
            .map_or(0, Vec::len)
    }

    /// Aborts and forgets every running task for one account.
    fn stop(&self, account_id: &str) {
        if let Some(handles) = self
            .tasks
            .lock()
            .expect("background-tasks mutex poisoned")
            .remove(account_id)
        {
            for handle in handles {
                handle.abort();
            }
        }
    }
}

/// An added account's first sync, with its background work started between the mail and the
/// warm-up. Before the mail sync a new account has no stored folders, so there is none to watch;
/// after the warm-up the watches would wait for every body in the window to be cached, which on a
/// large mailbox is many minutes of new mail arriving unannounced.
pub(crate) async fn sync_added_account(
    app: &SharedApp,
    background: &BackgroundManager,
    id: &AccountId,
) {
    app.sync_added_mail(id).await;
    background.apply_current(id.as_str()).await;
    app.warm_added_account(id).await;
}

/// What one standing watch covers.
#[derive(Clone, Debug, PartialEq, Eq)]
enum WatchTarget {
    /// One folder (IMAP `IDLE`), by its key.
    Folder(String),
    /// The whole account (a JMAP `EventSource` stream).
    Account,
}

impl WatchTarget {
    /// The name the watch goes by in the log and the backoff's seed.
    fn label(&self) -> &str {
        match self {
            Self::Folder(key) => key,
            Self::Account => "account",
        }
    }
}

/// A standing push watch on one folder (IMAP `IDLE`) or on a whole account (a JMAP `EventSource`
/// stream): connect, sync once, then sync on every `Changed`; on a dropped connection reconnect
/// after a backoff. Runs until aborted.
async fn watch_loop(
    app: SharedApp,
    registry: SharedRegistry,
    account_id: String,
    target: WatchTarget,
) {
    let mut online = app.online_signal();
    let mut backoff = Backoff::new(target.label());
    let log_scope = watch_log_scope(&account_id, target.label());
    // The folder's refreshes run beside the watch, never in it: one can wait minutes for a folder
    // another sync holds, and the watch has to be back in IDLE meanwhile to hear the next change.
    let refresher = Refresher::spawn({
        let (app, registry, account_id, target) = (
            Arc::clone(&app),
            Arc::clone(&registry),
            account_id.clone(),
            target.clone(),
        );
        move || {
            let (app, registry, account_id, target) = (
                Arc::clone(&app),
                Arc::clone(&registry),
                account_id.clone(),
                target.clone(),
            );
            async move { sync_pushed(&app, &registry, &account_id, &target).await }
        }
    });
    driver::run(
        || connect_watch(&registry, &account_id, &target),
        &mut online,
        &refresher,
        &mut backoff,
        &log_scope,
    )
    .await;
}

/// Opens the account's watch, asking the registry for its credentials afresh each time so a
/// reconnect presents what is current. `None` when there is nothing to watch: the account was
/// removed, or `target` is not what the account offers (Graph and Google have no push stream
/// here). A mailbox shared with a JMAP account has no stream: its parent's wakes it
/// ([`sync_pushed`]).
async fn connect_watch(
    registry: &SharedRegistry,
    account_id: &str,
    target: &WatchTarget,
) -> Option<Result<Box<dyn engine_provider::Watch>, mailcal_account::AccountError>> {
    if let WatchTarget::Folder(folder_key) = target {
        let ((config, connections, tokens), shared) = registry.imap_store(account_id)?;
        return Some(
            mailcal_account::connect_imap_watcher(
                &connections,
                &config,
                tokens.as_ref(),
                folder_key,
                shared.as_ref(),
            )
            .await,
        );
    }
    let (config, tokens, shared) = registry.jmap_store(account_id)?;
    if shared.is_some() {
        return None;
    }
    Some(mailcal_account::connect_jmap_watcher(&config, tokens.as_ref(), None).await)
}

/// Whether a watch that idled for `uptime` and then failed with `class` ended routinely: a session
/// past [`HEALTHY_WATCH_UPTIME`] ending in a retryable failure. That is the `* BYE` some servers
/// send after a fixed time, and equally a connection the network dropped, which the class does not
/// tell apart, so the line names neither; a reconnect that then fails warns on its own. A watch
/// that dropped almost at once, or failed for a reason a reconnect will not cure, is a warning.
fn ended_routinely(uptime: Duration, class: engine_api::FailureClass) -> bool {
    uptime >= HEALTHY_WATCH_UPTIME && class == engine_api::FailureClass::Retryable
}

fn watch_log_scope(account_id: &str, folder_key: &str) -> String {
    format!(
        "{}/{folder_key}",
        mailcal_account::account_log_handle(account_id)
    )
}

/// One watched folder's refreshes, run by a task of their own so the watch never waits on one.
///
/// A request that arrives while a refresh runs is kept, and requests that arrive together are one:
/// [`Notify`](tokio::sync::Notify) holds a single wake-up for a waiter that is not waiting yet. So
/// a burst of changes during a long refresh costs exactly one more refresh, which reads all of
/// them. Dropping the refresher, with the watch loop that owns it, stops the task.
struct Refresher {
    wake: Arc<tokio::sync::Notify>,
    task: JoinHandle<()>,
}

impl Refresher {
    fn spawn<F, Fut>(refresh: F) -> Self
    where
        F: Fn() -> Fut + Send + 'static,
        Fut: std::future::Future<Output = ()> + Send,
    {
        let wake = Arc::new(tokio::sync::Notify::new());
        let task = tokio::spawn({
            let wake = Arc::clone(&wake);
            async move {
                loop {
                    wake.notified().await;
                    refresh().await;
                }
            }
        });
        Self { wake, task }
    }

    /// Asks for a refresh: now, or once the one running finishes.
    fn request(&self) {
        self.wake.notify_one();
    }
}

impl Drop for Refresher {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// What a change reported by a watch refreshes. A folder watch (IMAP) names its folder. An
/// account watch (a JMAP stream) hears the whole account, folder list included, so it runs the
/// account pass the poll loop runs, for the account and for each mailbox shared through its
/// sign-in, which have no stream of their own.
async fn sync_pushed(
    app: &SharedApp,
    registry: &SharedRegistry,
    account_id: &str,
    target: &WatchTarget,
) {
    run_wake(
        registry,
        account_id,
        target,
        |id| async move {
            if let Ok(id) = AccountId::try_from(id.as_str()) {
                app.refresh_account(&id).await;
            }
        },
        |folder_key| async move { sync_watched(app, account_id, &folder_key).await },
    )
    .await;
}

/// [`sync_pushed`] with its two refreshes handed in: `account_pass` for an account id, `folder`
/// for the watched folder.
async fn run_wake<P, PFut, F, FFut>(
    registry: &SharedRegistry,
    account_id: &str,
    target: &WatchTarget,
    account_pass: P,
    folder: F,
) where
    P: Fn(String) -> PFut,
    PFut: std::future::Future<Output = ()>,
    F: FnOnce(String) -> FFut,
    FFut: std::future::Future<Output = ()>,
{
    match target {
        WatchTarget::Folder(folder_key) => folder(folder_key.clone()).await,
        WatchTarget::Account => {
            let shared = registry.jmap_shared_mail(account_id).unwrap_or_default();
            for id in std::iter::once(account_id.to_owned()).chain(shared) {
                account_pass(id).await;
            }
        }
    }
}

/// Re-syncs the watched folder through the core (parsing the account id once per call).
async fn sync_watched(app: &SharedApp, account_id: &str, folder_key: &str) {
    if let Ok(id) = AccountId::try_from(account_id) {
        app.sync_watched_folder(&id, folder_key).await;
    }
}

/// A periodic per-account poll: refresh the account every `minutes`, starting hidden and showing
/// progress only if mail is actually downloaded. Runs until aborted. The immediate first tick is
/// consumed (boot/add already synced the account).
async fn poll_loop(app: SharedApp, account_id: String, minutes: u16) {
    let period = Duration::from_secs(u64::from(minutes) * 60);
    let mut interval = tokio::time::interval(period);
    interval.tick().await;
    loop {
        interval.tick().await;
        // `refresh_account` itself no-ops while offline, so the tick stays cheap, when online
        // returns, the app's own reachability handler refreshes every account, so the poll
        // needs no offline gate of its own.
        if let Ok(id) = AccountId::try_from(account_id.as_str()) {
            // Where the provider named a window, sit out the rest of it before the next tick.
            // The engine reports a long refusal instead of sleeping a task through it, so
            // honouring the number is this loop's job; ignoring it would walk the next tick
            // into the same refusal and spend a round trip learning nothing. Shorter than the
            // poll period is already covered by the interval, so only the excess is waited.
            if let Some(asked) = app.refresh_account(&id).await
                && let Some(excess) = asked.checked_sub(period)
            {
                log::info!(
                    "{}: rate limited; holding the poll a further {}s the server asked for",
                    poll_log_scope(&account_id),
                    excess.as_secs(),
                );
                tokio::time::sleep(excess).await;
                // The interval kept ticking while we slept; drop the backlog so returning
                // does not immediately fire the tick this wait exists to postpone.
                interval.reset();
            }
        }
    }
}

/// A poll loop's log scope: the account, hashed, never its address (`docs/logging.md`).
fn poll_log_scope(account_id: &str) -> String {
    format!("poll:{}", mailcal_account::account_log_handle(account_id))
}

mod driver;

#[cfg(test)]
#[path = "background_tests.rs"]
mod tests;

impl crate::MailcalApp {
    /// Recomputes and restarts one account's background sync from the current settings;
    /// called after an account is added or its sync behaviour changes.
    pub(crate) fn refresh_background(&self, account_id: &str) {
        self.runtime
            .block_on(|| self.background.apply_current(account_id));
    }
}
