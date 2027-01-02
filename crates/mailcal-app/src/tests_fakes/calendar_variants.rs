//! The [`CalendarFake`] variants: the same provider with one fact about its server changed.
//!
//! Split from `calendar.rs`, which holds the provider and its default shape, when the two
//! together crossed the 500-line limit.

use std::sync::{Arc, Mutex, atomic::AtomicUsize};

use engine_api::{CalendarUserAddresses, DeleteTarget, DraftRecurrence, MeetingDraft};
use engine_core::{
    calendar::{ConferenceService, Event},
    version::RevisionTokens,
};
use engine_provider::{Capabilities, OverrideSurvival, ProviderError, ReplyDelivery, WriteGuard};

use super::{
    calendar::{CalendarFake, RecordedPatches, RecordedRsvps, SERVER_SCHEDULED_RSVP},
    free_busy::FreeBusyFake,
};

impl CalendarFake {
    /// A calendar holding `events` whose RSVP write receipt carries `delivery`; what the server
    /// reported about getting the reply to the organiser.
    ///
    /// This is the one knob that turns a stored answer into a *question for the user*, so it
    /// takes the whole verdict rather than a bool: "the server said nothing" and "the server
    /// said 5.2" must be distinguishable in a test, because conflating them is exactly the bug
    /// (`docs/invitations.md`).
    pub(crate) fn reporting_delivery(events: Vec<Event>, delivery: ReplyDelivery) -> Self {
        Self {
            reply_delivery: delivery,
            ..Self::with_events(events)
        }
    }

    /// The same, but every patch is rejected: the server said no.
    pub(crate) fn rejecting_writes(events: Vec<Event>) -> Self {
        Self {
            patch_failure: Some(|| ProviderError::invalid_state("the server rejected the patch")),
            ..Self::with_events(events)
        }
    }

    /// The same, but every patch's answer is lost after it was sent, so it may have landed.
    pub(crate) fn losing_patch_answers(events: Vec<Event>) -> Self {
        Self {
            patch_failure: Some(|| {
                ProviderError::needs_confirmation("the connection closed after the patch was sent")
            }),
            ..Self::with_events(events)
        }
    }

