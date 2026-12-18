//! The keyword the app marks its own mail with is never a label (`docs/labels.md`).

use engine_api::{AccountId, Keyword};
use mailcal_account::DRAFTED_REPLY_KEYWORD;

use super::*;
use crate::MailActionError;

const OWN: &str = "keyword:writing-assistant";

fn keyword(name: &str) -> LabelId {
    label_id(LabelAxis::Keyword, name)
}

fn marked(mut message: Message) -> Message {
    for name in [DRAFTED_REPLY_KEYWORD, "work"] {
        message.keywords.insert(Keyword::new(name).unwrap());
    }
    message
}

async fn keyword_rig() -> (
    App<FakeProvider>,
    Arc<Mutex<Vec<MailEdit>>>,
    tempfile::TempDir,
) {
    let mut support = LabelSupport::keywords();
    support.listed = true;
    let labels = FakeLabels::new(
        support,
        vec![
            Label::new(keyword("work"), "work"),
            Label::new(keyword(DRAFTED_REPLY_KEYWORD), DRAFTED_REPLY_KEYWORD),
        ],
    );
    let provider =
        FakeProvider::with_trash(vec![marked(message("m1", "a", "One"))]).with_labels(labels);
    let edits = provider.edits();
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let dir = tempfile::TempDir::new().unwrap();
    let app = crate::tests_fakes::app_with_prefs(
        vec![account(ACCOUNT, provider)],
        dir.path().join("preferences.toml"),
        &surfaces,
    );
    app.dispatch(Intent::RefreshMail).await;
    (app, edits, dir)
}

#[tokio::test]
async fn the_apps_own_keyword_shows_no_chip_and_no_label() {
    let (app, _, _dir) = keyword_rig().await;
    let account = AccountId::try_from(ACCOUNT).unwrap();

    assert_eq!(shown(&app, "m1"), ["work"]);
    let looks = app.label_looks(&account).await.unwrap();
    assert_eq!(
        looks.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(),
        ["keyword:work"]
    );
    let picker = app.label_picker(&[row("m1")]).await.unwrap();
    assert!(picker.labels.iter().all(|label| label.look.id != OWN));
    assert_eq!(picker.labels.len(), 1);
}

#[tokio::test]
async fn the_apps_own_keyword_is_not_applied_or_removed() {
    let (app, edits, _dir) = keyword_rig().await;
    let own = keyword(DRAFTED_REPLY_KEYWORD);

    assert_eq!(
        app.act_set_labels(&msg("m1"), std::slice::from_ref(&own), &[])
            .await,
        Err(MailActionError::NoLabels)
    );
    assert_eq!(
        app.act_set_labels(&msg("m1"), &[], std::slice::from_ref(&own))
            .await,
        Err(MailActionError::NoLabels)
    );
    app.dispatch(Intent::SetLabels {
        rows: vec![row("m1")],
        add: vec![own],
        remove: Vec::new(),
    })
    .await;
    assert!(edits.lock().unwrap().is_empty());
}
