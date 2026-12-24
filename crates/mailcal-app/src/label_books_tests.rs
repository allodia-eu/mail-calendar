//! The labels a list row, a conversation message and the menu carry, over a fake account that
//! lists categories (`docs/labels.md`, "Showing").

use std::sync::{Arc, Mutex};

use engine_api::{Category, Label, LabelAxis, Message};
use mailcal_rules::{RowLabels, SnapshotRow};

use crate::{
    App, Intent, MessageRef, RowRef, ViewMode,
    tests_fakes::{FakeLabels, FakeProvider, account, app, colour, label_id, message, threaded},
};

fn tagged(mut message: Message, categories: &[&str]) -> Message {
    for name in categories {
        message.categories.insert(Category::new(*name).unwrap());
    }
    message
}

fn outlook(messages: Vec<Message>) -> App<FakeProvider> {
    let labels = FakeLabels::categories(
        vec![colour("#e74c3c", None)],
        vec![
            Label::new(label_id(LabelAxis::Category, "Work"), "Work")
                .with_colour(Some(colour("#e74c3c", None))),
            Label::new(label_id(LabelAxis::Category, "Banking"), "Banking"),
        ],
    );
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    app(
        vec![
            account(
                "outlook",
                FakeProvider::with_trash(messages).with_labels(labels),
            ),
            account("plain", FakeProvider::with_trash(Vec::new())),
        ],
        &surfaces,
    )
}

fn flat_labels(app: &App<FakeProvider>, key: &str) -> RowLabels {
    app.mailbox_list()
        .rows
        .iter()
        .find_map(|row| match row {
            SnapshotRow::Flat(flat) if flat.key == key => Some(flat.labels.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no row {key}"))
}

fn names(labels: &RowLabels) -> Vec<&str> {
    labels.shown.iter().map(|look| look.name.as_str()).collect()
}

#[tokio::test]
async fn a_row_carries_its_labels_as_looks_in_the_accounts_order() {
    let app = outlook(vec![
        tagged(message("m1", "a", "One"), &["Work", "Banking", "Unlisted"]),
        message("m2", "a", "Two"),
    ]);
    app.dispatch(Intent::RefreshMail).await;

    let labels = flat_labels(&app, "m1");
    assert_eq!(names(&labels), ["Banking", "Unlisted", "Work"]);
    assert_eq!(labels.more, 0);
    let work = labels.shown.iter().find(|l| l.name == "Work").unwrap();
    assert!(work.coloured);
    assert_eq!(work.colour.as_deref(), Some("#e74c3c"));
    let unlisted = labels.shown.iter().find(|l| l.name == "Unlisted").unwrap();
    assert!(!unlisted.coloured, "a label the list lacks is neutral here");
    assert!(flat_labels(&app, "m2").is_empty());
}

#[tokio::test]
async fn a_row_shows_three_and_counts_the_rest() {
    let app = outlook(vec![tagged(
        message("m1", "a", "One"),
        &["A", "B", "C", "D", "E"],
    )]);
    app.dispatch(Intent::RefreshMail).await;
    let labels = flat_labels(&app, "m1");
    assert_eq!((labels.shown.len(), labels.more), (3, 2));
}

#[tokio::test]
async fn a_conversation_carries_the_labels_of_all_its_messages() {
    let app = outlook(vec![
        tagged(threaded("m1", "a", "T", "t1"), &["Work"]),
        tagged(threaded("m2", "a", "T", "t1"), &["Banking"]),
    ]);
    app.dispatch(Intent::SetViewMode(ViewMode::Threaded)).await;
    app.dispatch(Intent::RefreshMail).await;
    let list = app.mailbox_list();
    let SnapshotRow::Thread(thread) = &list.rows[0] else {
        panic!("expected a conversation");
    };
    assert_eq!(names(&thread.labels), ["Banking", "Work"]);
    assert_eq!(thread.messages.len(), 2);
}

#[tokio::test]
async fn labels_are_offered_where_the_account_lists_them_and_nowhere_else() {
    let app = outlook(vec![message("m1", "a", "One")]);
    app.dispatch(Intent::RefreshMail).await;
    assert!(app.labels_offered("outlook"));
    assert!(!app.labels_offered("plain"));
    assert!(!app.labels_offered("nobody"));
}

#[tokio::test]
async fn labels_stay_offered_while_the_books_are_dropped() {
    let app = outlook(vec![message("m1", "a", "One")]);
    app.dispatch(Intent::RefreshMail).await;
    app.drop_label_books();
    assert!(app.labels_offered("outlook"));
}

#[tokio::test]
async fn the_row_menu_offers_labels_only_on_an_account_that_has_them() {
    let app = outlook(vec![message("m1", "a", "One")]);
    app.dispatch(Intent::RefreshMail).await;
    let row = RowRef::Message(MessageRef::from_parts("outlook", "m1".to_owned()).unwrap());
    let menu = app.row_menu(&[row]);
    let offered = menu
        .sections
        .iter()
        .flatten()
        .any(|item| item.action == mailcal_rules::RowAction::Labels);
    assert!(offered);
}

#[tokio::test]
async fn a_conversations_labels_submenu_lists_the_account_and_marks_every_message() {
    use mailcal_rules::{LabelState, RowAction, SubmenuItem};

    use crate::ThreadRef;

    let app = outlook(vec![
        tagged(threaded("m1", "a", "T", "t1"), &["Work", "Banking"]),
        tagged(threaded("m2", "a", "T", "t1"), &["Banking"]),
    ]);
    app.dispatch(Intent::SetViewMode(ViewMode::Threaded)).await;
    app.dispatch(Intent::RefreshMail).await;
    app.drop_label_books();
    let SnapshotRow::Thread(thread) = &app.mailbox_list().rows[0] else {
        panic!("expected a conversation");
    };
    let row = RowRef::Thread(ThreadRef::from_parts("outlook", thread.thread_id.clone()).unwrap());

    let menu = app.row_menu(&[row]);
    let mut items = menu.sections.iter().flatten();
    let labels = items.find(|i| i.action == RowAction::Labels).unwrap();
    let marked: Vec<(&str, LabelState)> = labels.submenu.as_ref().unwrap().sections[0]
        .iter()
        .filter_map(|entry| match entry {
            SubmenuItem::Label(label) => Some((label.look.name.as_str(), label.state)),
            _ => None,
        })
        .collect();
    assert_eq!(
        marked,
        [("Banking", LabelState::On), ("Work", LabelState::Mixed)]
    );
}

/// A live commit (the sync that follows a label change streams its messages in) republishes the
/// list from memory. Its rows keep the labels they carry: without them each label would vanish
/// until the full rebuild after the sync put it back.
#[tokio::test]
async fn a_live_commit_keeps_the_labels_on_its_rows() {
    let tagged_one = || {
        let mut one = tagged(message("m1", "a", "One"), &["Work"]);
        one.received_at = Some("2026-06-01T09:00:00Z".parse().unwrap());
        one
    };
    let app = outlook(vec![tagged_one(), message("m2", "a", "Two")]);
    app.dispatch(Intent::RefreshMail).await;
    let before = app.mailbox_list();
    assert_eq!(names(&flat_labels(&app, "m1")), ["Work"]);

    let outlook = engine_api::AccountId::try_from("outlook").unwrap();
    app.apply_live_mail_delta(&outlook, &[tagged_one()], &[], 0);

    assert_eq!(names(&flat_labels(&app, "m1")), ["Work"]);
    assert_eq!(app.mailbox_list(), before, "nothing on the list changed");
}
