//! Calendar agenda operations across every account's calendars: sync over the horizon,
//! rebuild the merged agenda in the active display zone, and create/delete events through
//! the outbox. Split out of `lib.rs` to keep it under the 500-line limit; an `impl App`
//! block here reuses the runtime's fields and the active-zone accessor.

// A child of this module rather than of `lib.rs`, which is at its line limit: it is the editor's
// half of the event writes here.
#[path = "meeting_accounts.rs"]
mod meeting_accounts;
#[path = "meeting_defaults.rs"]
mod meeting_defaults;
#[path = "meeting_span.rs"]
mod meeting_span;
#[path = "unanswered_meetings.rs"]
pub(crate) mod unanswered_meetings;
#[path = "video_meeting.rs"]
pub(crate) mod video_meeting;

use std::collections::{HashMap, HashSet};

use engine_api::{AccountId, Event, Provider, ProviderKey};
use mailcal_viewmodel::calendar::{self, AccountEvent};

use crate::{
    Account, App, CalendarWriteStatus,
    helpers::{generated_idempotency, generated_uid, now_utc},
    reference::EventRef,
};

impl<P: Provider> App<P> {
    /// Paints the grid from what the store **already has**: no network, no expansion.
    ///
    /// The mail list has done this since the beginning ([`App::prime_snapshot`]): the store
    /// survives across launches, so a returning user sees their last-synced mail the instant the
    /// app boots, and the background sync merely corrects it.
    ///
    /// The calendar did not, and the omission was invisible in every test and brutal in the hand:
    /// the cache starts empty, and *nothing built it but `App::refresh_calendar`*, which syncs
    /// every calendar over the network first. So opening the calendar meant staring at "loading
    /// this period…" for as long as CalDAV took to answer, over a store that had held the answer
    /// all along. The grid is a pull from this cache; if the cache is cold, the grid is blank.
    ///
    /// Cheap by construction: local reads only. It is on the boot path, so it must stay that way.
    ///
    /// On a store that has **never** been synced it deliberately does nothing. Priming it would set
    /// the cache window, and `is_materialized` would flip to `true` over an empty store: so a
    /// first-run user would be shown a confidently empty week instead of "loading this period…".
    /// That is the one lie `docs/calendar.md` exists to forbid: `false` means *we have not looked*,
    /// and it must not be rendered as *there is nothing there*.
    pub async fn prime_calendar(&self) {
        if !self.has_stored_calendars().await {
            return;
        }
        if self.rebuild_calendar_expanded().await {
            self.rebuild_calendar().await;
        }
    }

    /// Whether the store has ever seen this user's calendars.
    ///
    /// A synced calendar account always has at least one collection, so "no calendars at all" is
    /// the honest signal for *we have never synced*, as distinct from *you have nothing on*.
    async fn has_stored_calendars(&self) -> bool {
        for id in self.account_ids() {
            if !self
                .engine
                .calendars(&id)
                .await
                .unwrap_or_default()
                .is_empty()
            {
                return true;
            }
        }
        false
    }

    /// Projects the events in the materialized window into the agenda, ordered by absolute
    /// instant and localised in the active display zone; then signals [`Surface::Calendar`].
    /// Used after a calendar sync and after a display-zone change (the latter needs no network
    /// round-trip, just a re-projection).
    ///
    /// The agenda is the **same windowed set the grid draws**, not every event the store has
    /// ever held. A real diary is ~10,000 events, of which a few hundred are live in the
    /// rolling window; listing all of them merely to sort them soonest-first cost a full
    /// `events()` decode per account here *and* a ~10,000-row reconcile on the host's UI thread
    /// every refresh. The window's event keys are read straight off the in-memory grid cache
    /// ([`Self::windowed_event_keys`]) and resolved in one targeted read each, so this touches
    /// only what the user could actually be shown.
    pub(super) async fn rebuild_calendar(&self) {
        let zone = self.active_zone();
        let wanted = self.windowed_event_keys();
        let mut events = Vec::new();
        for account in self.account_handles().await {
            let can_write = self.account_can_write(&account);
            let read_only =
                read_only_calendars(&self.engine.calendars(&account.id).await.unwrap_or_default());
            let account_id = account.id.as_str().to_owned();
            let keys = wanted.get(&account_id).map_or(&[][..], Vec::as_slice);
            // The account's own addresses, so an unanswered hold reads as one in the agenda too.
            // Declined events cannot reach here at all: `keys` comes from the occurrence cache,
            // which already dropped them; one hiding rule, one place.
            let addresses = self.account_address_set(&account.id).await;
            events.extend(
                self.engine
                    .events_by_keys(&account.id, keys)
                    .await
                    .unwrap_or_default()
                    .into_iter()
                    .map(|event| AccountEvent {
                        account: account_id.clone(),
                        participation: crate::invitations::diary_participation(&event, &addresses),
                        can_write: can_write && !on_read_only_calendars(&event, &read_only),
                        event,
                    }),
            );
        }
        self.calendar.publish(calendar::build(&events, &zone));
    }

