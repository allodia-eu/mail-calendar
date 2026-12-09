//! The assistant drawn from a fixed snapshot: its groups, rows, words and controls.

use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;
use mailcal_bindings::{
    Avatar, ControlState, GridDay, MeetingInvitee, MeetingInviteeKind, MeetingInviteeRole,
    SchedulingBlock, SchedulingBlockKind, SchedulingChosen, SchedulingGroup, SchedulingNotOffered,
    SchedulingRow, SchedulingRowState, SchedulingSnapshot, SchedulingSuggestion,
    SchedulingUnknownReason, Swatch,
};

use super::{Assistant, Hand};
use crate::{
    l10n,
    ui::calendar::when::{When, WhenRows},
};

fn avatar() -> Avatar {
    let swatch = || Swatch {
        background: "#dddddd".to_owned(),
        text: "#222222".to_owned(),
        border: "#bbbbbb".to_owned(),
    };
    Avatar {
        initials: "A".to_owned(),
        light: swatch(),
        dark: swatch(),
        image_path: None,
    }
}

fn row(
    address: &str,
    name: &str,
    group: SchedulingGroup,
    state: SchedulingRowState,
) -> SchedulingRow {
    SchedulingRow {
        address: address.to_owned(),
        name: Some(name.to_owned()),
        avatar: avatar(),
        group,
        state,
    }
}

fn snapshot(everyone_free: Option<bool>) -> SchedulingSnapshot {
    let busy = SchedulingRowState::Answered {
        blocks: vec![SchedulingBlock {
            day: 1,
            start_minutes: 9 * 60,
            end_minutes: 10 * 60 + 30,
            kind: SchedulingBlockKind::Busy,
        }],
    };
    SchedulingSnapshot {
        not_offered: None,
        days: ["2026-12-09", "2026-12-10", "2026-12-11"]
            .into_iter()
            .map(|date| GridDay {
                date: date.to_owned(),
                week: 50,
            })
            .collect(),
        rows: vec![
            row(
                "me@test.local",
                "Me",
                SchedulingGroup::Organiser,
                busy.clone(),
            ),
            row("ana@test.local", "Ana", SchedulingGroup::Required, busy),
            row(
                "bo@test.local",
                "Bo",
                SchedulingGroup::Required,
                SchedulingRowState::Unknown {
                    reason: SchedulingUnknownReason::NotPermitted,
                },
            ),
            row(
                "room@test.local",
                "Room 1",
                SchedulingGroup::Rooms,
                SchedulingRowState::Loading {
                    control: ControlState {
                        enabled: false,
                        running: true,
                    },
                },
            ),
        ],
        chosen: SchedulingChosen {
            start_day: 1,
            start_minutes: 10 * 60,
            end_day: 1,
            end_minutes: 11 * 60,
        },
        everyone_free,
        suggestions: vec![SchedulingSuggestion {
            start: "2026-12-10T14:00:00".to_owned(),
            end: "2026-12-10T15:00:00".to_owned(),
            day: 1,
            start_minutes: 14 * 60,
            end_minutes: 15 * 60,
            optional_busy: 1,
            not_checked: 0,
        }],
        timezone: "Europe/Amsterdam".to_owned(),
    }
}

fn invitee(email: &str, kind: Option<MeetingInviteeKind>) -> MeetingInvitee {
    MeetingInvitee {
        name: None,
        email: email.to_owned(),
        role: MeetingInviteeRole::Required,
        kind,
    }
}

struct Rig {
    assistant: Rc<Assistant>,
    when: Rc<RefCell<When>>,
    invitees: Rc<RefCell<Vec<MeetingInvitee>>>,
}

fn rig() -> Rig {
    let when = Rc::new(RefCell::new(
        When::parse("2026-12-10T10:00:00", "2026-12-10T11:00:00", false).unwrap(),
    ));
    let form_rows = WhenRows::new(Rc::clone(&when), true, Rc::new(|| {}));
    let invitees = Rc::new(RefCell::new(vec![
        invitee("ana@test.local", None),
        invitee("bo@test.local", None),
        invitee("room@test.local", Some(MeetingInviteeKind::Room)),
    ]));
    let assistant = Assistant::new(Hand {
        app: None,
        form_rows,
        form_all_day: adw::SwitchRow::new(),
        invitees: Rc::clone(&invitees),
        redraw_invitees: Rc::new(|| {}),
        zone: "Europe/Amsterdam".to_owned(),
        use_24_hour: true,
        calendar: Rc::new(|| None),
        organiser: Rc::new(|| "me@test.local".to_owned()),
        others: Vec::new(),
        back: Rc::new(|| {}),
        original: None,
    });
    Rig {
        assistant,
        when,
        invitees,
    }
}

fn descendants(root: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut found = Vec::new();
    let mut child = root.first_child();
    while let Some(widget) = child {
        found.push(widget.clone());
        found.extend(descendants(&widget));
        child = widget.next_sibling();
    }
    found
}

fn labels(root: &gtk::Widget) -> Vec<String> {
    descendants(root)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Label>().ok())
        .map(|label| label.text().to_string())
        .collect()
}

