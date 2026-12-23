//! A video meeting made through an account the person connected (`docs/conferencing.md`, rules
//! 14 to 16): the choice it adds to every writable calendar, the meeting made before the write,
//! and the meeting deleted again when the write fails.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use async_trait::async_trait;
use engine_api::{
    Conference, ConferenceEdit, ConferenceKey, ConferenceOrigin, ConferenceService, ConferenceText,
    ConferenceUri, EntryPoint, MeetingKey, MeetingRequest, MeetingService, NewConference,
};
use engine_provider::{ProviderError, ProviderResult};
use mailcal_account::{EventEdit, MeetingChange, MeetingChoice};

use super::fakes::{CalendarFake, calendar_account, calendar_app, event_from_today, evt};
use crate::{Account, CalendarWriteStatus, EventIntent, Intent};

const TALK: &str = "https://cloud.example.org/index.php/call/83h5s7dz";

/// A meeting service that records what it was asked, answering with a Talk conversation, or
/// refusing every creation, or failing the next ones as told.
#[derive(Default)]
struct Talk {
    refuses: bool,
    failures: Mutex<VecDeque<ProviderError>>,
    /// The key of every request, answered or not.
    asked: Mutex<Vec<MeetingKey>>,
    made: Mutex<Vec<MeetingRequest>>,
    deleted: Mutex<Vec<String>>,
}

#[async_trait]
impl MeetingService for Talk {
    fn service(&self) -> ConferenceService {
        ConferenceService::NextcloudTalk
    }

    async fn create_meeting(&self, request: &MeetingRequest) -> ProviderResult<Conference> {
        self.asked.lock().unwrap().push(request.key.clone());
        if let Some(failure) = self.failures.lock().unwrap().pop_front() {
            return Err(failure);
        }
        if self.refuses {
            return Err(ProviderError::permanent("this account may not start one"));
        }
        self.made.lock().unwrap().push(request.clone());
        Ok(talk_conference(ConferenceOrigin::Attached))
    }

    async fn delete_meeting(&self, meeting: &Conference) -> ProviderResult<()> {
        let link = meeting.join().unwrap().as_str().to_owned();
        self.deleted.lock().unwrap().push(link);
        Ok(())
    }
}

fn talk_conference(origin: ConferenceOrigin) -> Conference {
    Conference {
        key: ConferenceKey::new(TALK),
        service: Some(ConferenceService::NextcloudTalk),
        origin,
        entry_points: vec![EntryPoint::at(ConferenceUri::parse(TALK).unwrap())],
        label: Some("Nextcloud Talk".to_owned()),
        meeting_id: None,
        notes: None,
    }
}

fn words() -> Box<ConferenceText> {
    Box::new(ConferenceText {
        meeting: "Video meeting".into(),
        join: "Join".into(),
        meeting_id: "Meeting ID".into(),
        passcode: "Passcode".into(),
        dial_in: "Dial in".into(),
        dial_in_code: "Conference ID".into(),
    })
}

fn through(account: &str) -> MeetingChange {
    MeetingChange::Set {
        choice: MeetingChoice::Account {
            service: ConferenceService::NextcloudTalk,
            account: account.try_into().unwrap(),
        },
        words: words(),
    }
}

/// `account` used for video meetings through `talk`.
fn meeting_account(id: &str, fake: CalendarFake, talk: &Arc<Talk>) -> Account<CalendarFake> {
    Account {
        meetings: Some(Arc::clone(talk) as Arc<dyn MeetingService>),
        ..calendar_account(id, fake)
    }
}

