//! Background mail-sync orchestration: the app methods that reconcile + sync whole **accounts**.
//!
//! The app drives each account's folders concurrently: the folder list once, then every
//! folder's email streamed in parallel (`engine-api`'s per-folder split): so the work overlaps
//! instead of running one folder at a time on a single core. The per-account sync itself and its
//! progress aggregation live in `sync_account` and `sync_progress`; the targeted one-folder
//! refresh (a push, or the folder you just opened) lives in `sync_folder`.

use std::time::{Duration, Instant};

use engine_api::{AccountId, CalendarDate, Provider, StreamTuning, SyncWindow};
use futures::future::join_all;
use mailcal_account::SyncDepth;

use crate::{
    App,
    signin_expired::{PassVerdict, SignInsSeen},
    sync_account::SyncAccountOutcome,
    use_problems::refresh::PassClock,
};

/// Objects a streamed pass asks the provider for per network round trip.
const STREAM_FETCH_BATCH: usize = 200;

/// Objects committed per chunk, and so the granularity a pass costs, not just reports.
///
/// Each commit splices the cached rows and rebuilds the visible list from them
/// (`live_mailbox.rs`): a clone of the whole cached window, a scan of it per upserted message,
/// a re-sort. One message per chunk made a first sync pay that per message: a measured
/// five-account sync of 7,107 messages saturated a core for three minutes with the reading pane
/// parked behind the backlog. It is a store transaction and a thread derivation per chunk too.
///
/// A maximum, not a target: a push delivering two messages still commits once. Its ceiling is
/// how coarsely a cold list may fill in: a chunk at a time, each a fraction of the
/// [`STREAM_FETCH_BATCH`] the network already made the user wait for.
pub(crate) const STREAM_CHUNK_SIZE: usize = 50;
pub(crate) const ACCOUNT_SYNC_BUSY_RETRY_ATTEMPTS: usize = 30;
const ACCOUNT_SYNC_BUSY_RETRY_MS: [u64; 5] = [250, 500, 1_000, 2_000, 5_000];

/// What a [`refresh_mail`](App::refresh_mail) pass is allowed to say about its downloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RefreshProgress {
    /// An explicit, user-**awaited** re-download (a reset / full refetch): the bar is up from
    /// the start, even though the pre-reset list is still painted.
    Awaited,
    /// A routine background pass: no bar, and the accounts it is syncing reach the status hint
    /// only once streamed commits actually download messages.
    Background,
}

impl<P: Provider> App<P> {
    /// Reconciles + syncs every account **concurrently**, then rebuilds + signals the
    /// snapshot. Routine refreshes keep cursors intact so QRESYNC / resume can do cheap
    /// incremental work; explicit resnapshots clear cursors at their call site.
    pub(crate) async fn refresh_mail(&self, progress_policy: RefreshProgress) {
        self.refresh_mail_holding(progress_policy, None).await;
    }

