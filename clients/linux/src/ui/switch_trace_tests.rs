use std::time::{Duration, Instant};

use adw::prelude::*;
use mailcal_bindings::SwitchMarks;

use super::{Laps, Pane, Trace, arm, armed, dispatched, received, rendered, updated};

fn later(from: Instant, ms: u64) -> Instant {
    from + Duration::from_millis(ms)
}

#[test]
fn the_report_names_every_hand_off_in_order() {
    let clicked = Instant::now();
    let trace = Trace {
        clicked: Some(clicked),
        dispatched: Some(later(clicked, 1)),
        received: Some(later(clicked, 20)),
        rendered: Some(later(clicked, 40)),
        update: Duration::from_millis(3),
        laps: [Duration::from_millis(2); 6],
        click_render: Duration::from_millis(5),
        snapshots: 1,
        renders: 2,
        ..Trace::default()
    };
    let marks = SwitchMarks {
        entered: Some(later(clicked, 2)),
        rebuild_started: Some(later(clicked, 4)),
        published: Some(later(clicked, 10)),
    };

    let line = trace.report(marks, later(clicked, 50));

    assert_eq!(
        line,
        "folder switch: click>dispatch 1.0ms, >core 1.0ms, >rebuild 2.0ms, rebuild 6.0ms, \
         publish>ui 10.0ms, update 3.0ms, render 12.0ms (header 2.0, folders 2.0, list 2.0, \
         toolbar 2.0, reading 2.0, rest 2.0; click render 5.0ms), >paint 10.0ms, total 50.0ms, \
         snapshots 1, renders 2"
    );
}

#[test]
fn a_mark_from_before_the_click_is_not_reported_as_this_switchs() {
    let earlier = Instant::now();
    let clicked = later(earlier, 100);
    let trace = Trace {
        clicked: Some(clicked),
        dispatched: Some(later(clicked, 1)),
        received: Some(later(clicked, 9)),
        rendered: Some(later(clicked, 10)),
        ..Trace::default()
    };
    let stale = SwitchMarks {
        entered: Some(earlier),
        rebuild_started: Some(earlier),
        published: Some(earlier),
    };

    let line = trace.report(stale, later(clicked, 12));

    assert!(
        line.contains(">core ?, >rebuild ?, rebuild ?, publish>ui ?"),
        "{line}"
    );
}

/// A switch that is armed, signalled, and drawn is reported by the next frame that paints, and
/// then the trace is idle again: a later snapshot (a sync's) is not mistaken for another switch.
pub(crate) fn a_switch_ends_at_the_frame_that_paints_its_render() {
    let window = adw::ApplicationWindow::builder().build();
    window.set_content(Some(&gtk::Label::new(Some("list"))));
    window.present();
    super::super::mailbox::thread_tests::pump_until(|| window.is_mapped());

    arm();
    dispatched();
    received();
    updated();
    let mut laps = Laps::start();
    laps.end(Pane::List);
    rendered(&window);
    assert!(armed(), "the switch waits for its frame");

    super::super::mailbox::thread_tests::pump_until(|| !armed());

    assert!(!armed(), "the painted frame ended the switch");
    received();
    assert!(!armed(), "a later signal does not start another");
    window.close();
}