fn create(meeting: MeetingChange) -> Intent {
    Intent::Events(EventIntent::Create {
        title: "Kickoff".to_owned(),
        start: "2026-09-01T09:00:00Z".to_owned(),
        end: "2026-09-01T09:30:00Z".to_owned(),
        account: Some("work".to_owned()),
        calendar: None,
        all_day: false,
        timezone: None,
        notes: Some("Agenda attached".to_owned()),
        location: Some("Room 4".to_owned()),
        recurrence: None,
        invitees: None,
        meeting: Some(meeting),
    })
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

#[tokio::test]
async fn an_account_used_for_meetings_offers_them_on_every_writable_calendar() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let talk = Arc::new(Talk::default());
    let cloud = meeting_account("cloud", CalendarFake::writing_meetings(vec![], &[]), &talk);
    let work = calendar_account(
        "work",
        CalendarFake::writing_meetings(vec![], &[ConferenceService::Teams]),
    );
    let app = calendar_app(vec![cloud, work], &surfaces);
    app.dispatch(Intent::RefreshCalendar).await;
    app.set_jitsi_server(Some("https://meet.example.org"))
        .unwrap();

    let via = |account: &str| Some(format!("me@{account}.local"));
    assert_eq!(
        choices(&app, "work"),
        [
            ("server:teams".to_owned(), None),
            ("account:nextcloud-talk:cloud".to_owned(), via("cloud")),
            ("jitsi".to_owned(), None),
        ],
        "the server's own first, then each account's, then Jitsi"
    );
    assert_eq!(
        choices(&app, "cloud"),
        [
            ("account:nextcloud-talk:cloud".to_owned(), via("cloud")),
            ("jitsi".to_owned(), None),
        ]
    );
}

#[tokio::test]
async fn a_service_the_calendars_server_makes_is_offered_as_the_servers_only() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let talk = Arc::new(Talk::default());
    let fake = CalendarFake::writing_meetings(vec![], &[ConferenceService::NextcloudTalk]);
    let app = calendar_app(vec![meeting_account("cloud", fake, &talk)], &surfaces);
    app.dispatch(Intent::RefreshCalendar).await;
    assert_eq!(
        choices(&app, "cloud"),
        [("server:nextcloud-talk".to_owned(), None)]
    );
}

#[tokio::test]
async fn the_meeting_is_made_from_the_title_and_times_and_put_on_the_event() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let talk = Arc::new(Talk::default());
    let cloud = calendar_account("cloud", CalendarFake::writing_meetings(vec![], &[]));
    let fake = CalendarFake::writing_meetings(vec![], &[]);
    let attached = fake.create_conferences();
    let work = meeting_account("work", fake, &talk);
    let app = calendar_app(vec![work, cloud], &surfaces);
    app.dispatch(Intent::RefreshCalendar).await;
    app.dispatch(create(through("work"))).await;

    let made = talk.made.lock().unwrap();
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].title, "Kickoff");
    assert_eq!(made[0].start.to_string(), "2026-09-01T09:00:00Z");
    assert_eq!(made[0].end.to_string(), "2026-09-01T09:30:00Z");
    let attached = attached.lock().unwrap();
    let Some(Some(NewConference::Attach(meeting))) = attached.first() else {
        panic!("the meeting is put on as one made elsewhere: {attached:?}");
    };
    assert_eq!(meeting.conference.join().unwrap().as_str(), TALK);
    assert!(talk.deleted.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_meeting_the_account_could_not_make_saves_nothing() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let talk = Arc::new(Talk {
        refuses: true,
        ..Talk::default()
    });
    let fake = CalendarFake::writing_meetings(vec![], &[]);
    let created = fake.creations();
    let app = calendar_app(vec![meeting_account("work", fake, &talk)], &surfaces);
    app.dispatch(Intent::RefreshCalendar).await;
    app.dispatch(create(through("work"))).await;
    // An account that makes no meetings is no way to make one either.
    app.dispatch(create(through("nobody"))).await;

    assert!(created.lock().unwrap().is_empty());
    assert_eq!(app.calendar_write_status(), CalendarWriteStatus::NotSaved);
}

