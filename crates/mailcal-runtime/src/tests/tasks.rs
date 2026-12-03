//! Keyed tasks.

use std::{future::Future, pin::Pin};

use super::{
    combinators::{Race, Unordered, job},
    toy::{Answer, INBOX, Intent, Key, Question, Reason, Seen, Surface, Toy, page, rows},
};
use crate::{Io, testing::TestHost};

fn note(io: &Io<Toy>, n: u32) -> impl Future<Output = ()> + use<> {
    io.update(move |core: &mut Toy, _| core.notes.push(n))
}

#[test]
fn a_task_asks_then_reads_state_through_an_update() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Select(INBOX));
    host.answer(host.asked(Question::is_page), page(1, 3));
    host.intent(Intent::Archive(1));
    let members = host.asked(|q| *q == Question::Members(1));
    let output = host.answer(members, Answer::Rows(vec![1, 2]));
    assert_eq!(output.asked.len(), 2, "both moves in one batch: {output:?}");
    assert_eq!(
        host.core().seen,
        vec![Seen {
            item: 1,
            members: Some(vec![1, 2])
        }]
    );
    assert_eq!(rows(host.snapshot(Surface::List)), vec![3]);
    let moves: Vec<_> = host.open().iter().map(|a| a.id).collect();
    host.refuse(moves[0], Reason::NotFound);
    assert_eq!(rows(host.snapshot(Surface::List)), vec![1, 3]);
}

#[test]
fn a_new_task_under_a_key_aborts_the_old_one() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Archive(1));
    let first = host.asked(|q| *q == Question::Members(1));
    host.intent(Intent::Archive(1));
    let second = host.asked(|q| *q == Question::Members(1));
    assert!(second > first);
    assert_eq!(
        host.runtime().awaiting(),
        (0, 1, 1),
        "the old task left no entry"
    );
    host.answer(first, Answer::Rows(vec![7]));
    assert_eq!(host.core().seen, [], "an aborted task is never resumed");
    host.answer(second, Answer::Rows(vec![8]));
    assert_eq!(
        host.core().seen,
        vec![Seen {
            item: 1,
            members: Some(vec![8])
        }]
    );
    assert_eq!(host.runtime().awaiting(), (0, 0, 0));
}

#[test]
fn tasks_under_different_keys_run_side_by_side() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Archive(1));
    host.intent(Intent::Archive(2));
    host.answer(
        host.asked(|q| *q == Question::Members(1)),
        Answer::Rows(vec![]),
    );
    host.answer(
        host.asked(|q| *q == Question::Members(2)),
        Answer::Rows(vec![]),
    );
    let items: Vec<u32> = host.core().seen.iter().map(|s| s.item).collect();
    assert_eq!(items, vec![1, 2]);
}

#[test]
fn an_aborted_tasks_late_answer_is_ignored_quietly() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Archive(1));
    let id = host.asked(|q| *q == Question::Members(1));
    host.intent(Intent::Abort(Key::Archive(1)));
    assert_eq!(host.runtime().awaiting(), (0, 0, 0));
    let output = host.answer(id, Answer::Rows(vec![1]));
    assert!(output.asked.is_empty() && output.changed.is_empty());
    assert_eq!(host.core().seen, []);
}

#[test]
fn a_task_runs_until_its_first_question_in_the_event_that_started_it() {
    let mut host = TestHost::new(Toy::default());
    let output = host.intent(Intent::Run(
        Key::Job(1),
        job(|io| async move {
            note(&io, 1).await;
            note(&io, 2).await;
            io.ask(Question::Part(1, 0)).await;
            note(&io, 3).await;
        }),
    ));
    assert_eq!(output.asked.len(), 1);
    assert_eq!(host.core().notes, vec![1, 2]);
    host.answer(
        host.asked(|q| *q == Question::Part(1, 0)),
        Answer::Rows(vec![]),
    );
    assert_eq!(host.core().notes, vec![1, 2, 3]);
    assert_eq!(host.runtime().awaiting(), (0, 0, 0));
}

