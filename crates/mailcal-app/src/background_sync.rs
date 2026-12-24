//! One-shot background sync: a bounded pass across every account that reports the
//! **newly-arrived inbound Inbox mail** since the previous run, for a host to raise local
//! notifications from.
//!
//! On Android and iOS the OS suspends the process shortly after it leaves the foreground,
//! freezing the live IDLE/poll runtime (`crate::sync` + the bindings' `background` manager).
//! A host therefore schedules this from its OS background mechanism: a WorkManager worker
//! (Android) or a `BGAppRefreshTask` (iOS); to catch up while backgrounded. It reuses
//! [`App::refresh_mail`] for the sync itself and the snapshot's own message cache for
//! detection, so it needs no extra store I/O and no engine change.
//!
//! Dedupe is a **persisted per-account high-water-mark** (the newest inbound-Inbox instant
//! already reported), kept in the shared `preferences.toml`. The first run per account seeds
//! the mark and reports nothing, so enabling the feature never notifies the existing inbox.
//! This same entry point is what a future push handler will call (`docs/background-sync.md`).

use std::{collections::BTreeMap, time::Duration};

use engine_api::{MailListRow, UtcDateTime};
use time::OffsetDateTime;

use crate::{
    App, Event, Feature, Surface, preferences_file::PreferencesFile, snapshot::is_outgoing,
    sync::RefreshProgress,
};

/// How many message previews one account contributes to the result, at most. A host raises one
/// notification per preview, then a summary for any messages beyond this cap;
/// [`AccountNewMail::new_count`] carries the true total needed for that summary.
const MAX_PREVIEWS: usize = 5;

/// How far ahead of this device's clock an arrival can lie and still be read as one: clocks that
/// disagree. Further ahead it is not when a message arrived, whoever wrote it: a migration tool can
/// file mail years ahead, and an earlier version could store a `Date` header's year.
const FARTHEST_AHEAD: Duration = Duration::from_hours(24);

/// One newly-arrived inbound message, projected for a host notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMailPreview {
    /// The first sender address (empty if the header supplied none).
    pub sender: String,
    /// The sender's display name, when the header supplied one: a friendlier notification
    /// title than the bare address.
    pub sender_name: Option<String>,
    /// The subject (empty if none).
    pub subject: String,
    /// How the message begins: the same body snippet the list row shows, plain text, empty when
    /// the provider supplied none or the body has not been fetched yet.
    pub preview: String,
    /// The received instant, RFC3339 (`…Z`); empty if the message carried no date.
    pub received: String,
    /// The message's provider key; its stable identity, so a host can dedupe the OS
    /// notification and deep-link a tap to the message (the key mailbox rows open by).
    pub message_key: String,
}

/// The new inbound Inbox mail one account received during a background pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountNewMail {
    /// The id of the account the mail arrived on.
    pub account_id: String,
    /// The account's address (its login identity), for a per-account notification group.
    pub account_label: String,
    /// How many new messages arrived; may exceed `messages.len()`, which is capped.
    pub new_count: u32,
    /// The newest few previews (capped), newest first.
    pub messages: Vec<NewMailPreview>,
}

/// The result of one background pass: the new inbound mail per account (accounts with none
/// omitted), and whether the sync was cut short by its time budget.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BackgroundNewMail {
    /// Accounts that received new inbound Inbox mail this pass.
    pub accounts: Vec<AccountNewMail>,
    /// Whether the sync pass hit its budget before finishing (some accounts may not have
    /// synced this pass; their mark is untouched, so they catch up next time).
    pub timed_out: bool,
}

impl<P: engine_api::Provider> App<P> {
    /// Reports newly-arrived inbound Inbox mail already present in the cache, without starting a
    /// network refresh. Desktop hosts call this after their live IDLE/poll runtime publishes a
    /// mailbox change, so notifications inherit the user's configured sync cadence rather than
    /// introducing a second timer. Like [`Self::run_background_sync`], the first call seeds the
    /// persisted high-water marks and reports nothing.
    ///
    /// Mail that arrived **before this session started** is never reported, only marked seen: a
    /// desktop launch begins with a catch-up sync, and every message it commits is already on
    /// screen in the list by the time the host could raise anything. Without the floor, opening
    /// the app after a weekend announced the weekend.
    pub async fn collect_cached_new_mail(&self) -> BackgroundNewMail {
        BackgroundNewMail {
            accounts: self.collect_new_inbound(Some(self.session_start())).await,
            timed_out: false,
        }
    }

