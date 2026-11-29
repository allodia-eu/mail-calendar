//! What a write comes to (`docs/automatic-replies.md` rules 12 and 13): a reply changed elsewhere
//! read again and replaced by the next Save, an answer lost read again, the account's rules
//! switched off by the server, and a refusal.

use engine_api::{ProviderError, RulesEffect};
use mailcal_viewmodel::automatic_replies::{
    ReplyChangeKind, ReplyFailure, ReplyResult, ReplyRulesEffect,
};

use super::{C, I, act, at, change, fixture, form, holiday, html, reply};

#[tokio::test]
async fn a_reply_changed_elsewhere_is_read_again_and_the_next_save_replaces_it() {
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
    held.changed_elsewhere(reply(
        "Theirs",
        "Theirs.",
        at(2026, 8, 1, 0, 0),
        at(2026, 8, 2, 0, 0),
    ));

    act(&app, I::Save).await;

    let page = app.automatic_replies_page();
    assert_eq!(
        page.outcome.clone().unwrap().result,
        ReplyResult::ChangedElsewhere
    );
    assert_eq!(held.held().writes.len(), 0, "nothing was written over it");
    let shown = form(&page);
    assert_eq!(shown.message.body, html("Mine."), "what was typed stays");
    assert_eq!(
        shown.subject.as_deref(),
        Some("Theirs"),
        "what was not follows the read"
    );
    assert_eq!(shown.start.date.as_deref(), Some("2026-08-01"));

    act(&app, I::Save).await;

    let stored = held.held().reply.clone();
    assert_eq!(stored.reply.text.as_deref(), Some("Mine."));
    assert_eq!(stored.reply.subject.as_deref(), Some("Theirs"));
    assert_eq!(
        app.automatic_replies_page().outcome.unwrap().result,
        ReplyResult::Saved { rules: None }
    );
}

#[tokio::test]
async fn an_answer_lost_says_it_may_have_been_saved_and_reads_again() {
    let held = holiday();
    {
        let mut scripted = held.held();
        scripted
            .write_failures
            .push_back(ProviderError::needs_confirmation("no answer"));
        scripted.stored_anyway = true;
    }
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;
    change(
        &app,
        C::SetMessage {
            html: "Mine.".to_owned(),
        },
    )
    .await;
    let reads = held.held().reads;

    act(&app, I::Save).await;

    let page = app.automatic_replies_page();
    let outcome = page.outcome.clone().unwrap();
    assert_eq!(outcome.result, ReplyResult::MayHaveSaved);
    assert!(!outcome.transient);
    assert_eq!(
        held.held().reads,
        reads + 1,
        "read again before another write"
    );
    assert_eq!(
        form(&page).message.body,
        html("Mine."),
        "the reply as the server now holds it"
    );
    assert!(!form(&page).changed);
}

#[tokio::test]
async fn a_server_that_switched_the_account_rules_off_says_so() {
    for (effect, said) in [
        (RulesEffect::Deactivated, ReplyRulesEffect::SwitchedOff),
        (RulesEffect::StillDeactivated, ReplyRulesEffect::StillOff),
        (RulesEffect::Unknown, ReplyRulesEffect::Unknown),
    ] {
        let held = holiday();
        held.held().rules = effect;
        let (app, _) = fixture(&held);
        act(&app, I::Opened).await;
        change(
            &app,
            C::SetMessage {
                html: "Mine.".to_owned(),
            },
        )
        .await;

        act(&app, I::Save).await;

        let outcome = app.automatic_replies_page().outcome.unwrap();
        assert_eq!(outcome.result, ReplyResult::Saved { rules: Some(said) });
        assert!(!outcome.transient, "something to read");
    }
}

#[tokio::test]
async fn a_refused_write_says_why_and_keeps_the_form() {
    let held = holiday();
    held.held()
        .write_failures
        .push_back(ProviderError::retryable("no answer yet"));
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;
    change(
        &app,
        C::SetMessage {
            html: "Mine.".to_owned(),
        },
    )
    .await;

    act(&app, I::Save).await;

    let page = app.automatic_replies_page();
    let outcome = page.outcome.clone().unwrap();
    assert_eq!(outcome.change, ReplyChangeKind::Save);
    assert_eq!(
        outcome.result,
        ReplyResult::Refused {
            failure: ReplyFailure::Unreachable
        }
    );
    assert!(
        form(&page).changed && form(&page).can_save,
        "Save tries again"
    );
}

#[tokio::test]
async fn while_a_save_runs_the_form_is_held_and_the_core_refuses_what_it_would_send() {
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

    assert!(
        app.automatic_replies_intent(I::Save),
        "queued, nothing runs it yet"
    );
    let page = app.automatic_replies_page();
    assert!(page.fields_held && page.held && page.picker_held);
    assert!(!form(&page).can_save);
    change(
        &app,
        C::SetMessage {
            html: "Changed meanwhile.".to_owned(),
        },
    )
    .await;
    assert!(
        !app.automatic_replies_intent(I::Save),
        "held: nothing more is queued"
    );

    app.run_automatic_replies().await;

    assert_eq!(held.held().writes.len(), 1);
    assert_eq!(held.held().reply.reply.text.as_deref(), Some("Mine."));
    assert!(!app.automatic_replies_page().fields_held);
}
