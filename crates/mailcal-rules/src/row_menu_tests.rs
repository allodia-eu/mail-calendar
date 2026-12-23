//! The row menu over the three conversations `docs/row-actions.md` is written against: one whose
//! newest message was received, one whose newest was sent, and one whose newest is a draft.

use engine_core::mail::{Keyword, SystemKeyword};

use super::*;
use crate::test_list::{List, Mail, mail, marked, row_menu, row_menu_offering, threaded_in};

fn threaded(messages: &[Mail]) -> List {
    threaded_in("inbox", messages)
}

fn thread(id: &str) -> MenuRow {
    MenuRow::Thread {
        account: "a".to_owned(),
        thread_id: id.to_owned(),
    }
}

fn message(key: &str) -> MenuRow {
    MenuRow::Message {
        account: "a".to_owned(),
        key: key.to_owned(),
    }
}

/// The item for `action`, which the menu must hold.
fn find(menu: &RowMenu, action: RowAction) -> &RowMenuItem {
    menu.sections
        .iter()
        .flatten()
        .find(|item| item.action == action)
        .unwrap_or_else(|| panic!("no {action:?} in {menu:?}"))
}

fn has(menu: &RowMenu, action: RowAction) -> bool {
    menu.sections
        .iter()
        .flatten()
        .any(|item| item.action == action)
}

fn target(menu: &RowMenu, action: RowAction) -> Option<(&str, MessageKind)> {
    find(menu, action)
        .target
        .as_ref()
        .map(|m| (m.key.as_str(), m.kind))
}

fn enabled(menu: &RowMenu, action: RowAction) -> bool {
    find(menu, action).enabled
}

/// Received, then the owner's reply (filed in Sent), then a received answer, unread.
fn latest_received() -> Vec<Mail> {
    vec![
        mail("r1", "inbox", 0, "t", MessageKind::Received),
        mail("s1", "sent", 10, "t", MessageKind::Sent),
        marked("r2", "inbox", 20, "t", MessageKind::Received, "u"),
    ]
}

/// Received, then the owner's reply, which is the newest.
fn latest_sent() -> Vec<Mail> {
    vec![
        mail("r1", "inbox", 0, "t", MessageKind::Received),
        mail("s1", "sent", 10, "t", MessageKind::Sent),
    ]
}

/// Received, the owner's reply, and a draft answering it, which is the newest.
fn latest_draft() -> Vec<Mail> {
    vec![
        mail("r1", "inbox", 0, "t", MessageKind::Received),
        mail("s1", "sent", 10, "t", MessageKind::Sent),
        mail("d1", "drafts", 20, "t", MessageKind::Draft),
    ]
}

#[test]
fn a_conversation_opens_and_answers_its_newest_message_whatever_its_kind() {
    for (messages, newest, kind) in [
        (latest_received(), "r2", MessageKind::Received),
        (latest_sent(), "s1", MessageKind::Sent),
        (latest_draft(), "d1", MessageKind::Draft),
    ] {
        let menu = row_menu(&threaded(&messages), &[thread("t")], false);
        assert_eq!(target(&menu, RowAction::Open), Some((newest, kind)));
        assert_eq!(target(&menu, RowAction::Reply), Some((newest, kind)));
        assert_eq!(target(&menu, RowAction::Forward), Some((newest, kind)));
    }
}

#[test]
fn a_draft_cannot_be_answered_and_the_message_beside_it_can() {
    let snapshot = threaded(&latest_draft());
    let menu = row_menu(&snapshot, &[thread("t")], false);
    for action in [RowAction::Reply, RowAction::ReplyAll, RowAction::Forward] {
        assert!(!enabled(&menu, action), "{action:?} on a draft");
    }
    assert!(enabled(&menu, RowAction::Open), "a draft still opens");

    let sent = row_menu(&snapshot, &[message("s1")], false);
    assert!(enabled(&sent, RowAction::Reply));
    assert_eq!(
        target(&sent, RowAction::Reply),
        Some(("s1", MessageKind::Sent))
    );
}

