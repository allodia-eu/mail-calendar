//! What the form holds over the reply as read (`docs/automatic-replies.md` rules 10 and 13): a
//! field brought back to what was read is no change, so the form follows the next read; Discard
//! goes back to the reply as last read; an answer lost on a write that did not land keeps what was
//! typed; a read that fails once one succeeded keeps the form; and each account's editor is given
//! its own message.

use std::sync::{Arc, Mutex};

use engine_api::{AutoReply, ProviderError, VacationResponse};
use mailcal_viewmodel::automatic_replies::{ReplyBound, ReplyFailure, ReplyListState, ReplyResult};

use super::{
    C, I, act, at, change, fixture, form, holiday, html, reply, set_date, set_time, type_message,
};
use crate::tests_fakes::{FakeProvider, FakeVacation, account, app, jmap_vacation};

fn subject(app: &crate::App<FakeProvider>) -> Option<String> {
    form(&app.automatic_replies_page()).subject.clone()
}

#[tokio::test]
async fn words_sent_back_as_read_follow_a_reply_changed_elsewhere() {
    let held = FakeVacation::new(
        VacationResponse::default().with_reply(
            AutoReply::default()
                .with_subject("Away")
                .with_html("<p>Away</p>"),
        ),
        jmap_vacation(),
    );
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;
    let seed = form(&app.automatic_replies_page()).message.seed;

    // The editor and the subject field send back what they were given; only the switch moves.
    type_message(&app, "<p>Away</p>").await;
    let subject_typed = "Away".to_owned();
    change(
        &app,
        C::SetSubject {
            subject: subject_typed,
        },
    )
    .await;
    change(&app, C::SetEnabled { enabled: true }).await;
    held.changed_elsewhere(
        VacationResponse::default().with_reply(
            AutoReply::default()
                .with_subject("Theirs")
                .with_html("<p>Theirs</p>"),
        ),
    );
    act(&app, I::Save).await;

    let page = app.automatic_replies_page();
    assert_eq!(
        page.outcome.clone().unwrap().result,
        ReplyResult::ChangedElsewhere
    );
    assert_eq!(form(&page).message.body, html("<p>Theirs</p>"), "not typed");
    assert_ne!(
        form(&page).message.seed,
        seed,
        "the editor loads the words read"
    );
    assert_eq!(subject(&app).as_deref(), Some("Theirs"));
    act(&app, I::Save).await;
    let stored = held.held().reply.clone();
    assert!(stored.enabled, "what was typed is saved");
    assert_eq!(stored.reply.html.as_deref(), Some("<p>Theirs</p>"));
    assert_eq!(stored.reply.subject.as_deref(), Some("Theirs"));
}

#[tokio::test]
async fn a_form_brought_back_to_the_reply_as_read_follows_the_next_read() {
    let held = holiday();
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;

    let away = |text: &str| C::SetSubject {
        subject: text.to_owned(),
    };
    change(&app, away("Awa")).await;
    change(&app, away("Away")).await;
    set_date(&app, ReplyBound::End, None).await;
    set_date(&app, ReplyBound::End, Some("2026-07-11")).await;
    set_date(&app, ReplyBound::Start, Some("2026-07-05")).await;
    set_date(&app, ReplyBound::Start, Some("2026-07-01")).await;
    set_time(&app, ReplyBound::Start, "09:00").await;
    set_time(&app, ReplyBound::Start, "00:00").await;
    let page = app.automatic_replies_page();
    assert!(!form(&page).changed && !page.picker_held);

    held.changed_elsewhere(reply(
        "Theirs",
        "Theirs.",
        at(2026, 8, 1, 0, 0),
        at(2026, 8, 2, 0, 0),
    ));
    act(&app, I::Refresh).await;

    assert_eq!(subject(&app).as_deref(), Some("Theirs"));
    assert_eq!(
        form(&app.automatic_replies_page()).start.date.as_deref(),
        Some("2026-08-01")
    );
}

#[tokio::test]
async fn a_time_set_with_no_day_is_not_kept() {
    let held = FakeVacation::new(
        VacationResponse::default().with_reply(AutoReply::default().with_text("Away")),
        jmap_vacation(),
    );
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;

    set_time(&app, ReplyBound::Start, "09:00").await;
    let page = app.automatic_replies_page();
    assert!(!form(&page).changed);
    assert_eq!(form(&page).start.time, None, "shown only beside a day");

    set_date(&app, ReplyBound::Start, Some("2026-07-01")).await;
    assert_eq!(
        form(&app.automatic_replies_page()).start.time.as_deref(),
        Some("00:00")
    );
}

