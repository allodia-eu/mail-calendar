//! An account used for video meetings alone, a Zoom account (`docs/conferencing.md` rule 17):
//! offered on every writable calendar while it is connected, made through before the write, and
//! listed on Settings → Videoconferencing.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use engine_api::{
    AccountId, Conference, ConferenceKey, ConferenceOrigin, ConferenceService, ConferenceText,
    ConferenceUri, EntryPoint, MeetingRequest, MeetingService, NewConference,
};
use engine_provider::ProviderResult;
use mailcal_account::{
    MeetingChange, MeetingChoice, RecurrenceEnd, RecurrenceFrequency, SimpleRecurrence,
};
use mailcal_viewmodel::calendar::ServiceAccount;

use super::fakes::{CalendarFake, calendar_account, calendar_app};
use crate::{EventIntent, Intent, Surface};

const JOIN: &str = "https://zoom.us/j/85746065432?pwd=abc.1";

/// A Zoom account that records the meetings it was asked for.
#[derive(Default)]
struct Zoom {
    made: Mutex<Vec<MeetingRequest>>,
}

#[async_trait]
impl MeetingService for Zoom {
    fn service(&self) -> ConferenceService {
        ConferenceService::Zoom
    }

    async fn create_meeting(&self, request: &MeetingRequest) -> ProviderResult<Conference> {
        self.made.lock().unwrap().push(request.clone());
        Ok(Conference {
            key: ConferenceKey::new(JOIN),
            service: Some(ConferenceService::Zoom),
            origin: ConferenceOrigin::Attached,
            entry_points: vec![EntryPoint::at(ConferenceUri::parse(JOIN).unwrap())],
            label: Some("Zoom".to_owned()),
            meeting_id: Some("85746065432".to_owned()),
            notes: None,
        })
    }

    async fn delete_meeting(&self, _meeting: &Conference) -> ProviderResult<()> {
        Ok(())
    }
}

fn id(account: &str) -> AccountId {
    account.try_into().unwrap()
}

fn choices(app: &crate::App<CalendarFake>, account: &str) -> Vec<(String, Option<String>)> {
    app.calendar_range(super::today(), 7)
        .calendars
        .into_iter()
        .filter(|row| row.account == account)
        .flat_map(|row| row.meeting_choices)
        .map(|choice| (choice.id, choice.through))
        .collect()
}

fn through_zoom(account: &str) -> MeetingChange {
    MeetingChange::Set {
        choice: MeetingChoice::Account {
            service: ConferenceService::Zoom,
            account: id(account),
        },
        words: Box::new(ConferenceText {
            meeting: "Video meeting".into(),
            join: "Join".into(),
            meeting_id: "Meeting ID".into(),
            passcode: "Passcode".into(),
            dial_in: "Dial in".into(),
            dial_in_code: "Conference ID".into(),
        }),
    }
}

#[tokio::test]
async fn each_zoom_account_is_a_choice_of_its_own_until_it_is_disconnected() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let work = calendar_account(
        "work",
        CalendarFake::writing_meetings(vec![], &[ConferenceService::Teams]),
    );
    let app = calendar_app(vec![work], &surfaces);
    app.dispatch(Intent::RefreshCalendar).await;

    for (account, address) in [
        ("a@zoom.us", "a@example.com"),
        ("b@zoom.us", "b@example.com"),
    ] {
        let zoom: Arc<dyn MeetingService> = Arc::new(Zoom::default());
        app.connect_meeting_account(id(account), address.to_owned(), zoom)
            .await;
    }
    assert_eq!(
        choices(&app, "work"),
        [
            ("server:teams".to_owned(), None),
            (
                "account:zoom:a@zoom.us".to_owned(),
                Some("a@example.com".to_owned())
            ),
            (
                "account:zoom:b@zoom.us".to_owned(),
                Some("b@example.com".to_owned())
            ),
        ]
    );
    assert!(surfaces.lock().unwrap().contains(&Surface::Settings));
    assert_eq!(
        app.videoconferencing_page().service_accounts,
        [
            ServiceAccount {
                account: "a@zoom.us".to_owned(),
                address: "a@example.com".to_owned(),
                service: "Zoom".to_owned(),
            },
            ServiceAccount {
                account: "b@zoom.us".to_owned(),
                address: "b@example.com".to_owned(),
                service: "Zoom".to_owned(),
            },
        ]
    );

    assert!(app.disconnect_meeting_account(&id("a@zoom.us")).await);
    assert!(!app.disconnect_meeting_account(&id("a@zoom.us")).await);
    assert_eq!(
        choices(&app, "work"),
        [
            ("server:teams".to_owned(), None),
            (
                "account:zoom:b@zoom.us".to_owned(),
                Some("b@example.com".to_owned())
            ),
        ]
    );
    assert_eq!(app.videoconferencing_page().service_accounts.len(), 1);
}

