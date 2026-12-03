//! Declared writes and their overlays.

use super::toy::{
    Answer, Change, Folder, INBOX, Intent, Question, Reason, Snapshot, Surface, Toy, page, rows,
};
use crate::{Reply, testing::TestHost};

/// A host on Inbox, showing items 1 to 3.
fn on_inbox() -> TestHost<Toy> {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Select(INBOX));
    host.answer(host.asked(Question::is_page), page(1, 3));
    host
}

fn notices(host: &TestHost<Toy>) -> Vec<Reason> {
    match host.snapshot(Surface::Notices) {
        Snapshot::Notices(notices) => notices.iter().map(|(_, reason)| *reason).collect(),
        other => panic!("not notices: {other:?}"),
    }
}

#[test]
fn a_write_asks_its_question_and_shows_its_overlay_at_once() {
    let mut host = on_inbox();
    let output = host.intent(Intent::Move(2));
    assert_eq!(output.asked.len(), 1);
    assert_eq!(
        output.asked[0].question,
        Question::Move {
            item: 2,
            from: INBOX
        }
    );
    assert_eq!(rows(host.snapshot(Surface::List)), vec![1, 3]);
}

#[test]
fn the_overlay_lives_until_a_read_asked_after_acceptance_lands() {
    let mut host = on_inbox();
    host.intent(Intent::Move(2));
    let write = host.asked(Question::is_move);
    // A change notice before the verdict: its read is asked before the acceptance.
    host.changed(Change::Folder(INBOX));
    let before = host.asked(Question::is_page);
    host.accept(write);
    let after = host.asked(Question::is_page);
    assert!(after > write, "acceptance asks the affected read again");
    assert_ne!(after, before);
    host.answer(before, page(1, 3));
    assert_eq!(rows(host.snapshot(Surface::List)), vec![1, 3]);
    // The server still lists the item: the overlay goes all the same, because this answer was
    // asked after the server applied the write. Server data wins.
    host.answer(after, page(1, 3));
    assert_eq!(rows(host.snapshot(Surface::List)), vec![1, 2, 3]);
    assert_eq!(host.data().overlays().count(), 0);
}

#[test]
fn an_accepted_write_retires_once_its_read_shows_it() {
    let mut host = on_inbox();
    host.intent(Intent::Move(2));
    host.accept(host.asked(Question::is_move));
    host.answer(host.asked(Question::is_page), Answer::Rows(vec![1, 3]));
    assert_eq!(rows(host.snapshot(Surface::List)), vec![1, 3]);
    assert_eq!(host.data().overlays().count(), 0);
}

#[test]
fn an_accepted_write_no_needed_read_shows_retires_at_once() {
    let mut host = on_inbox();
    host.intent(Intent::Move(2));
    host.intent(Intent::Select(Folder(7)));
    host.accept(host.asked(Question::is_move));
    assert_eq!(host.data().overlays().count(), 0);
}

#[test]
fn a_refused_write_drops_its_overlay_and_raises_its_notice() {
    let mut host = on_inbox();
    host.intent(Intent::Move(2));
    let output = host.refuse(host.asked(Question::is_move), Reason::Forbidden);
    assert_eq!(output.changed, vec![Surface::List, Surface::Notices]);
    assert!(
        output.asked.is_empty(),
        "a refusal changed nothing on the server"
    );
    assert_eq!(rows(host.snapshot(Surface::List)), vec![1, 2, 3]);
    assert_eq!(notices(&host), vec![Reason::Forbidden]);
}

#[test]
fn a_notice_is_dismissed_by_its_id() {
    let mut host = on_inbox();
    host.intent(Intent::Move(1));
    host.intent(Intent::Move(2));
    host.refuse(host.open()[0].id, Reason::NotFound);
    host.refuse(host.open()[0].id, Reason::Forbidden);
    let Snapshot::Notices(raised) = host.snapshot(Surface::Notices).clone() else {
        unreachable!()
    };
    host.intent(Intent::Dismiss(raised[0].0));
    assert_eq!(notices(&host), vec![Reason::Forbidden]);
}

#[test]
fn two_writes_to_one_item_own_their_overlays() {
    let mut host = on_inbox();
    host.intent(Intent::Move(2));
    let older = host.asked(Question::is_move);
    host.intent(Intent::Move(2));
    let newer = host.asked(Question::is_move);
    host.refuse(older, Reason::Forbidden);
    assert_eq!(
        rows(host.snapshot(Surface::List)),
        vec![1, 3],
        "the newer write still hides it"
    );
    host.refuse(newer, Reason::Forbidden);
    assert_eq!(rows(host.snapshot(Surface::List)), vec![1, 2, 3]);
}

#[test]
fn a_write_that_failed_in_transport_drops_its_overlay_and_asks_again() {
    let mut host = on_inbox();
    host.intent(Intent::Move(2));
    let output = host.fail(host.asked(Question::is_move), true);
    assert_eq!(
        output.asked.len(),
        1,
        "server data wins: the page is asked again"
    );
    assert_eq!(output.asked[0].question, Question::Page(INBOX));
    assert_eq!(rows(host.snapshot(Surface::List)), vec![1, 2, 3]);
    assert!(
        notices(&host).is_empty(),
        "it may have been applied: no refusal is said"
    );
}

#[test]
fn a_late_verdict_is_ignored() {
    let mut host = on_inbox();
    host.intent(Intent::Move(2));
    let write = host.asked(Question::is_move);
    host.refuse(write, Reason::Forbidden);
    let output = host.reply(write, Reply::Accepted);
    assert!(output.asked.is_empty() && output.changed.is_empty());
}
