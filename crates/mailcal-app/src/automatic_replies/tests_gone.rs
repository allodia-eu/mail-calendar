//! An account that stops being used for mail while its work waits takes the work and the form with
//! it, and the page shows another (`docs/automatic-replies.md` rule 3); and a Save that landed but
//! could not be read again leaves no stale form behind.

use std::sync::Arc;

use engine_api::ProviderError;
use mailcal_viewmodel::automatic_replies::ReplyResult;

use super::{C, I, act, change, fixture, form, holiday, html};
use crate::tests_fakes::{FakeProvider, account};

async fn stop_using_for_mail(
    app: &crate::App<FakeProvider>,
    held: &Arc<crate::tests_fakes::FakeVacation>,
) {
    let mut calendar_only = account("jmap", FakeProvider::new().with_vacation(Arc::clone(held)));
    calendar_only.uses_mail = false;
    app.add_account_deferred(calendar_only).await;
}

#[tokio::test]
async fn a_save_queued_behind_a_read_that_finds_the_account_gone_is_dropped() {
    let held = holiday();
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;
    change(
        &app,
        C::SetMessage {
            html: "Mine.".to_owned(),
        },
    )
    .await;
    // The read it queues runs first.
    stop_using_for_mail(&app, &held).await;
    app.automatic_replies_intent(I::Save);

    app.run_automatic_replies().await;

    assert_eq!(held.held().writes.len(), 0);
    let page = app.automatic_replies_page();
    assert_eq!(
        page.selected.as_deref(),
        Some("plain"),
        "another account is shown"
    );
    assert_eq!(page.form, None);
    assert!(!page.picker_held && !page.held);
    let outcome = page
        .outcome
        .unwrap_or_else(|| panic!("the form's change was not saved, and the page says so"));
    assert_eq!(outcome.result, ReplyResult::AccountGone);
}

#[tokio::test]
async fn a_save_taken_up_after_its_account_stopped_being_used_for_mail_sends_nothing() {
    let held = holiday();
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;
    change(
        &app,
        C::SetMessage {
            html: "Mine.".to_owned(),
        },
    )
    .await;
    assert!(app.automatic_replies_intent(I::Save));
    stop_using_for_mail(&app, &held).await;

    app.run_automatic_replies().await;

    assert_eq!(held.held().writes.len(), 0);
    let page = app.automatic_replies_page();
    assert_eq!(page.selected.as_deref(), Some("plain"));
    assert!(!page.picker_held && !page.held);
    assert_eq!(
        page.outcome.clone().unwrap().result,
        ReplyResult::AccountGone
    );
    assert!(!page.accounts.iter().any(|row| row.account_id == "jmap"));
}

#[tokio::test]
async fn a_save_that_landed_and_could_not_be_read_again_leaves_no_stale_form() {
    let held = holiday();
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;
    change(
        &app,
        C::SetMessage {
            html: "Mine.".to_owned(),
        },
    )
    .await;
    held.held()
        .read_failures
        .push_back(ProviderError::retryable("no answer"));

    act(&app, I::Save).await;
    act(&app, I::Refresh).await;

    let page = app.automatic_replies_page();
    let shown = form(&page);
    assert_eq!(shown.message.body, html("Mine."));
    assert!(!shown.changed, "the reply as saved, nothing left to save");
    change(
        &app,
        C::SetMessage {
            html: "Mine, again.".to_owned(),
        },
    )
    .await;
    act(&app, I::Save).await;
    assert_eq!(
        app.automatic_replies_page().outcome.unwrap().result,
        ReplyResult::Saved { rules: None },
        "not taken for a change made elsewhere"
    );
}
