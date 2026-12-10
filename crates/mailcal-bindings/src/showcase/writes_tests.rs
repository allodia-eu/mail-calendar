//! The showcase diary takes writes in memory, so the event editor and the scheduling assistant
//! can be driven and photographed on the showcase dataset. Nothing is sent: the showcase has no
//! mail transport and no invitations leave it.

use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

use crate::{
    tests::{ChannelObserver, NullLogger},
    *,
};

fn showcase_app() -> (std::sync::Arc<MailcalApp>, mpsc::Receiver<Surface>) {
    let (tx, rx) = mpsc::channel();
    let app = MailcalApp::new_showcase(
        Box::new(ChannelObserver { tx }),
        Box::new(NullLogger),
        LogLevel::Info,
        "Europe/Amsterdam".to_owned(),
        ShowcaseLocale::En,
        crate::DeviceClass::Unknown,
    );
    // The boot has synced the diary already. A second refresh here would still hold the event
    // scope when a test's write reconciles; the write is then told the scope is busy, leaves
    // the settling to the sync in flight, and that sync has read the diary from before the write.
    assert!(!app.calendars().is_empty(), "the boot syncs the calendar");
    (app, rx)
}

/// Drains surfaces until `done` holds, so a test reads state after the core settled on it.
fn wait_for(rx: &mpsc::Receiver<Surface>, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < deadline, "the core never settled");
        let _ = rx.recv_timeout(Duration::from_millis(100));
    }
}

fn work_row(app: &MailcalApp) -> CalendarRow {
    let target = showcase_meeting();
    let detail = app
        .event_detail(target.account, target.event_key, None)
        .expect("Design sync is in the diary");
    app.calendars()
        .into_iter()
        .find(|row| row.id == detail.calendar)
        .expect("the work calendar is listed")
}

fn design_sync(app: &MailcalApp) -> EventDetail {
    let target = showcase_meeting();
    app.event_detail(target.account, target.event_key, None)
        .expect("Design sync is in the diary")
}

fn day_of(detail: &EventDetail) -> String {
    detail.start[..10].to_owned()
}

#[test]
fn the_work_calendar_can_be_written_invited_to_and_asked_about_availability() {
    let (app, _rx) = showcase_app();
    let row = work_row(&app);
    assert!(row.can_write, "New event must be enabled");
    assert!(row.can_invite);
    assert!(row.can_check_availability);
    assert!(row.can_list_rooms);
}

#[test]
fn design_sync_is_organised_by_the_account_so_its_roster_can_be_edited() {
    let (app, _rx) = showcase_app();
    let detail = design_sync(&app);
    assert!(detail.can_write);
    assert!(detail.can_edit_invitees);
    assert!(detail.attendees.len() >= 3, "{:?}", detail.attendees);
}

#[test]
fn a_created_event_lands_in_the_diary_and_the_grid() {
    let (app, rx) = showcase_app();
    let row = work_row(&app);
    let day = day_of(&design_sync(&app));
    app.dispatch(Intent::Events {
        intent: EventIntent::Create {
            title: "Roadmap review".to_owned(),
            start: format!("{day}T10:00:00"),
            end: format!("{day}T11:00:00"),
            account: Some(row.account.clone()),
            calendar: Some(row.id.clone()),
            all_day: false,
            timezone: Some("Europe/Amsterdam".to_owned()),
            notes: None,
            location: None,
            recurrence: None,
            invitees: Some(vec![MeetingInvitee {
                name: None,
                email: "sofia.ruiz@northwind.example".to_owned(),
                role: MeetingInviteeRole::Required,
                kind: None,
            }]),
            meeting: None,
        },
    });
    let week = app.week_start_date(day.clone());
    let listed = || {
        app.calendar_range(week.clone(), 7)
            .timed
            .iter()
            .any(|block| block.title == "Roadmap review")
    };
    wait_for(&rx, listed);
}

#[test]
fn an_update_moves_design_sync_and_changes_who_is_invited() {
    let (app, rx) = showcase_app();
    let target = showcase_meeting();
    let day = day_of(&design_sync(&app));
    app.dispatch(Intent::Events {
        intent: EventIntent::Update {
            account: target.account.clone(),
            key: target.event_key.clone(),
            title: None,
            start: Some(format!("{day}T11:30:00")),
            end: Some(format!("{day}T12:15:00")),
            notes: None,
            location: None,
            occurrence: None,
            recurrence: None,
            times_from_occurrence: None,
            invitees: Some(MeetingInviteePatch {
                upsert: vec![MeetingInvitee {
                    name: None,
                    email: "amara.mensah@northwind.example".to_owned(),
                    role: MeetingInviteeRole::Optional,
                    kind: None,
                }],
                remove: vec!["tom.devries@northwind.example".to_owned()],
            }),
            meeting: None,
        },
    });
    wait_for(&rx, || design_sync(&app).start == format!("{day}T11:30:00"));
    let detail = design_sync(&app);
    assert_eq!(detail.end, format!("{day}T12:15:00"));
    let emails: Vec<_> = detail.attendees.iter().map(|a| a.email.clone()).collect();
    assert!(
        emails.iter().any(|e| e == "amara.mensah@northwind.example"),
        "{emails:?}"
    );
    assert!(!emails.iter().any(|e| e == "tom.devries@northwind.example"));
}

#[test]
fn a_deleted_event_leaves_the_diary() {
    let (app, rx) = showcase_app();
    let target = showcase_meeting();
    app.dispatch(Intent::Events {
        intent: EventIntent::Delete {
            account: target.account.clone(),
            key: target.event_key.clone(),
            occurrence: None,
        },
    });
    wait_for(&rx, || {
        app.event_detail(target.account.clone(), target.event_key.clone(), None)
            .is_none()
    });
}

#[test]
fn the_scheduling_assistant_has_rows_for_design_sync() {
    let (app, rx) = showcase_app();
    let row = work_row(&app);
    let detail = design_sync(&app);
    app.dispatch(Intent::Scheduling {
        intent: SchedulingIntent::Open {
            account: row.account.clone(),
            calendar: row.id.clone(),
            zone: "Europe/Amsterdam".to_owned(),
            original_start: Some(detail.start.clone()),
            original_end: Some(detail.end.clone()),
        },
    });
    app.dispatch(Intent::Scheduling {
        intent: SchedulingIntent::Update {
            start: detail.start.clone(),
            end: detail.end.clone(),
            all_day: false,
            people: [
                "sofia.ruiz@northwind.example",
                "tom.devries@northwind.example",
            ]
            .into_iter()
            .map(|email| MeetingInvitee {
                name: None,
                email: email.to_owned(),
                role: MeetingInviteeRole::Required,
                kind: None,
            })
            .collect(),
        },
    });
    wait_for(&rx, || {
        app.scheduling_snapshot().is_some_and(|snapshot| {
            snapshot.not_offered.is_none()
                && snapshot.rows.len() >= 2
                && snapshot
                    .rows
                    .iter()
                    .all(|row| !matches!(row.state, SchedulingRowState::Loading { .. }))
        })
    });
    let snapshot = app.scheduling_snapshot().expect("a snapshot");
    let organiser = snapshot
        .rows
        .iter()
        .find(|row| matches!(row.group, SchedulingGroup::Organiser))
        .expect("an organiser row");
    assert_eq!(organiser.name.as_deref(), Some("Eva Jansen"));
}