#[test]
fn flag_and_report_are_about_the_newest_received_message() {
    let menu = row_menu(&threaded(&latest_sent()), &[thread("t")], false);
    assert_eq!(
        target(&menu, RowAction::Flag),
        Some(("r1", MessageKind::Received))
    );
    assert_eq!(
        target(&menu, RowAction::MarkAsSpam),
        Some(("r1", MessageKind::Received))
    );
    assert!(enabled(&menu, RowAction::MarkAsSpam));
}

#[test]
fn read_follows_the_received_messages_and_acts_on_the_rows() {
    let menu = row_menu(&threaded(&latest_received()), &[thread("t")], false);
    assert!(enabled(&menu, RowAction::MarkRead), "r2 is unread");
    assert_eq!(find(&menu, RowAction::MarkRead).target, None);

    let all_read = row_menu(&threaded(&latest_sent()), &[thread("t")], false);
    assert!(enabled(&all_read, RowAction::MarkUnread));

    // The owner's own messages alone carry no read state to change.
    let own = threaded_in(
        "sent",
        &[
            mail("s1", "sent", 0, "t", MessageKind::Sent),
            marked("s2", "sent", 10, "t", MessageKind::Sent, "u"),
        ],
    );
    let menu = row_menu(&own, &[thread("t")], false);
    assert!(!enabled(&menu, RowAction::MarkUnread));
}

#[test]
fn a_conversation_with_nothing_received_flags_its_newest_message() {
    let own = threaded_in(
        "sent",
        &[
            mail("s1", "sent", 0, "t", MessageKind::Sent),
            mail("s2", "sent", 10, "t", MessageKind::Sent),
        ],
    );
    let menu = row_menu(&own, &[thread("t")], false);
    assert_eq!(
        target(&menu, RowAction::Flag),
        Some(("s2", MessageKind::Sent))
    );
    assert!(!enabled(&menu, RowAction::MarkAsSpam), "nothing to report");
}

#[test]
fn a_conversation_move_leaves_sent_copies_and_drafts_where_they_are() {
    // Every message here stays put, so none of the moves has anything to take.
    let own = threaded_in(
        "archive",
        &[
            mail("r1", "archive", 0, "t", MessageKind::Received),
            mail("s1", "sent", 10, "t", MessageKind::Sent),
            mail("d1", "drafts", 20, "t", MessageKind::Draft),
        ],
    );
    let menu = row_menu(&own, &[thread("t")], false);
    assert!(
        !enabled(&menu, RowAction::Archive),
        "r1 is already archived"
    );
    assert!(
        enabled(&menu, RowAction::Delete),
        "r1 can still go to Trash"
    );

    // The user named the Sent copy itself, so it moves.
    let named = row_menu(&own, &[message("s1")], false);
    assert!(enabled(&named, RowAction::Archive));
    assert_eq!(
        target(&named, RowAction::Archive),
        Some(("s1", MessageKind::Sent))
    );
}

#[test]
fn archive_and_delete_are_disabled_where_nothing_would_move() {
    let snapshot = threaded_in(
        "archive",
        &[
            mail("r1", "archive", 0, "t", MessageKind::Received),
            mail("r2", "archive", 10, "t", MessageKind::Received),
        ],
    );
    let menu = row_menu(&snapshot, &[thread("t")], false);
    assert!(!enabled(&menu, RowAction::Archive));
    assert!(enabled(&menu, RowAction::Delete));

    let mut no_archive = threaded(&latest_received());
    no_archive.places[0].archive = None;
    let menu = row_menu(&no_archive, &[thread("t")], false);
    assert!(
        !enabled(&menu, RowAction::Archive),
        "the account has no Archive"
    );
}

#[test]
fn a_message_in_junk_is_reported_as_not_junk() {
    let snapshot = threaded_in(
        "junk",
        &[
            mail("j1", "junk", 0, "t", MessageKind::Received),
            mail("j2", "junk", 10, "t", MessageKind::Received),
        ],
    );
    let menu = row_menu(&snapshot, &[thread("t")], false);
    assert!(!has(&menu, RowAction::MarkAsSpam));
    assert!(enabled(&menu, RowAction::MarkAsNotSpam));
}