    /// [`Self::refresh_mail`] for one a person asked for: `hold` is let go once the mail is synced
    /// and the list rebuilt, before the body warm, which can run for minutes and says so in the
    /// status line itself.
    pub(crate) async fn refresh_mail_holding(
        &self,
        progress_policy: RefreshProgress,
        hold: Option<crate::RefreshHold>,
    ) {
        // Offline: don't attempt the network round-trips. Over many folders and accounts they
        // would fail instantly and storm a dead network (the overnight-wake bug); the offline
        // banner already explains the pause, and coming back online re-triggers this. A host
        // that never reports reachability is always "online", so this is a no-op there.
        //
        // We still re-signal the mailbox list so the already-built (primed / cached) snapshot
        // renders: a cold offline launch's boot-prime signal can fire before the host's observer
        // is wired, and without this the list would come up blank until the device returns online
        // (the bug the Android reload-at-connect worked around, and which macOS otherwise hit).
        if !self.is_online() {
            self.mailbox_list.resignal();
            return;
        }
        // Clone the account handles, then sync over them with the read guard released; the
        // per-folder syncs are network round-trips and must not hold the lock (a long
        // round-trip would stall a concurrent `add_account`).
        let seen = self.sign_ins_seen();
        let accounts = self.account_handles().await;
        log::info!("refresh_mail: syncing {} account(s)", accounts.len());
        let sync_start = Instant::now();
        // A background refresh over already-rendered cached mail raises no bar; it names the
        // accounts it is downloading for in the status hint instead. A cold load with nothing on
        // screen is a different thing: the user is waiting on the first paint, so it is awaited,
        // like an explicit re-download. The same flags pair `begin`/`end` so the in-flight pass
        // counts stay balanced.
        let (awaited, announceable) = match progress_policy {
            RefreshProgress::Awaited => (true, true),
            RefreshProgress::Background => (self.mailbox_list_is_empty(), true),
        };
        let scopes: usize = accounts.iter().map(|account| account.providers.len()).sum();
        let progress = self.begin_sync_labeled(awaited, announceable, scopes, "refresh-mail");
        // Time each account's own pass, not the whole join: the accounts sync concurrently, so
        // the pass duration is the slowest one and attributing it to every account would report
        // a fast account as slow. Each account's verdict lands as its own pass ends, so a notice
        // a working account raised earlier goes as soon as that account has synced, not when the
        // slowest account of the pass is done. The pass rebuilds once below.
        join_all(accounts.iter().enumerate().map(|(i, account)| {
            let tuning = self.sync_tuning_for(&account.id);
            // Borrow the shared forwarder: `async move` would otherwise move it into the first
            // future, and every account's sync reports progress through the same one.
            let progress = &progress;
            async move {
                let clock = self.pass_clock();
                let started = Instant::now();
                let outcome = self.sync_account_pass(account, tuning, progress, i).await;
                let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                self.apply_pass_outcome(&account.id, i, &outcome, &clock, seen, Some(elapsed_ms));
            }
        }))
        .await;
        self.end_sync(&progress);
        // Anything queued whose backoff has elapsed goes out on the same pass. The
        // reachability signal cannot be relied on for this: a server that was refusing
        // while the device stayed online never produces one, so without this a queued
        // message would wait for a transition that may not come until the next launch.
        self.drain_outboxes().await;
        let sync_ms = sync_start.elapsed().as_millis();
        let rebuild_start = Instant::now();
        self.rebuild_snapshot().await;
        log::info!(
            "refresh_mail: sync {sync_ms}ms + rebuild {}ms",
            rebuild_start.elapsed().as_millis(),
        );
        drop(hold);
        // Warm every account's body cache after the list is on screen (this method runs off
        // the UI thread and the rebuild above already published the snapshot), so each synced
        // window becomes instantly openable and readable offline. Concurrent across accounts;
        // each drains on its own mail connection, and a no-op per already-warm account.
        join_all(
            accounts
                .iter()
                .map(|account| self.prefetch_account_bodies(&account.id)),
        )
        .await;
    }

    /// Syncs one account's mail (used when it is first added), without touching the others.
    /// **Streams** the result through engine commit events. The caller rebuilds afterwards for
    /// the authoritative, fully-threaded snapshot.
    pub(crate) async fn sync_account(&self, id: &AccountId) {
        let seen = self.sign_ins_seen();
        let Some(account) = self.account_handle(id).await else {
            return;
        };
        // Adding an account is an explicit, user-awaited download; show the bar even if other
        // accounts' mail is already on screen.
        let progress = self.begin_sync_labeled(true, true, account.providers.len(), "account-add");
        let tuning = self.sync_tuning_for(id);
        let acct = self.account_ordinal(id).await;
        let clock = self.pass_clock();
        let outcome = self
            .sync_account_pass(&account, tuning, &progress, acct)
            .await;
        self.end_sync(&progress);
        self.apply_pass_outcome(id, acct, &outcome, &clock, seen, None);
    }

