//! Settings → Labels while the account does not answer: a change waits in the outbox, the row says
//! so and offers nothing, and the page follows when the change lands.

use engine_api::{LabelChange, ProviderError};
use mailcal_viewmodel::labels_page::{LabelChangeKind, LabelsFailure, LabelsResult};

use super::{LabelsIntent, fixture, id, names};

#[tokio::test]
async fn a_change_the_account_does_not_answer_waits_and_the_row_says_so() {
    let fx = fixture();
    fx.open().await;
    fx.outlook
        .held()
        .failures
        .push_back(ProviderError::retryable("offline"));

    let view = fx
        .send(LabelsIntent::Rename {
            label: "category:work".into(),
            name: "Job".into(),
        })
        .await;

    let outcome = view.outcome.clone().unwrap();
    assert_eq!(outcome.result, LabelsResult::Queued);
    assert!(!outcome.transient);
    let work = view
        .labels
        .iter()
        .find(|row| row.look.id == "category:work")
        .unwrap();
    assert!(work.waiting);
    let banking = view
        .labels
        .iter()
        .find(|row| row.look.id == "category:Banking")
        .unwrap();
    assert!(!banking.waiting);
    // A second change to the label waits for the first: the page offers none.
    assert!(!fx.app.labels_intent(LabelsIntent::Delete {
        label: "category:work".into()
    }));
}

#[tokio::test]
async fn a_queued_create_is_named_until_it_is_made() {
    let fx = fixture();
    fx.open().await;
    fx.outlook
        .held()
        .failures
        .push_back(ProviderError::retryable("offline"));
    let view = fx
        .send(LabelsIntent::Create {
            name: "Receipts".into(),
            colour: None,
        })
        .await;
    assert_eq!(view.creating, ["Receipts"]);
    assert_eq!(names(&view), ["Banking", "work"]);

    fx.app.flush_outboxes().await;
    fx.app.run_labels().await;

    let view = fx.app.labels_page();
    assert_eq!(view.creating, Vec::<String>::new());
    assert_eq!(names(&view), ["Banking", "Receipts", "work"]);
    assert!(matches!(
        fx.outlook.held().changes.as_slice(),
        [LabelChange::Create { .. }]
    ));
}

#[tokio::test]
async fn a_change_the_account_refuses_says_what_it_was() {
    let fx = fixture();
    fx.open().await;
    fx.outlook
        .held()
        .failures
        .push_back(ProviderError::authentication("expired"));
    let view = fx
        .send(LabelsIntent::Delete {
            label: "category:work".into(),
        })
        .await;
    let outcome = view.outcome.unwrap();
    assert_eq!(outcome.change, LabelChangeKind::Delete);
    assert_eq!(outcome.result, LabelsResult::Failed(LabelsFailure::SignIn));
    let _ = id("outlook");
}

#[tokio::test]
async fn a_queued_delete_that_lands_makes_this_device_forget_the_label() {
    let fx = fixture();
    fx.open().await;
    fx.show("device").await;
    fx.send(LabelsIntent::Create {
        name: "Receipts".into(),
        colour: None,
    })
    .await;
    fx.device
        .held()
        .failures
        .push_back(ProviderError::retryable("offline"));
    fx.send(LabelsIntent::Delete {
        label: "keyword:receipts".into(),
    })
    .await;
    assert_eq!(fx.app.prefs.load().label_attrs_of("device").len(), 1);

    fx.app.flush_outboxes().await;

    assert!(fx.app.prefs.load().label_attrs_of("device").is_empty());
}