fn buttons_named(root: &gtk::Widget, name: &str) -> Vec<gtk::Button> {
    descendants(root)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Button>().ok())
        .filter(|button| button.tooltip_text().as_deref() == Some(name))
        .collect()
}

fn settle() {
    let context = gtk::glib::MainContext::default();
    while context.iteration(false) {}
}

pub(crate) fn the_assistant_draws_each_person_in_their_group_with_what_is_known_of_them() {
    let rig = rig();
    let root = rig.assistant.widget().clone().upcast::<gtk::Widget>();
    rig.assistant.apply(snapshot(Some(false)));
    let said = labels(&root);
    for expected in [
        l10n::scheduling_group_organiser(),
        l10n::scheduling_group_required(),
        l10n::scheduling_group_optional(),
        l10n::scheduling_group_rooms(),
        "Ana",
        "Bo",
        "Room 1",
        l10n::scheduling_unknown_not_permitted(),
        l10n::scheduling_loading(),
        l10n::scheduling_someone_busy(),
    ] {
        assert!(
            said.iter().any(|text| text == expected),
            "{expected:?} is on screen; saw {said:?}"
        );
    }
    assert!(
        descendants(&root).iter().any(ObjectExt::is::<adw::Spinner>),
        "the row still being asked shows a spinner"
    );
    // The organiser has no remove button; the others do.
    let removes = descendants(&root)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Button>().ok())
        .filter(|button| {
            button
                .tooltip_text()
                .is_some_and(|text| text == l10n::event_invitee_remove("Ana"))
        })
        .count();
    assert_eq!(removes, 1);
    assert_eq!(
        buttons_named(&root, &l10n::event_invitee_remove("Me")).len(),
        0
    );
}

pub(crate) fn the_summary_never_says_everyone_is_free_for_what_was_not_checked() {
    let rig = rig();
    let root = rig.assistant.widget().clone().upcast::<gtk::Widget>();
    rig.assistant.apply(snapshot(None));
    let said = labels(&root);
    assert!(
        said.iter()
            .any(|text| text == l10n::scheduling_not_everyone_checked())
    );
    assert!(
        !said
            .iter()
            .any(|text| text == l10n::scheduling_everyone_free())
    );
    rig.assistant.apply(snapshot(Some(true)));
    assert!(
        labels(&root)
            .iter()
            .any(|text| text == l10n::scheduling_everyone_free())
    );
}

pub(crate) fn a_suggestion_sets_the_start_and_end() {
    let rig = rig();
    let root = rig.assistant.widget().clone().upcast::<gtk::Widget>();
    rig.assistant.apply(snapshot(Some(true)));
    let suggestion = descendants(&root)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Button>().ok())
        .find(|button| {
            button
                .child()
                .is_some_and(|child| labels(&child).iter().any(|text| text.contains("14:00")))
        })
        .expect("the suggested time is a button");
    suggestion.emit_clicked();
    assert_eq!(rig.when.borrow().start_value(), "2026-12-10T14:00:00");
    assert_eq!(rig.when.borrow().end_value(), "2026-12-10T15:00:00");
}

pub(crate) fn taking_somebody_off_removes_their_row_before_the_core_answers() {
    let rig = rig();
    let root = rig.assistant.widget().clone().upcast::<gtk::Widget>();
    rig.assistant.apply(snapshot(Some(false)));
    buttons_named(&root, &l10n::event_invitee_remove("Bo"))[0].emit_clicked();
    settle();
    assert!(
        rig.invitees
            .borrow()
            .iter()
            .all(|invitee| invitee.email != "bo@test.local")
    );
    assert!(!labels(&root).iter().any(|text| text == "Bo"));
    assert!(labels(&root).iter().any(|text| text == "Ana"));
}

pub(crate) fn a_room_is_added_as_a_room_and_a_refused_address_says_why() {
    let rig = rig();
    assert!(rig.assistant.add(
        SchedulingGroup::Rooms,
        "room.2@test.local",
        Some("Room 2".to_owned())
    ));
    let invitees = rig.invitees.borrow();
    let added = invitees.last().expect("the room was added");
    assert_eq!(added.email, "room.2@test.local");
    assert_eq!(added.kind, Some(MeetingInviteeKind::Room));
    drop(invitees);
    assert!(
        !rig.assistant
            .add(SchedulingGroup::Required, "me@test.local", None)
    );
    assert_eq!(rig.assistant.notice.text(), l10n::event_invitee_organiser());
    assert!(rig.assistant.notice.is_visible());
}

pub(crate) fn an_account_that_cannot_ask_shows_one_line_and_no_rows() {
    let rig = rig();
    let root = rig.assistant.widget().clone().upcast::<gtk::Widget>();
    let mut none = snapshot(None);
    none.not_offered = Some(SchedulingNotOffered::ServerCannot);
    none.rows.clear();
    rig.assistant.apply(none);
    assert_eq!(
        rig.assistant.pages.visible_child_name().as_deref(),
        Some("not-offered")
    );
    assert!(
        labels(&root)
            .iter()
            .any(|text| text == l10n::scheduling_not_offered_server())
    );
}
