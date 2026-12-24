use std::collections::BTreeSet;

use engine_core::{
    calendar::{Participant, ParticipantRole, ParticipationStatus},
    ids::{CalendarId, EventId, Uid},
    membership::Memberships,
    time::{CalendarDateTime, LocalDateTime},
};

use super::*;

fn event_with(participants: Vec<Participant>) -> Event {
    let mut event = Event::new(
        EventId::try_from("/cal/e.ics").unwrap(),
        Uid::new("meeting-1@test.local").unwrap(),
        Memberships::of_one(CalendarId::try_from("/cal/").unwrap()),
        CalendarDateTime::utc(LocalDateTime::new(2026, 7, 30, 14, 30, 0).unwrap()),
    );
    event.participants = participants;
    event
}

fn attendee(email: &str, status: ParticipationStatus) -> Participant {
    let mut participant = Participant::attendee(email);
    participant.participation_status = status;
    participant
}

fn organizer(name: &str, email: &str) -> Participant {
    let mut participant = Participant::attendee(email);
    participant.name = Some(name.to_owned());
    participant.roles = BTreeSet::from([ParticipantRole::Owner]);
    participant
}

// --- the two-condition RSVP gate ------------------------------------------------------

#[test]
fn the_rsvp_gate_is_a_table_and_both_conditions_are_load_bearing() {
    // Every case that matters, stated once. `PUBLISH` is the row this table exists for: it is
    // rejected *even when we are listed as an attendee*, because no organiser is awaiting a
    // reply (RFC 5546 §1.4), which is why attendee-matching alone cannot be the rule.
    let cases: &[(ScheduleMethod, bool, Option<InvitationKind>, &str)] = &[
        (
            ScheduleMethod::Request,
            true,
            Some(InvitationKind::Rsvp),
            "a request addressed to us is the whole point",
        ),
        (
            ScheduleMethod::Request,
            false,
            Some(InvitationKind::Informational),
            "somebody else's meeting: show it, offer no reply",
        ),
        (
            ScheduleMethod::Publish,
            true,
            None,
            "a PUBLISH listing us is still informational: no card, the .ics keeps its chip",
        ),
        (
            ScheduleMethod::Publish,
            false,
            None,
            "a published .ics newsletter is not an invitation",
        ),
        (
            ScheduleMethod::Cancel,
            true,
            Some(InvitationKind::Cancelled),
            "our meeting was cancelled: say so, and offer to clear the hold",
        ),
        (
            ScheduleMethod::Cancel,
            false,
            Some(InvitationKind::Informational),
            "a cancellation for a meeting that was never ours",
        ),
        (
            ScheduleMethod::Reply,
            true,
            None,
            "an attendee answering us needs its own UI, not an invitation card",
        ),
        (
            ScheduleMethod::Counter,
            true,
            None,
            "propose-new-time is not in v1 (a known gap)",
        ),
        (ScheduleMethod::Add, true, None, "ADD needs its own UI"),
        (
            ScheduleMethod::Refresh,
            true,
            None,
            "REFRESH is a request for data, not something to show",
        ),
        (
            ScheduleMethod::DeclineCounter,
            true,
            None,
            "DECLINECOUNTER needs its own UI",
        ),
        (
            ScheduleMethod::Other("x-vendor".to_owned()),
            true,
            None,
            "an unknown method must not be guessed at",
        ),
    ];

    for (method, mine, expected, why) in cases {
        assert_eq!(
            classify(method, *mine),
            *expected,
            "METHOD={method:?} attendee={mine}: {why}"
        );
    }
}

// --- alias matching (D5) --------------------------------------------------------------

#[test]
fn an_attendee_matching_an_alias_is_me_and_the_matched_address_comes_back() {
    // The reported case: primary is alice@, the invitation names info@. Returning the *matched*
    // address is load-bearing: the CalDAV RSVP primitive patches the PARTSTAT of a named
    // ATTENDEE line, so handing it the primary would find no line and the RSVP would fail (D4).
    let event = event_with(vec![
        organizer("Boss", "boss@test.local"),
        attendee("info@example.com", ParticipationStatus::NeedsAction),
    ]);
    let addresses = vec![
        "alice@example.com".to_owned(),
        "info@example.com".to_owned(),
    ];
    assert_eq!(
        matched_attendee(&event, &addresses).as_deref(),
        Some("info@example.com")
    );
}

#[test]
fn matching_ignores_case_and_the_mailto_scheme() {
    // iCalendar writes `mailto:` inconsistently and cases domains freely. A missed match here
    // silently means "you are not invited to this", which hides the RSVP the user is waiting for.
    let event = event_with(vec![attendee(
        "mailto:Info@Test.LOCAL",
        ParticipationStatus::NeedsAction,
    )]);
    assert!(matched_attendee(&event, &["info@test.local".to_owned()]).is_some());
}

#[test]
fn an_attendee_who_is_not_us_does_not_match() {
    let event = event_with(vec![attendee(
        "someone@test.local",
        ParticipationStatus::NeedsAction,
    )]);
    assert!(matched_attendee(&event, &["me@test.local".to_owned()]).is_none());
    // A near-miss on the local part must not match either.
    let similar = event_with(vec![attendee(
        "me2@test.local",
        ParticipationStatus::Accepted,
    )]);
    assert!(matched_attendee(&similar, &["me@test.local".to_owned()]).is_none());
}
