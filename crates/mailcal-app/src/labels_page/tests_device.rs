//! Settings → Labels on an account that keeps names and colours on this device: what is sent, and
//! what this device keeps.

use engine_api::LabelChange;
use mailcal_rules::labels_page::{LabelNameProblem, LabelsResult};

use super::{Fixture, LabelsIntent, fixture, id, names};

/// A device account whose page is shown, with a label `receipts` this device named.
async fn shown() -> Fixture {
    let fx = fixture();
    Box::pin(fx.open()).await;
    Box::pin(fx.show("device")).await;
    Box::pin(fx.send(LabelsIntent::Create {
        name: "Receipts".into(),
        colour: Some("#7a4fa6".into()),
    }))
    .await;
    fx
}

#[tokio::test]
async fn a_new_label_is_minted_by_the_engine_and_named_and_coloured_on_this_device() {
    let fx = shown().await;
    let view = fx.app.labels_page();

    assert!(matches!(
        fx.device.held().changes.as_slice(),
        [LabelChange::Create { name, colour: None }] if name == "Receipts"
    ));
    // No message carries the keyword yet, and the label is on the page all the same.
    assert_eq!(names(&view), ["Receipts"]);
    assert_eq!(view.labels[0].look.id, "keyword:receipts");
    assert_eq!(view.labels[0].look.colour.as_deref(), Some("#7a4fa6"));
    assert_eq!(view.outcome.unwrap().result, LabelsResult::Done);
}

#[tokio::test]
async fn a_rename_and_a_recolour_are_kept_here_and_sent_nowhere() {
    let fx = shown().await;
    let sent = fx.device.held().changes.len();

    let view = fx
        .send(LabelsIntent::Rename {
            label: "keyword:receipts".into(),
            name: "Receipts 2026".into(),
        })
        .await;
    assert_eq!(names(&view), ["Receipts 2026"]);
    let view = fx
        .send(LabelsIntent::Recolour {
            label: "keyword:receipts".into(),
            colour: Some("#3f8f55".into()),
        })
        .await;

    assert_eq!(fx.device.held().changes.len(), sent);
    assert_eq!(view.labels[0].look.colour.as_deref(), Some("#3f8f55"));
    assert_eq!(view.outcome.unwrap().result, LabelsResult::Done);
}

#[tokio::test]
async fn a_delete_goes_to_the_account_and_this_device_forgets_the_label() {
    let fx = shown().await;
    assert_eq!(fx.app.prefs.load().label_attrs_of("device").len(), 1);

    let view = fx
        .send(LabelsIntent::Delete {
            label: "keyword:receipts".into(),
        })
        .await;

    assert!(matches!(
        fx.device.held().changes.last(),
        Some(LabelChange::Delete { .. })
    ));
    assert!(fx.app.prefs.load().label_attrs_of("device").is_empty());
    assert_eq!(view.labels, []);
}

#[tokio::test]
async fn a_name_minting_the_keyword_of_another_label_is_taken() {
    let fx = shown().await;
    assert_eq!(
        fx.app.label_name_check("device", "receipts", None),
        Err(LabelNameProblem::Taken)
    );
    assert_eq!(
        fx.app.label_name_check("device", "writing-assistant", None),
        Err(LabelNameProblem::Reserved)
    );
    let _ = id("device");
}

#[tokio::test]
async fn a_name_this_device_would_tidy_is_refused_rather_than_stored_changed() {
    let fx = shown().await;
    for name in ["Two  spaces", "Tab\there", &"x".repeat(200)] {
        assert_eq!(
            fx.app
                .label_name_check("device", name, Some("keyword:receipts")),
            Err(LabelNameProblem::Unusable),
            "{name:?}"
        );
    }
    assert_eq!(
        fx.app
            .label_name_check("device", "Receipts 2026", Some("keyword:receipts")),
        Ok(())
    );
}

#[tokio::test]
async fn a_change_to_a_label_redraws_the_rows_that_carry_it() {
    let fx = shown().await;
    fx.surfaces.lock().unwrap().clear();

    fx.send(LabelsIntent::Rename {
        label: "keyword:receipts".into(),
        name: "Receipts 2026".into(),
    })
    .await;

    assert!(
        fx.surfaces
            .lock()
            .unwrap()
            .contains(&crate::Surface::MailboxList),
        "the list was not drawn again"
    );
}
