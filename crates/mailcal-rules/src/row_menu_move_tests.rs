//! The row menu and the batch write judge a conversation's move by one rule: what the menu says
//! a move takes is what the write moves.

use std::collections::BTreeSet;

use engine_core::ids::{MailboxId, ProviderKey};

use super::{
    ListedRows, find,
    listed_tests::{ACCOUNT, conversation, message, places},
};
use crate::{ConversationMessage, MenuRow, MessageKind, SnapshotRow, conversation_moves};

/// A conversation with a member of every kind a move treats apart: received in the Inbox,
/// received and already archived, received and thrown away, a Sent copy and a draft.
fn listed() -> SnapshotRow {
    conversation(
        "t",
        vec![
            message("r3", MessageKind::Received, false, "trash"),
            message("d1", MessageKind::Draft, false, "drafts"),
            message("r2", MessageKind::Received, false, "archive"),
            message("s1", MessageKind::Sent, false, "sent"),
            message("r1", MessageKind::Received, false, "inbox"),
        ],
    )
}

/// The same messages as the write reads them.
fn stored(row: &SnapshotRow) -> Vec<ConversationMessage> {
    let SnapshotRow::Thread(thread) = row else {
        panic!("a conversation row");
    };
    thread
        .messages
        .iter()
        .map(|message| ConversationMessage {
            key: ProviderKey::new(message.key.as_str()).unwrap(),
            mailboxes: message
                .folders
                .iter()
                .map(|folder| MailboxId::try_from(folder.as_str()).unwrap())
                .collect(),
            draft: message.kind == MessageKind::Draft,
        })
        .collect()
}

#[test]
fn the_menu_and_the_write_take_the_same_members_to_every_destination() {
    let rows = vec![listed()];
    let members = stored(&rows[0]);
    let places = places();
    let list = ListedRows {
        rows: &rows,
        places: &places,
        showing_drafts: false,
        showing_trash: false,
    };
    let row = MenuRow::Thread {
        account: ACCOUNT.to_owned(),
        thread_id: "t".to_owned(),
    };
    let found = find(list, &row).expect("the conversation is listed");

    for (destination, expected) in [
        (Some("archive"), &["r1", "r3"][..]),
        (Some("trash"), &["r1", "r2"][..]),
        (None, &["r1", "r2", "r3"][..]),
    ] {
        let destination = destination.map(|key| MailboxId::try_from(key).unwrap());
        let menu: BTreeSet<String> = found
            .moving(destination.as_ref())
            .iter()
            .map(|member| member.key.to_owned())
            .collect();
        let write: BTreeSet<String> =
            conversation_moves(&members, &places[0], destination.as_ref())
                .iter()
                .map(|key| key.as_str().to_owned())
                .collect();
        let expected: BTreeSet<String> = expected.iter().map(|key| (*key).to_owned()).collect();
        assert_eq!(menu, write, "to {destination:?}");
        assert_eq!(write, expected, "to {destination:?}");
    }
}
