//! What a mailbox snapshot hands the rules, and that a row shows what its menu then acts on.

use std::sync::Arc;

use engine_api::{Keyword, Message, SystemKeyword, ThreadRef};
use engine_core::{
    ids::{AccountId, MailboxId, MessageId, ThreadId},
    membership::Memberships,
};
use mailcal_rules::{AccountPlaces, MessageKind, RowAction, RowMenuItem, SearchScope, SnapshotRow};

use super::*;
use crate::{
    SearchHorizon,
    view::{AccountMessage, ViewMode, build},
};

/// One message of thread `thread`, filed in `folder`, at minute `minute`, read and unflagged.
pub(crate) fn mail(
    key: &str,
    folder: &str,
    minute: u8,
    thread: &str,
    kind: MessageKind,
) -> AccountMessage {
    marked(key, folder, minute, thread, kind, "")
}

/// [`mail`], with `marks` naming what differs: `u` for unread, `f` for flagged.
fn marked(
    key: &str,
    folder: &str,
    minute: u8,
    thread: &str,
    kind: MessageKind,
    marks: &str,
) -> AccountMessage {
    let mut message = Message::new(
        MessageId::try_from(key).unwrap(),
        Memberships::of_one(MailboxId::try_from(folder).unwrap()),
    );
    message.envelope.subject = Some("Test thread".to_owned());
    message.received_at = Some(format!("2026-10-30T09:{minute:02}:00Z").parse().unwrap());
    message.thread = Some(ThreadRef::provider_assigned(
        ThreadId::try_from(thread).unwrap(),
    ));
    if !marks.contains('u') {
        message
            .keywords
            .insert(Keyword::system(SystemKeyword::Seen));
    }
    if marks.contains('f') {
        message
            .keywords
            .insert(Keyword::system(SystemKeyword::Flagged));
    }
    if kind == MessageKind::Draft {
        message
            .keywords
            .insert(Keyword::system(SystemKeyword::Draft));
    }
    AccountMessage {
        row: Arc::new(MailListRow::project(
            &AccountId::try_from("a").unwrap(),
            &message,
        )),
        in_scope: folder == "inbox",
        outgoing: kind == MessageKind::Sent,
    }
}

/// Account `a`'s folders, every one of them present.
pub(crate) fn places() -> AccountPlaces {
    AccountPlaces {
        account: "a".to_owned(),
        inbox: Some(MailboxId::try_from("inbox").unwrap()),
        archive: Some(MailboxId::try_from("archive").unwrap()),
        trash: Some(MailboxId::try_from("trash").unwrap()),
        junk: Some(MailboxId::try_from("junk").unwrap()),
        kept: vec![MailboxId::try_from("sent").unwrap()],
        beside_trash: ["inbox", "archive", "junk", "sent", "work"]
            .map(|key| MailboxId::try_from(key).unwrap())
            .to_vec(),
        purge_leaves: Some(MailboxId::try_from("trash").unwrap()),
    }
}

/// The threaded list of `folder`: a conversation is listed when one of its messages is there.
pub(crate) fn threaded_in(folder: &str, messages: &[AccountMessage]) -> MailboxListSnapshot {
    let messages: Vec<AccountMessage> = messages
        .iter()
        .cloned()
        .map(|mut item| {
            item.in_scope = item
                .row
                .mailboxes
                .iter()
                .any(|id| id.key().as_str() == folder);
            item
        })
        .collect();
    let mut snapshot = build(
        &messages,
        &[],
        &[],
        vec![],
        Some("a"),
        Some(folder),
        ViewMode::Threaded,
        usize::MAX,
    );
    snapshot.places = vec![places()];
    snapshot
}

