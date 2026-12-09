use mailcal_app::scheduling::{SchedulingIntent as AppIntent, SchedulingKind, SchedulingRole};

use super::{SchedulingIntent, SchedulingRoomsState};
use crate::{MeetingInvitee, MeetingInviteeKind, MeetingInviteeRole};

fn invitee(
    email: &str,
    role: MeetingInviteeRole,
    kind: Option<MeetingInviteeKind>,
) -> MeetingInvitee {
    MeetingInvitee {
        name: None,
        email: email.to_owned(),
        role,
        kind,
    }
}

#[test]
fn an_update_carries_each_persons_role_and_whether_it_is_a_room() {
    let AppIntent::Update { span, people } = AppIntent::from(SchedulingIntent::Update {
        start: "2030-07-08T09:00:00".to_owned(),
        end: "2030-07-08T10:00:00".to_owned(),
        all_day: false,
        people: vec![
            invitee("a@test.local", MeetingInviteeRole::Required, None),
            invitee(
                "b@test.local",
                MeetingInviteeRole::Optional,
                Some(MeetingInviteeKind::Person),
            ),
            invitee(
                "r@test.local",
                MeetingInviteeRole::Required,
                Some(MeetingInviteeKind::Room),
            ),
        ],
    }) else {
        panic!("an update");
    };
    assert_eq!(span.start, "2030-07-08T09:00:00");
    assert!(!span.all_day);
    let shape: Vec<_> = people.iter().map(|p| (p.role, p.kind)).collect();
    assert_eq!(
        shape,
        [
            (SchedulingRole::Required, SchedulingKind::Person),
            (SchedulingRole::Optional, SchedulingKind::Person),
            (SchedulingRole::Required, SchedulingKind::Room),
        ]
    );
}

#[test]
fn the_other_intents_pass_their_values_through() {
    assert_eq!(
        AppIntent::from(SchedulingIntent::ShowDays {
            first: "2030-07-08".to_owned(),
            count: 7
        }),
        AppIntent::ShowDays {
            first: "2030-07-08".to_owned(),
            count: 7
        }
    );
    assert_eq!(
        AppIntent::from(SchedulingIntent::ListRooms),
        AppIntent::ListRooms
    );
    assert_eq!(AppIntent::from(SchedulingIntent::Close), AppIntent::Close);
}

#[test]
fn rooms_are_not_asked_for_until_a_session_asks() {
    let rooms = super::convert::rooms(mailcal_app::scheduling::RoomListing {
        state: mailcal_app::scheduling::RoomsState::NotAsked,
        rooms: Vec::new(),
        coverage: mailcal_app::scheduling::RoomsCoverage::Complete,
    });
    assert_eq!(rooms.state, SchedulingRoomsState::NotAsked);
    assert!(rooms.rooms.is_empty());
    assert_eq!(rooms.coverage, super::SchedulingRoomsCoverage::Complete);
}
