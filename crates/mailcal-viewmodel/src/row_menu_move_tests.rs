//! The row menu and the batch write judge a conversation's move by one rule: what the menu says
//! a move takes is what the write moves.

use std::collections::BTreeSet;

use engine_core::ids::MailboxId;

use super::{
    find,
    tests::{mail, places, threaded_in},
};
use crate::{ConversationMessage, MenuRow, MessageKind, conversation_moves, view::AccountMessage};

/// A conversation with a member of every kind a move treats apart: received in the Inbox,
/// received and already archived, received and thrown away, a Sent copy and a draft.
fn conversation() -> Vec<AccountMessage> {
    vec![
        mail("r1", "inbox", 1, "t", MessageKind::Received),
        mail("s1", "sent", 2, "t", MessageKind::Sent),
        mail("r2", "archive", 3, "t", MessageKind::Received),
        mail("d1", "drafts", 4, "t", MessageKind::Draft),
        mail("r3", "trash", 5, "t", MessageKind::Received),
    ]
}

#[test]
fn the_menu_and_the_write_take_the_same_members_to_every_destination() {
    let messages = conversation();
    let snapshot = threaded_in("inbox", &messages);
    let row = MenuRow::Thread {
        account: "a".to_owned(),
        thread_id: "t".to_owned(),
    };
    let found = find(snapshot.listed(), &row).expect("the conversation is listed");
    let members: Vec<ConversationMessage> = messages
        .iter()
        .map(|message| ConversationMessage::of(&message.row))
        .collect();
    let kept = places().kept;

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
        let write: BTreeSet<String> = conversation_moves(&members, &kept, destination.as_ref())
            .iter()
            .map(|key| key.as_str().to_owned())
            .collect();
        let expected: BTreeSet<String> = expected.iter().map(|key| (*key).to_owned()).collect();
        assert_eq!(menu, write, "to {destination:?}");
        assert_eq!(write, expected, "to {destination:?}");
    }
}