#[tokio::test]
async fn a_meeting_made_for_an_event_that_was_not_saved_is_deleted_again() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let talk = Arc::new(Talk::default());
    let fake =
        CalendarFake::writing_meetings(vec![event_from_today("call", 1, 9, 30)], &[]).refusing();
    let app = calendar_app(vec![meeting_account("work", fake, &talk)], &surfaces);
    app.dispatch(Intent::RefreshCalendar).await;

    app.dispatch(create(through("work"))).await;
    assert_eq!(*talk.deleted.lock().unwrap(), [TALK]);

    let edit = EventEdit {
        meeting: Some(through("work")),
        ..EventEdit::default()
    };
    assert!(app.update_event(&evt("work", "call"), &edit).await.is_err());
    assert_eq!(*talk.deleted.lock().unwrap(), [TALK, TALK]);
    assert_eq!(talk.made.lock().unwrap().len(), 2);
}

/// The event may be on the calendar, and on its invitees', so the link it carries must work.
#[tokio::test]
async fn a_meeting_on_an_event_that_may_have_been_saved_is_kept() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let talk = Arc::new(Talk::default());
    let fake =
        CalendarFake::writing_meetings(vec![event_from_today("call", 1, 9, 30)], &[]).unanswering();
    let app = calendar_app(vec![meeting_account("work", fake, &talk)], &surfaces);
    app.dispatch(Intent::RefreshCalendar).await;

    app.dispatch(create(through("work"))).await;
    assert_eq!(
        app.calendar_write_status(),
        CalendarWriteStatus::Unconfirmed
    );
    assert!(talk.deleted.lock().unwrap().is_empty(), "a new event");

    let edit = EventEdit {
        meeting: Some(through("work")),
        ..EventEdit::default()
    };
    assert!(app.update_event(&evt("work", "call"), &edit).await.is_err());
    assert!(talk.deleted.lock().unwrap().is_empty(), "an edited one");
    assert_eq!(talk.made.lock().unwrap().len(), 2);
}

/// A service that keeps the key answers a repeat with the meeting the first request made, so the
/// key stays while nobody knows whether one was, and goes once it was answered.
#[tokio::test]
async fn saving_again_after_an_unanswered_meeting_asks_for_the_same_one() {
    crate::tests_log_capture::install();
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let talk = Arc::new(Talk::default());
    talk.failures.lock().unwrap().extend([
        ProviderError::needs_confirmation("no answer"),
        ProviderError::retryable("connection reset"),
    ]);
    let fake = CalendarFake::writing_meetings(vec![event_from_today("call", 1, 9, 30)], &[]);
    let created = fake.creations();
    let app = calendar_app(vec![meeting_account("work", fake, &talk)], &surfaces);
    app.dispatch(Intent::RefreshCalendar).await;

    app.dispatch(create(through("work"))).await;
    assert_eq!(app.calendar_write_status(), CalendarWriteStatus::NotSaved);
    assert!(created.lock().unwrap().is_empty());
    let edit = EventEdit {
        meeting: Some(through("work")),
        ..EventEdit::default()
    };
    // Another event's meeting is another meeting.
    assert!(app.update_event(&evt("work", "call"), &edit).await.is_err());
    app.dispatch(create(through("work"))).await;
    app.dispatch(create(through("work"))).await;

    let asked = talk.asked.lock().unwrap();
    assert_ne!(asked[0], asked[1], "another event");
    assert_eq!(asked[0], asked[2], "the same one, asked again");
    assert_ne!(asked[2], asked[3], "answered, so the next is a new one");
    let lines = crate::tests_log_capture::lines_from(&["mailcal_app::calendar_ops::video_meeting"]);
    assert!(
        lines.iter().any(|line| line.contains("may have been made")),
        "{lines:?}"
    );
}

#[tokio::test]
async fn taking_a_meeting_off_leaves_it_at_its_service() {
    let mut event = event_from_today("call", 1, 9, 30);
    event.conferences = vec![talk_conference(ConferenceOrigin::Attached)];
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let talk = Arc::new(Talk::default());
    let fake = CalendarFake::writing_meetings(vec![event], &[]);
    let patches = fake.patches();
    let app = calendar_app(vec![meeting_account("work", fake, &talk)], &surfaces);
    app.dispatch(Intent::RefreshCalendar).await;

    let detail = app.event_detail(&evt("work", "call"), None).await.unwrap();
    assert_eq!(
        detail.editor_meeting.and_then(|meeting| meeting.choice),
        Some(MeetingChoice::Account {
            service: ConferenceService::NextcloudTalk,
            account: "work".try_into().unwrap(),
        }),
        "the one account making Talk is the choice the editor opens on"
    );

    let edit = EventEdit {
        meeting: Some(MeetingChange::Remove),
        ..EventEdit::default()
    };
    app.update_event(&evt("work", "call"), &edit).await.unwrap();
    assert!(matches!(
        patches.lock().unwrap()[0].conference,
        Some(ConferenceEdit::Remove(_))
    ));
    assert!(talk.deleted.lock().unwrap().is_empty());
}