#[tokio::test]
async fn discard_goes_back_to_the_reply_as_last_read() {
    let held = holiday();
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;
    let typed = "Mine".to_owned();
    change(&app, C::SetSubject { subject: typed }).await;
    held.changed_elsewhere(reply(
        "Theirs",
        "Theirs.",
        at(2026, 8, 1, 0, 0),
        at(2026, 8, 2, 0, 0),
    ));
    act(&app, I::Refresh).await;
    assert_eq!(subject(&app).as_deref(), Some("Mine"), "kept while typed");

    act(&app, I::Discard).await;

    let page = app.automatic_replies_page();
    assert_eq!(subject(&app).as_deref(), Some("Theirs"));
    assert_eq!(form(&page).start.date.as_deref(), Some("2026-08-01"));
    assert!(!form(&page).changed);
}

#[tokio::test]
async fn an_answer_lost_on_a_write_that_did_not_land_keeps_what_was_typed() {
    let held = holiday();
    held.held()
        .write_failures
        .push_back(ProviderError::needs_confirmation("no answer"));
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;
    type_message(&app, "<p>A long message.</p>").await;

    act(&app, I::Save).await;

    let page = app.automatic_replies_page();
    assert_eq!(
        page.outcome.clone().unwrap().result,
        ReplyResult::MayHaveSaved
    );
    assert_eq!(form(&page).message.body, html("<p>A long message.</p>"));
    assert!(form(&page).changed && form(&page).can_save);
}

#[tokio::test]
async fn a_subject_s_line_breaks_are_written_as_one_kind() {
    let held = holiday();
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;
    let typed = "Out of\r\nthe office\rtoday".to_owned();
    change(&app, C::SetSubject { subject: typed }).await;

    act(&app, I::Save).await;

    assert_eq!(
        held.held().reply.reply.subject.as_deref(),
        Some("Out of\nthe office\ntoday")
    );
}

#[tokio::test]
async fn another_account_s_reply_is_a_new_seed_for_the_editor() {
    let same = || holiday();
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![
            account("one", FakeProvider::new().with_vacation(same())),
            account("two", FakeProvider::new().with_vacation(same())),
        ],
        &surfaces,
    );
    act(&app, I::Opened).await;
    let first = form(&app.automatic_replies_page()).message.seed;

    let account = "two".to_owned();
    act(&app, I::SelectAccount { account }).await;

    let page = app.automatic_replies_page();
    assert_eq!(page.selected.as_deref(), Some("two"));
    assert_ne!(
        form(&page).message.seed,
        first,
        "the same words, another reply"
    );
}

#[tokio::test]
async fn a_read_that_fails_after_one_succeeded_keeps_the_form_and_says_so() {
    let held = holiday();
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;
    let typed = "Mine".to_owned();
    change(&app, C::SetSubject { subject: typed }).await;
    let seed = form(&app.automatic_replies_page()).message.seed;
    held.held()
        .read_failures
        .push_back(ProviderError::retryable("no answer"));

    act(&app, I::Refresh).await;

    let page = app.automatic_replies_page();
    assert_eq!(page.state, ReplyListState::Read, "the reply as last read");
    assert_eq!(page.read_failed, Some(ReplyFailure::Unreachable));
    assert_eq!(
        subject(&app).as_deref(),
        Some("Mine"),
        "what was typed stays"
    );
    assert!(form(&page).changed && form(&page).can_save);
    assert_eq!(form(&page).message.seed, seed, "the editor is left alone");

    act(&app, I::Refresh).await;

    let page = app.automatic_replies_page();
    assert_eq!(page.read_failed, None, "read again");
    assert_eq!(subject(&app).as_deref(), Some("Mine"));
}

#[tokio::test]
async fn a_read_that_fails_with_nothing_read_yet_shows_the_failure_alone() {
    let held = holiday();
    held.held()
        .read_failures
        .push_back(ProviderError::retryable("no answer"));
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;

    let page = app.automatic_replies_page();
    assert_eq!(
        page.state,
        ReplyListState::Failed(ReplyFailure::Unreachable)
    );
    assert_eq!((page.form, page.read_failed), (None, None));
}
