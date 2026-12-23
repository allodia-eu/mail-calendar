//! The half that needs the main loop is called from the crate's single `gtk::init` test (see
//! [`crate::ui::mailbox::tests`]).

use std::{
    cell::Cell,
    process::Command,
    rc::Rc,
    time::{Duration, Instant},
};

use gtk::glib;

use super::{ending_and_not_ignored, ignored_signals, quit_on_signals};

/// Each is sent to this process, which does not outlive one that nothing takes. One it was started
/// to ignore, as under `nohup`, would never arrive.
pub(crate) fn a_signal_that_ends_the_app_makes_it_quit() {
    let quits = Rc::new(Cell::new(0));
    let taken = ending_and_not_ignored();
    quit_on_signals({
        let quits = Rc::clone(&quits);
        move || quits.set(quits.get() + 1)
    });
    for (sent, signal) in (1..).zip(taken) {
        let status = Command::new("kill")
            .args([format!("-{signal}"), std::process::id().to_string()])
            .status()
            .expect("run kill");
        assert!(status.success(), "signal {signal} was sent");
        let limit = Instant::now() + Duration::from_secs(15);
        while quits.get() < sent && Instant::now() < limit {
            if !glib::MainContext::default().iteration(false) {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        assert_eq!(quits.get(), sent, "signal {signal} quits once");
    }
}

#[test]
fn the_signals_the_app_was_started_to_ignore_are_read_from_its_status() {
    let status = "Name:\tmailcal\nSigBlk:\t0000000000000002\nSigIgn:\t0000000000001001\n";
    assert_eq!(ignored_signals(status), Some(0x1001));
    assert_eq!(ignored_signals("Name:\tmailcal\n"), None);
}