#[test]
fn a_task_that_restarts_its_own_key_ends_there() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Run(
        Key::Job(1),
        job(|io| async move {
            io.update(|_: &mut Toy, cx| {
                cx.task(Key::Job(1), |io| async move { note(&io, 2).await });
            })
            .await;
            note(&io, 1).await; // never reached: the update aborted this task
        }),
    ));
    assert_eq!(host.core().notes, vec![2]);
    assert_eq!(host.runtime().awaiting(), (0, 0, 0));
}

#[test]
fn an_update_queued_beside_one_that_aborts_the_task_never_runs() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Run(
        Key::Job(1),
        job(|io| async move {
            let restart = io.update(|_: &mut Toy, cx| {
                cx.task(Key::Job(1), |io| async move { note(&io, 2).await });
            });
            let after = note(&io, 99);
            let both: Vec<Pin<Box<dyn Future<Output = ()>>>> =
                vec![Box::pin(restart), Box::pin(after)];
            Unordered::new(both).await;
        }),
    ));
    assert_eq!(host.core().notes, vec![2]);
}

#[test]
fn a_task_awaits_many_questions_at_once_through_a_combinator_that_honours_wakers() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Run(
        Key::Job(1),
        job(|io| async move {
            let asks: Vec<Pin<Box<dyn Future<Output = _>>>> = (0..40)
                .map(|part| {
                    Box::pin(io.ask(Question::Part(1, part))) as Pin<Box<dyn Future<Output = _>>>
                })
                .collect();
            let replies = Unordered::new(asks).await;
            note(&io, u32::try_from(replies.len()).unwrap()).await;
        }),
    ));
    assert_eq!(host.open().len(), 40);
    let mut ids: Vec<_> = host.open().iter().map(|a| a.id).collect();
    ids.reverse();
    ids.rotate_left(17);
    for id in ids {
        assert_eq!(host.answer(id, Answer::Rows(vec![])).evicted, []);
    }
    assert_eq!(host.core().notes, vec![40]);
    assert_eq!(host.runtime().awaiting(), (0, 0, 0));
}

#[test]
fn a_task_spawned_by_a_task_runs_in_the_same_event() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Run(
        Key::Job(1),
        job(|io| async move {
            io.update(|_: &mut Toy, cx| {
                cx.task(Key::Job(2), |io| async move {
                    io.ask(Question::Part(2, 0)).await;
                    note(&io, 2).await;
                });
            })
            .await;
            note(&io, 1).await;
        }),
    ));
    assert_eq!(host.core().notes, vec![1]);
    host.answer(
        host.asked(|q| *q == Question::Part(2, 0)),
        Answer::Rows(vec![]),
    );
    assert_eq!(host.core().notes, vec![1, 2]);
}

#[test]
#[should_panic(expected = "evicted")]
fn a_task_awaiting_a_foreign_future_panics_in_a_debug_build() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Run(
        Key::Job(1),
        job(|_| std::future::pending::<()>()),
    ));
}

#[test]
fn a_task_awaiting_a_foreign_future_is_evicted_and_listed() {
    let mut host = TestHost::new(Toy::default());
    host.quiet();
    let output = host.intent(Intent::Run(
        Key::Job(1),
        job(|io| async move {
            note(&io, 1).await;
            std::future::pending::<()>().await;
        }),
    ));
    assert_eq!(output.evicted, vec![Key::Job(1)]);
    assert_eq!(host.core().notes, vec![1]);
    assert_eq!(
        host.runtime().awaiting(),
        (0, 0, 0),
        "nothing could resume it"
    );
}

#[test]
fn a_task_that_only_ever_updates_is_evicted() {
    let mut host = TestHost::new(Toy::default());
    host.quiet();
    let output = host.intent(Intent::Run(
        Key::Job(1),
        job(|io| async move {
            loop {
                io.update(|_: &mut Toy, _| ()).await;
            }
        }),
    ));
    assert_eq!(output.evicted, vec![Key::Job(1)]);
    assert_eq!(host.runtime().awaiting(), (0, 0, 0));
}

