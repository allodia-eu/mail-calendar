//! Declared reads.

use std::time::Duration;

use super::toy::{
    ARCHIVE, Answer, Change, Folder, INBOX, Intent, Query, Question, Surface, Toy, list_status,
    page, rows,
};
use crate::{Id, Status, testing::TestHost};

#[test]
fn a_page_for_a_folder_the_person_left_is_dropped() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Select(INBOX));
    let inbox = host.asked(Question::is_page);
    host.intent(Intent::Select(ARCHIVE));
    host.answer(inbox, page(1, 3));
    assert_eq!(rows(host.snapshot(Surface::List)), Vec::<u32>::new());
    assert_eq!(list_status(host.snapshot(Surface::List)), Status::Loading);
}

#[test]
fn an_older_answer_for_a_folder_wanted_again_is_dropped() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Select(INBOX));
    let first = host.asked(Question::is_page);
    host.intent(Intent::Select(ARCHIVE));
    host.intent(Intent::Select(INBOX));
    let second = host.asked(Question::is_page);
    assert_ne!(first, second);
    host.answer(second, page(1, 2));
    host.answer(first, page(1, 3)); // same query, asked before it left the needs
    assert_eq!(rows(host.snapshot(Surface::List)), vec![1, 2]);
}

#[test]
fn two_surfaces_needing_one_query_share_one_question() {
    let mut host = TestHost::new(Toy::default());
    let asked = &host.intent(Intent::Select(INBOX)).asked;
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(asked[0].question, Question::Page(INBOX));
}

#[test]
fn the_questions_of_one_event_travel_in_one_batch() {
    let mut host = TestHost::new(Toy::with_folder_pane());
    let first: Vec<_> = host
        .last()
        .asked
        .iter()
        .map(|a| a.question.clone())
        .collect();
    assert_eq!(first, vec![Question::Folders]);
    host.intent(Intent::Select(INBOX));
    for id in [Question::Folders, Question::Page(INBOX)].map(|q| host.asked(|asked| *asked == q)) {
        host.answer(id, page(1, 1));
    }
    host.reconnected();
    let again: Vec<_> = host
        .last()
        .asked
        .iter()
        .map(|a| a.question.clone())
        .collect();
    assert_eq!(again, vec![Question::Folders, Question::Page(INBOX)]);
}

#[test]
fn a_need_that_stays_is_not_asked_again() {
    let mut host = TestHost::new(Toy::with_folder_pane());
    let folders = host.asked(|q| *q == Question::Folders);
    host.answer(folders, Answer::Folders(vec![INBOX]));
    assert!(
        host.intent(Intent::Select(INBOX))
            .asked
            .iter()
            .all(|a| a.question != Question::Folders)
    );
}

#[test]
fn a_change_notice_asks_again_at_once_when_nothing_is_in_flight() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Select(INBOX));
    host.answer(host.asked(Question::is_page), page(1, 3));
    host.changed(Change::Folder(ARCHIVE)); // another folder: nothing to ask
    assert_eq!(host.last().asked, []);
    let asked = host.changed(Change::Folder(INBOX)).asked.clone();
    assert_eq!(asked.len(), 1);
    host.answer(asked[0].id, page(1, 2));
    assert_eq!(rows(host.snapshot(Surface::List)), vec![1, 2]);
}

#[test]
fn a_read_a_change_overtook_lands_and_is_asked_again_once_it_returns() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Select(INBOX));
    let before = host.asked(Question::is_page);
    let output = host.changed(Change::Folder(INBOX));
    assert_eq!(output.asked, [], "one request in flight per query");
    let output = host.answer(before, page(1, 3)).asked.clone();
    assert_eq!(
        rows(host.snapshot(Surface::List)),
        vec![1, 2, 3],
        "newer than nothing"
    );
    assert_eq!(output.len(), 1, "asked again at once");
    assert!(host.data().read(&Query::Page(INBOX)).unwrap().asking);
    host.answer(output[0].id, page(1, 2));
    assert_eq!(rows(host.snapshot(Surface::List)), vec![1, 2]);
}

