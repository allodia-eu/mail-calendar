//! The scheduling assistant as the core decides it (`docs/scheduling-assistant.md`): the day
//! strip, a row for each person and room with what is known of their busy times, the span the
//! meeting occupies, whether everyone is free, and the times that suit. Unit-free, like the
//! calendar grid: a block is a day column and wall-clock minutes. A client draws this and words
//! every kind from the catalog; it keeps no rule of its own about any of it.

use crate::{Avatar, ControlState, GridDay};

/// Which group of the grid a row sits in, in drawing order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SchedulingGroup {
    /// The person organising: the account's own address.
    Organiser,
    /// A required invitee.
    Required,
    /// An optional invitee.
    Optional,
    /// A room.
    Rooms,
}

/// What a block says about its time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SchedulingBlockKind {
    /// Busy.
    Busy,
    /// Busy, but tentatively.
    Tentative,
    /// Out of office.
    OutOfOffice,
    /// Working, but not at the usual place.
    WorkingElsewhere,
    /// Not bookable.
    Unavailable,
    /// The meeting being edited, held by the server as a busy period of exactly its own span.
    /// Drawn, and not a clash.
    ThisMeeting,
    /// Nothing is known about this time; drawn hatched, never as free.
    NoInformation,
}

/// Why a server gave no busy times for somebody. The client words it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SchedulingUnknownReason {
    /// Not a person this server knows.
    NotFound,
    /// Not shared with this account.
    NotPermitted,
    /// The range is wider than the server answers for.
    RangeTooLarge,
    /// The server gave no answer for them.
    NotAnswered,
}

/// Why the account cannot show busy times at all. The client words it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SchedulingNotOffered {
    /// The server offers no way to ask.
    ServerCannot,
    /// The account was found unable to answer, as a personal Microsoft account is.
    AccountCannot,
}

/// One block of a row: a stretch of one day's column.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SchedulingBlock {
    /// Which day column, an index into [`SchedulingSnapshot::days`].
    pub day: u32,
    /// Wall-clock minutes from midnight where it starts, `0..1440`.
    pub start_minutes: u32,
    /// Wall-clock minutes where it ends, `1..=1440`, after the start.
    pub end_minutes: u32,
    /// What it says.
    pub kind: SchedulingBlockKind,
}

/// What a row says.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum SchedulingRowState {
    /// The answer is being asked for: drawn with the platform's running look once it has run
    /// longer than `held_look_after_ms()`.
    Loading {
        /// Running, never enabled.
        control: ControlState,
    },
    /// The server answered: the blocks across the shown days. Time with no block is free.
    Answered {
        /// By day, then time.
        blocks: Vec<SchedulingBlock>,
    },
    /// The server gave no busy times: nothing is drawn, and the person is not free.
    Unknown {
        /// Why.
        reason: SchedulingUnknownReason,
    },
}

/// One person or room.
#[derive(uniffi::Record)]
pub struct SchedulingRow {
    /// The calendar address.
    pub address: String,
    /// The name to show, where one is known; otherwise the client shows the address.
    pub name: Option<String>,
    /// The avatar.
    pub avatar: Avatar,
    /// The group.
    pub group: SchedulingGroup,
    /// What the row says.
    pub state: SchedulingRowState,
}

/// The span the meeting occupies. A day is an index into the days, negative or past the last
/// where the day is not shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct SchedulingChosen {
    /// The start's day column.
    pub start_day: i32,
    /// Where it starts, in minutes from midnight.
    pub start_minutes: u32,
    /// The end's day column; an end on a midnight belongs to the day before, at 1440.
    pub end_day: i32,
    /// Where it ends.
    pub end_minutes: u32,
}

/// A time that suits.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SchedulingSuggestion {
    /// The start as the editor's wall clock, `YYYY-MM-DDTHH:MM:SS`: what `EventIntent::Create`
    /// takes beside the editor's zone.
    pub start: String,
    /// The end, same terms.
    pub end: String,
    /// The start's day column; negative or past the last where the day is not shown.
    pub day: i32,
    /// Where it starts, in minutes from midnight.
    pub start_minutes: u32,
    /// Where it ends.
    pub end_minutes: u32,
    /// How many optional people are busy then.
    pub optional_busy: u32,
    /// How many people and rooms could not be checked then.
    pub not_checked: u32,
}

/// Everything the assistant draws, pulled after `Surface::Scheduling`.
#[derive(uniffi::Record)]
pub struct SchedulingSnapshot {
    /// Why busy times cannot be shown at all, or `None` when they can; then there are no rows.
    pub not_offered: Option<SchedulingNotOffered>,
    /// The day columns, left to right.
    pub days: Vec<GridDay>,
    /// The rows: organiser, required, optional, rooms.
    pub rows: Vec<SchedulingRow>,
    /// The meeting's span.
    pub chosen: SchedulingChosen,
    /// Where the timeline opens, in minutes into `chosen.start_day`: the start of the working
    /// day (08:00), or an hour before a meeting that starts earlier. A client puts it at the left
    /// edge and scrolls further only when the meeting's end would otherwise be out of view.
    pub opens_at_minutes: u32,
    /// `Some(true)` only when every required person and every room was answered over the whole
    /// span and is free; `Some(false)` as soon as one is known to be busy; `None` while any is
    /// unknown or loading, or nobody required is on the meeting.
    pub everyone_free: Option<bool>,
    /// Up to five times that suit; none for an all-day event.
    pub suggestions: Vec<SchedulingSuggestion>,
    /// Whether the search for times ran and found none; the only case a client says so.
    pub no_time_found: bool,
    /// The IANA zone everything is in.
    pub timezone: String,
}

/// Where the room listing stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SchedulingRoomsState {
    /// Not asked for yet.
    NotAsked,
    /// Being read.
    Loading,
    /// Listed.
    Listed,
    /// The account lists no rooms.
    NotOffered,
    /// The read failed; asking again tries again.
    Failed,
}

/// How much of the directory a room listing holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SchedulingRoomsCoverage {
    /// Every room the server has.
    Complete,
    /// Only the rooms the account can see.
    VisibleOnly,
    /// The server lists no rooms: they are invited by typing their address.
    NotListed,
}

/// One room an account can book.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SchedulingRoom {
    /// The address asked about and invited.
    pub address: String,
    /// The name the server gives it.
    pub name: Option<String>,
    /// How many people it holds, where the server says.
    pub capacity: Option<u32>,
}

/// The rooms of the editor's account, pulled after `Surface::Scheduling`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SchedulingRooms {
    /// Where the listing stands.
    pub state: SchedulingRoomsState,
    /// The rooms, once listed.
    pub rooms: Vec<SchedulingRoom>,
    /// How much of the directory the list is; a client words `VisibleOnly` and `NotListed`
    /// (`scheduling_rooms_visible_only`, `scheduling_rooms_not_listed`), and still takes a typed
    /// room address.
    pub coverage: SchedulingRoomsCoverage,
}