    /// A calendar account that cannot be reached: no network. Its capabilities are unchanged, so
    /// the app still expects a calendar from it; it simply never gets one.
    pub(crate) fn unreachable() -> Self {
        Self {
            unreachable: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)),
            ..Self::with_events(Vec::new())
        }
    }

    /// The same provider, whose server also lists events under `keys` that cannot be read for
    /// `reason`.
    pub(crate) fn with_unreadable(mut self, keys: &[&str], reason: &str) -> Self {
        self.unreadable = keys
            .iter()
            .map(|key| {
                let key = engine_api::ProviderKey::new(*key).unwrap();
                engine_api::UnreadableItem::new(key, &reason)
            })
            .collect();
        self
    }

    /// The switch that makes every read fail, as a server that stopped answering does.
    pub(crate) fn outage(&self) -> std::sync::Arc<std::sync::atomic::AtomicBool> {
        std::sync::Arc::clone(&self.unreachable)
    }

    /// A writable account whose **post-write reconcile fails**: the create/edit/delete lands,
    /// but the event delta the engine runs to confirm it comes back an error, so the write
    /// settles as `Reconciled::Failed` and the calendar status as `Failed`.
    pub(crate) fn failing_reconcile(events: Vec<Event>) -> Self {
        Self {
            reject_event_delta: true,
            ..Self::with_events(events)
        }
    }

    /// A **read-only** calendar account: it syncs calendars and events but advertises no
    /// calendar writes, so `Capabilities::calendar_write_guard()` is `None` and every row it
    /// contributes must come back `can_write: false`. This is the subscribed-feed / read-only
    /// share case a client hides its edit affordances for.
    pub(crate) fn read_only(events: Vec<Event>) -> Self {
        Self {
            caps: Capabilities::none().with_calendars(),
            ..Self::with_events(events)
        }
    }

    /// A writable calendar account whose server **discards** what the user changed about a
    /// single occurrence when the series is edited: the Graph shape, and the case a client
    /// has to warn about before it lets the edit through.
    pub(crate) fn losing_overrides(events: Vec<Event>) -> Self {
        Self {
            caps: Capabilities::none()
                .with_calendars()
                .with_calendar_writes(
                    WriteGuard::Enforced,
                    OverrideSurvival {
                        survives_time_change: false,
                        survives_rule_change: false,
                        clobbers_own_fields: false,
                    },
                )
                .with_calendar_rsvp(SERVER_SCHEDULED_RSVP),
            ..Self::with_events(events)
        }
    }

    /// A writable calendar whose server **schedules**: storing a meeting is what sends its
    /// invitations (RFC 6638 auto-schedule, JMAP, Graph, Google). The only shape on which the
    /// core lets an organiser invite anyone.
    pub(crate) fn scheduling(events: Vec<Event>) -> Self {
        let fake = Self::with_events(events);
        Self {
            caps: fake.caps.with_calendar_scheduling(),
            ..fake
        }
    }

    /// A writable calendar whose provider writes video meetings and whose server makes these
    /// services' meetings itself.
    pub(crate) fn writing_meetings(events: Vec<Event>, server_makes: &[ConferenceService]) -> Self {
        let mut fake = Self::with_events(events);
        fake.caps = fake.caps.with_conference_writes();
        for calendar in &mut fake.calendars {
            calendar.native_conferences = server_makes.to_vec();
        }
        fake
    }

    /// The same, but every write is refused: the server said no.
    pub(crate) fn refusing(mut self) -> Self {
        self.patch_failure = Some(|| ProviderError::invalid_state("the server rejected the patch"));
        self.create_failure =
            Some(|| ProviderError::invalid_state("the server rejected the event"));
        self
    }

    /// The same, but the answer to every write is lost after it was sent, so it may have landed.
    pub(crate) fn unanswering(mut self) -> Self {
        let lost = || ProviderError::needs_confirmation("the connection closed after the write");
        self.patch_failure = Some(lost);
        self.create_failure = Some(lost);
        self
    }

    /// A writable account listing these calendars, each `(id, the colour its server sends)`.
    pub(crate) fn with_server_colors(calendars: &[(&str, Option<&str>)]) -> Self {
        let ids: Vec<&str> = calendars.iter().map(|(id, _)| *id).collect();
        let mut fake = Self::with_calendars(&ids);
        for (calendar, (_, color)) in fake.calendars.iter_mut().zip(calendars) {
            calendar.color = color.map(str::to_owned);
        }
        fake
    }

    /// The same scheduling server, naming the addresses it schedules as for this user.
    pub(crate) fn scheduling_as(events: Vec<Event>, users: CalendarUserAddresses) -> Self {
        Self {
            calendar_users: users,
            ..Self::scheduling(events)
        }
    }

    /// A CalDAV-shaped server: the calendars `(id, collection tag)` and the events on them,
    /// each calendar's events under a scope of its own.
    pub(crate) fn on_dav(listed: &[(&str, &str)], events: Vec<Event>) -> Self {
        let id = |id: &str| engine_core::ids::CalendarId::try_from(id).unwrap();
        let calendars = listed
            .iter()
            .map(|(calendar, _)| engine_core::calendar::Calendar::new(id(calendar), *calendar))
            .collect();
        let tags = listed
            .iter()
            .map(|(calendar, tag)| (id(calendar), engine_core::version::CollectionTag::new(*tag)))
            .collect();
        Self {
            calendars,
            tags,
            per_calendar: true,
            ..Self::with_events(events)
        }
    }

    /// The same server, with `calendar` shared with this account read-only.
    pub(crate) fn read_only_calendar(mut self, calendar: &str) -> Self {
        for listed in self
            .calendars
            .iter_mut()
            .filter(|c| c.id.as_str() == calendar)
        {
            listed.access = engine_core::calendar::CalendarAccess::reader();
        }
        self
    }

    /// The same server, naming `calendar` its default for new events.
    pub(crate) fn server_default(mut self, calendar: &str) -> Self {
        for listed in &mut self.calendars {
            listed.is_default = listed.id.as_str() == calendar;
        }
        self
    }

    /// The calendar each event fetch named, in order.
    pub(crate) fn event_fetches(&self) -> std::sync::Arc<std::sync::Mutex<Vec<String>>> {
        std::sync::Arc::clone(&self.event_fetches)
    }

    /// A shared handle to the uid of each draft this provider was asked to create.
    pub(crate) fn creations(&self) -> Arc<Mutex<Vec<String>>> {
        Arc::clone(&self.creations)
    }

    /// A shared handle to the calendar key each create was routed into.
    pub(crate) fn create_targets(&self) -> Arc<Mutex<Vec<String>>> {
        Arc::clone(&self.create_targets)
    }

    /// A shared handle to the repeat rule each create carried.
    pub(crate) fn create_rules(&self) -> Arc<Mutex<Vec<Option<DraftRecurrence>>>> {
        Arc::clone(&self.create_rules)
    }

    /// A shared handle to the scheduling data each create carried.
    pub(crate) fn create_meetings(&self) -> Arc<Mutex<Vec<Option<MeetingDraft>>>> {
        Arc::clone(&self.create_meetings)
    }

    /// A shared handle to the video meeting each create carried.
    pub(crate) fn create_conferences(&self) -> Arc<Mutex<Vec<Option<engine_api::NewConference>>>> {
        Arc::clone(&self.create_conferences)
    }

    /// A shared handle to what each delete removed: the event, or one occurrence.
    pub(crate) fn delete_targets(&self) -> Arc<Mutex<Vec<DeleteTarget>>> {
        Arc::clone(&self.delete_targets)
    }

    /// A shared handle to the event keys this provider was asked to delete.
    pub(crate) fn deletions(&self) -> Arc<Mutex<Vec<String>>> {
        Arc::clone(&self.deletions)
    }

    /// A shared handle to the revision guard each delete carried.
    pub(crate) fn delete_guards(&self) -> Arc<Mutex<Vec<Option<RevisionTokens>>>> {
        Arc::clone(&self.delete_guards)
    }

    /// A shared handle to every edit this provider was asked to patch.
    pub(crate) fn patches(&self) -> RecordedPatches {
        Arc::clone(&self.patches)
    }

    /// A shared handle to the `(attendee, answer, comment, notify)` of each RSVP.
    pub(crate) fn rsvps(&self) -> RecordedRsvps {
        Arc::clone(&self.rsvps)
    }

    /// A shared handle to this provider's round-trip count.
    pub(crate) fn syncs(&self) -> Arc<AtomicUsize> {
        Arc::clone(&self.syncs)
    }

    /// The same fake, answering busy times and rooms as `free_busy` says.
    pub(crate) fn with_free_busy(mut self, free_busy: Arc<FreeBusyFake>) -> Self {
        self.free_busy = Some(free_busy);
        self
    }
}