#[tokio::test]
async fn a_sign_in_again_replaces_the_connection_rather_than_adding_one() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let work = calendar_account("work", CalendarFake::writing_meetings(vec![], &[]));
    let app = calendar_app(vec![work], &surfaces);
    app.dispatch(Intent::RefreshCalendar).await;
    let first = Arc::new(Zoom::default());
    let second = Arc::new(Zoom::default());
    for zoom in [&first, &second] {
        let zoom: Arc<dyn MeetingService> = Arc::clone(zoom) as _;
        app.connect_meeting_account(id("a@zoom.us"), "a@example.com".to_owned(), zoom)
            .await;
    }
    assert_eq!(choices(&app, "work").len(), 1);

    app.dispatch(Intent::Events(EventIntent::Create {
        title: "Kickoff".to_owned(),
        start: "2026-09-01T09:00:00Z".to_owned(),
        end: "2026-09-01T09:30:00Z".to_owned(),
        account: Some("work".to_owned()),
        calendar: None,
        all_day: false,
        timezone: None,
        notes: None,
        location: None,
        recurrence: None,
        invitees: None,
        meeting: Some(through_zoom("a@zoom.us")),
    }))
    .await;

    assert!(first.made.lock().unwrap().is_empty());
    assert_eq!(second.made.lock().unwrap()[0].title, "Kickoff");
}

#[tokio::test]
async fn the_meeting_is_made_through_the_zoom_account_and_put_on_the_event() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let fake = CalendarFake::writing_meetings(vec![], &[]);
    let attached = fake.create_conferences();
    let app = calendar_app(vec![calendar_account("work", fake)], &surfaces);
    app.dispatch(Intent::RefreshCalendar).await;
    let zoom = Arc::new(Zoom::default());
    app.connect_meeting_account(
        id("a@zoom.us"),
        "a@example.com".to_owned(),
        Arc::clone(&zoom) as Arc<dyn MeetingService>,
    )
    .await;

    app.dispatch(Intent::Events(EventIntent::Create {
        title: "Kickoff".to_owned(),
        start: "2026-09-01T09:00:00Z".to_owned(),
        end: "2026-09-01T09:30:00Z".to_owned(),
        account: Some("work".to_owned()),
        calendar: None,
        all_day: false,
        timezone: None,
        notes: Some("Agenda attached".to_owned()),
        location: None,
        recurrence: None,
        invitees: None,
        meeting: Some(through_zoom("a@zoom.us")),
    }))
    .await;

    let made = zoom.made.lock().unwrap();
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].start.to_string(), "2026-09-01T09:00:00Z");
    assert_eq!(made[0].end.to_string(), "2026-09-01T09:30:00Z");
    let attached = attached.lock().unwrap();
    let Some(Some(NewConference::Attach(meeting))) = attached.first() else {
        panic!("the meeting is put on as one made elsewhere: {attached:?}");
    };
    assert_eq!(meeting.conference.join().unwrap().as_str(), JOIN);
}

/// Asks the Zoom account `a@zoom.us` for a meeting for a weekly series from 2026-09-01 that ends
/// as `end` says, and answers the start and end it was asked for.
async fn series_meeting(end: RecurrenceEnd) -> (String, String) {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let work = calendar_account("work", CalendarFake::writing_meetings(vec![], &[]));
    let app = calendar_app(vec![work], &surfaces);
    app.dispatch(Intent::RefreshCalendar).await;
    let zoom = Arc::new(Zoom::default());
    app.connect_meeting_account(
        id("a@zoom.us"),
        "a@example.com".to_owned(),
        Arc::clone(&zoom) as Arc<dyn MeetingService>,
    )
    .await;
    app.dispatch(Intent::Events(EventIntent::Create {
        title: "Stand-up".to_owned(),
        start: "2026-09-01T09:00:00Z".to_owned(),
        end: "2026-09-01T09:15:00Z".to_owned(),
        account: Some("work".to_owned()),
        calendar: None,
        all_day: false,
        timezone: None,
        notes: None,
        location: None,
        recurrence: Some(SimpleRecurrence {
            frequency: RecurrenceFrequency::Weekly,
            interval: 1,
            days: Vec::new(),
            month_days: Vec::new(),
            months: Vec::new(),
            end,
        }),
        invitees: None,
        meeting: Some(through_zoom("a@zoom.us")),
    }))
    .await;
    let made = zoom.made.lock().unwrap();
    assert_eq!(made.len(), 1, "one meeting serves the whole series");
    (made[0].start.to_string(), made[0].end.to_string())
}

#[tokio::test]
async fn a_series_meeting_lasts_until_its_last_occurrence_ends() {
    assert_eq!(
        series_meeting(RecurrenceEnd::AfterCount { count: 4 }).await,
        (
            "2026-09-01T09:00:00Z".to_owned(),
            "2026-09-22T09:15:00Z".to_owned()
        )
    );
}

#[tokio::test]
async fn a_series_that_never_ends_has_its_meeting_kept_open_for_a_year() {
    assert_eq!(
        series_meeting(RecurrenceEnd::Never).await,
        (
            "2026-09-01T09:00:00Z".to_owned(),
            "2027-09-01T09:00:00Z".to_owned()
        )
    );
}