    /// Runs one **bounded** sync pass across every account, then reports the newly-arrived
    /// inbound Inbox mail since the previous pass so the host can raise a local notification
    /// per message.
    ///
    /// Reuses `refresh_mail` (which honours per-account push/poll settings, the sync-depth window,
    /// and offline gating) under a `budget` timeout. Safe whether or not the live sync runtime is
    /// up: `refresh_mail` drops the accounts read-guard before any
    /// network round-trip and per-scope contention with a live poll is absorbed as a skipped
    /// (`Busy`) sync, so a warm app's poll and this one-shot coexist.
    pub async fn run_background_sync(&self, budget: Duration) -> BackgroundNewMail {
        // Counts that background delivery ran at all: the adoption signal for the feature. The
        // per-account sync events `refresh_mail` emits carry its health.
        self.track(Event::FeatureUsed {
            feature: Feature::BackgroundSync,
        });
        // On timeout still report whatever synced before the deadline; better than dropping
        // fetched mail, and flag the partial pass.
        let timed_out =
            tokio::time::timeout(budget, self.refresh_mail(RefreshProgress::Background))
                .await
                .is_err();
        let accounts = self.collect_new_inbound(None).await;
        BackgroundNewMail {
            accounts,
            timed_out,
        }
    }

    /// Scans each account's freshly-synced Inbox for messages newer than its persisted
    /// high-water-mark, advances the mark, and returns the previews. The first run per account
    /// (no mark) seeds the mark to the newest existing message (or "now" over an empty inbox)
    /// and reports nothing, so enabling notifications never floods the existing inbox.
    ///
    /// `session_floor` additionally withholds mail received before it, without withholding the
    /// mark advance: what it covers is a whole session's catch-up rather than one pass, which is
    /// why it cannot be expressed as a mark. `None` reports everything past the mark.
    ///
    /// With new-mail notifications off, the marks advance exactly as they would and nothing is
    /// returned, so turning them on again announces only what arrives from then on.
    async fn collect_new_inbound(&self, session_floor: Option<UtcDateTime>) -> Vec<AccountNewMail> {
        let announce = self.new_mail_notifications();
        let window = self.load_window();
        let mut out = Vec::new();
        // Marks are advanced in memory during the loop and persisted **once** at the end, so a
        // multi-account pass (and every first run, which seeds every account) rewrites the shared
        // `preferences.toml` a single time instead of once per account.
        let mut marks_changed = false;
        for account in self.account_handles().await {
            let id = &account.id;
            let owner = account.identity.email.as_str();
            let Some(inbox) = self.inbox_key(id).await else {
                continue;
            };
            // Read straight from the store rather than through the shown list's cache: a
            // background pass must not replace what the UI is holding, and the read is one
            // indexed query.
            // An account that cannot be read is not one without mail: its mark stays as it is.
            let read = self
                .engine
                .mail_window(core::slice::from_ref(id), window)
                .await;
            let rows = match read {
                Ok(rows) => rows,
                Err(err) => {
                    log::warn!("background-sync: an account's mail could not be read: {err}");
                    continue;
                }
            };
            let now = now_utc();
            let Some(rows) = within_reach(rows, now) else {
                continue;
            };
            let mark = self.mark_for(id.as_str());
            let scan = newly_arrived(&rows, &inbox, Some(owner), mark, session_floor);
            if mark.is_none() {
                // First run: seed and report nothing.
                self.set_mark(id.as_str(), scan.high_water.unwrap_or(now));
                marks_changed = true;
            } else {
                // Established mark: report only strictly-newer mail, advancing the mark to the
                // newest inbound message this pass saw (so nothing is ever reported twice).
                //
                // The advance is not conditional on having reported anything: mail withheld by
                // `session_floor` is mail the user can already see in the list, so it counts as
                // seen and must not be announced by a later pass either.
                let moved = mark.and_then(|mark| moved_mark(mark, scan.high_water, now));
                if let Some(moved) = moved {
                    self.set_mark(id.as_str(), moved);
                    marks_changed = true;
                }
                if scan.previews.is_empty() || !announce {
                    continue;
                }
                let new_count = u32::try_from(scan.previews.len()).unwrap_or(u32::MAX);
                out.push(AccountNewMail {
                    account_id: id.as_str().to_owned(),
                    account_label: owner.to_owned(),
                    new_count,
                    messages: scan.previews.into_iter().take(MAX_PREVIEWS).collect(),
                });
            }
        }
        if marks_changed {
            self.persist_marks();
        }
        // A pass can be the last thing its process does, and a mark that never reached the disk
        // announces the same mail again; a choice changed as the core was built, before this
        // pass, would be lost with it. So nothing is left to write when a pass returns.
        self.settle_preferences();
        out
    }

    /// Whether a pass announces the new mail it finds: Settings → Notifications. On by default.
    #[must_use]
    pub fn new_mail_notifications(&self) -> bool {
        self.notify_marks
            .lock()
            .expect("notify-marks mutex poisoned")
            .announce
    }

