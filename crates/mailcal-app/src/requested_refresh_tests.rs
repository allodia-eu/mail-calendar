//! A refresh someone asked for stays up until the last holder lets go, shows for a minimum time,
//! and signals the progress surface on both edges.

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use super::{RefreshCounts, RefreshSurface, SHOWN_FOR, hold};
use crate::{
    Surface,
    tests_fakes::{FakeProvider, RecordingObserver, account, app},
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
    let pass = app.begin_requested_refresh(RefreshSurface::Mail);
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
