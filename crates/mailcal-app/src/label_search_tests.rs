//! Pressing a label finds the mail carrying it, in its own account.

use std::sync::{Arc, Mutex};

use engine_api::{Category, Label, LabelAxis, Message};

use crate::{
    App, Intent,
    tests_fakes::{
        FakeLabels, FakeProvider, account, app, colour, flat_subjects, label_id, message,
    },
};

fn tagged(mut message: Message, name: &str) -> Message {
    message.categories.insert(Category::new(name).unwrap());
    message
}

fn labels() -> Arc<FakeLabels> {
    FakeLabels::categories(
        vec![colour("#e74c3c", None)],
        vec![
            Label::new(label_id(LabelAxis::Category, "Work"), "Work"),
            Label::new(label_id(LabelAxis::Category, "Red Alert"), "Red Alert"),
        ],
    )
}

async fn two_accounts() -> App<FakeProvider> {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![
            account(
                "one",
                FakeProvider::with_trash(vec![
                    tagged(message("a1", "a", "Tagged one"), "Work"),
                    tagged(message("a2", "a", "Spaced one"), "Red Alert"),
                    message("a3", "a", "Plain one"),
                ])
                .with_labels(labels()),
            ),
            account(
                "two",
                FakeProvider::with_trash(vec![tagged(message("b1", "a", "Tagged two"), "Work")])
                    .with_labels(labels()),
            ),
        ],
        &surfaces,
    );
    app.dispatch(Intent::RefreshMail).await;
    app
}

fn account_id(id: &str) -> engine_api::AccountId {
    engine_api::AccountId::try_from(id).unwrap()
}

#[tokio::test]
async fn a_label_finds_its_mail_in_its_own_account_only() {
    let app = two_accounts().await;
    app.dispatch(Intent::SearchLabel {
        account: account_id("one"),
        label: label_id(LabelAxis::Category, "Work"),
    })
    .await;
    assert_eq!(flat_subjects(&app.mailbox_list()), ["Tagged one"]);
    assert_eq!(
        app.mailbox_list().selected_account.as_deref(),
        Some("one"),
        "the list stays on the account searched"
    );
}

#[tokio::test]
async fn a_label_name_with_a_space_is_found() {
    let app = two_accounts().await;
    app.dispatch(Intent::SearchLabel {
        account: account_id("one"),
        label: label_id(LabelAxis::Category, "Red Alert"),
    })
    .await;
    assert_eq!(flat_subjects(&app.mailbox_list()), ["Spaced one"]);
}

#[tokio::test]
async fn leaving_a_label_search_returns_to_the_place_it_began_from() {
    let app = two_accounts().await;
    assert_eq!(app.mailbox_list().selected_account, None);

    app.dispatch(Intent::SearchLabel {
        account: account_id("one"),
        label: label_id(LabelAxis::Category, "Work"),
    })
    .await;
    assert_eq!(app.mailbox_list().selected_account.as_deref(), Some("one"));

    app.dispatch(Intent::Search(None)).await;
    assert_eq!(app.mailbox_list().selected_account, None);
}

#[tokio::test]
async fn choosing_the_labels_account_after_a_label_search_keeps_it_when_the_search_is_cleared() {
    let app = two_accounts().await;
    app.dispatch(Intent::SearchLabel {
        account: account_id("one"),
        label: label_id(LabelAxis::Category, "Work"),
    })
    .await;
    app.dispatch(Intent::SelectAccount(Some("one".to_owned())))
        .await;

    app.dispatch(Intent::Search(None)).await;
    assert_eq!(app.mailbox_list().selected_account.as_deref(), Some("one"));
}

#[tokio::test]
async fn a_label_search_says_the_query_it_runs_so_a_client_can_show_it_in_its_field() {
    let app = two_accounts().await;
    assert_eq!(app.search_in_force(), None);

    app.dispatch(Intent::SearchLabel {
        account: account_id("one"),
        label: label_id(LabelAxis::Category, "Red Alert"),
    })
    .await;
    assert_eq!(
        app.search_in_force().as_deref(),
        Some(r#"label:"category:Red Alert""#)
    );

    app.dispatch(Intent::Search(None)).await;
    assert_eq!(app.search_in_force(), None);
}
