//! Messages the server gave no readable arrival for: dated by their `Date` header, and last in
//! the list when that names no instant either.

use mailcal_rules::list_view::{ListSort, ListSortDirection, ListSortKey};

use super::*;

/// `id`, a message of unknown arrival that says it was sent at `sent`.
fn unknown_arrival(id: &str, sent: Option<&str>, thread: Option<&str>) -> AccountMessage {
    let mut message = message(id, id, 0, thread);
    message.received_at = None;
    message.sent_at = sent.map(|raw| raw.parse().unwrap());
    at("a", &message)
}

fn by_date(
    messages: &[AccountMessage],
    mode: ViewMode,
    direction: ListSortDirection,
) -> MailboxListSnapshot {
    let sort = ListSort {
        key: ListSortKey::Date,
        direction,
    };
    build_sorted(messages, &[], &[], vec![], (None, None), mode, sort, ALL)
}

/// Each row's subject and date, in the list's order.
fn dated(snapshot: &MailboxListSnapshot) -> Vec<(&str, &str)> {
    let rows = snapshot.rows.iter().map(|row| match row {
        SnapshotRow::Flat(flat) => (flat.subject.as_str(), flat.date.as_str()),
        SnapshotRow::Thread(thread) => (thread.subject.as_str(), thread.latest_date.as_str()),
    });
    rows.collect()
}

#[test]
fn a_message_of_unknown_arrival_is_placed_and_dated_by_when_it_was_sent() {
    let messages = [
        unknown_arrival("undated", None, None),
        at("a", &message("early", "early", 10, None)),
        unknown_arrival("sent", Some("2026-06-01T09:20:00Z"), None),
        at("a", &message("late", "late", 30, None)),
    ];
    let early = ("early", "2026-06-01T09:10:00Z");
    let sent = ("sent", "2026-06-01T09:20:00Z");
    let late = ("late", "2026-06-01T09:30:00Z");
    let undated = ("undated", "");
    for mode in [ViewMode::Flat, ViewMode::Threaded] {
        let newest = by_date(&messages, mode, ListSortDirection::Descending);
        assert_eq!(dated(&newest), [late, sent, early, undated], "{mode:?}");
        let oldest = by_date(&messages, mode, ListSortDirection::Ascending);
        assert_eq!(dated(&oldest), [early, sent, late, undated], "{mode:?}");
    }
    let found = search_results(&messages, &[], vec![], ViewMode::Flat, ALL);
    assert_eq!(dated(&found), [late, sent, early, undated]);
}

#[test]
fn an_undated_message_neither_places_nor_dates_its_conversation() {
    let messages = [
        unknown_arrival("undated", None, Some("t1")),
        at("a", &message("dated", "dated", 20, Some("t1"))),
        at("a", &message("other", "other", 10, None)),
    ];
    let snapshot = by_date(&messages, ViewMode::Threaded, ListSortDirection::Descending);
    assert_eq!(
        dated(&snapshot),
        [
            ("dated", "2026-06-01T09:20:00Z"),
            ("other", "2026-06-01T09:10:00Z")
        ]
    );
    let SnapshotRow::Thread(thread) = &snapshot.rows[0] else {
        panic!("two messages of one conversation are a thread row");
    };
    let members: Vec<(&str, &str)> = thread
        .messages
        .iter()
        .map(|member| (member.key.as_str(), member.date.as_str()))
        .collect();
    assert_eq!(
        members,
        [("dated", "2026-06-01T09:20:00Z"), ("undated", "")]
    );
}