    /// The distinct event keys with an occurrence in the materialized window, grouped by
    /// account; read off the in-memory grid cache so the agenda projects exactly the set the
    /// grid draws, with no second store scan. Empty before the first cache build (a store that
    /// has never synced), which yields an empty agenda rather than the whole store.
    fn windowed_event_keys(&self) -> HashMap<String, Vec<ProviderKey>> {
        let cache = self.calendar_cache.lock().expect("calendar cache poisoned");
        let mut by_account: HashMap<String, HashSet<ProviderKey>> = HashMap::new();
        for occurrence in &cache.occurrences {
            if let Ok(key) = ProviderKey::new(occurrence.event.clone()) {
                by_account
                    .entry(occurrence.account.clone())
                    .or_default()
                    .insert(key);
            }
        }
        by_account
            .into_iter()
            .map(|(account, keys)| (account, keys.into_iter().collect()))
            .collect()
    }

    /// Rebuilds the grid cache and the agenda from the store, **without** syncing.
    ///
    /// Call this after a write: the store is already fresh when the engine's write
    /// call returns, so a second sync would only waste a network round-trip.
    pub(crate) async fn rebuild_calendar_view(&self) {
        if self.rebuild_calendar_expanded().await {
            self.rebuild_calendar().await;
        }
    }

