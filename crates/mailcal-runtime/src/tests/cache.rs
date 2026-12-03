//! The answers kept for queries that left the needs: never one a change may have overtaken.

use super::toy::{ARCHIVE, Change, INBOX, Intent, Question, Surface, Toy, list_status, page, rows};
use crate::{Status, testing::TestHost};

/// Inbox shows items 1 and 2; item 2 is moved, then the person goes to Archive.
fn moved_then_left() -> (TestHost<Toy>, crate::Id) {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Select(INBOX));
    host.answer(host.asked(Question::is_page), page(1, 2));
    host.intent(Intent::Move(2));
    let write = host.asked(Question::is_move);
    host.intent(Intent::Select(ARCHIVE));
    (host, write)
}

#[test]
fn an_accepted_move_is_not_undone_by_the_page_kept_from_before() {
    let (mut host, write) = moved_then_left();
    host.accept(write);
    assert_eq!(
        host.data().overlays().count(),
        0,
        "nothing on screen needs it"
    );
    host.intent(Intent::Select(INBOX));
    assert_eq!(rows(host.snapshot(Surface::List)), Vec::<u32>::new());
    assert_eq!(list_status(host.snapshot(Surface::List)), Status::Loading);
}

#[test]
fn a_change_while_a_query_is_away_forgets_its_kept_answer() {
    let (mut host, _) = moved_then_left();
    host.changed(Change::Folder(INBOX));
    host.intent(Intent::Select(INBOX));
    assert_eq!(rows(host.snapshot(Surface::List)), Vec::<u32>::new());
}

#[test]
fn a_reconnect_while_a_query_is_away_forgets_its_kept_answer() {
    let (mut host, _) = moved_then_left();
    host.reconnected();
    host.intent(Intent::Select(INBOX));
    assert_eq!(rows(host.snapshot(Surface::List)), Vec::<u32>::new());
}

#[test]
fn a_change_elsewhere_keeps_the_kept_answer() {
    let (mut host, _) = moved_then_left();
    host.changed(Change::Folder(ARCHIVE));
    host.intent(Intent::Select(INBOX));
    assert_eq!(
        rows(host.snapshot(Surface::List)),
        vec![1],
        "item 2 still pending"
    );
}

#[test]
fn a_page_a_change_overtook_is_not_kept_when_the_query_leaves() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Select(INBOX));
    host.answer(host.asked(Question::is_page), page(1, 2));
    host.intent(Intent::Move(2));
    host.accept(host.asked(Question::is_move)); // the page is asked again
    host.intent(Intent::Select(ARCHIVE)); // before the fresh page came
    host.intent(Intent::Select(INBOX));
    assert_eq!(rows(host.snapshot(Surface::List)), Vec::<u32>::new());
}
