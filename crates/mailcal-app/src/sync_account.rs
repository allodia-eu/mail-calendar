//! Per-account sync of a single account's folders, plus reachability classification.
//!
//! Split out of `sync.rs` to keep each file under the size limit. [`sync_account_providers`]
//! hands the account's providers to the engine, which syncs the folder list once and fans the
//! folders out itself, syncs any folder the list names that no provider is bound to yet
//! (`sync_unbound`), and turns the per-scope report back into the two product answers only this
//! layer can give: whether the account reached its server ([`Reach`], for the outage badge) and
//! whether its sign-in was refused. It also writes the pass to the diagnostic log.

use std::{sync::Mutex, time::Duration};

use engine_api::{
    AccountId, Engine, FolderSync, MailSyncReport, Provider, StreamTuning, SyncCommit,
    SyncObserver, SyncScope,
};
use engine_core::ids::MailboxId;
use futures::channel::oneshot;

use crate::{
    Account, App, MailboxConnector,
    connectivity::throttled_for,
    signin_expired::PassVerdict,
    sync_unbound::{still_listed, sync_unbound_folders},
};

/// The result of one per-account sync pass.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SyncAccountOutcome {
    /// Whether this pass reached the server, and what the server made of the account's sign-in.
    pub(crate) verdict: PassVerdict,
    /// How many scopes were skipped because another sync already held them.
    pub(crate) busy_scopes: usize,
    /// The longest wait any scope's provider **named** this pass, where one did.
    ///
    /// The longest, because coming back before the furthest-out instant just meets the same
    /// refusal again; and only where the server named one, since the engine reports an instant
    /// exactly when it declined to absorb the wait itself (`http-throttling.md`). `None` means
    /// nothing was throttled, or nothing said when. Either way the caller keeps its own
    /// schedule.
    pub(crate) throttled_for: Option<Duration>,
    /// Whether the account's server **refused this pass for now**: `Some(true)` raises the
    /// paused notice, `Some(false)` clears it, `None` leaves it alone ([`throttled`]).
    ///
    /// Separate from [`throttled_for`](Self::throttled_for) because the two answer different
    /// questions and neither implies the other: about two Gmail refusals in three state no
    /// instant at all, so a pause with no figure is the common case, not an edge one.
    pub(crate) throttled: Option<bool>,
    /// Whether the folder list and every folder this pass attempted synced: none failed, was
    /// busy or was refused. A folder the server no longer lists does not count against it.
    pub(crate) complete: bool,
}

/// Syncs one account's mail **concurrently**: sync the folder list **once**, then stream
/// **every folder's email in parallel** (distinct per-folder scopes never contend). A folder the
/// list names that no provider is bound to is bound through `connector` and synced in the same
/// pass, so every folder the account lists is synced by every pass.
/// A free function (not a method) so callers can run it while holding
/// the `accounts` read guard, and so several accounts can run it at once under one `join_all`.
///
/// Reports the account's **reachability** this pass for its outage badge
/// ([`App::set_account_reachable`]): `Some(true)` if the folder list or any folder synced,
/// `Some(false)` if every network op failed with a real error (server down, no route, revoked
/// credentials), or `None` when the result is **indeterminate**; every op was skipped because
/// a concurrent sync already held the scope ([`ApiError::Busy`]), which says nothing about
/// reachability, so the caller leaves the existing badge untouched.
pub(crate) async fn sync_account_providers<P: Provider, K: SyncObserver>(
    engine: &Engine,
    account: &Account<P>,
    connector: Option<&dyn MailboxConnector<P>>,
    tuning: StreamTuning,
    observer: &K,
    acct: usize,
) -> SyncAccountOutcome {
    // `acct` is a per-pass ordinal (not the account id, which carries the address) so the
    // interleaved timing of concurrent accounts stays attributable without logging identity.
    if account.providers.is_empty() {
        log::info!("sync[a{acct}]: skipped; no live mail providers");
        return SyncAccountOutcome {
            verdict: PassVerdict {
                reachable: None,
                expired: None,
                accepted: false,
            },
            busy_scopes: 0,
            throttled_for: None,
            throttled: None,
            complete: false,
        };
    }

    // The engine owns the fan-out: the folder list once, then the folders bounded and Inbox
    // first. What comes back is per scope, which is the whole reason this can still tell an
    // outage from a refused credential from a scope another pass is holding.
    let mut report = engine
        .sync_mail(&account.providers, &account.id, tuning.clone(), observer)
        .await;
    // The folder list as this pass left it, when the pass read one: where the folders no
    // provider is bound to are found, and what tells a folder the server no longer has from one
    // that failed.
    let listed = match &report.mailboxes {
        Some(Ok(_)) => engine.mailboxes(&account.id).await.ok(),
        _ => None,
    };
    if let Some(listed) = &listed {
        sync_unbound_folders(
            engine,
            account,
            listed,
            connector,
            tuning,
            observer,
            &mut report,
        )
        .await;
    }

    // `None` means this pass never looked at the folder list, which says nothing about whether
    // the server answered: the same standing as a scope another pass was holding.
    let list_reach = report.mailboxes.as_ref().map_or(Reach::Busy, reach_of);
    let folder_reaches: Vec<Reach> = report
        .folders
        .iter()
        .map(|folder| match (reach_of(&folder.result), &listed) {
            // Only a failure that would otherwise read as an outage: a refused credential or a
            // throttle says the same about the account whichever folder it came from.
            (Reach::Unreachable, Some(listed)) if !still_listed(listed, &folder.scope) => {
                Reach::Gone
            }
            (reach, _) => reach,
        })
        .collect();

    log_pass(acct, &report, &folder_reaches);

    SyncAccountOutcome {
        verdict: pass_verdict(list_reach, &folder_reaches),
        busy_scopes: usize::from(list_reach == Reach::Busy)
            + folder_reaches.iter().filter(|r| **r == Reach::Busy).count(),
        throttled_for: longest_stated_wait(&report),
        throttled: throttled(list_reach, folder_reaches.iter().copied()),
        complete: list_reach == Reach::Reached
            && folder_reaches
                .iter()
                .all(|reach| matches!(reach, Reach::Reached | Reach::Gone)),
    }
}