    /// Creates a calendar event via the engine's outbox (awaited inline; there is no
    /// background drainer yet), then rebuilds the agenda from the store. The `mailcal-account`
    /// glue builds the intent (`EventDraft`); the adapter serializes it, so the app needs no
    /// `provider-caldav` dependency.
    ///
    /// `account`/`calendar` are the client's picker choice: the owning account id and the
    /// calendar's row key (`CalendarRow.id`). The event lands in that calendar when the account
    /// can write; otherwise it falls back to the default writable account
    /// ([`Self::create_account`]) and the calendar new events take there
    /// ([`Self::calendar_for_new_events`]), which is also where a key unknown there lands.
    /// `all_day` selects the event form; `timezone` (when set) creates a timed event in that
    /// zone rather than UTC; `notes` its description; `location` its place; `recurrence` makes
    /// it repeat. Settles as not saved, sending nothing, when no connected account can write,
    /// the account has no calendar, or the fields are invalid.
    // A flat pass-through of `EventIntent::Create`'s fields; each a distinct scalar from the
    // create form. A parameter struct would only re-wrap the same values `dispatch` just
    // destructured, so it stays flat.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn create_event(
        &self,
        title: String,
        start: String,
        end: String,
        account: Option<String>,
        calendar: Option<String>,
        all_day: bool,
        timezone: Option<String>,
        notes: Option<String>,
        location: Option<String>,
        recurrence: Option<mailcal_account::SimpleRecurrence>,
        invitees: Option<Vec<engine_api::Invitee>>,
        meeting: Option<mailcal_account::MeetingChange>,
    ) {
        let chosen = account.clone();
        let Some(account) = self.create_account(account).await else {
            self.set_calendar_write_status(CalendarWriteStatus::NotSaved);
            return;
        };
        let calendars = self.engine.calendars(&account).await.unwrap_or_default();
        // The chosen calendar, matched by the row key the picker sends (`CalendarRow.id` is a
        // calendar's `key()`), else the one new events take on this account.
        let Some(calendar) = calendar
            .as_deref()
            .and_then(|key| calendars.iter().find(|c| c.id.key().as_str() == key))
            .or_else(|| self.calendar_for_new_events(&account, &calendars))
        else {
            self.set_calendar_write_status(CalendarWriteStatus::NotSaved);
            return;
        };
        let Ok(stamp) = now_utc() else {
            self.set_calendar_write_status(CalendarWriteStatus::NotSaved);
            return;
        };
        let uid = generated_uid();
        let Ok(mut draft) = mailcal_account::build_event_draft(
            calendar.id.clone(),
            &uid,
            &title,
            &start,
            &end,
            all_day,
            timezone.as_deref(),
            notes.as_deref(),
            location.as_deref(),
            recurrence.as_ref(),
            stamp,
        ) else {
            self.set_calendar_write_status(CalendarWriteStatus::NotSaved);
            return;
        };
        if let Some(invitees) = invitees {
            let Some(meeting) = self
                .meeting_draft(chosen.as_deref(), &account, draft, invitees)
                .await
            else {
                self.set_calendar_write_status(CalendarWriteStatus::NotSaved);
                return;
            };
            draft = meeting;
        }
        let mut made = None;
        if let Some(change) = meeting {
            let Some((with_meeting, meeting)) =
                self.with_meeting(&account, calendar, draft, &change).await
            else {
                self.set_calendar_write_status(CalendarWriteStatus::NotSaved);
                return;
            };
            (draft, made) = (with_meeting, meeting);
        }
        // Clone the account handle, then write with the read guard released.
        let mut status = None;
        if let Some(acct) = self.account_handle(&account).await
            && let Some(provider) = self.connected_calendar(&acct)
        {
            self.set_calendar_write_status(CalendarWriteStatus::Saving);
            let write = self
                .engine
                .create_calendar_event(provider, &account, &generated_idempotency(), &draft)
                .await;
            status = Some(match write {
                Ok(write) => Self::settle_calendar_write(&account, write.reconciled),
                Err(err) => {
                    log::warn!(
                        "create_calendar_event failed for [{}]: {err}",
                        mailcal_account::account_log_handle(account.as_str()),
                    );
                    // The event may be on the calendar, and on its invitees', with this link.
                    if !err.may_have_applied() {
                        Self::delete_meeting(made.take()).await;
                    }
                    crate::connectivity::calendar_status(&err)
                }
            });
        }
        if status.is_none() {
            Self::delete_meeting(made).await;
        }
        self.rebuild_calendar_view().await;
        // No adapter took the write: the calendar is not connected, and nothing was sent.
        self.set_calendar_write_status(status.unwrap_or(CalendarWriteStatus::NotSaved));
    }

    /// Edits a stored calendar event (retitle, move, or resize) by **patching the stored
    /// provider payload**, then rebuilding the agenda from the store. The
    /// `mailcal-account` glue turns the edit into a provider-neutral [`EventPatch`]; the
    /// adapter applies it, so only what the user changed changes and the recurrence rule,
    /// attendees, alarms and timezone survive.
    ///
    /// Unlike its neighbours here, this **returns its failure** rather than swallowing it.
    /// The write is still awaited inline with no outbox drainer behind it, so a failed edit
    /// is simply a failed edit; the caller must not report it as saved.
    ///
    /// # Errors
    ///
    /// Returns the reason the edit did not happen: the event is not in the store, its
    /// account has no calendar provider, the edit names an occurrence the series does not
    /// have, the event cannot be patched, the edit is invalid, or the provider call itself
    /// failed.
    pub(super) async fn update_event(
        &self,
        event: &EventRef,
        edit: &mailcal_account::EventEdit,
    ) -> Result<(), String> {
        let Some(stored) = self.stored_event(event).await else {
            return Err(format!("no event {:?} in the store", event.key.as_str()));
        };
        if let Some(occurrence) = edit.occurrence
            && !self
                .names_a_stored_occurrence(event, &stored, occurrence)
                .await
        {
            self.set_calendar_write_status(CalendarWriteStatus::NotSaved);
            return Err("the edit names no occurrence of this series".to_owned());
        }
        if let Some(changes) = edit.invitees.as_ref().filter(|changes| !changes.is_empty())
            && !self
                .may_apply_roster(&event.account, &stored, changes)
                .await
        {
            self.set_calendar_write_status(CalendarWriteStatus::NotSaved);
            return Err("this account may not change the meeting's invitees".to_owned());
        }

        let (target, mut patch) = mailcal_account::build_event_patch(&stored, edit, now_utc()?)
            .map_err(|err| {
                // Refused before anything was sent: a repeat rule this app could not describe
                // in full, or a wall clock the stored event's form cannot hold. Nothing
                // happened, and the user must not be left reading an unchanged event with no
                // sign that their save did not take.
                self.set_calendar_write_status(CalendarWriteStatus::NotSaved);
                err.to_string()
            })?;

        // Clone the account handle, then write with the read guard released.
        let Some(acct) = self.account_handle(&event.account).await else {
            self.set_calendar_write_status(CalendarWriteStatus::NotSaved);
            return Err(format!(
                "account {:?} is not configured",
                event.account.as_str()
            ));
        };
        let Some(provider) = self.connected_calendar(&acct) else {
            self.set_calendar_write_status(CalendarWriteStatus::NotSaved);
            return Err("the calendar is not connected".to_owned());
        };
        let mut made = None;
        if let Some(change) = &edit.meeting {
            // A meeting belongs to the series (`docs/conferencing.md`, rule 11).
            let meeting = if edit.occurrence.is_some() {
                Err("a video meeting belongs to the series, not one occurrence".to_owned())
            } else {
                self.meeting_edit(&event.account, &stored, change).await
            };
            let (conference, meeting) = meeting.inspect_err(|_| {
                self.set_calendar_write_status(CalendarWriteStatus::NotSaved);
            })?;
            (patch, made) = (patch.conference(conference), meeting);
        }
        self.set_calendar_write_status(CalendarWriteStatus::Saving);
        let write = self
            .engine
            .patch_calendar_event(
                provider,
                &event.account,
                &generated_idempotency(),
                &stored,
                target,
                patch,
            )
            .await;
        let write = match write {
            Ok(write) => write,
            Err(err) => {
                self.set_calendar_write_status(crate::connectivity::calendar_status(&err));
                if err.may_have_applied() {
                    // The event may carry the new meeting, so its link must go on working.
                    return Err(format!(
                        "the edit may have been saved, but the server did not confirm it: {err}"
                    ));
                }
                Self::delete_meeting(made).await;
                return Err(err.to_string());
            }
        };

        let status = Self::settle_calendar_write(&event.account, write.reconciled);
        self.rebuild_calendar_view().await;
        self.set_calendar_write_status(status);
        Ok(())
    }

    /// Looks up the stored [`Event`] an [`EventRef`] names in its owning account. Shared with
    /// the event-detail read ([`crate::calendar_detail`]).
    ///
    /// A **targeted** read: it resolves the one named key rather than decoding the account's
    /// whole event history to scan for it. That distinction is the difference between a
    /// tap-to-open that is instant and one that stalls for seconds; on a real diary
    /// [`engine_api::Engine::events`] deserializes every one of thousands of event payloads,
    /// and this runs on the boot-blocking-free but user-facing detail path, once per tap.
    pub(crate) async fn stored_event(&self, event: &EventRef) -> Option<Event> {
        self.engine
            .events_by_keys(&event.account, std::slice::from_ref(&event.key))
            .await
            .unwrap_or_default()
            .into_iter()
            .next()
    }

    /// Whether `account`'s calendar is connected ([`Self::connected_calendar`]) and its provider
    /// advertises writes: the same predicate that stamps `can_write` onto every row the account
    /// contributes. Shared with the event-detail read ([`crate::calendar_detail`]).
    pub(crate) fn account_can_write(&self, account: &Account<P>) -> bool {
        self.connected_calendar(account).is_some_and(|provider| {
            provider
                .connection_info()
                .capabilities
                .calendar_write_guard()
                .is_some()
        })
    }

    /// The accounts a new event can go to, in account order: those whose provider writes and
    /// which list at least one calendar they may write. That is exactly the accounts with a
    /// `can_write` calendar row, which is what a client enables its create affordance on, so an
    /// enabled "New event" and the routed write cannot disagree.
    async fn accounts_taking_new_events(&self) -> Vec<AccountId> {
        let writers: Vec<AccountId> = self
            .accounts
            .read()
            .await
            .iter()
            .filter(|account| self.account_can_write(account))
            .map(|account| account.id.clone())
            .collect();
        let mut taking = Vec::new();
        for account in writers {
            let calendars = self.engine.calendars(&account).await.unwrap_or_default();
            if calendars.iter().any(|calendar| calendar.access.may_write) {
                taking.push(account);
            }
        }
        taking
    }

    /// The account a create is routed to: the client's explicit picker choice, else the
    /// selected account, else the first account, among those that can take a new event
    /// ([`Self::accounts_taking_new_events`]). A choice that has since lost its last writable
    /// calendar still lands somewhere writable rather than failing. `None` (the create is a
    /// no-op) when no account can take one.
    async fn create_account(&self, chosen: Option<String>) -> Option<AccountId> {
        let taking = self.accounts_taking_new_events().await;
        let selected = self
            .scope
            .lock()
            .expect("scope mutex poisoned")
            .account()
            .cloned();
        let preferred = chosen
            .and_then(|chosen| taking.iter().find(|a| a.as_str() == chosen).cloned())
            .or_else(|| selected.filter(|selected| taking.contains(selected)));
        preferred.or_else(|| taking.into_iter().next())
    }
}

/// The keys of the calendars among `calendars` that may not be written to: a share granted
/// read-only, a subscribed feed. [`App::account_can_write`] answers for the provider; a calendar
/// narrows that for itself.
pub(crate) fn read_only_calendars(calendars: &[engine_api::Calendar]) -> HashSet<String> {
    calendars
        .iter()
        .filter(|calendar| !calendar.access.may_write)
        .map(|calendar| calendar.id.key().as_str().to_owned())
        .collect()
}

/// Whether every calendar `event` is on is one of `read_only`.
pub(crate) fn on_read_only_calendars(event: &Event, read_only: &HashSet<String>) -> bool {
    let mut on = event.calendars.iter().peekable();
    on.peek().is_some() && on.all(|id| read_only.contains(id.key().as_str()))
}

/// Where a meeting may be organised, and as whom: the create and the roster edit above both ask.
#[path = "calendar_meeting.rs"]
mod meeting;

/// Deleting an event or one occurrence of it.
#[path = "calendar_delete.rs"]
mod delete;
