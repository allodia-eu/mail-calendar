//! A refresh someone asked for stays up until the last holder lets go, shows for a minimum time,
//! and signals the progress surface on both edges.

use std::{
    sync::{Arc, Mutex, atomic::Ordering},
    time::{Duration, Instant},
};

use super::{RefreshCounts, RefreshSurface, SHOWN_FOR, hold};
use crate::{
    Surface,
    tests_fakes::{EditGate, FakeProvider, RecordingObserver, account, app},
};

type Signals = Arc<Mutex<Vec<Surface>>>;

fn observer() -> (Signals, Arc<RecordingObserver>) {
    let surfaces: Signals = Arc::new(Mutex::new(Vec::new()));
    let observer = Arc::new(RecordingObserver {
        surfaces: Arc::clone(&surfaces),
    });
    (surfaces, observer)
}

fn progress_signals(surfaces: &Signals) -> usize {
    surfaces
        .lock()
        .unwrap()
        .iter()
        .filter(|surface| **surface == Surface::SyncProgress)
        .count()
}

#[test]
fn a_hold_raises_only_its_own_surface_and_signals_both_edges() {
    let (surfaces, observer) = observer();
    let counts = Arc::new(RefreshCounts::default());
    let mine = hold(
        Arc::clone(&counts),
        observer,
        RefreshSurface::Calendar,
        Duration::ZERO,
    );
    let flags = counts.snapshot();
    assert!(flags.calendar && !flags.mail && !flags.contacts);
    assert_eq!(progress_signals(&surfaces), 1, "the start edge");

    drop(mine);
    assert!(!counts.snapshot().calendar);
    assert_eq!(progress_signals(&surfaces), 2, "the end edge");
}

/// A re-dial the refresh started shares the hold: the pass ending first does not end it.
#[test]
fn a_hold_lasts_until_the_last_clone_is_dropped() {
    let (surfaces, observer) = observer();
    let counts = Arc::new(RefreshCounts::default());
    let pass = hold(
        Arc::clone(&counts),
        observer,
        RefreshSurface::Mail,
        Duration::ZERO,
    );
    let redial = pass.clone();
    drop(pass);
    assert!(counts.snapshot().mail, "the re-dial still runs");
    assert_eq!(progress_signals(&surfaces), 1);
    drop(redial);
    assert!(!counts.snapshot().mail);
    assert_eq!(progress_signals(&surfaces), 2);
}

#[test]
fn two_refreshes_of_one_surface_end_one_at_a_time() {
    let (_, observer) = observer();
    let counts = Arc::new(RefreshCounts::default());
    let first = hold(
        Arc::clone(&counts),
        Arc::clone(&observer) as _,
        RefreshSurface::Contacts,
        Duration::ZERO,
    );
    let second = hold(
        Arc::clone(&counts),
        observer,
        RefreshSurface::Contacts,
        Duration::ZERO,
    );
    drop(first);
    assert!(counts.snapshot().contacts);
    drop(second);
    assert!(!counts.snapshot().contacts);
}

/// A pass that finds nothing ends at once, and the surface is delivered at most once per
/// debounce window: the press still has to be seen.
#[test]
fn a_refresh_that_ends_at_once_stays_up_for_the_minimum_time() {
    let (surfaces, _) = observer();
    let app = app(vec![account("acct-1", FakeProvider::new())], &surfaces);
    let began = Instant::now();
    let pass = app
        .begin_requested_refresh(RefreshSurface::Mail)
        .expect("nothing was running");
    assert!(app.sync_progress().requested_refresh.mail);
    drop(pass);
    assert!(
        app.sync_progress().requested_refresh.mail,
        "dropped at once, still shown"
    );
    while app.sync_progress().requested_refresh.mail {
        assert!(began.elapsed() < Duration::from_secs(10), "it must end");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(began.elapsed() >= SHOWN_FOR);
    assert_eq!(progress_signals(&surfaces), 2);
}

/// The control is held from the press, but the client draws that only once the surface is
/// delivered; a second press in between is the same refresh and starts nothing.
#[test]
fn a_press_while_that_refresh_runs_starts_nothing() {
    let (surfaces, _) = observer();
    let app = app(vec![account("acct-1", FakeProvider::new())], &surfaces);
    let first = app
        .begin_requested_refresh(RefreshSurface::Calendar)
        .expect("nothing was running");
    assert!(
        app.begin_requested_refresh(RefreshSurface::Calendar)
            .is_none(),
        "the calendar's refresh is already running"
    );
    assert_eq!(
        progress_signals(&surfaces),
        1,
        "only the first press's edge"
    );
    let other = app
        .begin_requested_refresh(RefreshSurface::Contacts)
        .expect("another surface's refresh is its own");
    drop(other);
    drop(first);
    let began = Instant::now();
    while app.sync_progress().requested_refresh.calendar {
        assert!(began.elapsed() < Duration::from_secs(10), "it must end");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        app.begin_requested_refresh(RefreshSurface::Calendar)
            .is_some(),
        "once it has ended, a press starts one again"
    );
}

#[test]
fn a_hold_that_waits_out_the_floor_releases_exactly_once() {
    let (_, observer) = observer();
    let counts = Arc::new(RefreshCounts::default());
    let pass = hold(
        Arc::clone(&counts),
        observer,
        RefreshSurface::Mail,
        Duration::from_millis(60),
    );
    drop(pass);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        counts.counter(RefreshSurface::Mail).load(Ordering::SeqCst),
        0
    );
    assert!(!counts.snapshot().mail);
}

#[test]
fn a_release_below_nought_stays_at_nought() {
    let (_, observer) = observer();
    let counts = Arc::new(RefreshCounts::default());
    let pass = hold(
        Arc::clone(&counts),
        observer,
        RefreshSurface::Mail,
        Duration::ZERO,
    );
    pass.0.release();
    drop(pass);
    assert_eq!(
        counts.counter(RefreshSurface::Mail).load(Ordering::SeqCst),
        0
    );
}

#[tokio::test]
async fn the_hold_ends_before_the_body_warm_that_follows_a_mail_pass() {
    let (surfaces, _) = observer();
    let gate = EditGate::new();
    let provider = FakeProvider::new().gating_sources(&gate);
    let app = Arc::new(app(vec![account("acct-1", provider)], &surfaces));
    let hold = app
        .begin_requested_refresh(RefreshSurface::Mail)
        .expect("nothing was running");
    let pass = {
        let app = Arc::clone(&app);
        tokio::spawn(async move { app.refresh_mail_requested(hold).await })
    };
    gate.await_entry().await;
    tokio::time::sleep(SHOWN_FOR + Duration::from_millis(400)).await;
    assert!(
        !app.sync_progress().requested_refresh.mail,
        "the warm is still fetching, and the control is free"
    );
    pass.abort();
}