impl<P: Provider> App<P> {
    /// [`sync_account_providers`] for one of this app's accounts, drawing the account's folders
    /// as soon as the pass has read the folder list ([`App::redraw_if_folders_moved`]) rather
    /// than when every folder's mail is in.
    ///
    /// The engine says when the list step is over from inside the pass, where nothing can be
    /// awaited, so the redraw runs beside the pass and waits for that word. It comes whether the
    /// list was read, failed or held by another pass; the tree comparison is what keeps a pass
    /// that stored nothing new from drawing again.
    pub(crate) async fn sync_account_pass<K: SyncObserver>(
        &self,
        account: &Account<P>,
        observer: &K,
        acct: usize,
    ) -> SyncAccountOutcome {
        let depth = self.effective_sync_depth(account.id.as_str());
        let tuning = self.sync_tuning_for(&account.id);
        let (listed, folders_known) = oneshot::channel();
        let watch = ListedWatch {
            inner: observer,
            listed: Mutex::new(Some(listed)),
        };
        let pass = async move {
            let outcome = sync_account_providers(
                &self.engine,
                account,
                self.connector.as_deref(),
                tuning,
                &watch,
                acct,
            )
            .await;
            // Ends the redraw's wait when the pass never reported a folder list.
            drop(watch);
            outcome
        };
        // Boxed: a full rebuild's future is large, and inline it would grow every sync's future
        // by its size.
        let draw = Box::pin(async {
            if folders_known.await.is_ok() {
                self.redraw_if_folders_moved(&account.id).await;
            }
        });
        let outcome = futures::join!(pass, draw).0;
        self.drop_mail_beyond_a_narrowed_depth(&account.id, depth)
            .await;
        self.forget_unlisted_folder_depths(&account.id).await;
        self.labels_account_synced(&account.id);
        outcome
    }
}

/// Passes every event on to `inner`, and says once, on `listed`, that the pass is past its
/// folder-list step.
struct ListedWatch<'a, K> {
    inner: &'a K,
    listed: Mutex<Option<oneshot::Sender<()>>>,
}

impl<K: SyncObserver> SyncObserver for ListedWatch<'_, K> {
    fn committed(&self, commit: &SyncCommit<'_>) {
        self.inner.committed(commit);
    }

    /// The engine reports the start after the folder-list step, with the stored folders it is
    /// about to stream. The paths that stop before streaming report none, and say nothing.
    fn account_sync_started(&self, account: &AccountId, folders: usize, inbox: Option<&MailboxId>) {
        self.inner.account_sync_started(account, folders, inbox);
        if folders > 0
            && let Some(listed) = self.listed.lock().expect("listed mutex poisoned").take()
        {
            let _ = listed.send(());
        }
    }

    fn folder_sync_finished(&self, account: &AccountId, scope: &SyncScope, synced: bool) {
        self.inner.folder_sync_finished(account, scope, synced);
    }

    fn account_sync_finished(&self, account: &AccountId) {
        self.inner.account_sync_finished(account);
    }
}

