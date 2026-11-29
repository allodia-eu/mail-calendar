//! Turn off from the notice (`docs/automatic-replies.md` rules 13 and 14, `docs/notices.md` rule
//! 10): its notice runs from the moment it is asked until it ends, a Turn off that did not switch
//! the reply off is said on the notice and on its own account's page only, it waits behind a Save,
//! and an answer lost keeps what the person typed.

use std::sync::Arc;

use engine_api::ProviderError;
use mailcal_viewmodel::automatic_replies::ReplyResult;

use super::{C, I, act, at, change, fixture, form, reply};
use crate::{
    Surface,
    tests_fakes::{FakeVacation, jmap_vacation},
};

/// A reply being sent on the first of June, the fixture's today.
fn away() -> Arc<FakeVacation> {
    FakeVacation::new(
        reply(
            "Away",
            "Back on the 10th.",
            at(2026, 5, 30, 0, 0),
            at(2026, 6, 10, 0, 0),
        ),
        jmap_vacation(),
    )
}

fn turn_off() -> I {
    I::TurnOff {
        account: "jmap".to_owned(),
    }
}

#[tokio::test]
async fn the_notice_runs_from_the_moment_turn_off_is_asked_until_it_ends() {
    let held = away();
    held.held()
        .write_failures
        .push_back(ProviderError::retryable("no answer yet"));
    let (app, surfaces) = fixture(&held);
    act(&app, I::Opened).await;
    surfaces.lock().unwrap().clear();

    assert!(app.automatic_replies_intent(turn_off()));

    assert!(surfaces.lock().unwrap().contains(&Surface::Notices));
    assert!(app.automatic_replies_sending()[0].turning_off);
    surfaces.lock().unwrap().clear();

    app.run_automatic_replies().await;

    assert!(
        surfaces.lock().unwrap().contains(&Surface::Notices),
        "a Turn off that ended is a notices change, whatever it came to"
    );
    assert!(!app.automatic_replies_sending()[0].turning_off);
}

#[tokio::test]
async fn a_turn_off_that_failed_is_said_on_the_notice_and_on_its_own_page_only() {
    let held = away();
    held.held()
        .write_failures
        .push_back(ProviderError::retryable("no answer yet"));
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;
    act(
        &app,
        I::SelectAccount {
            account: "plain".to_owned(),
        },
    )
    .await;

    act(&app, turn_off()).await;

    assert!(app.automatic_replies_sending()[0].turn_off_failed);
    assert_eq!(
        app.automatic_replies_page().outcome,
        None,
        "not said on another account's page"
    );
    act(
        &app,
        I::SelectAccount {
            account: "jmap".to_owned(),
        },
    )
    .await;
    let outcome = app.automatic_replies_page().outcome.unwrap();
    assert_eq!(outcome.account_id, "jmap");
    assert!(matches!(outcome.result, ReplyResult::Refused { .. }));

    // Asked again, it has not failed yet.
    assert!(app.automatic_replies_intent(turn_off()));
    assert!(!app.automatic_replies_sending()[0].turn_off_failed);
    app.run_automatic_replies().await;
    assert!(app.automatic_replies_sending().is_empty(), "off this time");
}

#[tokio::test]
async fn a_failed_turn_off_is_forgotten_once_the_reply_changes() {
    let held = away();
    held.held()
        .write_failures
        .push_back(ProviderError::retryable("no answer yet"));
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;
    act(&app, turn_off()).await;
    assert!(app.automatic_replies_sending()[0].turn_off_failed);

    held.changed_elsewhere(reply(
        "Away",
        "Back on the 12th.",
        at(2026, 5, 30, 0, 0),
        at(2026, 6, 12, 0, 0),
    ));
    act(&app, I::Refresh).await;

    assert!(!app.automatic_replies_sending()[0].turn_off_failed);
}

#[tokio::test]
async fn turn_off_waits_behind_a_save_of_the_same_reply() {
    let held = away();
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;
    change(
        &app,
        C::SetMessage {
            html: "Back on the 11th.".to_owned(),
        },
    )
    .await;
    assert!(app.automatic_replies_intent(I::Save));

    app.automatic_replies_intent(turn_off());
    app.run_automatic_replies().await;

    let held = held.held();
    assert_eq!(held.writes.len(), 2, "the Save, then the Turn off");
    assert!(!held.reply.enabled);
    assert_eq!(held.reply.reply.text.as_deref(), Some("Back on the 11th."));
}

#[tokio::test]
async fn a_turn_off_whose_answer_was_lost_keeps_what_was_typed() {
    let held = away();
    held.held()
        .write_failures
        .push_back(ProviderError::needs_confirmation("no answer"));
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;
    change(
        &app,
        C::SetSubject {
            subject: "Typed, not saved".to_owned(),
        },
    )
    .await;

    act(&app, turn_off()).await;

    let page = app.automatic_replies_page();
    assert_eq!(
        page.outcome.clone().unwrap().result,
        ReplyResult::MayHaveSaved
    );
    let shown = form(&page);
    assert_eq!(shown.subject.as_deref(), Some("Typed, not saved"));
    assert!(
        shown.enabled,
        "the reply as read again: the write did not land"
    );
    assert!(shown.changed);
}
