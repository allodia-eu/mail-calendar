use std::{collections::BTreeMap, sync::Arc};

use engine_api::{MailListRow, Message};
use engine_core::{
    ids::{AccountId, MailboxId, MessageId, ThreadId},
    mail::{Label, LabelMailboxes, LabelSupport},
    membership::Memberships,
};

use super::*;
use crate::view::{ViewMode, build};

fn tagged(id: &str, minute: u8, thread: &str, keywords: &[&str]) -> AccountMessage {
    let mut message = Message::new(
        MessageId::try_from(id).unwrap(),
        Memberships::of_one(MailboxId::try_from("inbox").unwrap()),
    );
    message.received_at = Some(format!("2026-06-01T09:{minute:02}:00Z").parse().unwrap());
    message.thread = Some(engine_api::ThreadRef::provider_assigned(
        ThreadId::try_from(thread).unwrap(),
    ));
    for keyword in keywords {
        message
            .keywords
            .insert(engine_core::mail::Keyword::new(*keyword).unwrap());
    }
    AccountMessage {
        row: Arc::new(MailListRow::project(
            &AccountId::try_from("acct").unwrap(),
            &message,
        )),
        in_scope: true,
        outgoing: false,
    }
}

fn books() -> HashMap<String, Arc<AccountLabels>> {
    let listed: Vec<Label> = ["alpha", "beta", "gamma"]
        .iter()
        .map(|name| Label::new(format!("keyword:{name}").parse().unwrap(), *name))
        .collect();
    HashMap::from([(
        "acct".to_owned(),
        Arc::new(AccountLabels::new(
            &listed,
            LabelSupport::keywords(),
            BTreeMap::new(),
            LabelMailboxes::default(),
        )),
    )])
}

fn names(row: &RowLabels) -> Vec<&str> {
    row.shown.iter().map(|look| look.name.as_str()).collect()
}

#[test]
fn a_flat_row_carries_its_labels_and_no_system_keyword() {
    let messages = vec![tagged("m1", 1, "t1", &["beta", "alpha", "$seen"])];
    let mut snapshot = build(
        &messages,
        &[],
        &[],
        Vec::new(),
        None,
        None,
        ViewMode::Flat,
        10,
    );
    attach_labels(&mut snapshot.rows, &messages, &books());
    let SnapshotRow::Flat(flat) = &snapshot.rows[0] else {
        panic!("flat")
    };
    assert_eq!(names(&flat.labels), ["alpha", "beta"]);
}

#[test]
fn a_conversation_carries_the_union_of_its_messages_labels() {
    let messages = vec![
        tagged("m1", 1, "t1", &["gamma"]),
        tagged("m2", 2, "t1", &["alpha", "gamma"]),
    ];
    let mut snapshot = build(
        &messages,
        &[],
        &[],
        Vec::new(),
        None,
        None,
        ViewMode::Threaded,
        10,
    );
    attach_labels(&mut snapshot.rows, &messages, &books());
    let SnapshotRow::Thread(thread) = &snapshot.rows[0] else {
        panic!("thread")
    };
    assert_eq!(names(&thread.labels), ["alpha", "gamma"]);
    let newest = &thread.messages[0];
    assert_eq!(names(&newest.labels), ["alpha", "gamma"]);
    assert_eq!(names(&thread.messages[1].labels), ["gamma"]);
}

#[test]
fn an_account_without_a_book_shows_none() {
    let messages = vec![tagged("m1", 1, "t1", &["alpha"])];
    let mut snapshot = build(
        &messages,
        &[],
        &[],
        Vec::new(),
        None,
        None,
        ViewMode::Flat,
        10,
    );
    attach_labels(&mut snapshot.rows, &messages, &HashMap::new());
    let SnapshotRow::Flat(flat) = &snapshot.rows[0] else {
        panic!("flat")
    };
    assert!(flat.labels.is_empty());
}
