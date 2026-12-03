//! Keyed timers and wake-ups.

use std::time::Duration;

use super::toy::{Intent, Job, Key, Toy};
use crate::{Time, testing::TestHost};

#[test]
fn a_timer_fires_once_its_time_has_come() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Type("a"));
    assert_eq!(host.wake_at(), Some(Time::from_millis(300)));
    host.advance(Duration::from_millis(299));
    assert_eq!(host.core().searched, Vec::<&str>::new());
    host.advance(Duration::from_millis(1));
    assert_eq!(host.core().searched, vec!["a"]);
    assert_eq!(host.wake_at(), None);
}

#[test]
fn a_new_timer_under_a_key_replaces_the_old_one() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Type("a"));
    host.advance(Duration::from_millis(200));
    host.intent(Intent::Type("ab"));
    assert_eq!(host.wake_at(), Some(Time::from_millis(500)));
    host.advance(Duration::from_millis(200));
    assert!(
        host.core().searched.is_empty(),
        "the first pause was restarted"
    );
    assert!(host.wake());
    assert_eq!(host.core().searched, vec!["ab"]);
}

#[test]
fn a_timer_that_sets_itself_again_waits_for_the_next_event() {
    fn again(core: &mut Toy, cx: &mut crate::Cx<'_, Toy>) {
        core.notes.push(1);
        cx.after(Key::Pause, Duration::ZERO, again);
    }
    let mut host = TestHost::new(Toy::default());
    let start: Job = Box::new(|io| {
        Box::pin(async move {
            io.update(|_: &mut Toy, cx| cx.after(Key::Pause, Duration::ZERO, again))
                .await;
        })
    });
    host.intent(Intent::Run(Key::Job(1), start));
    assert_eq!(host.core().notes, Vec::<u32>::new());
    assert_eq!(host.wake_at(), Some(host.now()), "due at once");
    host.wake();
    assert_eq!(host.core().notes, vec![1]);
    host.wake();
    assert_eq!(host.core().notes, vec![1, 1]);
}

#[test]
fn time_never_runs_backwards() {
    let mut runtime = crate::Runtime::new(Toy::default(), crate::Id::from_raw(1));
    runtime.tick(Time::from_millis(10_000));
    runtime.intent(Time::from_millis(5), Intent::Type("a"));
    assert_eq!(runtime.data().now(), Time::from_millis(10_000));
    let output = runtime.tick(Time::from_millis(10_299));
    assert_eq!(output.wake_at, Some(Time::from_millis(10_300)));
}
