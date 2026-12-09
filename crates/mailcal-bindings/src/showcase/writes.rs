//! How the showcase diary applies a create, an edit and a delete to its in-memory events. The
//! showcase sends no mail and no invitations: a roster change only changes the roster.

use engine_core::{
    calendar::{Event, Location, Participant, ParticipantRole},
    ids::EventId,
    membership::Memberships,
    time::Duration,
};
use engine_provider::{
    EventDraft, EventPatch, Invitee, InviteeRole, ProviderError, ProviderResult, TextEdit,
};

/// A participant as the engine models an invitee; `owner` makes it the organiser.
fn participant(
    address: &str,
    name: Option<&str>,
    role: ParticipantRole,
    kind: Option<engine_core::calendar::ParticipantKind>,
) -> Participant {
    let mut participant = Participant::attendee(address);
    participant.name = name.map(str::to_owned);
    participant.kind = kind;
    participant.roles.clear();
    participant.roles.insert(role);
    participant
}

fn invitee_participant(invitee: &Invitee) -> Participant {
    let role = match invitee.role() {
        InviteeRole::Required => ParticipantRole::Attendee,
        InviteeRole::Optional => ParticipantRole::Optional,
    };
    participant(
        invitee.identity().address().as_str(),
        invitee.identity().name(),
        role,
        invitee.kind().cloned(),
    )
}

/// The event a create stores. Repeating events are refused: the diary has no recurrence engine.
pub(crate) fn event_from(draft: &EventDraft, id: EventId) -> ProviderResult<Event> {
    if draft.recurrence.is_some() {
        return Err(ProviderError::invalid_state(
            "the showcase diary does not repeat events",
        ));
    }
    let duration = draft
        .start
        .duration_until(&draft.end)
        .map_err(|_| ProviderError::invalid_state("the event ends before it starts"))?;
    let mut event = Event::new(
        id,
        draft.uid.clone(),
        Memberships::of_one(draft.calendar.clone()),
        draft.start.clone(),
    );
    event.title.clone_from(&draft.summary);
    event.duration = duration;
    event.description.clone_from(&draft.description);
    event.locations = draft.location.iter().map(Location::named).collect();
    if let Some(meeting) = &draft.meeting {
        let organiser = meeting.organiser();
        event.participants.push(participant(
            organiser.address().as_str(),
            organiser.name(),
            ParticipantRole::Owner,
            None,
        ));
        event
            .participants
            .extend(meeting.invitees().iter().map(invitee_participant));
    }
    event.updated = Some(draft.stamp);
    Ok(event)
}

/// Applies a series edit to `event`. The end is kept as a duration, so an edit of either end
/// moves the other only when it must.
pub(crate) fn apply_patch(event: &mut Event, patch: &EventPatch) -> ProviderResult<()> {
    if patch.recurrence_edit().is_some() {
        return Err(ProviderError::invalid_state(
            "the showcase diary does not repeat events",
        ));
    }
    let old_end_matters = patch.end_edit().is_some();
    if let Some(title) = patch.summary_edit() {
        title.clone_into(&mut event.title);
    }
    match patch.description_edit() {
        Some(TextEdit::Set(text)) => event.description = Some(text.clone()),
        Some(TextEdit::Clear) => event.description = None,
        None => {}
    }
    match patch.location_edit() {
        Some(TextEdit::Set(text)) => event.locations = vec![Location::named(text)],
        Some(TextEdit::Clear) => event.locations.clear(),
        None => {}
    }
    let duration: Option<Duration> = if old_end_matters {
        let start = patch.start_edit().unwrap_or(&event.start);
        let end = patch.end_edit().expect("checked above");
        Some(
            start
                .duration_until(end)
                .map_err(|_| ProviderError::invalid_state("the event ends before it starts"))?,
        )
    } else {
        None
    };
    if let Some(start) = patch.start_edit() {
        event.start = start.clone();
    }
    if let Some(duration) = duration {
        event.duration = duration;
    }
    if let Some(changes) = patch.invitee_edit() {
        event.participants.retain(|existing| {
            !changes.removals().iter().any(|gone| {
                existing.email.as_deref().is_some_and(|email| {
                    engine_core::scheduling::addresses_match(email, gone.as_str())
                })
            })
        });
        for invitee in changes.upserts() {
            let incoming = invitee_participant(invitee);
            let address = invitee.identity().address().as_str();
            match event.participants.iter_mut().find(|existing| {
                existing
                    .email
                    .as_deref()
                    .is_some_and(|email| engine_core::scheduling::addresses_match(email, address))
            }) {
                Some(existing) => {
                    existing.name = incoming.name;
                    existing.roles = incoming.roles;
                }
                None => event.participants.push(incoming),
            }
        }
    }
    event.sequence += 1;
    event.updated = Some(patch.stamp());
    Ok(())
}
