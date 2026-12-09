//! What the scheduling assistant is sent, nested behind one `Intent::Scheduling` variant as the
//! other families are. Every intent returns at once: what reaches the network runs off the
//! caller's thread, and the snapshot says what runs.

use mailcal_app::scheduling::{
    SchedulingIntent as AppIntent, SchedulingKind, SchedulingPerson, SchedulingRole, SchedulingSpan,
};

use crate::{MeetingInvitee, MeetingInviteeKind, MeetingInviteeRole};

/// What the scheduling assistant is asked.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum SchedulingIntent {
    /// An event editor opened. Replaces a session still open; nothing is asked until the first
    /// `Update`.
    Open {
        /// The account of the editor's calendar (`CalendarRow::account`).
        account: String,
        /// The calendar's row key (`CalendarRow::id`).
        calendar: String,
        /// The editor's IANA zone.
        zone: String,
    },
    /// The editor's time or people changed. Sent as they change: the core waits until they stop
    /// before it asks.
    Update {
        /// The start: a wall clock in the zone (`2026-07-01T10:00:00`), or the first day
        /// (`2026-07-01`) for an all-day event.
        start: String,
        /// The end, same terms; the end day of an all-day event is exclusive.
        end: String,
        /// Whether the event lasts whole days.
        all_day: bool,
        /// Everyone invited: people and rooms, in the editor's order.
        people: Vec<MeetingInvitee>,
    },
    /// The timeline shows these days, which are asked about too.
    ShowDays {
        /// The first day, `YYYY-MM-DD`.
        first: String,
        /// How many days, at most a month.
        count: u32,
    },
    /// The rooms the account can book are wanted: read once per session, then pulled with
    /// `scheduling_rooms`.
    ListRooms,
    /// The editor closed: everything held is dropped.
    Close,
}

impl From<SchedulingIntent> for AppIntent {
    fn from(intent: SchedulingIntent) -> Self {
        match intent {
            SchedulingIntent::Open {
                account,
                calendar,
                zone,
            } => Self::Open {
                account,
                calendar,
                zone,
            },
            SchedulingIntent::Update {
                start,
                end,
                all_day,
                people,
            } => Self::Update {
                span: SchedulingSpan {
                    start,
                    end,
                    all_day,
                },
                people: people.into_iter().map(person).collect(),
            },
            SchedulingIntent::ShowDays { first, count } => Self::ShowDays { first, count },
            SchedulingIntent::ListRooms => Self::ListRooms,
            SchedulingIntent::Close => Self::Close,
        }
    }
}

fn person(invitee: MeetingInvitee) -> SchedulingPerson {
    SchedulingPerson {
        address: invitee.email,
        name: invitee.name,
        role: match invitee.role {
            MeetingInviteeRole::Required => SchedulingRole::Required,
            MeetingInviteeRole::Optional => SchedulingRole::Optional,
        },
        kind: match invitee.kind {
            Some(MeetingInviteeKind::Room) => SchedulingKind::Room,
            Some(MeetingInviteeKind::Person) | None => SchedulingKind::Person,
        },
    }
}