    /// Lands one account's pass: whether it reached the server (an indeterminate `None` leaves
    /// the badge as it is), the rows whose move was never confirmed, its sign-in and throttle
    /// states, and its cache, dropped so the rebuild reloads only what changed. `elapsed_ms`
    /// reports the pass to the usage statistics, which hear only a pass that counted.
    fn apply_pass_outcome(
        &self,
        id: &AccountId,
        acct: usize,
        outcome: &SyncAccountOutcome,
        clock: &PassClock,
        seen: SignInsSeen,
        elapsed_ms: Option<u64>,
    ) {
        let PassVerdict {
            reachable, expired, ..
        } = self.judge_pass(id, seen, outcome.verdict);
        if let Some(reachable) = reachable {
            let counted = self.note_account_pass(id, acct, reachable, clock);
            if let Some(elapsed_ms) = elapsed_ms.filter(|_| counted) {
                self.track_sync(id, reachable, elapsed_ms);
            }
        }
        // Reached, not complete: a folder that fails on every pass must not hide a message in
        // another one for good.
        if reachable == Some(true) {
            self.settle_doubted_rows(id, clock.began());
        }
        self.apply_signin_expired(id, seen, expired);
        self.apply_throttle(id, outcome.throttled, outcome.throttled_for);
        self.drop_list_rows();
    }

    /// Syncs a just-added account's mail with the download bar **visible**; adding an account
    /// is an explicit, user-awaited first download, so it shows progress immediately; then
    /// rebuilds the snapshot so its mail appears. The bindings register the
    /// account first (so the switcher shows it and the setup modal dismisses at once), then spawn
    /// this in the background. The deferred counterpart is
    /// [`refresh_account`](Self::refresh_account): it starts hidden, then shows progress only if
    /// it actually downloads mail. A no-op for an unknown account id.
    ///
    /// The two halves are [`sync_added_mail`](Self::sync_added_mail) and
    /// [`warm_added_account`](Self::warm_added_account), for a host that has to act between them.
    pub async fn sync_added_account(&self, id: &AccountId) {
        self.sync_added_mail(id).await;
        self.warm_added_account(id).await;
    }

    /// The first half of [`sync_added_account`](Self::sync_added_account): the account's mail is
    /// synced and on screen. A new account's folders are known from here on, and not before, so
    /// this is the earliest point [`sync_settings`](Self::sync_settings) can name one to watch.
    pub async fn sync_added_mail(&self, id: &AccountId) {
        self.sync_account(id).await;
        self.rebuild_snapshot().await;
    }

    /// The second half of [`sync_added_account`](Self::sync_added_account): the calendar, the
    /// contacts and the body cache. On a large mailbox the body pass runs for many minutes.
    pub async fn warm_added_account(&self, id: &AccountId) {
        // Fetch the account's calendar too, for the same reason the bodies beside it are fetched:
        // the user asked for this account, not for its mail. Without it a brand-new account has
        // no diary until the calendar tab is opened, so the first session: the one where an
        // invitation is most likely to be read; could only answer "we have not looked".
        //
        // Warm the body cache for the just-synced window in the background (the bindings already
        // run this method off the UI thread): opening the account's recent mail is then instant
        // and works offline, instead of each first open blocking on (or failing without) a
        // provider fetch. Runs after the list is on screen, so it never delays the first paint.
        //
        // Its contacts likewise: a sender's face comes from a contact card, so without them the
        // new account's mail shows monograms until the Contacts tab is opened.
        //
        // Side by side, not one after the other: they talk to different servers and neither
        // needs the other, and a calendar refresh can take longer than the first mail sync did.
        // This account's alone: nothing about the others changed.
        let only = std::slice::from_ref(id);
        futures::join!(
            self.refresh_calendar_of(only),
            self.refresh_contacts_of(only),
            self.prefetch_account_bodies(id),
        );
    }

