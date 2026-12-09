//! What the scheduling assistant is told: the editor it sits beside, and what that editor holds.

/// Whether somebody on the meeting is needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchedulingRole {
    /// Needed: a time is suggested only where they are free.
    Required,
    /// Welcome: they rank a time, and never rule one out.
    Optional,
}

/// Whether an invitee is a person or a room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchedulingKind {
    /// A person.
    Person,
    /// A room, asked about like a person and invited as one.
    Room,
}

/// One person or room on the meeting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchedulingPerson {
    /// The calendar address.
    pub address: String,
    /// The name the editor shows for them, when it has one.
    pub name: Option<String>,
    /// Required or optional; a room is asked as required.
    pub role: SchedulingRole,
    /// A person or a room.
    pub kind: SchedulingKind,
}

/// The time the editor holds for the meeting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchedulingSpan {
    /// The start: a wall clock in the session's zone (`2026-07-01T10:00:00`), or the first day
    /// (`2026-07-01`) for an all-day event.
    pub start: String,
    /// The end, same terms; the end day of an all-day event is exclusive.
    pub end: String,
    /// Whether the event lasts whole days.
    pub all_day: bool,
}

/// What the scheduling assistant is asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchedulingIntent {
    /// An event editor opened: busy times are asked of `account`, for the editor's calendar, in
    /// `zone` (an IANA zone). Replaces any session still open. Nothing is asked until the first
    /// [`Self::Update`].
    Open {
        /// The account of the editor's calendar.
        account: String,
        /// The calendar's row key.
        calendar: String,
        /// The editor's zone.
        zone: String,
        /// The time an existing meeting had when the editor opened, so that its own busy period
        /// is drawn as the meeting itself and is no clash; `None` for a new event.
        original: Option<SchedulingSpan>,
    },
    /// The editor's time or people changed. Asked about once the changes stop for
    /// [`DEBOUNCE`](super::DEBOUNCE).
    Update {
        /// The time the editor holds.
        span: SchedulingSpan,
        /// Everyone invited, in the editor's order.
        people: Vec<SchedulingPerson>,
    },
    /// The client's timeline shows these days, which are asked about too.
    ShowDays {
        /// The first day, `YYYY-MM-DD`.
        first: String,
        /// How many days, at most a month.
        count: u32,
    },
    /// The rooms the account can book are wanted (see [`App::scheduling_rooms`]); read once per
    /// session.
    ///
    /// [`App::scheduling_rooms`]: crate::App::scheduling_rooms
    ListRooms,
    /// The editor closed: everything held is dropped.
    Close,
}
