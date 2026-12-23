//! The row menu and the reading pane's next stop over rows a host built itself, without the
//! engine facade: what a browser asks of the same rules.

use engine_core::{ids::MailboxId, mail::Importance};

use super::*;
use crate::{
    Avatar, Command, ThreadRow, command_bar_over, conversation_opens, row_hover,
    stop_after_removing_from,
};

pub(super) const ACCOUNT: &str = "a1";

pub(super) fn message(key: &str, kind: MessageKind, unread: bool, folder: &str) -> ThreadMessage {
    ThreadMessage {
        account: ACCOUNT.to_owned(),
        key: key.to_owned(),
        from: String::new(),
        from_address: String::new(),
        avatar: Avatar::default(),
        date: String::new(),
        preview: String::new(),
        unread,
        flagged: false,
        kind,
        has_attachment: false,
        importance: Importance::Normal,
        folders: vec![folder.to_owned()],
        labels: crate::RowLabels::default(),
    }
}

/// A conversation row, its messages newest first.
pub(super) fn conversation(thread_id: &str, messages: Vec<ThreadMessage>) -> SnapshotRow {
    SnapshotRow::Thread(ThreadRow {
        account: ACCOUNT.to_owned(),
        thread_id: thread_id.to_owned(),
        latest_key: messages.first().map_or_else(String::new, |m| m.key.clone()),
        subject: String::new(),
        latest_from: String::new(),
        latest_from_address: String::new(),
        avatar: Avatar::default(),
        latest_date: String::new(),
        message_count: u32::try_from(messages.len()).unwrap(),
        unread_count: 0,
        flagged: false,
        has_attachment: false,
        importance: Importance::Normal,
        preview: String::new(),
        labels: crate::RowLabels::default(),
        messages,
    })
}

fn folder(key: &str) -> MailboxId {
    MailboxId::try_from(key).unwrap()
}

pub(super) fn places() -> Vec<AccountPlaces> {
    vec![AccountPlaces {
        account: ACCOUNT.to_owned(),
        inbox: Some(folder("inbox")),
        archive: Some(folder("archive")),
        trash: Some(folder("trash")),
        junk: Some(folder("junk")),
        kept: vec![folder("sent")],
        beside_trash: ["inbox", "archive", "junk", "sent"].map(folder).to_vec(),
        purge_leaves: Some(folder("trash")),
    }]
}

/// The Inbox: a conversation whose newest message is the owner's reply, filed in Sent, to an
/// unread message received; below it one read message received.
fn inbox() -> Vec<SnapshotRow> {
    vec![
        conversation(
            "t1",
            vec![
                message("m2", MessageKind::Sent, false, "sent"),
                message("m1", MessageKind::Received, true, "inbox"),
            ],
        ),
        conversation(
            "t2",
            vec![message("m3", MessageKind::Received, false, "inbox")],
        ),
    ]
}

fn thread(thread_id: &str) -> MenuRow {
    MenuRow::Thread {
        account: ACCOUNT.to_owned(),
        thread_id: thread_id.to_owned(),
    }
}

fn item(menu: &RowMenu, action: RowAction) -> Option<&RowMenuItem> {
    menu.sections.iter().flatten().find(|i| i.action == action)
}

#[test]
fn a_conversation_row_gets_the_native_menu_from_rows_built_by_hand() {
    let rows = inbox();
    let places = places();
    let list = ListedRows {
        rows: &rows,
        places: &places,
        showing_drafts: false,
        showing_trash: false,
    };
    let menu = row_menu_over(list, &[thread("t1")], false);

    let reply = item(&menu, RowAction::Reply).unwrap();
    assert_eq!(reply.target.as_ref().map(|m| m.key.as_str()), Some("m2"));
    let read = item(&menu, RowAction::MarkRead).unwrap();
    assert!(read.enabled, "the received message is unread");
    assert_eq!(
        read.target, None,
        "a conversation's read reaches its members"
    );
    let flag = item(&menu, RowAction::Flag).unwrap();
    assert_eq!(
        flag.target.as_ref().map(|m| m.key.as_str()),
        Some("m1"),
        "Flag marks the newest received message"
    );
    assert!(item(&menu, RowAction::Archive).unwrap().enabled);
    assert!(item(&menu, RowAction::Delete).unwrap().enabled);
}

#[test]
fn in_trash_delete_is_for_good() {
    let rows = vec![conversation(
        "t9",
        vec![message("m9", MessageKind::Received, false, "trash")],
    )];
    let places = places();
    let list = ListedRows {
        rows: &rows,
        places: &places,
        showing_drafts: false,
        showing_trash: false,
    };
    let menu = row_menu_over(list, &[thread("t9")], false);
    assert!(item(&menu, RowAction::Delete).is_none());
    assert!(item(&menu, RowAction::PermanentlyDelete).unwrap().enabled);
}

