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

#[tokio::test]
async fn a_queued_create_that_lands_keeps_its_name_and_colour_on_this_device() {
    let fx = fixture();
    fx.open().await;
    fx.show("device").await;
    fx.device
        .held()
        .failures
        .push_back(ProviderError::retryable("offline"));
    let view = fx
        .send(LabelsIntent::Create {
            name: "Receipts".into(),
            colour: Some("#7a4fa6".into()),
        })
        .await;
    assert_eq!(view.outcome.unwrap().result, LabelsResult::Queued);
    let kept = fx.app.prefs.load().label_attrs_of("device");
    assert_eq!(
        kept.get("keyword:receipts").unwrap().colour.as_deref(),
        Some("#7a4fa6")
    );

    fx.app.flush_outboxes().await;

    let kept = fx.app.prefs.load().label_attrs_of("device");
    let attrs = kept.get("keyword:receipts").expect("kept");
    assert_eq!(attrs.name.as_deref(), Some("Receipts"));
    assert_eq!(attrs.colour.as_deref(), Some("#7a4fa6"));
}

#[tokio::test]
async fn a_queued_create_refused_for_good_makes_this_device_forget_it() {
    let fx = fixture();
    fx.open().await;
    fx.show("device").await;
    fx.device
        .held()
        .failures
        .push_back(ProviderError::retryable("offline"));
    fx.send(LabelsIntent::Create {
        name: "Receipts".into(),
        colour: Some("#7a4fa6".into()),
    })
    .await;
    assert_eq!(fx.app.prefs.load().label_attrs_of("device").len(), 1);
    fx.device
        .held()
        .failures
        .push_back(ProviderError::authentication("expired"));

    fx.app.flush_outboxes().await;

    assert!(fx.app.prefs.load().label_attrs_of("device").is_empty());
}

#[tokio::test]
async fn an_account_removed_while_a_change_waits_to_be_written_says_so() {
    let fx = fixture();
    fx.open().await;
    fx.app.remove_account(&id("outlook")).await;
    fx.app
        .write_labels(
            &id("outlook"),
            crate::labels_page::Change::Delete {
                label: "category:work".into(),
            },
        )
        .await;

    let outcome = fx.app.labels_state().outcome.clone().expect("an outcome");
    assert_eq!(outcome.result, LabelsResult::AccountGone);
}

/// The older change waits out its delay, so the newer one waits with it although the account
/// would answer now.
#[tokio::test]
async fn a_change_behind_a_waiting_one_waits_too() {
    let fx = fixture();
    fx.open().await;
    fx.outlook
        .held()
        .failures
        .push_back(ProviderError::retryable("offline"));
    fx.send(LabelsIntent::Create {
        name: "Receipts".into(),
        colour: None,
    })
    .await;

    let result = fx
        .app
        .write_labels(
            &id("outlook"),
            crate::labels_page::Change::Rename {
                label: "category:work".into(),
                name: "Job".into(),
            },
        )
        .await;

    assert_eq!(result, LabelsResult::Queued);
}

#[tokio::test]
async fn a_change_the_account_never_confirmed_may_have_been_made() {
    let fx = fixture();
    fx.open().await;
    fx.outlook
        .held()
        .failures
        .push_back(ProviderError::needs_confirmation("no answer"));

    let view = fx
        .send(LabelsIntent::Rename {
            label: "category:work".into(),
            name: "Job".into(),
        })
        .await;

    let outcome = view.outcome.clone().unwrap();
    assert_eq!(outcome.result, LabelsResult::MayHaveSaved);
    assert!(!outcome.transient, "it stays until it is read");
    assert!(
        view.labels.iter().all(|row| !row.waiting),
        "nothing repeats it"
    );
}

/// The account may have the label, so the name and colour only this device keeps stay with it.
#[tokio::test]
async fn a_create_never_confirmed_keeps_its_look_on_this_device() {
    for waited in [false, true] {
        let fx = fixture();
        fx.open().await;
        fx.show("device").await;
        if waited {
            fx.device
                .held()
                .failures
                .push_back(ProviderError::retryable("offline"));
        }
        fx.device
            .held()
            .failures
            .push_back(ProviderError::needs_confirmation("no answer"));
        fx.send(LabelsIntent::Create {
            name: "Receipts".into(),
            colour: Some("#7a4fa6".into()),
        })
        .await;
        fx.app.flush_outboxes().await;

        let kept = fx.app.prefs.load().label_attrs_of("device");
        assert!(kept.contains_key("keyword:receipts"), "waited: {waited}");
    }
}
