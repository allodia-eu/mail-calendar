//! What a client pulls: the grid, and the rooms the account can book.

use engine_api::{Provider, RoomCoverage, RoomList};
use mailcal_viewmodel::scheduling::{self, Chosen, Input, SchedulingGrid};

use crate::App;

/// One room an account can book.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomEntry {
    /// The address asked about and invited.
    pub address: String,
    /// The name the server gives it.
    pub name: Option<String>,
    /// How many people it holds, where the server says.
    pub capacity: Option<u32>,
}

/// How much of the directory a listing holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomsCoverage {
    /// Every room the server has.
    Complete,
    /// Only the rooms the account can see; a room missing from it may still exist, and its
    /// address may still be typed.
    VisibleOnly,
    /// The server lists no rooms; a room can still be invited by its address.
    NotListed,
}

/// Where the room listing stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomsState {
    /// Not asked for yet.
    NotAsked,
    /// Being read.
    Loading,
    /// Listed: see the rooms and the coverage.
    Listed,
    /// The account lists no rooms.
    NotOffered,
    /// The read failed; asking again tries again.
    Failed,
}

/// The rooms of the session's account, kept for the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomListing {
    /// Where the listing stands.
    pub state: RoomsState,
    /// The rooms, once listed.
    pub rooms: Vec<RoomEntry>,
    /// How complete they are, once listed.
    pub coverage: RoomsCoverage,
}

/// The slot a session keeps its room listing in.
#[derive(Debug, Clone)]
pub(super) enum RoomsSlot {
    NotAsked,
    /// Asked for, not yet started.
    Wanted,
    Loading,
    Listed(Vec<RoomEntry>, RoomsCoverage),
    NotOffered,
    Failed,
}

impl RoomsSlot {
    /// Whether a listing should be asked for: none was, or the last failed.
    pub(super) fn wants(&self) -> bool {
        matches!(self, Self::NotAsked | Self::Failed)
    }

    /// The slot after the account answered `list`.
    pub(super) fn listed(list: &RoomList) -> Self {
        let rooms = list
            .rooms
            .iter()
            .map(|room| RoomEntry {
                address: room.address.as_str().to_owned(),
                name: room.name.clone(),
                capacity: room.capacity,
            })
            .collect();
        let coverage = match list.coverage {
            RoomCoverage::Complete => RoomsCoverage::Complete,
            RoomCoverage::NotListed => RoomsCoverage::NotListed,
            _ => RoomsCoverage::VisibleOnly,
        };
        Self::Listed(rooms, coverage)
    }
}

impl<P: Provider> App<P> {
    /// The assistant as the open editor shows it, or `None` while no session is open or the
    /// editor has not yet said what time it holds. Read from memory, so a UI thread may ask
    /// it; pulled after [`Surface::Scheduling`](crate::Surface::Scheduling).
    #[must_use]
    pub fn scheduling_grid(&self) -> Option<SchedulingGrid> {
        let now = crate::helpers::now_utc().ok()?;
        let state = self.scheduling_state();
        let session = state.session.as_ref()?;
        let span = session.span?;
        let (first_day, day_count) = session.shown.unwrap_or_else(|| {
            let first = match span {
                Chosen::Timed { start, .. } => {
                    engine_api::CalendarDate::new(start.year(), start.month(), start.day())
                }
                Chosen::AllDay { first, .. } => Ok(first),
            };
            (
                first.expect("a date taken from a wall clock"),
                super::SHOWN_DAYS_DEFAULT,
            )
        });
        let people = session.everybody(|address| self.resolved_photo(address));
        Some(scheduling::project(&Input {
            zone: &session.zone,
            offer: session.offer,
            chosen: span,
            first_day,
            day_count,
            now,
            original: session.original,
            people: &people,
        }))
    }

    /// The rooms of the session's account: read once per session after
    /// [`SchedulingIntent::ListRooms`](super::SchedulingIntent::ListRooms), kept until the editor
    /// closes. Read from memory.
    #[must_use]
    pub fn scheduling_rooms(&self) -> RoomListing {
        let state = self.scheduling_state();
        let slot = state.session.as_ref().map(|session| &session.rooms);
        let none = |state| RoomListing {
            state,
            rooms: Vec::new(),
            coverage: RoomsCoverage::Complete,
        };
        match slot {
            None | Some(RoomsSlot::NotAsked) => none(RoomsState::NotAsked),
            Some(RoomsSlot::Wanted | RoomsSlot::Loading) => none(RoomsState::Loading),
            Some(RoomsSlot::NotOffered) => none(RoomsState::NotOffered),
            Some(RoomsSlot::Failed) => none(RoomsState::Failed),
            Some(RoomsSlot::Listed(rooms, coverage)) => RoomListing {
                state: RoomsState::Listed,
                rooms: rooms.clone(),
                coverage: *coverage,
            },
        }
    }
}