#[test]
fn a_row_under_the_pointer_offers_its_menus_flag_then_delete() {
    let rows = inbox();
    let places = places();
    let list = ListedRows {
        rows: &rows,
        places: &places,
        showing_drafts: false,
        showing_trash: false,
    };
    let menu = row_menu_over(list, &[thread("t1")], false);
    let hover = row_hover(&menu);
    let actions: Vec<RowAction> = hover.iter().map(|i| i.action).collect();
    assert_eq!(actions, [RowAction::Flag, RowAction::Delete]);
    assert_eq!(hover[0], *item(&menu, RowAction::Flag).unwrap());

    let trash = vec![conversation(
        "t9",
        vec![message("m9", MessageKind::Received, false, "trash")],
    )];
    let list = ListedRows {
        rows: &trash,
        places: &places,
        showing_drafts: false,
        showing_trash: false,
    };
    let hover = row_hover(&row_menu_over(list, &[thread("t9")], false));
    assert_eq!(
        hover.iter().map(|i| i.action).collect::<Vec<_>>(),
        [RowAction::Flag, RowAction::PermanentlyDelete],
        "in Trash the row's Delete is for good, as its menu's is"
    );
    assert_eq!(row_hover(&RowMenu::default()), Vec::<RowMenuItem>::new());
}

#[test]
fn the_bar_over_rows_built_by_hand_is_the_menus_items() {
    let rows = inbox();
    let places = places();
    let list = ListedRows {
        rows: &rows,
        places: &places,
        showing_drafts: false,
        showing_trash: false,
    };
    let bar = command_bar_over(list, &[thread("t1")], true);
    let menu = row_menu_over(list, &[thread("t1")], true);
    let flag = bar.sections[0]
        .iter()
        .find(|i| i.command == Command::Act(RowAction::Flag))
        .unwrap();
    let from_menu = item(&menu, RowAction::Flag).unwrap();
    assert_eq!(flag.target, from_menu.target);
    assert_eq!(flag.enabled, from_menu.enabled);
    assert_eq!(bar.sections[1][0].command, Command::Sync);
    assert_eq!(
        bar.menu[0].command,
        Command::Act(RowAction::MarkAsSpam),
        "the report always stands in the overflow"
    );

    let nothing = command_bar_over(list, &[], true);
    assert!(
        nothing.sections[0].iter().all(|i| !i.enabled),
        "with nothing selected every action is disabled"
    );
}

#[test]
fn the_pane_moves_to_the_next_row_else_the_one_above() {
    let rows = inbox();
    let list = ListedRows {
        rows: &rows,
        places: &[],
        showing_drafts: false,
        showing_trash: false,
    };
    let collapsed = |_: &ThreadRow| false;
    let next = stop_after_removing_from(list, ACCOUNT, "m2", collapsed).unwrap();
    assert_eq!(next.key, "m3");
    let above = stop_after_removing_from(list, ACCOUNT, "m3", collapsed).unwrap();
    assert_eq!(above.key, "m2", "a collapsed conversation opens its newest");
    let SnapshotRow::Thread(first) = &rows[0] else {
        unreachable!()
    };
    assert_eq!(conversation_opens(first, false).unwrap().key, "m2");
}

#[cfg(feature = "serde")]
#[test]
fn a_menu_reads_as_json_for_a_host() {
    let rows = inbox();
    let places = places();
    let list = ListedRows {
        rows: &rows,
        places: &places,
        showing_drafts: false,
        showing_trash: false,
    };
    let menu = row_menu_over(list, &[thread("t2")], false);
    let json = serde_json::to_value(&menu).unwrap();
    assert_eq!(
        json["sections"][0][0],
        serde_json::json!({
            "action": "open",
            "enabled": true,
            "target": { "account": ACCOUNT, "key": "m3", "kind": "received" },
        })
    );
    let asked: Vec<MenuRow> = serde_json::from_value(
        serde_json::json!([{ "thread": { "account": ACCOUNT, "thread_id": "t2" } }]),
    )
    .unwrap();
    assert_eq!(asked, [thread("t2")]);
    assert_eq!(serde_json::from_value::<RowMenu>(json).unwrap(), menu);

    let bar = command_bar_over(list, &[thread("t2")], true);
    let json = serde_json::to_value(&bar).unwrap();
    assert_eq!(
        json["sections"][0][0]["command"],
        serde_json::json!({ "act": "delete" })
    );
    assert_eq!(json["sections"][1][0]["command"], serde_json::json!("sync"));
}

#[test]
fn a_conversation_listed_without_its_messages_gets_an_empty_menu() {
    let rows = vec![conversation("t0", Vec::new())];
    let places = places();
    let list = ListedRows {
        rows: &rows,
        places: &places,
        showing_drafts: false,
        showing_trash: false,
    };
    assert_eq!(
        row_menu_over(list, &[thread("t0")], false),
        RowMenu::default()
    );
    let collapsed = |_: &ThreadRow| false;
    assert_eq!(
        stop_after_removing_from(list, ACCOUNT, "m1", collapsed),
        None
    );
}
