//! Opening drafts over the showcase app, as a client does.

use std::sync::{Arc, mpsc};

use crate::{
    EventDraftAt, EventDraftScope, EventEditScope, LogLevel, MailcalApp, ShowcaseLocale,
    event_draft_view,
    tests::{ChannelObserver, NullLogger},
};

const ZONE: &str = "Europe/Amsterdam";

fn showcase() -> Arc<MailcalApp> {
    let (tx, _rx) = mpsc::channel();
    MailcalApp::new_showcase(
        Box::new(ChannelObserver { tx }),
        Box::new(NullLogger),
        LogLevel::Info,
        ZONE.to_owned(),
        ShowcaseLocale::En,
        crate::DeviceClass::Unknown,
    )
}

fn today() -> String {
    let seeded = crate::showcase_data::seeded_now(&crate::device_zone(ZONE.to_owned()));
    let days = seeded.unix_timestamp().div_euclid(86_400);
    mailcal_viewmodel::calendar::days::date_at(days).to_string()
}

#[test]
fn a_new_event_opens_on_the_default_calendar_in_the_display_zone() {
    let app = showcase();
    let draft = app
        .event_draft_new(EventDraftAt::Now {
            date: today(),
            minutes: 9 * 60 + 10,
        })
        .expect("the showcase has calendars");
    assert_eq!(draft.zone, app.timezone_settings().active);
    let view = event_draft_view(draft);
    assert!(view.calendar.is_some_and(|calendar| calendar.is_default));
    assert_eq!(view.start_minutes, 10 * 60);
}

#[test]
fn an_event_opened_for_this_event_or_all_events_is_scoped_by_what_it_is() {
    let app = showcase();
    let page = app.calendar_range(app.week_start_date(today()), 7);
    let mut seen = (false, false);
    for segment in page.timed.iter().filter(|segment| segment.can_write) {
        let Some(detail) = app.event_detail(
            segment.account.clone(),
            segment.event.clone(),
            Some(segment.occurrence_start.clone()),
        ) else {
            continue;
        };
        let open = |scope| {
            app.event_draft_edit(
                segment.account.clone(),
                segment.event.clone(),
                Some(segment.occurrence_start.clone()),
                scope,
            )
            .expect("a writable event opens")
        };
        let this = open(EventEditScope::ThisEvent);
        let all = open(EventEditScope::AllEvents);
        if detail.is_recurring {
            assert_eq!(this.scope, EventDraftScope::Occurrence);
            assert_eq!(all.scope, EventDraftScope::Series);
            seen.0 = true;
        } else {
            assert_eq!(
                (this.scope, all.scope),
                (EventDraftScope::Event, EventDraftScope::Event)
            );
            seen.1 = true;
        }
        assert_eq!(this.values.title, detail.title);
        assert!(!event_draft_view(this).changed);
    }
    assert!(seen.1, "the showcase week holds a one-off event");
}
