//! The picker's New label…: its outcome is the page's, and a label made in Settings is one the
//! picker finds.

use engine_api::ProviderError;
use mailcal_viewmodel::{NewLabel, labels_page::LabelsResult};

use super::*;
use crate::labels_page::LabelsIntent;

/// What the last change came to; every outcome here answers the picker, and says so.
fn outcome(rig: &Rig) -> LabelsResult {
    let outcome = rig.app.labels_page().outcome.expect("an outcome");
    assert!(outcome.from_picker, "New label… in the picker asked for it");
    outcome.result
}

#[tokio::test]
async fn a_new_label_says_it_was_made_and_a_refused_name_says_why() {
    let rig = rig(vec![message("m1", "a", "One")]);
    rig.app.dispatch(Intent::RefreshMail).await;
    let new = |name: &str| Intent::NewLabelOn {
        rows: vec![row("m1")],
        name: name.to_owned(),
    };

    rig.app.dispatch(new("Travel")).await;
    assert_eq!(outcome(&rig), LabelsResult::Done);

    rig.app.dispatch(new(" Padded")).await;
    assert_eq!(
        outcome(&rig),
        LabelsResult::Refused(LabelNameProblem::Padded)
    );
}

#[tokio::test]
async fn opening_the_labels_page_does_not_show_an_outcome_made_in_the_picker() {
    let rig = rig(vec![message("m1", "a", "One")]);
    rig.app.dispatch(Intent::RefreshMail).await;
    rig.app
        .dispatch(Intent::NewLabelOn {
            rows: vec![row("m1")],
            name: " Padded".to_owned(),
        })
        .await;
    assert!(rig.app.labels_page().outcome.is_some());

    rig.app.labels_intent(LabelsIntent::Opened);
    assert_eq!(rig.app.labels_page().outcome, None);
}

#[tokio::test]
async fn a_new_label_the_account_cannot_make_now_says_it_waits() {
    let rig = rig(vec![message("m1", "a", "One")]);
    rig.app.dispatch(Intent::RefreshMail).await;
    rig.labels
        .held()
        .failures
        .push_back(ProviderError::retryable("offline"));

    rig.app
        .dispatch(Intent::NewLabelOn {
            rows: vec![row("m1")],
            name: "Travel".to_owned(),
        })
        .await;

    assert_eq!(outcome(&rig), LabelsResult::Queued);
    assert!(rig.edits.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_label_made_on_this_device_in_settings_is_found_by_the_picker() {
    let labels = FakeLabels::keywords();
    let provider = FakeProvider::with_trash(vec![message("m1", "a", "One")]).with_labels(labels);
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let dir = tempfile::TempDir::new().unwrap();
    let app = crate::tests_fakes::app_with_prefs(
        vec![account("device", provider)],
        dir.path().join("preferences.toml"),
        &surfaces,
    );
    app.dispatch(Intent::RefreshMail).await;
    let device = engine_api::AccountId::try_from("device").unwrap();
    app.set_local_label_name(&device, "keyword:work", "Work");

    assert_eq!(
        app.check_new_label(&device, "work").await,
        Some(NewLabel::Existing("keyword:work".to_owned()))
    );
}