#[test]
fn only_a_desktop_offers_a_window_of_its_own() {
    let snapshot = threaded(&latest_sent());
    assert!(!has(
        &row_menu(&snapshot, &[thread("t")], false),
        RowAction::OpenInWindow
    ));
    let desktop = row_menu(&snapshot, &[thread("t")], true);
    assert_eq!(
        target(&desktop, RowAction::OpenInWindow),
        Some(("s1", MessageKind::Sent))
    );
}

#[test]
fn a_selection_menu_offers_the_batch_over_every_row() {
    let mut messages = latest_received();
    messages.extend([
        mail("x1", "inbox", 1, "x", MessageKind::Received),
        mail("x2", "inbox", 2, "x", MessageKind::Received),
    ]);
    let snapshot = threaded(&messages);
    let menu = row_menu(&snapshot, &[thread("t"), thread("x")], true);
    for action in [RowAction::Open, RowAction::Reply, RowAction::MarkAsSpam] {
        assert!(!has(&menu, action), "{action:?} is about one row");
    }
    assert!(enabled(&menu, RowAction::MarkRead), "t holds unread mail");
    assert!(enabled(&menu, RowAction::Flag));
    assert!(has(&menu, RowAction::MoveToFolder), "one account");
    assert!(
        menu.sections
            .iter()
            .flatten()
            .all(|item| item.target.is_none()),
        "a selection's items act on its rows"
    );
}

#[test]
fn a_row_the_list_no_longer_shows_has_no_menu() {
    let menu = row_menu(&threaded(&latest_sent()), &[thread("gone")], true);
    assert_eq!(menu, RowMenu::default());
}

#[test]
fn a_draft_reads_as_a_draft_even_from_the_owners_address() {
    let draft = Keyword::system(SystemKeyword::Draft);
    assert_eq!(MessageKind::of(&[draft], true), MessageKind::Draft);
}

fn with_rules(messages: &[Mail], rows: &[MenuRow], offered: bool) -> RowMenu {
    let offers = AccountOffers {
        rules: &|_| offered,
        labels: &|_| None,
    };
    row_menu_offering(&threaded(messages), rows, false, offers)
}

#[test]
fn create_rule_closes_a_single_rows_menu_where_the_account_offers_rules() {
    let menu = with_rules(&latest_received(), &[message("r1")], true);
    assert_eq!(
        target(&menu, RowAction::CreateRule),
        Some(("r1", MessageKind::Received))
    );
    assert!(enabled(&menu, RowAction::CreateRule));
    let last = menu.sections.last().expect("sections");
    assert_eq!(last.len(), 1, "a section of its own, last");
    assert_eq!(last[0].action, RowAction::CreateRule);
}

#[test]
fn create_rule_is_left_out_where_no_rules_are_offered_and_of_a_selection() {
    let none = with_rules(&latest_received(), &[message("r1")], false);
    assert!(!has(&none, RowAction::CreateRule));
    let several = with_rules(&latest_received(), &[message("r1"), message("r2")], true);
    assert!(!has(&several, RowAction::CreateRule));
    let plain = row_menu(&threaded(&latest_received()), &[message("r1")], false);
    assert!(!has(&plain, RowAction::CreateRule));
}

#[test]
fn create_rule_on_a_conversation_is_about_its_newest_received_message() {
    let menu = with_rules(&latest_sent(), &[thread("t")], true);
    assert_eq!(
        target(&menu, RowAction::CreateRule),
        Some(("r1", MessageKind::Received))
    );
    let menu = with_rules(&latest_received(), &[thread("t")], true);
    assert_eq!(
        target(&menu, RowAction::CreateRule),
        Some(("r2", MessageKind::Received))
    );
    let sent = with_rules(&latest_sent(), &[message("s1")], true);
    assert!(
        !enabled(&sent, RowAction::CreateRule),
        "the owner's own message"
    );
}
