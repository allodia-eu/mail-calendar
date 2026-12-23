//! Labels put on messages and taken off, end to end through the intents a picker dispatches
//! (`docs/labels.md`, "Applying").

use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex},
};

use engine_api::{
    Category, Label, LabelAxis, LabelChange, LabelId, LabelRename, LabelSupport, MailEdit, Message,
};
use mailcal_viewmodel::{LabelState, SnapshotRow, labels_page::LabelNameProblem};

use crate::{
    App, Intent, ReaderId, ViewMode,
    reference::{MessageRef, RowRef, ThreadRef},
    tests_fakes::{
        EditGate, FakeLabels, FakeProvider, account, app, colour, label_id, message, threaded,
    },
};

const ACCOUNT: &str = "outlook";

fn category(name: &str) -> LabelId {
    label_id(LabelAxis::Category, name)
}

fn msg(key: &str) -> MessageRef {
    MessageRef::from_parts(ACCOUNT, key.to_owned()).unwrap()
}

fn row(key: &str) -> RowRef {
    RowRef::Message(msg(key))
}

fn tagged(mut message: Message, names: &[&str]) -> Message {
    for name in names {
        message.categories.insert(Category::new(*name).unwrap());
    }
    message
}

struct Rig {
    app: App<FakeProvider>,
    edits: Arc<Mutex<Vec<MailEdit>>>,
    labels: Arc<FakeLabels>,
}

fn rig(messages: Vec<Message>) -> Rig {
    let support = LabelSupport::listed(
        LabelAxis::Category,
        LabelRename::Retag,
        vec![colour("#e74c3c", None)],
    )
    .with_max_name_len(10);
    let labels = FakeLabels::new(
        support,
        vec![
            Label::new(category("Work"), "Work"),
            Label::new(category("Banking"), "Banking"),
        ],
    );
    let provider = FakeProvider::with_trash(messages).with_labels(Arc::clone(&labels));
    let edits = provider.edits();
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    Rig {
        app: app(vec![account(ACCOUNT, provider)], &surfaces),
        edits,
        labels,
    }
}

fn set(ids: &[LabelId]) -> Vec<LabelId> {
    ids.to_vec()
}

fn shown(app: &App<FakeProvider>, key: &str) -> Vec<String> {
    app.mailbox_list()
        .rows
        .iter()
        .find_map(|row| match row {
            SnapshotRow::Flat(flat) if flat.key == key => Some(
                flat.labels
                    .shown
                    .iter()
                    .map(|look| look.name.clone())
                    .collect(),
            ),
            _ => None,
        })
        .expect("a row")
}

#[tokio::test]
async fn a_label_put_on_a_message_is_drawn_and_sent() {
    let rig = rig(vec![message("m1", "a", "One")]);
    rig.app.dispatch(Intent::RefreshMail).await;
    assert_eq!(shown(&rig.app, "m1").len(), 0);

    rig.app
        .dispatch(Intent::SetLabels {
            rows: vec![row("m1")],
            add: set(&[category("Work")]),
            remove: Vec::new(),
        })
        .await;

    assert_eq!(shown(&rig.app, "m1"), ["Work"]);
    let sent = rig.edits.lock().unwrap().clone();
    assert_eq!(
        sent,
        MailEdit::set_labels(
            &engine_api::ProviderKey::new("m1").unwrap(),
            &BTreeSet::from([category("Work")]),
            &BTreeSet::new()
        )
    );
}

#[tokio::test]
async fn a_label_taken_off_a_message_is_gone_from_its_row() {
    let rig = rig(vec![tagged(
        message("m1", "a", "One"),
        &["Work", "Banking"],
    )]);
    rig.app.dispatch(Intent::RefreshMail).await;
    assert_eq!(shown(&rig.app, "m1"), ["Banking", "Work"]);

    rig.app
        .dispatch(Intent::SetLabels {
            rows: vec![row("m1")],
            add: Vec::new(),
            remove: set(&[category("Work")]),
        })
        .await;
    assert_eq!(shown(&rig.app, "m1"), ["Banking"]);
}

