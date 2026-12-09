use mailcal_bindings::{
    ControlState, MeetingInvitee, MeetingInviteeKind, MeetingInviteeRole, SchedulingGroup,
    SchedulingRoomsCoverage, SchedulingRoomsState, SchedulingRow, SchedulingRowState,
    SchedulingUnknownReason,
};

use super::{admit, drop_address, is_listed, rooms_note, subtitle};
use crate::l10n;

fn row(
    address: &str,
    name: Option<&str>,
    group: SchedulingGroup,
    state: SchedulingRowState,
) -> SchedulingRow {
    SchedulingRow {
        address: address.to_owned(),
        name: name.map(str::to_owned),
        avatar: mailcal_bindings::Avatar {
            initials: String::new(),
            light: swatch(),
            dark: swatch(),
            image_path: None,
        },
        group,
        state,
    }
}

fn swatch() -> mailcal_bindings::Swatch {
    mailcal_bindings::Swatch {
        background: "#ffffff".to_owned(),
        text: "#000000".to_owned(),
        border: "#000000".to_owned(),
    }
}

#[test]
fn a_person_is_added_to_the_group_they_were_typed_in() {
    let mut list = Vec::new();
    admit(
        &mut list,
        "ana@test.local",
        None,
        SchedulingGroup::Required,
        "me@test.local",
        &[],
    )
    .unwrap();
    admit(
        &mut list,
        "bo@test.local",
        None,
        SchedulingGroup::Optional,
        "me@test.local",
        &[],
    )
    .unwrap();
    assert_eq!(list[0].role, MeetingInviteeRole::Required);
    assert_eq!(list[0].kind, None);
    assert_eq!(list[1].role, MeetingInviteeRole::Optional);
}

#[test]
fn a_room_is_added_as_a_room() {
    let mut list = Vec::new();
    admit(
        &mut list,
        "room.1@test.local",
        Some("Room 1".to_owned()),
        SchedulingGroup::Rooms,
        "me@test.local",
        &[],
    )
    .unwrap();
    assert_eq!(list[0].kind, Some(MeetingInviteeKind::Room));
    assert_eq!(list[0].name.as_deref(), Some("Room 1"));
}

#[test]
fn an_address_that_cannot_be_invited_says_why_and_changes_nothing() {
    let mut list: Vec<MeetingInvitee> = Vec::new();
    let again = |list: &mut Vec<MeetingInvitee>, typed: &str, others: &[String]| {
        admit(
            list,
            typed,
            None,
            SchedulingGroup::Required,
            "me@test.local",
            others,
        )
    };
    assert_eq!(
        again(&mut list, "nonsense", &[]),
        Err(l10n::event_invitee_not_an_address())
    );
    assert_eq!(
        again(&mut list, "ME@test.local", &[]),
        Err(l10n::event_invitee_organiser())
    );
    again(&mut list, "ana@test.local", &[]).unwrap();
    assert_eq!(
        again(&mut list, "ANA@test.local", &[]),
        Err(l10n::event_invitee_already_invited())
    );
    assert_eq!(
        again(
            &mut list,
            "chair@test.local",
            &["chair@test.local".to_owned()]
        ),
        Err(l10n::event_invitee_already_invited())
    );
    assert_eq!(list.len(), 1);
}

#[test]
fn a_removed_person_leaves_the_list_and_the_screen() {
    let mut list = Vec::new();
    admit(
        &mut list,
        "ana@test.local",
        None,
        SchedulingGroup::Required,
        "me@test.local",
        &[],
    )
    .unwrap();
    let ana = row(
        "ana@test.local",
        None,
        SchedulingGroup::Required,
        SchedulingRowState::Unknown {
            reason: SchedulingUnknownReason::NotFound,
        },
    );
    let me = row(
        "me@test.local",
        None,
        SchedulingGroup::Organiser,
        SchedulingRowState::Unknown {
            reason: SchedulingUnknownReason::NotFound,
        },
    );
    assert!(is_listed(&ana, &list));
    drop_address(&mut list, "ANA@test.local");
    assert_eq!(list.len(), 0);
    assert!(
        !is_listed(&ana, &list),
        "a row the core has not yet dropped is not drawn"
    );
    assert!(
        is_listed(&me, &list),
        "the organiser is not on the invitee list"
    );
}

#[test]
fn a_row_says_what_is_happening_or_why_nothing_is_known() {
    let loading = row(
        "a@test.local",
        Some("Ana"),
        SchedulingGroup::Required,
        SchedulingRowState::Loading {
            control: ControlState {
                enabled: false,
                running: true,
            },
        },
    );
    assert_eq!(
        subtitle(&loading).as_deref(),
        Some(l10n::scheduling_loading())
    );
    let unknown = row(
        "a@test.local",
        Some("Ana"),
        SchedulingGroup::Required,
        SchedulingRowState::Unknown {
            reason: SchedulingUnknownReason::NotPermitted,
        },
    );
    assert_eq!(
        subtitle(&unknown).as_deref(),
        Some(l10n::scheduling_unknown_not_permitted())
    );
    let named = row(
        "a@test.local",
        Some("Ana"),
        SchedulingGroup::Required,
        SchedulingRowState::Answered { blocks: Vec::new() },
    );
    assert_eq!(subtitle(&named).as_deref(), Some("a@test.local"));
    let bare = row(
        "a@test.local",
        None,
        SchedulingGroup::Required,
        SchedulingRowState::Answered { blocks: Vec::new() },
    );
    assert_eq!(subtitle(&bare), None);
}

#[test]
fn the_rooms_note_tells_how_complete_the_listing_is() {
    use SchedulingRoomsCoverage::{Complete, NotListed, VisibleOnly};
    use SchedulingRoomsState::{Failed, Listed, Loading, NotAsked, NotOffered};
    assert_eq!(
        rooms_note(Loading, Complete),
        Some(l10n::scheduling_rooms_loading())
    );
    assert_eq!(
        rooms_note(NotAsked, Complete),
        Some(l10n::scheduling_rooms_loading())
    );
    assert_eq!(
        rooms_note(NotOffered, Complete),
        Some(l10n::scheduling_rooms_none())
    );
    assert_eq!(
        rooms_note(Failed, Complete),
        Some(l10n::scheduling_rooms_failed())
    );
    assert_eq!(rooms_note(Listed, Complete), None);
    assert_eq!(
        rooms_note(Listed, VisibleOnly),
        Some(l10n::scheduling_rooms_visible_only())
    );
    assert_eq!(
        rooms_note(Listed, NotListed),
        Some(l10n::scheduling_rooms_not_listed())
    );
}
