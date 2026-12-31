//! The wait on a real core and a real main loop. The environment chooses the feed as the core
//! starts, so the core that offers it runs in a process of its own.

use std::{
    process::Command,
    sync::Arc,
    time::{Duration, Instant},
};

use futures::FutureExt;
use gtk::glib;
use mailcal_bindings::{Intent, LogLevel, Logger, MailcalApp, Observer, Surface};

use super::FeedWait;
use crate::ui::{AppInput, mailbox_snapshot::HeldSnapshot};

struct Silent;

impl Logger for Silent {
    fn log(&self, _level: LogLevel, _target: String, _message: String) {}
}

impl Observer for Silent {
    fn surface_changed(&self, _surface: Surface) {}
}

fn core() -> Arc<MailcalApp> {
    MailcalApp::new_demo(
        Box::new(Silent),
        Box::new(Silent),
        LogLevel::Error,
        "Etc/UTC".to_owned(),
    )
}

/// The main loop, turned until an input arrives or `limit` has passed. Answers the input, and how
/// often the loop came round while it waited.
fn turn(
    context: &glib::MainContext,
    received: &relm4::Receiver<AppInput>,
    limit: Duration,
) -> (Option<AppInput>, u32) {
    let until = Instant::now() + limit;
    let mut turns = 0;
    while Instant::now() < until {
        context.iteration(false);
        turns += 1;
        if let Some(input) = received.recv().now_or_never().flatten() {
            return (Some(input), turns);
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    (None, turns)
}

#[test]
fn a_core_that_offers_no_feed_is_not_waited_for() {
    let app = core();
    let held = HeldSnapshot::new(app.mailbox_list());
    let (input, _received) = relm4::channel();
    assert!(FeedWait::begin(&app, &held, &input).is_none());
}

#[test]
fn the_feed_is_followed_until_it_is_stopped() {
    let run = Command::new(std::env::current_exe().expect("this test's binary"))
        .args(["--exact", "--ignored"])
        .arg("ui::list_feed::tests::in_a_core_that_offers_the_feed")
        .env("MAILCAL_LIST_FEED", "drawn")
        .output()
        .expect("run this test's binary");
    let said = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success() && said.contains("1 passed"),
        "{said}{}",
        String::from_utf8_lossy(&run.stderr)
    );
}

#[test]
#[ignore = "run by the test above, with the environment a core that offers the feed needs"]
fn in_a_core_that_offers_the_feed() {
    const QUIET: Duration = Duration::from_millis(500);
    const PROMPT: Duration = Duration::from_secs(20);
    let app = core();
    let context = glib::MainContext::new();
    let (input, received) = relm4::channel();
    let mut held = HeldSnapshot::new(app.mailbox_list());
    context
        .with_thread_default(|| {
            let mut wait = FeedWait::begin(&app, &held, &input).expect("the feed is offered");
            app.dispatch(Intent::RefreshMail);
            // Until the sample mail is in and nothing has changed for a while.
            let until = Instant::now() + PROMPT;
            loop {
                assert!(Instant::now() < until, "the feed never comes to rest");
                let limit = if held.rows.is_empty() { PROMPT } else { QUIET };
                match turn(&context, &received, limit) {
                    (Some(AppInput::ListFed(update)), _) => {
                        held.take_in(*update);
                        // As a signal of the mail list does.
                        held.replace(app.mailbox_list());
                        wait.ask(held.seen(), &input);
                    }
                    (Some(other), _) => panic!("{other:?} is not the feed's"),
                    (None, turns) => {
                        assert!(turns > 20, "the loop stood still: {turns} turns");
                        held.replace(app.mailbox_list());
                        break;
                    }
                }
            }
            assert!(!held.rows.is_empty() && held.is_fed());
            assert_eq!(held.rows.len(), app.mailbox_list().rows.len());

            wait.stop();
            app.dispatch(Intent::ShowMore);
            assert!(turn(&context, &received, QUIET).0.is_none());
            wait.ask(held.seen(), &input);
            assert!(
                turn(&context, &received, QUIET).0.is_none(),
                "the end is the end"
            );
        })
        .expect("the context is this thread's");
}
