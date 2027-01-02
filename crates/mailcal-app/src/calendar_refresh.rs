//! Calendar sync entry points and their write-feedback policy.

use std::time::Instant;

use engine_api::{
    AccountId, EventScopePass, Horizon, Provider, TimeZoneId, UnexpandableEvent, UnreadableItem,
};

use crate::{
    App, CalendarWriteStatus,
    accounts::Account,
    calendar_unexpandable::{unexpandable_line, unreadable_line},
    signin_expired::SignInsSeen,
    sync_account::{pass_verdict, reach_of, reach_of_api, reachability},
    use_problems::refresh::RefreshedUse,
};

#[path = "calendar_listed.rs"]
pub(crate) mod listed;

use listed::ListStored;

/// What one account's calendar pass did, for the refresh's summary line.
#[derive(Default)]
struct CalendarPass {
    calendars: usize,
    synced: usize,
    unchanged: usize,
    busy: usize,
    failed: usize,
    /// Every event the engine refused to expand. Such an event is stored and the rest of the
    /// calendar materialises, so this is not a sync failure, but it draws *nowhere*, and dropping
    /// the report is what makes that unreproducible.
    refused: Vec<UnexpandableEvent>,
    /// Every event the server sent that could not be read. The pass goes on without it and the
    /// next one does not name it again.
    unreadable: Vec<UnreadableItem>,
}

impl<P: Provider> App<P> {
    /// Syncs every account's calendars and clears stale write feedback.
    ///
    /// This is the explicit retry behind [`crate::Intent::RefreshCalendar`]. Automatic refreshes
    /// use [`Self::refresh_calendar_in_background`] so they cannot dismiss a failed write.
    pub async fn refresh_calendar(&self) {
        self.refresh_calendars(None, true).await;
    }

    /// Syncs every account's calendars without changing the last write's feedback.
    ///
    /// Call this directly for a periodic refresh. Dispatching an intent would record feature
    /// adoption even when the user never opened the calendar.
    pub async fn refresh_calendar_in_background(&self) {
        self.refresh_calendars(None, false).await;
    }

    /// [`Self::refresh_calendar_in_background`], syncing the calendars of the accounts in `ids`
    /// alone: the ones a change reached (added, signed in again, given a calendar, reconnected).
    /// Every other account is left alone, each being a round trip and a scope lease. Every
    /// account is still re-expanded and the cache rebuilt, which costs no network, so the
    /// calendar window advances on a pass that connected nothing.
    pub async fn refresh_calendar_of(&self, ids: &[AccountId]) {
        self.refresh_calendars(Some(ids), false).await;
    }

    async fn refresh_calendars(&self, only: Option<&[AccountId]>, clear_write_status: bool) {
        let Some(horizon) = self.calendar_window() else {
            return;
        };
        let zone = self.active_zone();
        let sync_start = Instant::now();
        let seen = self.sign_ins_seen();
        let accounts = self.account_handles().await;
        // Accounts are independent servers, so they sync at once rather than in turn.
        let passes =
            futures::future::join_all(accounts.iter().enumerate().map(|(acct, account)| {
                let sync = only.is_none_or(|ids| ids.contains(&account.id));
                self.refresh_account_calendar(acct, account, seen, sync, horizon, &zone)
            }))
            .await;
        // A Microsoft or Google calendar is fetched inside a window, and the rolling horizon moves
        // past the one its first sync opened over as the account ages. The engine reopens it when
        // the horizon has moved (once a day at most) and asks nothing otherwise; one it could not
        // reach is fetched by the next refresh.
        self.reach_calendar().await;
        let synced = sync_start.elapsed();
        let rebuild_start = Instant::now();
        // Expanded after every sync rather than beside each, under the lock a widening takes, so a
        // window widened while a server was answering is expanded here too, not narrowed back.
        let expansion = self.expand_calendar().await;
        if !expansion.complete {
            self.owe_calendar_widening();
        }
        let changed = expansion.changed;
        if changed {
            self.rebuild_calendar().await;
        }
        if clear_write_status {
            self.set_calendar_write_status(CalendarWriteStatus::Idle);
        }
        let mut total = CalendarPass {
            refused: expansion.refused,
            ..CalendarPass::default()
        };
        for pass in passes {
            total.calendars += pass.calendars;
            total.synced += pass.synced;
            total.unchanged += pass.unchanged;
            total.busy += pass.busy;
            total.failed += pass.failed;
            total.refused.extend(pass.refused);
            total.unreadable.extend(pass.unreadable);
        }
        log::info!(
            "refresh_calendar: {} calendar(s); {} synced, {} unchanged, {} busy, {} failed; \
             sync {}ms + expand and rebuild {}ms{}",
            total.calendars,
            total.synced,
            total.unchanged,
            total.busy,
            total.failed,
            synced.as_millis(),
            rebuild_start.elapsed().as_millis(),
            if changed { "" } else { "; no redraw" }
        );
        if let Some(line) = unexpandable_line(&total.refused) {
            log::warn!("refresh_calendar: {line}");
        }
        if let Some(line) = unreadable_line(&total.unreadable) {
            log::warn!("refresh_calendar: {line}");
        }
    }

