//! An account's calendars are on the pane once the engine has stored their list, not once every
//! calendar's events have downloaded (`docs/calendar-pane.md`).

use std::sync::{Arc, Mutex};

use mailcal_viewmodel::calendar::days::{date_at, day_number};
use tokio::sync::Notify;

use super::{
    fakes::{CalendarFake, calendar_account, calendar_app, event_from_today},
    today,
};
use crate::Surface;

fn shown_calendars<P: engine_api::Provider>(app: &crate::App<P>) -> Vec<String> {
    app.calendars()
        .into_iter()
        .map(|calendar| calendar.id)
        .collect()
}

fn signals(surfaces: &Mutex<Vec<Surface>>) -> usize {
    surfaces
        .lock()
        .unwrap()
        .iter()
        .filter(|surface| **surface == Surface::Calendar)
        .count()
}

#[tokio::test]
async fn a_new_account_s_calendars_show_while_their_events_download() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let provider = CalendarFake::with_events(vec![event_from_today("now", 0, 9, 60)]);
    let fetch = provider.windowed_fetch();
    let app = calendar_app(vec![calendar_account("acct", provider)], &surfaces);
    let this_week = app.week_start_date(date_at(day_number(today())));
    assert_eq!(
        shown_calendars(&app),
        Vec::<String>::new(),
        "nothing synced yet"
    );

    // The pass stores the calendar list, then is held in the first calendar's events, like a
    // large calendar still downloading.
    let (entered, release) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    fetch.park_next(Arc::clone(&entered), Arc::clone(&release));
    tokio::join!(app.refresh_calendar(), async {
        entered.notified().await;
        let shown = tokio::time::timeout(std::time::Duration::from_secs(2), async {
            loop {
                let shown = shown_calendars(&app);
                if !shown.is_empty() {
                    return shown;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("the calendar list is drawn before the events are in");
        assert_eq!(shown.len(), 1);
        assert!(
            !app.calendar_range(this_week, 7).is_materialized,
            "a week the events have not reached is still unknown, never empty"
        );
        release.notify_one();
    });

    let page = app.calendar_range(this_week, 7);
    assert!(page.is_materialized);
    assert_eq!(page.grid.timed.len(), 1, "and the events follow");
}

#[tokio::test]
async fn a_refresh_over_calendars_already_shown_signals_nothing() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let provider = CalendarFake::with_events(vec![event_from_today("now", 0, 9, 60)]);
    let app = calendar_app(vec![calendar_account("acct", provider)], &surfaces);
    app.refresh_calendar().await;
    assert_eq!(shown_calendars(&app).len(), 1);

    let before = signals(&surfaces);
    app.refresh_calendar().await;
    assert_eq!(
        signals(&surfaces),
        before,
        "the list did not change, so neither did anything on screen"
    );
}
