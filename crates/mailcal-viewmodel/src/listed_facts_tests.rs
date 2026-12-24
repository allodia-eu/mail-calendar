//! The row menu judges a move over the listed rows and the batch write over the stored messages,
//! so both must read the same facts off a message.

use mailcal_rules::{MessageKind, SnapshotRow};

use super::{
    conversation_message,
    tests::{mail, threaded_in},
};

#[test]
fn a_listed_message_and_the_stored_one_state_the_same_facts_to_a_move() {
    let messages = [
        mail("r1", "inbox", 1, "t", MessageKind::Received),
        mail("s1", "sent", 2, "t", MessageKind::Sent),
        mail("r2", "archive", 3, "t", MessageKind::Received),
        mail("d1", "drafts", 4, "t", MessageKind::Draft),
        mail("r3", "trash", 5, "t", MessageKind::Received),
    ];
    let snapshot = threaded_in("inbox", &messages);
    let SnapshotRow::Thread(thread) = &snapshot.rows[0] else {
        panic!("a conversation row");
    };
    assert_eq!(thread.messages.len(), messages.len());
    for listed in &thread.messages {
        let stored = messages
            .iter()
            .map(|message| conversation_message(&message.row))
            .find(|stored| stored.key.as_str() == listed.key)
            .expect("listed from these messages");
        let folders: Vec<&str> = stored
            .mailboxes
            .iter()
            .map(|id| id.key().as_str())
            .collect();
        assert_eq!(folders, listed.folders, "{}", listed.key);
        assert_eq!(
            stored.draft,
            listed.kind == MessageKind::Draft,
            "{}",
            listed.key
        );
    }
}
