//! Keyed tasks.

use std::{
    future::Future,
    pin::Pin,
    task::{Context, Poll},
};

use super::toy::{
    Answer, INBOX, Intent, Job, Key, Question, Reason, Seen, Surface, Toy, page, rows,
};
use crate::{Io, testing::TestHost};

fn job<F: Future<Output = ()> + 'static>(f: impl FnOnce(Io<Toy>) -> F + 'static) -> Job {
    Box::new(move |io| Box::pin(f(io)))
}

fn note(io: &Io<Toy>, n: u32) -> impl Future<Output = ()> + use<> {
    io.update(move |core: &mut Toy, _| core.notes.push(n))
}

/// Resolves with the first of two futures, dropping the other.
struct Race<A, B>(Option<A>, Option<B>);

impl<A: Future + Unpin, B: Future<Output = A::Output> + Unpin> Future for Race<A, B> {
    type Output = A::Output;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<A::Output> {
        let this = &mut *self;
        if let Some(Poll::Ready(out)) = this.0.as_mut().map(|a| Pin::new(a).poll(cx)) {
            this.1 = None;
            return Poll::Ready(out);
        }
        if let Some(Poll::Ready(out)) = this.1.as_mut().map(|b| Pin::new(b).poll(cx)) {
            this.0 = None;
            return Poll::Ready(out);
        }
        Poll::Pending
    }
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
    assert!(
        host.core().seen.is_empty(),
        "an aborted task is never resumed"
    );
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
            io.ask(Question::Members(9)).await;
            note(&io, 3).await;
        }),
    ));
    assert_eq!(output.asked.len(), 1);
    assert_eq!(host.core().notes, vec![1, 2]);
    host.answer(
        host.asked(|q| *q == Question::Members(9)),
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
fn a_task_awaiting_a_foreign_future_is_evicted() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Run(
        Key::Job(1),
        job(|io| async move {
            note(&io, 1).await;
            std::future::pending::<()>().await;
        }),
    ));
    assert_eq!(host.core().notes, vec![1]);
    assert_eq!(
        host.runtime().awaiting(),
        (0, 0, 0),
        "nothing could resume it"
    );
}

#[test]
fn a_task_left_waiting_on_a_question_it_dropped_is_evicted() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Run(
        Key::Job(1),
        job(|io| async move {
            let first = io.ask(Question::Members(1));
            let second = io.ask(Question::Members(2));
            Race(Some(first), Some(second)).await;
            note(&io, 1).await;
            std::future::pending::<()>().await;
        }),
    ));
    assert_eq!(host.open().len(), 2, "both asked: {:?}", host.open());
    assert_eq!(host.runtime().awaiting(), (0, 2, 1));
    host.answer(
        host.asked(|q| *q == Question::Members(1)),
        Answer::Rows(vec![]),
    );
    assert_eq!(host.core().notes, vec![1]);
    assert_eq!(
        host.runtime().awaiting(),
        (0, 0, 0),
        "the dropped question left the registry, and the task with it"
    );
    let output = host.answer(
        host.asked(|q| *q == Question::Members(2)),
        Answer::Rows(vec![]),
    );
    assert!(output.asked.is_empty() && output.changed.is_empty());
}