    /// Syncs one account's calendars when `sync` asks for it, drawing them on the pane once their
    /// list is stored ([`App::redraw_listed_calendars`]) rather than once every event is in.
    async fn refresh_account_calendar(
        &self,
        acct: usize,
        account: &Account<P>,
        seen: SignInsSeen,
        sync: bool,
        horizon: Horizon,
        zone: &TimeZoneId,
    ) -> CalendarPass {
        let mut pass = CalendarPass::default();
        if let Some(provider) = account.calendar_provider.as_ref().filter(|_| sync) {
            let clock = self.pass_clock();
            let started = Instant::now();
            // The engine says the list is stored from inside the pass, where nothing can be
            // awaited, so the redraw runs beside the pass and waits for that word.
            let (stored, listed) = ListStored::new();
            let sync = async move {
                let result = self
                    .engine
                    .sync_calendar(provider, &account.id, horizon, zone, &stored)
                    .await;
                // Ends the redraw's wait when the list was never stored.
                drop(stored);
                result
            };
            let draw = async {
                if listed.await.is_ok() {
                    self.redraw_listed_calendars(&account.id).await;
                }
            };
            let (result, ()) = futures::join!(sync, draw);
            let list = reach_of_api(&result);
            let mut reaches = Vec::new();
            match result {
                Ok(report) => {
                    pass.calendars = report.scopes.len();
                    for (index, scope) in report.scopes.iter().enumerate() {
                        reaches.push(reach_of(&scope.result));
                        match &scope.result {
                            Ok(EventScopePass::Unchanged) => pass.unchanged += 1,
                            Ok(EventScopePass::Synced(_)) => pass.synced += 1,
                            // Another pass holds the scope and brings the same changes.
                            Err(error) if error.is_busy() => pass.busy += 1,
                            // Counted and logged: the calendars that did sync are still worth
                            // showing, so only a pass that reached nothing says so (below), and a
                            // failed write reaches the user through `CalendarWriteStatus`.
                            Err(error) => {
                                pass.failed += 1;
                                log::warn!("calendar[a{acct}]: calendar[{index}] failed: {error}");
                            }
                        }
                    }
                    pass.refused.extend(report.events.unexpandable);
                    pass.unreadable.extend(report.events.unreadable);
                }
                Err(engine_api::ApiError::Busy) => {
                    pass.busy += 1;
                    log::debug!("calendar[a{acct}]: busy, another pass holds the calendar list");
                }
                Err(error) => {
                    pass.failed += 1;
                    log::warn!(
                        "calendar[a{acct}]: calendar list failed in {}ms: {error}",
                        started.elapsed().as_millis(),
                    );
                }
            }
            let verdict = reachability(list, reaches.iter().copied());
            // An account with mail learns whether its server answers from its mail pass, and a
            // calendar that stops answering beside it is the calendar's own problem. One without
            // mail learns it here, or it could never say it is unreachable or signed out.
            if account.uses_mail {
                if self.note_use_refreshed(&account.id, RefreshedUse::Calendar, verdict) {
                    log::info!(
                        "calendar[a{acct}]: {}",
                        if verdict == Some(true) {
                            "answering again"
                        } else {
                            "not answering; held until a refresh reaches it"
                        }
                    );
                }
            } else {
                let pass = pass_verdict(list, &reaches);
                let pass = self.judge_pass(&account.id, seen, pass);
                if let Some(reachable) = pass.reachable {
                    self.note_account_pass(&account.id, acct, reachable, &clock);
                }
                self.apply_signin_expired(&account.id, seen, pass.expired);
            }
        }
        pass
    }
}