fn thread(id: &str) -> MenuRow {
    MenuRow::Thread {
        account: "a".to_owned(),
        thread_id: id.to_owned(),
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

fn received() -> Vec<AccountMessage> {
    vec![
        mail("r1", "inbox", 0, "t", MessageKind::Received),
        mail("s1", "sent", 10, "t", MessageKind::Sent),
        marked("r2", "inbox", 20, "t", MessageKind::Received, "u"),
    ]
}

#[test]
fn an_older_flag_makes_the_conversation_offer_unflag_over_the_rows() {
    let messages = vec![
        marked("r1", "inbox", 0, "t", MessageKind::Received, "f"),
        mail("r2", "inbox", 20, "t", MessageKind::Received),
    ];
    let snapshot = threaded_in("inbox", &messages);
    let menu = row_menu(&snapshot, &[thread("t")], false);
    assert!(find(&menu, RowAction::Unflag).enabled);
    assert_eq!(find(&menu, RowAction::Unflag).target, None);
    assert!(!has(&menu, RowAction::Flag));

    // The row shows the flag the menu offers to clear, though its newest message has none.
    let SnapshotRow::Thread(row) = &snapshot.rows[0] else {
        panic!("expected a conversation row");
    };
    assert!(row.flagged);
    assert_eq!(
        row.messages.iter().map(|m| m.flagged).collect::<Vec<_>>(),
        [false, true]
    );
}

#[test]
fn an_unflagged_conversation_shows_no_flag_and_offers_flag() {
    let snapshot = threaded_in("inbox", &received());
    let SnapshotRow::Thread(row) = &snapshot.rows[0] else {
        panic!("expected a conversation row");
    };
    assert!(!row.flagged);
    assert!(has(
        &row_menu(&snapshot, &[thread("t")], false),
        RowAction::Flag
    ));
}

#[test]
fn an_unread_copy_of_the_owners_own_leaves_the_conversation_read() {
    // Another client filed the owner's reply without the read mark. Nothing on the row reaches
    // it, so it must not bold the row either.
    let snapshot = threaded_in(
        "inbox",
        &[
            mail("r1", "inbox", 0, "t", MessageKind::Received),
            marked("s1", "sent", 10, "t", MessageKind::Sent, "u"),
        ],
    );
    let SnapshotRow::Thread(row) = &snapshot.rows[0] else {
        panic!("expected a conversation row");
    };
    assert_eq!(row.unread_count, 0);
    let menu = row_menu(&snapshot, &[thread("t")], false);
    assert!(has(&menu, RowAction::MarkUnread));
}

/// A search from Trash looks through the other folders unless it is narrowed to Trash, so there
/// Delete takes a message out of the folder it was found in.
#[test]
fn a_search_from_trash_is_the_list_of_trash_only_when_narrowed_to_it() {
    let mut message = mail("m1", "trash", 1, "m1", MessageKind::Received);
    let mut row = (*message.row).clone();
    row.mailboxes = ["trash", "work"]
        .map(|folder| MailboxId::try_from(folder).unwrap())
        .to_vec();
    message.row = Arc::new(row);
    let mut snapshot = threaded_in("trash", &[message]);
    snapshot.search_horizon = Some(SearchHorizon::AllTime);
    let asked = [MenuRow::Message {
        account: "a".to_owned(),
        key: "m1".to_owned(),
    }];
    for (scope, expected) in [
        (SearchScope::CurrentFolder, RowAction::PermanentlyDelete),
        (SearchScope::Subfolders, RowAction::PermanentlyDelete),
        (SearchScope::CurrentMailbox, RowAction::Delete),
        (SearchScope::AllMailboxes, RowAction::Delete),
    ] {
        snapshot.search_scopes.chosen = scope;
        let menu = row_menu(&snapshot, &asked, false);
        assert!(has(&menu, expected), "{scope:?}");
        let other = match expected {
            RowAction::Delete => RowAction::PermanentlyDelete,
            _ => RowAction::Delete,
        };
        assert!(!has(&menu, other), "{scope:?}: never both");
    }
}

/// The accounts' offers and the rows reach the rules through every way of asking.
#[test]
fn each_question_is_asked_over_the_snapshots_own_rows() {
    let snapshot = threaded_in("inbox", &received());
    let rows = [thread("t")];
    let offers = AccountOffers {
        rules: &|account| account == "a",
        labels: &|_| Some(Vec::new()),
    };
    let menu = row_menu_with_rules_of(&snapshot, &rows, false, offers);
    assert!(find(&menu, RowAction::CreateRule).enabled);
    assert!(has(&menu, RowAction::Labels));
    let act = |action| mailcal_rules::Command::Act(action);
    let plain = command_bar(&snapshot, &rows, true);
    assert!(
        plain
            .menu
            .iter()
            .all(|item| item.command != act(RowAction::Labels))
    );
    let offering = command_bar_offering_of(&snapshot, &rows, true, offers);
    assert!(
        offering
            .menu
            .iter()
            .any(|item| item.command == act(RowAction::Labels))
    );
    let next = stop_after_removing(&snapshot, "a", "r2", |_| true).expect("a next message");
    assert_eq!((next.key.as_str(), next.kind), ("s1", MessageKind::Sent));
}
