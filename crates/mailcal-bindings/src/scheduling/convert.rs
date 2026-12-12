//! The scheduling assistant's view-model as records.

use mailcal_app::scheduling::{RoomListing, RoomsCoverage, RoomsState};
use mailcal_viewmodel::scheduling as vm;

use super::records::{
    SchedulingBlock, SchedulingBlockKind, SchedulingChosen, SchedulingGroup, SchedulingNotOffered,
    SchedulingRoom, SchedulingRooms, SchedulingRoomsCoverage, SchedulingRoomsState, SchedulingRow,
    SchedulingRowState, SchedulingSnapshot, SchedulingSuggestion, SchedulingUnknownReason,
};
use crate::{ControlState, GridDay};

pub(super) fn snapshot(grid: vm::SchedulingGrid) -> SchedulingSnapshot {
    SchedulingSnapshot {
        not_offered: match grid.offer {
            vm::Offer::Offered => None,
            vm::Offer::NotOffered(why) => Some(not_offered(why)),
        },
        days: grid
            .days
            .into_iter()
            .map(|day| GridDay {
                date: day.date,
                week: day.week,
            })
            .collect(),
        rows: grid.rows.into_iter().map(row).collect(),
        chosen: SchedulingChosen {
            start_day: grid.chosen.start_day,
            start_minutes: grid.chosen.start_minutes,
            end_day: grid.chosen.end_day,
            end_minutes: grid.chosen.end_minutes,
        },
        opens_at_minutes: grid.opens_at_minutes,
        everyone_free: grid.everyone_free,
        suggestions: grid
            .suggestions
            .into_iter()
            .map(|suggestion| SchedulingSuggestion {
                start: suggestion.start,
                end: suggestion.end,
                day: suggestion.day,
                start_minutes: suggestion.start_minutes,
                end_minutes: suggestion.end_minutes,
                optional_busy: suggestion.optional_busy,
                not_checked: suggestion.not_checked,
            })
            .collect(),
        no_time_found: grid.no_time_found,
        timezone: grid.timezone,
    }
}

fn not_offered(why: vm::NotOffered) -> SchedulingNotOffered {
    match why {
        vm::NotOffered::ServerCannot => SchedulingNotOffered::ServerCannot,
        vm::NotOffered::AccountCannot => SchedulingNotOffered::AccountCannot,
    }
}

fn row(row: vm::Row) -> SchedulingRow {
    SchedulingRow {
        address: row.address,
        name: row.name,
        avatar: row.avatar.into(),
        group: match row.group {
            vm::RowGroup::Organiser => SchedulingGroup::Organiser,
            vm::RowGroup::Required => SchedulingGroup::Required,
            vm::RowGroup::Optional => SchedulingGroup::Optional,
            vm::RowGroup::Rooms => SchedulingGroup::Rooms,
        },
        state: match row.state {
            vm::RowState::Loading => SchedulingRowState::Loading {
                control: ControlState {
                    enabled: false,
                    running: true,
                },
            },
            vm::RowState::Answered { blocks } => SchedulingRowState::Answered {
                blocks: blocks
                    .into_iter()
                    .map(|block| SchedulingBlock {
                        day: block.day,
                        start_minutes: block.start_minutes,
                        end_minutes: block.end_minutes,
                        kind: block_kind(block.kind),
                    })
                    .collect(),
            },
            vm::RowState::Unknown { reason } => SchedulingRowState::Unknown {
                reason: match reason {
                    vm::UnknownReason::NotFound => SchedulingUnknownReason::NotFound,
                    vm::UnknownReason::NotPermitted => SchedulingUnknownReason::NotPermitted,
                    vm::UnknownReason::RangeTooLarge => SchedulingUnknownReason::RangeTooLarge,
                    vm::UnknownReason::NotAnswered => SchedulingUnknownReason::NotAnswered,
                },
            },
        },
    }
}

fn block_kind(kind: vm::BlockKind) -> SchedulingBlockKind {
    match kind {
        vm::BlockKind::Busy => SchedulingBlockKind::Busy,
        vm::BlockKind::Tentative => SchedulingBlockKind::Tentative,
        vm::BlockKind::OutOfOffice => SchedulingBlockKind::OutOfOffice,
        vm::BlockKind::WorkingElsewhere => SchedulingBlockKind::WorkingElsewhere,
        vm::BlockKind::Unavailable => SchedulingBlockKind::Unavailable,
        vm::BlockKind::ThisMeeting => SchedulingBlockKind::ThisMeeting,
        vm::BlockKind::NoInformation => SchedulingBlockKind::NoInformation,
    }
}

pub(super) fn rooms(listing: RoomListing) -> SchedulingRooms {
    SchedulingRooms {
        state: match listing.state {
            RoomsState::NotAsked => SchedulingRoomsState::NotAsked,
            RoomsState::Loading => SchedulingRoomsState::Loading,
            RoomsState::Listed => SchedulingRoomsState::Listed,
            RoomsState::NotOffered => SchedulingRoomsState::NotOffered,
            RoomsState::Failed => SchedulingRoomsState::Failed,
        },
        rooms: listing
            .rooms
            .into_iter()
            .map(|room| SchedulingRoom {
                address: room.address,
                name: room.name,
                capacity: room.capacity,
            })
            .collect(),
        coverage: match listing.coverage {
            RoomsCoverage::Complete => SchedulingRoomsCoverage::Complete,
            RoomsCoverage::VisibleOnly => SchedulingRoomsCoverage::VisibleOnly,
            RoomsCoverage::NotListed => SchedulingRoomsCoverage::NotListed,
        },
    }
}