#[test]
fn a_failure_of_a_read_a_change_overtook_is_asked_again_at_once_not_after_a_pause() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Select(INBOX));
    let before = host.asked(Question::is_page);
    host.changed(Change::Folder(INBOX));
    let output = host.fail(before, true);
    assert_eq!(output.asked.len(), 1);
    assert_eq!(output.wake_at, None, "no retry planned");
    assert_eq!(
        list_status(host.snapshot(Surface::List)),
        Status::Failed { retryable: true }
    );
}

#[test]
fn a_query_that_comes_back_shows_its_last_answer_while_it_is_asked_again() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Select(INBOX));
    host.answer(host.asked(Question::is_page), page(1, 2));
    host.intent(Intent::Select(ARCHIVE));
    let output = host.intent(Intent::Select(INBOX)).asked.clone();
    assert_eq!(output.len(), 1);
    assert_eq!(rows(host.snapshot(Surface::List)), vec![1, 2]);
    assert_eq!(list_status(host.snapshot(Surface::List)), Status::Loading);
    host.answer(output[0].id, page(1, 3));
    assert_eq!(rows(host.snapshot(Surface::List)), vec![1, 2, 3]);
    assert_eq!(list_status(host.snapshot(Surface::List)), Status::Ready);
}

#[test]
fn only_the_last_sixteen_queries_that_left_are_kept() {
    let mut host = TestHost::new(Toy::default());
    for folder in 0..=16 {
        host.intent(Intent::Select(Folder(folder)));
        host.answer(host.asked(Question::is_page), page(u32::from(folder), 1));
    }
    host.intent(Intent::Leave);
    host.intent(Intent::Select(Folder(0)));
    assert_eq!(
        rows(host.snapshot(Surface::List)),
        Vec::<u32>::new(),
        "the oldest went"
    );
    host.intent(Intent::Select(Folder(1)));
    assert_eq!(rows(host.snapshot(Surface::List)), vec![1]);
}

#[test]
fn the_host_gives_the_first_id() {
    let host = TestHost::with_first_id(Toy::with_folder_pane(), Id::from_raw(1_700_000_000_000));
    assert_eq!(host.last().asked[0].id, Id::from_raw(1_700_000_000_000));
}

#[test]
fn an_answer_stays_on_screen_while_it_is_asked_again() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Select(INBOX));
    host.answer(host.asked(Question::is_page), page(1, 2));
    host.changed(Change::Folder(INBOX));
    assert_eq!(rows(host.snapshot(Surface::List)), vec![1, 2]);
    assert_eq!(list_status(host.snapshot(Surface::List)), Status::Ready);
}

#[test]
fn reconnected_asks_every_need_again_and_leaves_requests_in_flight_alone() {
    let mut host = TestHost::new(Toy::with_folder_pane());
    host.intent(Intent::Select(INBOX));
    let page_before = host.asked(Question::is_page);
    host.answer(
        host.asked(|q| *q == Question::Folders),
        Answer::Folders(vec![INBOX]),
    );
    let asked: Vec<_> = host
        .reconnected()
        .asked
        .iter()
        .map(|a| a.question.clone())
        .collect();
    assert_eq!(
        asked,
        vec![Question::Folders],
        "the page is still in flight"
    );
    let asked: Vec<_> = host
        .answer(page_before, page(1, 3))
        .asked
        .iter()
        .map(|a| a.question.clone())
        .collect();
    assert_eq!(rows(host.snapshot(Surface::List)), vec![1, 2, 3]);
    assert_eq!(
        asked,
        vec![Question::Page(INBOX)],
        "asked again once it returned"
    );
}