/// Whether the calendar was told to pull its rows again since the last look.
fn redrawn(surfaces: &Mutex<Vec<crate::Surface>>) -> bool {
    std::mem::take(&mut *surfaces.lock().unwrap()).contains(&crate::Surface::Calendar)
}

fn writable(app: &crate::App<CalendarFake>, account: &str) -> Vec<bool> {
    app.calendar_range(super::today(), 7)
        .calendars
        .into_iter()
        .filter(|row| row.account == account)
        .map(|row| row.can_write)
        .collect()
}

#[tokio::test]
async fn an_accounts_meetings_come_and_go_with_its_connection_without_a_calendar_sync() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let talk = Arc::new(Talk::default());
    let cloud = calendar_account("cloud", CalendarFake::writing_meetings(vec![], &[]));
    let work = calendar_account("work", CalendarFake::writing_meetings(vec![], &[]));
    let app = calendar_app(vec![cloud, work], &surfaces);
    app.dispatch(Intent::RefreshCalendar).await;
    assert_eq!(choices(&app, "work"), Vec::new());
    redrawn(&surfaces);

    let fake = CalendarFake::writing_meetings(vec![], &[]);
    app.add_account_deferred(meeting_account("cloud", fake, &talk))
        .await;
    let talk_through_cloud = [(
        "account:nextcloud-talk:cloud".to_owned(),
        Some("me@cloud.local".to_owned()),
    )];
    assert_eq!(
        choices(&app, "work"),
        talk_through_cloud,
        "offered as soon as the account connects, not after the next calendar sync"
    );
    assert!(redrawn(&surfaces), "and the calendar pulls its rows again");

    let fake = CalendarFake::writing_meetings(vec![], &[]);
    app.add_account_deferred(calendar_account("cloud", fake))
        .await;
    assert_eq!(
        choices(&app, "work"),
        Vec::new(),
        "a connection without meetings takes them off"
    );
    assert!(redrawn(&surfaces));

    // Listed without providers while a use is switched, as the bindings do, then dialled again.
    let fake = CalendarFake::writing_meetings(vec![], &[]);
    app.add_account_deferred(crate::Account {
        calendar_provider: None,
        ..calendar_account("work", fake)
    })
    .await;
    assert_eq!(writable(&app, "work"), [false]);
    assert!(redrawn(&surfaces));
    let fake = CalendarFake::writing_meetings(vec![], &[]);
    app.add_account_deferred(calendar_account("work", fake))
        .await;
    let fake = CalendarFake::writing_meetings(vec![], &[]);
    app.add_account_deferred(meeting_account("cloud", fake, &talk))
        .await;
    assert_eq!(
        writable(&app, "work"),
        [true],
        "a calendar may be written again once its own account connects"
    );
    assert_eq!(choices(&app, "work"), talk_through_cloud);
    redrawn(&surfaces);

    app.remove_account(&"cloud".try_into().unwrap()).await;
    assert_eq!(
        choices(&app, "work"),
        Vec::new(),
        "a removed account makes no meeting"
    );
    assert_eq!(
        writable(&app, "cloud"),
        Vec::<bool>::new(),
        "and its calendars go with it"
    );
    assert!(redrawn(&surfaces));

    let fake = CalendarFake::writing_meetings(vec![], &[]);
    app.add_account_deferred(calendar_account("work", fake))
        .await;
    assert!(
        !redrawn(&surfaces),
        "a connection that changes no calendar redraws nothing"
    );
}