    /// A background refresh of every folder of one account, then a snapshot rebuild; the
    /// per-account polling timer's per-tick work. Unlike `sync_account` (which shows the bar for
    /// an explicit add), this starts hidden; a periodic poll over already-rendered mail does not
    /// flash a bar unless it actually downloads messages. A no-op for an unknown account id.
    /// Returns how long the account's provider asked to be left alone, where one asked.
    ///
    /// A poll caller adds it to its own interval. The engine hands a long refusal back rather
    /// than sleeping a task through it (`http-throttling.md`), so this is the other half of
    /// that bargain: without it the next tick walks into the same wall and spends a round trip
    /// being told so. `None` is the ordinary case and means "keep your own schedule".
    pub async fn refresh_account(&self, id: &AccountId) -> Option<Duration> {
        let throttled_for = self
            .refresh_account_once(id, "account-refresh", true)
            .await
            .and_then(|outcome| outcome.throttled_for);
        // Every poll tick tops the body cache up (new mail, and any backlog an earlier
        // interrupted pass left), so the synced window converges on fully-warm. A cheap no-op
        // once it is (one key scan), and single-flight if a pass is already draining.
        self.prefetch_account_bodies(id).await;
        throttled_for
    }

    /// The follow-up to the user's **own** mail action, on the one account the edit reached.
    ///
    /// The others cannot have changed because of it (the edit never left this account) so
    /// asking their servers is a round trip apiece bought by one swipe. What arrives on them
    /// meanwhile is what their poll timers and standing IDLE watches are for. Says nothing on
    /// either progress surface: a bar or a hint over the user's own archive is a row of layout
    /// appearing under their finger; see [`begin_sync_labeled`](App::begin_sync_labeled).
    /// **A skipped sync still owes the list a republish.** `refresh_account_once` returns
    /// without one while the device is offline, which is precisely when a send queues: the
    /// Outbox is in the store rather than on a server, so the row a user is told to look for
    /// would not appear until something else rebuilt, and nothing else is going to while the
    /// network is down (`docs/sending.md`). The body prefetch stays behind the network, being
    /// the only part of this that needs one.
    pub(crate) async fn refresh_after_write(&self, id: &AccountId) {
        // The store applies a write, or takes a refused one back, in any folder it named, and the
        // sync below reports only the folders it reaches.
        self.folder_counts.mail_changed(id, None);
        if self
            .refresh_account_once(id, "write-follow-up", false)
            .await
            .is_none()
        {
            self.rebuild_snapshot().await;
            return;
        }
        self.prefetch_account_bodies(id).await;
    }

    /// A catch-up refresh after a placeholder account reconnects with live providers. It retries
    /// through transient scope contention so boot's placeholder refresh or just-started watches
    /// cannot make the resumed backfill silently give up. What was queued while the account could
    /// not connect goes out after it.
    pub async fn refresh_reconnected_account(&self, id: &AccountId) {
        self.refresh_account_with_busy_retry(id, "reconnect", false)
            .await;
        self.flush_outbox(id).await;
        self.prefetch_account_bodies(id).await;
    }

    /// The catch-up after an account's credential was replaced in place: a sign-in again, a new
    /// password or new servers. Its mail catches up as [`refresh_reconnected_account`] does, then
    /// it is warmed as a new account is ([`warm_added_account`]), because the new grant may be
    /// the first to reach its calendar or contacts: a use added at the provider's consent screen
    /// has nothing stored, and nothing else fetches it until its tab is opened.
    ///
    /// [`refresh_reconnected_account`]: Self::refresh_reconnected_account
    /// [`warm_added_account`]: Self::warm_added_account
    pub async fn refresh_repaired_account(&self, id: &AccountId) {
        self.refresh_account_with_busy_retry(id, "reconnect", false)
            .await;
        self.flush_outbox(id).await;
        self.warm_added_account(id).await;
    }

    /// Reads one account's mail again from its server, its cursors cleared: for the first sync
    /// under the drafted-reply keyword's names, which an incremental pass would not bring to the
    /// mail it already holds (`docs/ai.md` rule 25).
    pub async fn read_mail_again(&self, id: &AccountId) {
        self.refresh_account_with_busy_retry(id, "keyword-names", true)
            .await;
    }