    /// Turns new-mail notifications on or off, and signals [`Surface::Settings`]. The marks go on
    /// advancing while they are off, so turning them on never announces what arrived meanwhile.
    // `async` with no inner `await` is intentional: every dispatched command method shares one
    // async shape so `dispatch` and the FFI adapter drive them uniformly.
    #[allow(clippy::unused_async)]
    pub async fn set_new_mail_notifications(&self, on: bool) {
        self.notify_marks
            .lock()
            .expect("notify-marks mutex poisoned")
            .set_announce(on);
        self.observer.surface_changed(Surface::Settings);
    }

    /// When this core was built, and so when this desktop session began.
    fn session_start(&self) -> UtcDateTime {
        self.notify_marks
            .lock()
            .expect("notify-marks mutex poisoned")
            .session_start
    }

    /// The account's stored high-water-mark, if any.
    fn mark_for(&self, id: &str) -> Option<UtcDateTime> {
        self.notify_marks
            .lock()
            .expect("notify-marks mutex poisoned")
            .get(id)
    }

    /// Advances the account's high-water-mark **in memory**. Call
    /// [`persist_marks`](Self::persist_marks) once after a pass to write the batch.
    fn set_mark(&self, id: &str, mark: UtcDateTime) {
        self.notify_marks
            .lock()
            .expect("notify-marks mutex poisoned")
            .set(id, mark);
    }

    /// Hands every advanced mark to the preferences file, in a single read-modify-write.
    fn persist_marks(&self) {
        self.notify_marks
            .lock()
            .expect("notify-marks mutex poisoned")
            .persist();
    }
}

/// The outcome of scanning one account's windowed messages: the new inbound-Inbox previews
/// (newest first; empty when `mark` is `None`) and the newest inbound-Inbox instant overall
/// (`high_water`, `None` when the inbox has no dated mail): the value to seed/advance the mark to.
struct NewMailScan {
    previews: Vec<NewMailPreview>,
    high_water: Option<UtcDateTime>,
}

/// Where a pass that saw mail up to `high_water` moves an account's `mark`, or `None` to leave it.
///
/// It moves on to newer mail, and back only where it lies after `now` with no mail there that
/// counts ([`within_reach`]): a mark a date years ahead or a wrong clock left, which would silence
/// every message until then. It goes back to `now`, or to the newest mail held if that is later, so
/// nothing already there is announced. A mark in the future with its mail held stands: the server's
/// clock is a little ahead of this device's.
fn moved_mark(
    mark: UtcDateTime,
    high_water: Option<UtcDateTime>,
    now: UtcDateTime,
) -> Option<UtcDateTime> {
    let moved = high_water.map_or(mark, |high| high.max(mark));
    let moved = if moved > now && high_water.is_none_or(|high| high < moved) {
        high_water.map_or(now, |high| high.max(now))
    } else {
        moved
    };
    (moved != mark).then_some(moved)
}

/// The `rows` a pass judges at `now`: all but those dated more than [`FARTHEST_AHEAD`] of it, which
/// are neither announced nor allowed to move a mark. `None` where every date there is lies that far
/// ahead: then it is the clock that is behind, and a mark moved by it would announce the inbox
/// again once it is right.
fn within_reach(mut rows: Vec<MailListRow>, now: UtcDateTime) -> Option<Vec<MailListRow>> {
    let dated = |rows: &[MailListRow]| rows.iter().any(|row| row.mail.date_utc.is_some());
    let had_dates = dated(&rows);
    if let Some(farthest) = now.checked_add(FARTHEST_AHEAD) {
        rows.retain(|row| row.mail.date_utc.is_none_or(|date| date <= farthest));
    }
    (dated(&rows) || !had_dates).then_some(rows)
}

/// Finds the `candidates` that are inbound (the `owner` did not send them), belong to the
/// account's `inbox`, and were received strictly after `mark`. Newest first. A row the store holds
/// no date for is skipped: it cannot be ordered against the mark. With `mark` `None` (a first run)
/// no previews are returned, only `high_water`, so the caller seeds the mark without notifying
/// the existing inbox.
///
/// `session_floor` raises the reporting floor without touching `high_water`: mail below it is
/// left out of the previews and still advances the caller's mark.
fn newly_arrived(
    candidates: &[MailListRow],
    inbox: &str,
    owner: Option<&str>,
    mark: Option<UtcDateTime>,
    session_floor: Option<UtcDateTime>,
) -> NewMailScan {
    let mut inbound: Vec<&MailListRow> = candidates
        .iter()
        .filter(|row| {
            !is_outgoing(row, owner)
                && row
                    .mailboxes
                    .iter()
                    .any(|mailbox| mailbox.as_str() == inbox)
        })
        .collect();
    // The row's instant is when the message arrived, which the engine's store decides. The list
    // orders by the same one, so a notification and its row cannot disagree.
    // Newest first; undated (`None`) sinks last and is excluded from previews anyway.
    inbound.sort_by_key(|row| std::cmp::Reverse(row.mail.date_utc));
    // With the sort above, the first element carries the newest instant (undated sinks last, so a
    // `None` here means every message was undated): no second pass needed.
    let high_water = inbound.first().and_then(|row| row.mail.date_utc);
    let previews = match mark {
        None => Vec::new(),
        // Past the mark, which a pass already saw, and not before the session. The floor is
        // inclusive: both instants are whole seconds, so mail stamped with the session's own
        // second may have arrived after it began, and withholding it loses it for good, since
        // the mark moves past it in this same pass.
        Some(mark) => inbound
            .iter()
            .filter(|row| {
                row.mail.date_utc.is_some_and(|received| {
                    received > mark && session_floor.is_none_or(|floor| received >= floor)
                })
            })
            .map(|row| preview_of(row))
            .collect(),
    };
    NewMailScan {
        previews,
        high_water,
    }
}

