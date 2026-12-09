//! A session that closes, an ask that fails, and a meeting being edited.

use std::{
    sync::{Arc, Mutex, atomic::Ordering},
    time::Duration,
};

use engine_api::{BusyKind, ProviderError};
use mailcal_viewmodel::scheduling::{BlockKind, RowState};

use super::{DAY, Says, SchedulingIntent, SchedulingSpan, open, required, row, update};
use crate::scheduling::RETRY_AFTER;

fn busy_at_the_meeting() -> Says {
    Says::Busy(vec![(
        format!("{DAY}T08:00:00Z"),
        format!("{DAY}T09:00:00Z"),
        BusyKind::Busy,
    )])
}

fn kinds(state: &RowState) -> Vec<BlockKind> {
    match state {
        RowState::Answered { blocks } => blocks.iter().map(|block| block.kind).collect(),
        other => panic!("expected an answered row, got {other:?}"),
    }
}

#[tokio::test]
async fn a_closed_editor_is_asked_no_further_queries() {
    let rig = super::rig().await;
    rig.fake.held_back.store(true, Ordering::SeqCst);
    open(&rig.app);
    update(&rig.app, vec![required("ada@x.test")]);
    // Days far from the meeting's make a second query.
    rig.app.scheduling_intent(SchedulingIntent::ShowDays {
        first: "2030-07-20".to_owned(),
        count: 2,
    });
    let run = rig.app.run_scheduling();
    let driver = async {
        rig.fake.arrived().await;
        rig.app.scheduling_intent(SchedulingIntent::Close);
        rig.fake.release();
    };
    tokio::join!(run, driver);
    assert_eq!(rig.fake.ask_count(), 1);
}

#[tokio::test]
async fn a_failed_ask_keeps_the_answer_it_could_not_renew_and_tries_again_by_itself() {
    let rig = super::rig().await;
    rig.fake.say("ada@x.test", busy_at_the_meeting());
    let timers: Arc<Mutex<Vec<(Duration, u64)>>> = Arc::default();
    let seen = Arc::clone(&timers);
    rig.app.set_scheduling_timer(move |after, generation| {
        seen.lock().unwrap().push((after, generation));
    });
    open(&rig.app);
    update(&rig.app, vec![required("ada@x.test")]);
    let first = rig.app.scheduling_state().debounce;
    rig.app.scheduling_timer_fired(first);
    rig.app.run_scheduling().await;
    assert_eq!(rig.fake.ask_count(), 1);
    timers.lock().unwrap().clear();

    // Stale, and the server cannot be reached.
    *rig.clock.lock().unwrap() = Duration::from_secs(301);
    *rig.fake.failure.lock().unwrap() = Some(|| ProviderError::retryable("offline"));
    update(&rig.app, vec![required("ada@x.test")]);
    let generation = rig.app.scheduling_state().debounce;
    rig.app.scheduling_timer_fired(generation);
    rig.app.run_scheduling().await;
    assert_eq!(rig.fake.ask_count(), 2);
    let grid = rig.app.scheduling_grid().unwrap();
    assert_eq!(
        kinds(&row(&grid, "ada@x.test").state),
        [BlockKind::Busy],
        "the last answer is still the server's last word"
    );
    let retry = *timers.lock().unwrap().last().expect("a retry was armed");
    assert_eq!(retry.0, RETRY_AFTER);

    // The timer runs out, the server is back, and the answer is renewed without any intent.
    *rig.fake.failure.lock().unwrap() = None;
    *rig.clock.lock().unwrap() = Duration::from_secs(301 + 16);
    rig.app.scheduling_timer_fired(retry.1);
    rig.app.run_scheduling().await;
    assert_eq!(rig.fake.ask_count(), 3);
}

#[tokio::test]
async fn the_meeting_being_edited_is_not_a_clash_with_itself() {
    let rig = super::rig().await;
    rig.fake.say("ada@x.test", busy_at_the_meeting());
    rig.app.scheduling_intent(SchedulingIntent::Open {
        account: "work".to_owned(),
        calendar: "cal".to_owned(),
        zone: "Europe/Amsterdam".to_owned(),
        original: Some(SchedulingSpan {
            start: format!("{DAY}T10:00:00"),
            end: format!("{DAY}T11:00:00"),
            all_day: false,
        }),
    });
    update(&rig.app, vec![required("ada@x.test")]);
    rig.app.run_scheduling().await;
    let grid = rig.app.scheduling_grid().unwrap();
    assert_eq!(
        kinds(&row(&grid, "ada@x.test").state),
        [BlockKind::ThisMeeting]
    );
    assert_eq!(grid.everyone_free, Some(true));
}