    /// Re-snapshots one account after a user changed its sync-depth window. The mail cursors
    /// are cleared once, which also stops a pass still running under the old window at its
    /// next commit. A pass that claims a folder after the clear (a poll that began before the
    /// change) is waited out and retried rather than leaving the user to pull-to-refresh, and
    /// a cursor it writes under a narrower window is not resumed from by a wider one.
    pub(crate) async fn resync_account_after_depth_change(&self, id: &AccountId) {
        self.refresh_account_with_busy_retry(id, "sync-depth", true)
            .await;
        // A widened window re-snapshots older mail whose bodies were never warmed; warm them
        // so the newly-visible depth is as offline-readable as the rest.
        self.prefetch_account_bodies(id).await;
    }

    pub(crate) async fn refresh_account_with_busy_retry(
        &self,
        id: &AccountId,
        label: &'static str,
        clear_cursors: bool,
    ) {
        if clear_cursors {
            let _ = self.engine.clear_mail_cursors(id).await;
        }
        for attempt in 0..ACCOUNT_SYNC_BUSY_RETRY_ATTEMPTS {
            let Some(outcome) = self.refresh_account_once(id, label, true).await else {
                log::info!("{label}: account refresh deferred until connectivity returns");
                return;
            };
            if outcome.busy_scopes == 0 {
                return;
            }
            let delay = busy_retry_delay(attempt);
            log::info!(
                "{label}: account refresh hit {} busy scope(s); retrying in {}ms",
                outcome.busy_scopes,
                delay.as_millis(),
            );
            tokio::time::sleep(delay).await;
        }
        log::warn!(
            "{label}: account refresh still busy after {ACCOUNT_SYNC_BUSY_RETRY_ATTEMPTS} attempts",
        );
    }

    /// One account's pass. `announce` is what the account may say about itself while it runs:
    /// a poll or a catch-up names itself in the status hint once it downloads mail, the
    /// follow-up to the user's own edit says nothing at all.
    pub(crate) async fn refresh_account_once(
        &self,
        id: &AccountId,
        label: &'static str,
        announce: bool,
    ) -> Option<SyncAccountOutcome> {
        // A poll tick over a dead network would just fail every folder; skip it while offline
        // (the watch/poll loops also gate on this) and let the return-to-online refresh catch up.
        if !self.is_online() {
            return None;
        }
        let seen = self.sign_ins_seen();
        let account = self.account_handle(id).await?;
        let progress = self.begin_sync_labeled(false, announce, account.providers.len(), label);
        let tuning = self.sync_tuning_for(id);
        let acct = self.account_ordinal(id).await;
        let clock = self.pass_clock();
        let outcome = self
            .sync_account_pass(&account, tuning, &progress, acct)
            .await;
        self.end_sync(&progress);
        self.apply_pass_outcome(id, acct, &outcome, &clock, seen, None);
        self.rebuild_snapshot().await;
        Some(outcome)
    }

    /// Whether the mailbox list is currently empty; i.e. there is no cached/previously
    /// synced mail on screen, so a sync is a *cold* load the user is genuinely waiting on
    /// (show the download bar) rather than a hidden background refresh over visible mail.
    fn mailbox_list_is_empty(&self) -> bool {
        self.mailbox_list.get().rows.is_empty()
    }

    pub(crate) fn sync_tuning_for(&self, id: &AccountId) -> StreamTuning {
        StreamTuning::new(STREAM_FETCH_BATCH, STREAM_CHUNK_SIZE)
            .within(self.mailbox_windows_for(id))
    }
}

pub(crate) fn busy_retry_delay(attempt: usize) -> Duration {
    Duration::from_millis(
        ACCOUNT_SYNC_BUSY_RETRY_MS
            .get(attempt)
            .copied()
            .unwrap_or(10_000),
    )
}

pub(crate) fn sync_window(depth: SyncDepth) -> SyncWindow {
    let Some(date) = depth.cutoff(time::OffsetDateTime::now_utc().date()) else {
        return SyncWindow::full();
    };
    CalendarDate::new(date.year(), u8::from(date.month()), date.day())
        .map_or_else(|_| SyncWindow::full(), SyncWindow::since)
}

#[cfg(test)]
#[path = "late_sign_in_tests.rs"]
mod late_sign_in_tests;
