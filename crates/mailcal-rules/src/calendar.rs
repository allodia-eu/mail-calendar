//! The calendar view-models: the agenda list, and the grid a day/week/month view renders.
//!
//! Two shapes over the same data, because they answer different questions. The
//! [`agenda`] is "what is next": a flat, chronological list. The [`grid`] is "what does
//! my week look like": a geometry: which day column, which minutes within it, and, when
//! meetings collide, which lane of which split.
//!
//! The grid's layout is solved **here**, in Rust, and emitted **unit-free**; day
//! indices, minutes, and column fractions, never pixels. Each client multiplies by its
//! own hour height. That split is not tidiness: the moment a drag moves one event into
//! another's slot, the *other* event's column count changes, so whatever re-packs the
//! neighbours has to be whatever holds the pending edit. Solving layout client-side would
//! mean reimplementing the packer in every client, and three greedy packers disagree on
//! the interesting cases almost immediately, invisibly, until someone compares two
//! screens.

pub mod agenda;
pub mod days;
pub mod focus;
pub mod grid;
pub mod meeting;
pub mod month;
pub mod packing;
pub mod pane;

// The agenda is what this module started as; keep its types reachable at the original
// path so every existing caller (and the FFI) still resolves.
pub use agenda::{AccountEvent, CalendarSnapshot, EventRow, build};

use crate::color::CalendarColor;

/// One calendar a user can see, colour, and toggle: the row a calendar manager lists and
/// the grid colours its blocks from.
// Four independent facts about one calendar: drawn or not, writable, able to host a meeting, and
// the default. Writable does not imply a server that sends invitations, so no enum names their
// combinations.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct CalendarRow {
    /// The owning account's id.
    pub account: String,
    /// The owning account's address: what a calendar list is grouped under, since the id is not
    /// something a person should read.
    pub account_address: String,
    /// The calendar's provider key, unique within its account.
    pub id: String,
    /// The display name.
    pub name: String,
    /// The resolved colour, for both themes.
    pub color: CalendarColor,
    /// Whether its events are currently drawn.
    pub visible: bool,
    /// Whether this account's calendar provider supports writes. A client hides edit affordances
    /// on a calendar that cannot be written.
    pub can_write: bool,
    /// Whether a meeting may be organised here: the calendar can be written **and** its server
    /// sends the invitations a meeting write implies. A client offers invitees only then.
    pub can_invite: bool,
    /// Whether the calendar's account can be asked when other people are busy, which the
    /// scheduling assistant needs. Independent of `can_invite`: the answer is about the account's
    /// server, not about whether this calendar may take a meeting.
    #[cfg_attr(feature = "uniffi", uniffi(default = false))]
    pub can_check_availability: bool,
    /// Whether the calendar's account can list the rooms it can book.
    #[cfg_attr(feature = "uniffi", uniffi(default = false))]
    pub can_list_rooms: bool,
    /// The video meetings the editor may put on an event here, in order: the services the
    /// calendar's own server makes, then Jitsi once a Jitsi server is set; empty for a calendar
    /// that cannot be written, which draws no Video meeting row (`docs/conferencing.md`, rule 9).
    #[cfg_attr(feature = "uniffi", uniffi(default = []))]
    pub meeting_choices: Vec<MeetingOption>,
    /// The `MeetingOption::id` a new event here takes once it has an invitee, unless the person
    /// chose for themselves: its account's default, while this calendar offers it
    /// (`docs/conferencing.md`, rule 10).
    #[cfg_attr(feature = "uniffi", uniffi(default = None))]
    pub default_meeting: Option<String>,
    /// Whether a new event lands here unless the user picks another calendar.
    ///
    /// The **effective** default, already resolved against what exists: the user's stored choice
    /// while it is still present and still writable, otherwise the first writable calendar.
    /// Exactly one row carries it whenever any calendar can be written to, and none when none
    /// can: so a client reads it rather than keeping a fallback rule of its own.
    pub is_default: bool,
}

/// One video meeting a calendar's editor offers.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct MeetingOption {
    /// What a write sends back to choose it (`MeetingChange::Set`'s `choice`).
    pub id: String,
    /// The service's name, a brand name the same in every language.
    pub name: String,
    /// The address of the account that makes it, for a meeting made through an account the
    /// person connected, which a client shows beside the name (`event_meeting_through`); `None`
    /// for the calendar's own server's and for Jitsi.
    #[cfg_attr(feature = "uniffi", uniffi(default = None))]
    pub through: Option<String>,
}

/// One account's default video meeting, as Settings → Videoconferencing lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeetingDefault {
    /// The account whose calendars the default is for.
    pub account: String,
    /// What a person reads the account by.
    pub account_address: String,
    /// Every meeting a calendar of the account offers, in the calendars' order.
    pub choices: Vec<MeetingOption>,
    /// The `id` of the chosen one, while a calendar of the account still offers it.
    pub chosen: Option<String>,
}

/// Settings → Videoconferencing, past the accounts that make meetings (those are the accounts
/// snapshot's): the person's Jitsi server and each account's default video meeting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoconferencingPage {
    /// The Jitsi server as stored, or `None` until the person sets one.
    pub jitsi_server: Option<String>,
    /// The text the core last refused to store as the Jitsi server, exactly as it was sent, until
    /// the next text is sent. The field says so while it still holds that text.
    pub jitsi_refused: Option<String>,
    /// Every account whose calendars offer a video meeting, with the one its new events take.
    pub defaults: Vec<MeetingDefault>,
    /// The accounts connected at a meeting service for video meetings alone, in the order they
    /// were connected.
    pub service_accounts: Vec<ServiceAccount>,
}

/// An account at a meeting service, connected for video meetings alone (a Zoom account).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceAccount {
    /// The account, as a disconnect names it.
    pub account: String,
    /// The address the service names its user by.
    pub address: String,
    /// The service's name, a brand name the same in every language.
    pub service: String,
}
