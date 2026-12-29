//! What counts as a difference between two lists, and what is explained.

use engine_api::AccountId;
use engine_core::mail::Message;
use mailcal_viewmodel::{AccountMessage, message_row};

use super::*;
use crate::{list_feed::host_fake::at, tests_fakes::message};

/// The rows of messages given as `(key, minute)`, in that order.
fn rows(messages: &[(&str, usize)]) -> Vec<SnapshotRow> {
    messages.iter().map(|one| row(&received(one))).collect()
}

fn received((key, minute): &(&str, usize)) -> Message {
    at(message(key, "a", "Subject"), *minute)
}

fn row(message: &Message) -> SnapshotRow {
    let account = AccountId::try_from("acct").unwrap();
    message_row(&AccountMessage {
        row: std::sync::Arc::new(engine_api::MailListRow::project(&account, message)),
        in_scope: true,
        outgoing: false,
    })
}

/// `agree, differ, removal` of a screen and a feed, each with whether it goes on.
fn counts(
    screen: (&[SnapshotRow], bool),
    feed: (&[SnapshotRow], bool),
    under_way: &[&str],
) -> [usize; 3] {
    let key = |key: &&str| ("acct".to_owned(), (*key).to_owned());
    let under_way = under_way.iter().map(key).collect();
    let one = compare(screen, feed, &under_way);
    [one.agree, one.differ, one.removal]
}

#[test]
fn a_row_missing_changed_or_moved_is_one_difference() {
    let screen = rows(&[("c", 3), ("b", 2), ("a", 1)]);
    assert_eq!(counts((&screen, false), (&screen, false), &[]), [3, 0, 0]);
    let missing = rows(&[("c", 3), ("a", 1)]);
    assert_eq!(counts((&screen, false), (&missing, false), &[]), [2, 1, 0]);
    assert_eq!(counts((&missing, false), (&screen, false), &[]), [2, 1, 0]);
    let mut changed = screen.clone();
    let SnapshotRow::Flat(row) = &mut changed[1] else {
        unreachable!()
    };
    row.flagged = true;
    assert_eq!(counts((&screen, false), (&changed, false), &[]), [2, 1, 0]);
    let moved = rows(&[("c", 3), ("a", 1), ("b", 2)]);
    assert_eq!(counts((&moved, false), (&screen, false), &[]), [2, 1, 0]);
}

#[test]
fn rows_past_the_end_of_the_shorter_list_are_not_compared() {
    let long = rows(&[("e", 5), ("d", 4), ("c", 3), ("b", 2), ("a", 1)]);
    // The screen stops within the minute of `c`, so what else that minute holds is not known.
    assert_eq!(counts((&long[..3], true), (&long, false), &[]), [2, 0, 0]);
    assert_eq!(counts((&long, false), (&long[..3], true), &[]), [2, 0, 0]);
    // A list that says it is whole and is not is a difference.
    assert_eq!(counts((&long[..3], false), (&long, false), &[])[1], 2);
    assert_eq!(counts((&[], true), (&long, false), &[]), [0; 3]);
}

#[test]
fn a_difference_is_a_removals_only_where_the_row_holds_its_message() {
    let screen = rows(&[("c", 3), ("b", 2), ("a", 1)]);
    let feed = rows(&[("c", 3)]);
    assert_eq!(counts((&screen, false), (&feed, false), &["b"]), [1, 1, 1]);
}