#[test]
fn an_unneeded_read_frees_its_cache_and_request() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Select(INBOX));
    host.answer(host.asked(Question::is_page), page(1, 2));
    host.intent(Intent::Select(ARCHIVE));
    assert!(host.data().read(&super::toy::Query::Page(INBOX)).is_none());
    host.intent(Intent::Leave);
    assert_eq!(host.runtime().awaiting(), (0, 0, 0));
}

#[test]
fn an_answer_to_an_unknown_id_is_ignored() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Select(INBOX));
    let output = host.answer(Id::from_raw(999), page(1, 1));
    assert!(output.asked.is_empty() && output.changed.is_empty());
}

#[test]
fn a_retryable_failure_is_asked_again_after_a_backoff() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Select(INBOX));
    host.fail(host.asked(Question::is_page), true);
    assert_eq!(
        list_status(host.snapshot(Surface::List)),
        Status::Failed { retryable: true }
    );
    assert_eq!(host.wake_at().map(crate::Time::as_millis), Some(1_000));
    assert_eq!(host.advance(Duration::from_millis(999)).asked, []);
    let retry = host.advance(Duration::from_millis(1)).asked.clone();
    assert_eq!(retry.len(), 1);
    host.fail(retry[0].id, true);
    assert_eq!(
        host.wake_at().map(crate::Time::as_millis),
        Some(3_000),
        "doubles"
    );
    host.wake();
    host.answer(host.asked(Question::is_page), page(1, 1));
    assert_eq!(list_status(host.snapshot(Surface::List)), Status::Ready);
    assert_eq!(host.wake_at(), None);
}

#[test]
fn the_backoff_doubles_up_to_a_minute() {
    let pauses: Vec<u128> = (1..=9)
        .map(|n| crate::wire::backoff(n).as_millis())
        .collect();
    assert_eq!(
        pauses,
        vec![
            1_000, 2_000, 4_000, 8_000, 16_000, 32_000, 60_000, 60_000, 60_000
        ]
    );
    assert_eq!(crate::wire::backoff(u32::MAX).as_millis(), 60_000);
}

#[test]
fn a_failure_that_is_not_retryable_waits_for_a_change() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Select(INBOX));
    host.fail(host.asked(Question::is_page), false);
    assert_eq!(host.wake_at(), None);
    assert_eq!(host.advance(Duration::from_secs(600)).asked, []);
    assert_eq!(host.changed(Change::Folder(INBOX)).asked.len(), 1);
}

#[test]
fn a_surface_is_announced_only_when_its_snapshot_changed() {
    let mut host = TestHost::new(Toy::default());
    assert_eq!(
        host.last().changed,
        vec![Surface::Folders, Surface::List, Surface::Notices],
        "the first event announces every surface"
    );
    assert_eq!(
        host.intent(Intent::Select(INBOX)).changed,
        vec![Surface::List]
    );
    let id = host.asked(Question::is_page);
    host.changed(Change::Folder(Folder(9)));
    assert_eq!(host.last().changed, []);
    assert_eq!(host.answer(id, page(1, 1)).changed, vec![Surface::List]);
}

#[test]
fn a_change_restarts_the_backoff() {
    let mut host = TestHost::new(Toy::default());
    host.intent(Intent::Select(INBOX));
    host.fail(host.asked(Question::is_page), true);
    host.wake(); // asked again after a second
    let retry = host.asked(Question::is_page);
    host.changed(Change::Folder(INBOX)); // while the retry is in flight
    host.fail(retry, true); // overtaken: asked again at once
    let now = host.now();
    host.fail(host.asked(Question::is_page), true);
    assert_eq!(
        host.wake_at(),
        Some(now.after(Duration::from_secs(2))),
        "two failures since the change"
    );
}

#[test]
#[should_panic(expected = "below 2^53")]
fn a_first_id_a_javascript_number_cannot_hold_is_refused() {
    let _ = crate::Runtime::new(Toy::default(), Id::from_raw(Id::LIMIT));
}