/// Writes the pass to the diagnostic log: one line for the account, one per folder that did
/// something worth knowing about.
///
/// Counts, durations and scope **positions** only; never a folder name, an address or an id
/// (`docs/logging.md`). A folder is named by its index in the pass, which is enough to line a
/// slow or failing one up against the account summary above it without putting the user's
/// mailbox names in a file they hand to support.
fn log_pass(acct: usize, report: &MailSyncReport, reaches: &[Reach]) {
    if let Err(err) = &report.account_steps {
        // Deliberately its own line, and deliberately not phrased as an outage: this is the
        // store failing, and reading it as "the server is down" is how a schema problem sends
        // someone to check their wifi.
        log::warn!("sync[a{acct}]: local store step failed: {err}");
    }
    if let Some(Err(err)) = &report.mailboxes
        && !err.is_busy()
    {
        log::warn!("sync[a{acct}]: folder list failed: {err}");
    }

    for (index, (folder, reach)) in report.folders.iter().zip(reaches).enumerate() {
        let ms = folder.elapsed.as_millis();
        // Where the time went, for a folder that did something. The three phases are parts of
        // `ms`, not a partition of it: the rest is the scope lease and the per-chunk
        // bookkeeping: so they are printed as parts and the reader can see the remainder.
        let split = |t: engine_api::SyncTiming| {
            format!(
                " (fetch {}ms, derive {}ms, store {}ms)",
                t.fetching.as_millis(),
                t.deriving.as_millis(),
                t.storing.as_millis(),
            )
        };
        match &folder.result {
            Ok(applied) if applied.upserted + applied.tombstoned > 0 => log::debug!(
                "sync[a{acct}]: folder[{index}] +{} -{} in {ms}ms{}",
                applied.upserted,
                applied.tombstoned,
                split(folder.timing),
            ),
            Ok(_) => log::debug!("sync[a{acct}]: folder[{index}] unchanged in {ms}ms"),
            Err(_) if *reach == Reach::Busy => {
                log::debug!("sync[a{acct}]: folder[{index}] busy in {ms}ms");
            }
            Err(_) if *reach == Reach::Gone => {
                log::debug!("sync[a{acct}]: folder[{index}] is no longer listed");
            }
            Err(err) => log::warn!("sync[a{acct}]: folder[{index}] failed in {ms}ms: {err}"),
        }
        warn_of_withheld(&format!("sync[a{acct}]: folder[{index}]"), folder);
    }

    let busy = reaches.iter().filter(|r| **r == Reach::Busy).count();
    let gone = reaches.iter().filter(|r| **r == Reach::Gone).count();
    let failed = report.folders.len() - report.folders_synced() - gone;
    // Summed across folders, which run concurrently: so these routinely exceed the pass's own
    // wall time, and the line says "work across concurrent folders" so that reads as arithmetic
    // rather than as a bug. They measure work done; the wall time measures what the user waited
    // for. Both are worth having: one says where the time went, the other what it cost them.
    let fetching: u128 = report
        .folders
        .iter()
        .map(|f| f.timing.fetching.as_millis())
        .sum();
    let deriving: u128 = report
        .folders
        .iter()
        .map(|f| f.timing.deriving.as_millis())
        .sum();
    let storing: u128 = report
        .folders
        .iter()
        .map(|f| f.timing.storing.as_millis())
        .sum();
    log::info!(
        "sync[a{acct}]: {} folder(s), {} synced, {} msg upserted, {} removed{}{} in {}ms; \
         work across concurrent folders: fetch {fetching}ms, derive {deriving}ms, store {storing}ms",
        report.folders.len(),
        report.folders_synced(),
        report.upserted(),
        report.tombstoned(),
        if busy > 0 {
            format!(", {busy} busy")
        } else {
            String::new()
        },
        if failed > busy {
            format!(", {} failed", failed - busy)
        } else {
            String::new()
        },
        report.elapsed.as_millis(),
    );
}

/// Warns of the messages the server listed in `folder` and gave no content for. The pass goes on
/// without them and a later one does not count them again, so this line is all that says why they
/// are not shown.
pub(crate) fn warn_of_withheld(place: &str, folder: &FolderSync) {
    if folder.withheld > 0 {
        log::warn!(
            "{place}: skipped {} message(s) the server lists but gives no content for",
            folder.withheld,
        );
    }
}

/// The furthest-out instant any scope in this pass was given.
///
/// A pass fans out, so several scopes can be refused at once and each may name its own window;
/// the caller wants the one that clears last, because returning before it meets the same
/// refusal again and spends a round trip proving it.
fn longest_stated_wait(report: &MailSyncReport) -> Option<Duration> {
    let folders = report.folders.iter().map(|folder| &folder.result);
    report
        .mailboxes
        .iter()
        .chain(folders)
        .filter_map(|result| result.as_ref().err())
        .filter_map(|err| throttled_for(err))
        .max()
}

/// How one op bears on whether the account reached its server, and the verdicts a pass folds
/// them into. A child module, so the mail pass reads it as its own.
#[path = "sync_reach.rs"]
mod reach;
use reach::throttled;
pub(crate) use reach::{Reach, pass_verdict, reach_of, reach_of_api, reachability};

#[cfg(test)]
#[path = "sync_account_tests.rs"]
mod tests;
