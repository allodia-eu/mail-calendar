//! An account's labels as clients draw them, over a fake account's labels.

use std::sync::{Arc, Mutex};

use engine_api::{AccountId, Label, LabelAxis, LabelColours, LabelSupport};
use tempfile::TempDir;

use crate::tests_fakes::{FakeLabels, FakeProvider, account, app_with_prefs, colour, label_id};

fn id(text: &str) -> AccountId {
    AccountId::try_from(text).unwrap()
}

/// Accounts `plain` (no labels), `outlook` (categories, a palette) and `device` (keywords that
/// are listed, so a sync pass stores them; names and colours on the device).
fn fixture() -> (crate::App<FakeProvider>, Arc<FakeLabels>, TempDir) {
    let outlook = FakeLabels::categories(
        vec![colour("#e74c3c", None), colour("#16a766", Some("#ffffff"))],
        vec![
            Label::new(label_id(LabelAxis::Category, "work"), "work")
                .with_colour(Some(colour("#16a766", Some("#ffffff")))),
            Label::new(label_id(LabelAxis::Category, "Banking"), "Banking"),
        ],
    );
    let mut support = LabelSupport::keywords();
    support.listed = true;
    let device = FakeLabels::new(
        support,
        vec![Label::new(
            label_id(LabelAxis::Keyword, "receipts"),
            "receipts",
        )],
    );
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let dir = TempDir::new().unwrap();
    let app = app_with_prefs(
        vec![
            account("plain", FakeProvider::new()),
            account(
                "outlook",
                FakeProvider::new().with_labels(Arc::clone(&outlook)),
            ),
            account("device", FakeProvider::new().with_labels(device)),
        ],
        dir.path().join("preferences.toml"),
        &surfaces,
    );
    (app, outlook, dir)
}

#[tokio::test]
async fn an_account_without_labels_has_no_support_and_no_looks() {
    let (app, _, _dir) = fixture();
    assert_eq!(app.label_support(&id("plain")).await, None);
    assert_eq!(app.label_looks(&id("plain")).await.unwrap().len(), 0);
    assert_eq!(app.label_colours(&id("plain")).await.len(), 0);
}

#[tokio::test]
async fn an_accounts_labels_come_sorted_with_the_accounts_own_colours() {
    let (app, outlook, _dir) = fixture();
    app.refresh_account(&id("outlook")).await;

    let support = app.label_support(&id("outlook")).await.unwrap();
    assert_eq!(support.axis, LabelAxis::Category);
    let looks = app.label_looks(&id("outlook")).await.unwrap();
    let shown: Vec<_> = looks
        .iter()
        .map(|look| (look.name.as_str(), look.colour.as_deref()))
        .collect();
    assert_eq!(shown, [("Banking", None), ("work", Some("#16a766"))]);
    assert!(!looks[0].coloured);
    let palette: Vec<_> = app
        .label_colours(&id("outlook"))
        .await
        .into_iter()
        .map(|entry| entry.colour)
        .collect();
    assert_eq!(palette, ["#e74c3c", "#16a766"]);

    outlook.changed_elsewhere(Vec::new());
    app.refresh_account(&id("outlook")).await;
    assert_eq!(app.label_looks(&id("outlook")).await.unwrap().len(), 0);
}

#[tokio::test]
async fn this_device_names_and_colours_the_labels_of_an_account_that_keeps_neither() {
    let (app, _, _dir) = fixture();
    app.refresh_account(&id("device")).await;
    let account = id("device");

    let before = app.label_looks(&account).await.unwrap();
    assert_eq!(before[0].name, "receipts");
    assert!(before[0].coloured);

    app.set_local_label_name(&account, "keyword:receipts", "Receipts 2026");
    app.set_local_label_colour(&account, "keyword:receipts", Some("#7a4fa6"));
    let after = app.label_looks(&account).await.unwrap();
    assert_eq!(after[0].name, "Receipts 2026");
    assert_eq!(after[0].colour.as_deref(), Some("#7a4fa6"));
    assert_eq!(app.label_colours(&account).await.len(), 10);

    app.forget_local_label(&account, "keyword:receipts");
    assert_eq!(app.label_looks(&account).await.unwrap(), before);
}

#[tokio::test]
async fn removing_an_account_forgets_what_the_device_kept_for_its_labels() {
    let (app, _, _dir) = fixture();
    app.refresh_account(&id("device")).await;
    let account = id("device");
    app.set_local_label_name(&account, "keyword:receipts", "Receipts 2026");
    assert_eq!(app.prefs.load().label_attrs_of("device").len(), 1);

    app.remove_account(&account).await;

    assert!(app.prefs.load().label_attrs_of("device").is_empty());
}

#[test]
fn the_fake_keeps_its_support() {
    let keywords = FakeLabels::keywords();
    let support = engine_api::MailLabels::label_support(&*keywords, &id("a"));
    assert_eq!(support.colours, LabelColours::OnDevice);
}