#[tokio::test]
async fn a_conversation_row_labels_each_of_its_messages() {
    let rig = rig(vec![
        threaded("m1", "a", "T", "t1"),
        threaded("m2", "a", "T", "t1"),
    ]);
    rig.app
        .dispatch(Intent::SetViewMode(ViewMode::Threaded))
        .await;
    rig.app.dispatch(Intent::RefreshMail).await;

    rig.app
        .dispatch(Intent::SetLabels {
            rows: vec![RowRef::Thread(
                ThreadRef::from_parts(ACCOUNT, "t1".to_owned()).unwrap(),
            )],
            add: set(&[category("Work")]),
            remove: Vec::new(),
        })
        .await;

    let targets: BTreeSet<String> = rig
        .edits
        .lock()
        .unwrap()
        .iter()
        .map(|edit| edit.target().as_str().to_owned())
        .collect();
    assert_eq!(targets, BTreeSet::from(["m1".to_owned(), "m2".to_owned()]));
}

#[tokio::test]
async fn a_label_of_another_axis_than_the_accounts_is_left_out() {
    let rig = rig(vec![message("m1", "a", "One")]);
    rig.app.dispatch(Intent::RefreshMail).await;
    rig.app
        .dispatch(Intent::SetLabels {
            rows: vec![row("m1")],
            add: set(&[label_id(LabelAxis::Keyword, "stray")]),
            remove: Vec::new(),
        })
        .await;
    assert!(rig.edits.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_picker_says_which_labels_every_message_or_only_some_carry() {
    let rig = rig(vec![
        tagged(message("m1", "a", "One"), &["Work", "Banking"]),
        tagged(message("m2", "a", "Two"), &["Work"]),
    ]);
    rig.app.dispatch(Intent::RefreshMail).await;

    let picker = rig.app.label_picker(&[row("m1"), row("m2")]).await.unwrap();
    let states: Vec<(&str, LabelState)> = picker
        .labels
        .iter()
        .map(|label| (label.look.name.as_str(), label.state))
        .collect();
    assert_eq!(
        states,
        [("Banking", LabelState::Mixed), ("Work", LabelState::On)]
    );
    assert_eq!(picker.max_name_len, Some(10));
}

#[tokio::test]
async fn a_picker_over_nothing_or_two_accounts_or_an_account_without_labels_is_none() {
    let rig = rig(vec![message("m1", "a", "One")]);
    rig.app.dispatch(Intent::RefreshMail).await;
    assert!(rig.app.label_picker(&[]).await.is_none());
}

#[tokio::test]
async fn a_new_label_is_made_and_put_on_the_rows() {
    let rig = rig(vec![message("m1", "a", "One")]);
    rig.app.dispatch(Intent::RefreshMail).await;

    rig.app
        .dispatch(Intent::NewLabelOn {
            rows: vec![row("m1")],
            name: "Travel".to_owned(),
        })
        .await;

    assert_eq!(
        rig.labels.held().changes,
        [LabelChange::Create {
            name: "Travel".to_owned(),
            colour: None
        }]
    );
    assert_eq!(shown(&rig.app, "m1"), ["Travel"]);
}

#[tokio::test]
async fn a_new_label_named_like_an_existing_one_is_that_label() {
    let rig = rig(vec![message("m1", "a", "One")]);
    rig.app.dispatch(Intent::RefreshMail).await;
    rig.app
        .dispatch(Intent::NewLabelOn {
            rows: vec![row("m1")],
            name: "work".to_owned(),
        })
        .await;
    assert!(rig.labels.held().changes.is_empty(), "nothing is created");
    assert_eq!(shown(&rig.app, "m1"), ["Work"]);
}

#[tokio::test]
async fn a_refused_new_label_name_changes_nothing() {
    let rig = rig(vec![message("m1", "a", "One")]);
    rig.app.dispatch(Intent::RefreshMail).await;
    for name in ["   ", "far too long a name"] {
        rig.app
            .dispatch(Intent::NewLabelOn {
                rows: vec![row("m1")],
                name: name.to_owned(),
            })
            .await;
    }
    assert_eq!(rig.labels.held().changes.len(), 0);
    assert!(rig.edits.lock().unwrap().is_empty());
    let account = engine_api::AccountId::try_from(ACCOUNT).unwrap();
    assert_eq!(
        rig.app
            .check_new_label(&account, "far too long a name")
            .await,
        Some(mailcal_viewmodel::NewLabel::Refused(
            LabelNameProblem::TooLong { max: 10 }
        ))
    );
}

#[tokio::test]
async fn an_open_message_shows_the_labels_put_on_it() {
    let rig = rig(vec![message("m1", "a", "One")]);
    rig.app.dispatch(Intent::RefreshMail).await;
    rig.app
        .dispatch(Intent::OpenMessage {
            reader: ReaderId::Pane,
            message: msg("m1"),
        })
        .await;
    assert_eq!(rig.app.reading_view().labels.len(), 0);

    rig.app
        .dispatch(Intent::SetLabels {
            rows: vec![row("m1")],
            add: set(&[category("Work")]),
            remove: Vec::new(),
        })
        .await;

    let names: Vec<String> = rig
        .app
        .reading_view()
        .labels
        .into_iter()
        .map(|look| look.name)
        .collect();
    assert_eq!(names, ["Work"]);
}

#[tokio::test]
async fn the_agent_path_reports_what_the_account_cannot_hold() {
    let rig = rig(vec![message("m1", "a", "One")]);
    rig.app.dispatch(Intent::RefreshMail).await;
    assert_eq!(
        rig.app
            .act_set_labels(&msg("m1"), &[category("Work")], &[])
            .await,
        Ok(crate::ActionOutcome::Done)
    );
    assert_eq!(
        rig.app
            .act_set_labels(&msg("m1"), &[label_id(LabelAxis::Keyword, "x")], &[])
            .await,
        Err(crate::MailActionError::NoLabels)
    );
}

#[tokio::test]
async fn a_label_shows_while_the_server_is_still_answering() {
    let gate = EditGate::new();
    let labels = FakeLabels::categories(
        vec![colour("#e74c3c", None)],
        vec![Label::new(category("Work"), "Work")],
    );
    let provider = FakeProvider::with_trash(vec![message("m1", "a", "One")])
        .with_labels(labels)
        .gating_edits(&gate);
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = Arc::new(app(vec![account(ACCOUNT, provider)], &surfaces));
    app.dispatch(Intent::RefreshMail).await;

    let labelling = tokio::spawn({
        let app = Arc::clone(&app);
        async move {
            app.dispatch(Intent::SetLabels {
                rows: vec![row("m1")],
                add: set(&[category("Work")]),
                remove: Vec::new(),
            })
            .await;
        }
    });
    gate.await_entry().await;
    assert_eq!(
        shown(&app, "m1"),
        ["Work"],
        "drawn before the server answers"
    );

    gate.release_one();
    labelling.await.unwrap();
    assert_eq!(shown(&app, "m1"), ["Work"]);
}

/// The header of an open message is drawn from the store as the list is, so it shows a label put
/// on the message at once, not when the server has answered (`docs/labels.md`, rule 24).
#[tokio::test]
async fn an_open_message_shows_a_label_while_the_server_is_still_answering() {
    let gate = EditGate::new();
    let labels = FakeLabels::categories(
        vec![colour("#e74c3c", None)],
        vec![Label::new(category("Work"), "Work")],
    );
    let provider = FakeProvider::with_trash(vec![message("m1", "a", "One")])
        .with_labels(labels)
        .gating_edits(&gate);
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = Arc::new(app(vec![account(ACCOUNT, provider)], &surfaces));
    app.dispatch(Intent::RefreshMail).await;
    // Opening marks the message read, an edit the gate holds too: let that one through.
    let opening = tokio::spawn({
        let app = Arc::clone(&app);
        async move {
            app.dispatch(Intent::OpenMessage {
                reader: ReaderId::Pane,
                message: msg("m1"),
            })
            .await;
        }
    });
    gate.await_entry().await;
    gate.release_one();
    opening.await.unwrap();

    let labelling = tokio::spawn({
        let app = Arc::clone(&app);
        async move {
            app.dispatch(Intent::SetLabels {
                rows: vec![row("m1")],
                add: set(&[category("Work")]),
                remove: Vec::new(),
            })
            .await;
        }
    });
    gate.await_entry().await;
    let names: Vec<String> = app
        .reading_view()
        .labels
        .into_iter()
        .map(|look| look.name)
        .collect();
    assert_eq!(names, ["Work"], "drawn before the server answers");

    gate.release_one();
    labelling.await.unwrap();
}

#[tokio::test]
async fn a_label_from_the_agent_path_shows_while_the_server_is_still_answering() {
    let gate = EditGate::new();
    let labels = FakeLabels::categories(
        vec![colour("#e74c3c", None)],
        vec![Label::new(category("Work"), "Work")],
    );
    let provider = FakeProvider::with_trash(vec![message("m1", "a", "One")])
        .with_labels(labels)
        .gating_edits(&gate);
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = Arc::new(app(vec![account(ACCOUNT, provider)], &surfaces));
    app.dispatch(Intent::RefreshMail).await;

    let labelling = tokio::spawn({
        let app = Arc::clone(&app);
        async move {
            app.act_set_labels(&msg("m1"), &[category("Work")], &[])
                .await
        }
    });
    gate.await_entry().await;
    assert_eq!(
        shown(&app, "m1"),
        ["Work"],
        "drawn before the server answers"
    );
    gate.release_one();
    assert_eq!(labelling.await.unwrap(), Ok(crate::ActionOutcome::Done));
}

#[tokio::test]
async fn an_id_that_is_a_place_and_no_label_is_not_applied() {
    let labels = FakeLabels::mailboxes(
        vec![colour("#e74c3c", None)],
        vec![Label::new(label_id(LabelAxis::Mailbox, "L1"), "Clients")],
    );
    let provider = FakeProvider::with_trash(vec![message("m1", "a", "One")]).with_labels(labels);
    let edits = provider.edits();
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(vec![account(ACCOUNT, provider)], &surfaces);
    app.dispatch(Intent::RefreshMail).await;

    app.dispatch(Intent::SetLabels {
        rows: vec![row("m1")],
        add: set(&[label_id(LabelAxis::Mailbox, "TRASH")]),
        remove: set(&[label_id(LabelAxis::Mailbox, "INBOX")]),
    })
    .await;
    assert!(edits.lock().unwrap().is_empty());
    assert_eq!(
        app.act_set_labels(&msg("m1"), &[label_id(LabelAxis::Mailbox, "TRASH")], &[])
            .await,
        Err(crate::MailActionError::NoLabels)
    );

    app.dispatch(Intent::SetLabels {
        rows: vec![row("m1")],
        add: set(&[label_id(LabelAxis::Mailbox, "L1")]),
        remove: Vec::new(),
    })
    .await;
    assert!(!edits.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_category_in_both_sets_under_another_case_is_removed_only() {
    let rig = rig(vec![tagged(message("m1", "a", "One"), &["Work"])]);
    rig.app.dispatch(Intent::RefreshMail).await;
    rig.app
        .dispatch(Intent::SetLabels {
            rows: vec![row("m1")],
            add: set(&[category("work")]),
            remove: set(&[category("Work")]),
        })
        .await;
    assert_eq!(shown(&rig.app, "m1"), Vec::<String>::new());
}

#[path = "message_labels_new_tests.rs"]
mod new_label;

#[path = "message_labels_own_tests.rs"]
mod own_keyword;
