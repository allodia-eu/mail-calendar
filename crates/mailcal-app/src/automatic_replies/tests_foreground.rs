//! The foreground and the timer (`docs/automatic-replies.md` rules 4 and 15): every reply is read
//! again from the foreground at most every five minutes, though the notice is decided again each
//! time; the page opening and Refresh read whenever asked; and one timer is asked for per edge,
//! again only where the clock moved past what it counted.

use std::sync::{Arc, Mutex};

use super::{I, act, at, holiday, notice::clocked};
use crate::{Surface, preferences_file::ScratchPreferences};

#[tokio::test]
async fn the_foreground_reads_every_reply_at_most_every_five_minutes() {
    let held = holiday();
    let clock = Arc::new(Mutex::new(at(2026, 7, 2, 9, 0)));
    let prefs = ScratchPreferences::new();
    let (app, _, surfaces) = clocked(&held, &clock, &prefs);
    act(&app, I::Opened).await;
    let reads = held.held().reads;

    *clock.lock().unwrap() = at(2026, 7, 2, 9, 4);
    surfaces.lock().unwrap().clear();
    app.automatic_replies_foregrounded();
    app.run_automatic_replies().await;
    assert_eq!(
        held.held().reads,
        reads,
        "four minutes after the last read of every reply"
    );
    assert!(
        surfaces.lock().unwrap().contains(&Surface::Notices),
        "the notice is decided again all the same"
    );

    *clock.lock().unwrap() = at(2026, 7, 2, 9, 6);
    app.automatic_replies_foregrounded();
    app.run_automatic_replies().await;
    assert_eq!(held.held().reads, reads + 1);

    // The page opening reads whenever it is asked.
    act(&app, I::Opened).await;
    assert_eq!(held.held().reads, reads + 2);
}

#[tokio::test]
async fn one_timer_is_asked_for_per_edge() {
    let held = holiday();
    let clock = Arc::new(Mutex::new(at(2026, 6, 30, 22, 0)));
    let prefs = ScratchPreferences::new();
    let (app, asked, _) = clocked(&held, &clock, &prefs);
    act(&app, I::Opened).await;
    let timers = asked.lock().unwrap().len();

    act(&app, I::Refresh).await;
    act(&app, I::Opened).await;
    assert_eq!(
        asked.lock().unwrap().len(),
        timers,
        "the same edge waits on the one timer"
    );

    // The clock moved an hour while the timer counted none of it: asked again, for what is left.
    *clock.lock().unwrap() = at(2026, 6, 30, 23, 0);
    app.automatic_replies_foregrounded();
    let (after, generation) = *asked.lock().unwrap().last().unwrap();
    assert_eq!(asked.lock().unwrap().len(), timers + 1);
    assert_eq!(after, std::time::Duration::from_hours(1));

    *clock.lock().unwrap() = at(2026, 7, 1, 0, 0);
    app.automatic_replies_timer_fired(generation);
    assert_eq!(
        asked.lock().unwrap().len(),
        timers + 2,
        "then one for the next edge"
    );
}