#[test]
fn a_task_that_wakes_itself_forever_is_evicted() {
    let mut host = TestHost::new(Toy::default());
    host.quiet();
    let spin = std::future::poll_fn(|cx| {
        cx.waker().wake_by_ref();
        std::task::Poll::<()>::Pending
    });
    let output = host.intent(Intent::Run(Key::Job(1), job(move |_| spin)));
    assert_eq!(output.evicted, vec![Key::Job(1)]);
}

#[test]
fn a_question_a_task_dropped_leaves_the_registry_and_its_answer_is_ignored() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Run(
        Key::Job(1),
        job(|io| async move {
            let first = io.ask(Question::Part(1, 0));
            let second = io.ask(Question::Part(1, 1));
            Race(Some(first), Some(second)).await;
            note(&io, 1).await;
        }),
    ));
    assert_eq!(host.open().len(), 2, "both asked: {:?}", host.open());
    assert_eq!(host.runtime().awaiting(), (0, 2, 1));
    host.answer(
        host.asked(|q| *q == Question::Part(1, 0)),
        Answer::Rows(vec![]),
    );
    assert_eq!(host.core().notes, vec![1]);
    assert_eq!(host.runtime().awaiting(), (0, 0, 0));
    let output = host.answer(
        host.asked(|q| *q == Question::Part(1, 1)),
        Answer::Rows(vec![]),
    );
    assert!(output.asked.is_empty() && output.changed.is_empty());
}

#[test]
fn a_task_loops_over_many_updates_without_being_evicted() {
    let mut host = TestHost::new(Toy::default());
    let output = host.intent(Intent::Run(
        Key::Job(1),
        job(|io| async move {
            for n in 0..600 {
                note(&io, n).await;
            }
        }),
    ));
    assert_eq!(output.evicted, []);
    assert_eq!(host.core().notes.len(), 600);
}

fn write_and_note(item: u32) -> super::toy::Job {
    job(move |io| async move {
        let outcome = io
            .write(
                Question::Move { item, from: INBOX },
                super::toy::Change::Folder(INBOX),
                move |write| {
                    write
                        .showing(super::toy::Hidden(item))
                        .if_refused(super::toy::Notice)
                        .if_failed(|| super::toy::Notice(Reason::Unknown));
                },
            )
            .await;
        let n = match outcome {
            crate::Outcome::Accepted => 1,
            crate::Outcome::Refused => 2,
            crate::Outcome::Failed => 3,
        };
        note(&io, n).await;
    })
}

#[test]
fn a_task_awaits_how_its_write_was_settled() {
    for (reply, expected, overlays_after) in [
        (crate::Reply::Accepted, 1, 1),
        (crate::Reply::Refused(Reason::Forbidden), 2, 0),
        (crate::Reply::Failed { retryable: true }, 3, 0),
    ] {
        let mut host = TestHost::new(Toy::default());
        host.intent(Intent::Select(INBOX));
        host.answer(host.asked(Question::is_page), page(1, 3));
        host.intent(Intent::Run(Key::Job(1), write_and_note(2)));
        assert_eq!(rows(host.snapshot(Surface::List)), vec![1, 3]);
        assert_eq!(host.runtime().awaiting(), (0, 0, 1), "waiting on the write");
        let notices = usize::from(expected != 1);
        host.reply(host.asked(Question::is_move), reply);
        assert_eq!(host.core().notes, vec![expected]);
        assert_eq!(
            host.data().overlays().count(),
            overlays_after,
            "the overlay as for any write"
        );
        assert_eq!(
            host.data().notices().count(),
            notices,
            "the notice as for any write"
        );
        assert_eq!(
            host.runtime().awaiting(),
            (usize::from(expected != 2), 0, 0)
        );
    }
}

#[test]
fn an_aborted_task_never_hears_its_writes_outcome() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Select(INBOX));
    host.answer(host.asked(Question::is_page), page(1, 3));
    host.intent(Intent::Run(Key::Job(1), write_and_note(2)));
    host.intent(Intent::Abort(Key::Job(1)));
    assert_eq!(
        rows(host.snapshot(Surface::List)),
        vec![1, 3],
        "the write still pends"
    );
    host.accept(host.asked(Question::is_move));
    assert_eq!(host.core().notes, Vec::<u32>::new());
}