/// Projects one row into a notification preview (sender, subject, received, stable key).
fn preview_of(row: &MailListRow) -> NewMailPreview {
    NewMailPreview {
        sender: row.mail.from_addr.clone().unwrap_or_default(),
        sender_name: row.mail.from_name.clone(),
        subject: row.mail.subject.clone().unwrap_or_default(),
        preview: mailcal_rules::preview_line(row.mail.preview.as_deref()),
        received: row
            .mail
            .date_utc
            .map_or_default(|received| received.to_string()),
        message_key: row.mail.key.as_str().to_owned(),
    }
}

/// The current wall-clock instant as a [`UtcDateTime`] (whole seconds), matching the engine's
/// own `SystemClock`. Seeds a first background pass over an **empty** inbox, so the next arrival
/// notifies rather than being swallowed as the seed, and stamps the session start a desktop
/// scan floors its reports at.
fn now_utc() -> UtcDateTime {
    let now = OffsetDateTime::now_utc();
    UtcDateTime::new(
        now.year(),
        u8::from(now.month()),
        now.day(),
        now.hour(),
        now.minute(),
        now.second(),
    )
    .expect("a civil UTC time from the system clock is always representable")
}

/// The persisted per-account new-mail high-water-marks, and whether a pass announces what it
/// finds. Stored in the shared `preferences.toml` (read-modify-write, preserving sibling settings)
/// exactly like [`SyncSettingsState`](crate::sync_settings); RFC3339 on disk, parsed to
/// [`UtcDateTime`] here.
pub(crate) struct NotifyMarksState {
    marks: BTreeMap<String, UtcDateTime>,
    announce: bool,
    prefs: PreferencesFile,
    /// When this state was built, which is when the core was: the floor a desktop cached scan
    /// reports above. It lives beside the marks because it is the same bookkeeping, one instant
    /// per session rather than one per account.
    session_start: UtcDateTime,
}

impl NotifyMarksState {
    /// Loads the stored marks from the preferences file (dropping any that fail to parse; a
    /// corrupt entry simply re-seeds that account on the next pass).
    pub(crate) fn new(prefs: PreferencesFile) -> Self {
        let stored = prefs.load();
        let announce = stored.new_mail_notifications;
        let marks = stored
            .notify_marks
            .into_iter()
            .filter_map(|(id, raw)| raw.parse::<UtcDateTime>().ok().map(|mark| (id, mark)))
            .collect();
        Self {
            marks,
            announce,
            prefs,
            session_start: now_utc(),
        }
    }

    /// Sets whether a pass announces new mail, and writes it behind.
    fn set_announce(&mut self, on: bool) {
        self.announce = on;
        self.prefs
            .edit(move |prefs| prefs.new_mail_notifications = on);
    }

    /// The account's mark, if one is stored.
    fn get(&self, id: &str) -> Option<UtcDateTime> {
        self.marks.get(id).copied()
    }

    /// Advances one account's mark in memory. [`persist`](Self::persist) writes the batch.
    fn set(&mut self, id: &str, mark: UtcDateTime) {
        self.marks.insert(id.to_owned(), mark);
    }

    /// Hands every in-memory mark to the preferences file, which writes it behind. A failed
    /// write keeps the marks for this session. Call once per pass, not per account, so a
    /// multi-account pass rewrites the file once.
    fn persist(&self) {
        let marks: BTreeMap<String, String> = self
            .marks
            .iter()
            .map(|(id, mark)| (id.clone(), mark.to_string()))
            .collect();
        self.prefs
            .edit(move |prefs| prefs.notify_marks.clone_from(&marks));
    }
}

#[cfg(test)]
#[path = "background_sync_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "background_sync_announce_tests.rs"]
mod announce_tests;
