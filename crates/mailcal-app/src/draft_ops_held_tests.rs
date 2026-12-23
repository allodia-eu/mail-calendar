//! A draft save the server never confirmed: held in the Outbox, never repeated on its own, and
//! settled by the person, by the next save, or by the send.

use std::sync::{Arc, Mutex};

use engine_api::ProviderKey;
use engine_provider::{Draft, ProviderError};
use mailcal_viewmodel::{QueuedRow, QueuedState};

use super::{SubmitProvider, app_over, composition, document, save};
use crate::{App, DraftStatus, DraftsIntent, Intent, OutboxIntent, QueuedRef, SendStatus};

/// Every draft the server stored, with the copy each one replaced.
type DraftSaves = Arc<Mutex<Vec<(Draft, Option<ProviderKey>)>>>;

const COMPOSER: &str = "compose-1";

fn unanswered() -> ProviderError {
    ProviderError::needs_confirmation("the connection closed before the server answered")
}

fn unreachable() -> ProviderError {
    ProviderError::retryable("no route to host")
}

/// A composer whose one save the server never confirmed, and what the server stores after that.
async fn held() -> (Arc<App<SubmitProvider>>, DraftSaves) {
    let provider = SubmitProvider::answering_saves([unanswered()]);
    let puts = provider.draft_puts();
    let app = app_over(provider);
    app.dispatch(save(COMPOSER, "words", false)).await;
    (app, puts)
}

fn outbox(app: &App<SubmitProvider>) -> Vec<QueuedRow> {
    app.mailbox_list().outbox
}

fn status(app: &App<SubmitProvider>) -> DraftStatus {
    app.draft_status(&composition(COMPOSER))
}

fn target(row: &QueuedRow) -> QueuedRef {
    QueuedRef::from_parts(&row.account, row.op).unwrap()
}

#[tokio::test]
async fn a_save_never_confirmed_is_held_in_the_outbox_and_not_repeated() {
    let (app, puts) = held().await;

    assert_eq!(status(&app), DraftStatus::Unconfirmed);
    let rows = outbox(&app);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].state, QueuedState::DraftUnconfirmed);
    assert_eq!(rows[0].subject, "Later");
    assert_eq!(rows[0].to, "you@test.local");
    assert!(!rows[0].editable, "its composer or Drafts opens it");

    app.dispatch(Intent::ReportNetworkReachable(false)).await;
    app.dispatch(Intent::ReportNetworkReachable(true)).await;
    assert!(puts.lock().unwrap().is_empty(), "nothing saves it again");
    assert_eq!(outbox(&app).len(), 1);
}

#[tokio::test]
async fn a_save_that_only_waits_is_not_in_the_outbox() {
    let app = app_over(SubmitProvider::saving_nothing_for(1));
    app.dispatch(save(COMPOSER, "words", false)).await;

    assert_eq!(status(&app), DraftStatus::Queued);
    assert!(outbox(&app).is_empty(), "it goes out by itself");
}

#[tokio::test]
async fn saving_again_stores_the_held_words_and_the_composer_follows() {
    let (app, puts) = held().await;
    let row = outbox(&app).remove(0);

    app.dispatch(Intent::Outbox(OutboxIntent::ConfirmNotSent(target(&row))))
        .await;

    assert_eq!(puts.lock().unwrap().len(), 1);
    assert_eq!(outbox(&app), []);
    assert_eq!(status(&app), DraftStatus::Saved);

    app.dispatch(save(COMPOSER, "more words", false)).await;
    assert_eq!(
        puts.lock().unwrap()[1].1,
        Some(ProviderKey::new("draft-1").unwrap()),
        "the next save supersedes the copy that was stored"
    );
}

/// Asked to be saved again with no server to save it to, the draft waits like any other, and its
/// composer says so.
#[tokio::test]
async fn saving_again_without_a_network_waits() {
    let provider = SubmitProvider::answering_saves([unanswered(), unreachable()]);
    let puts = provider.draft_puts();
    let app = app_over(provider);
    app.dispatch(save(COMPOSER, "words", false)).await;
    let row = outbox(&app).remove(0);

    app.dispatch(Intent::Outbox(OutboxIntent::ConfirmNotSent(target(&row))))
        .await;

    assert_eq!(status(&app), DraftStatus::Queued);
    app.flush_outboxes().await;
    assert_eq!(puts.lock().unwrap().len(), 1);
    assert_eq!(status(&app), DraftStatus::Saved);
}

#[tokio::test]
async fn giving_a_held_save_up_stores_nothing() {
    let (app, puts) = held().await;
    let row = outbox(&app).remove(0);

    app.dispatch(Intent::Outbox(OutboxIntent::Cancel(target(&row))))
        .await;

    assert_eq!(outbox(&app), []);
    assert!(puts.lock().unwrap().is_empty());
    assert_eq!(status(&app), DraftStatus::Idle);
}

/// Nobody asked for the held words to be stored a second time: an idle timer or a composer closing
/// on the same text says nothing new, and the Outbox goes on asking.
#[tokio::test]
async fn a_save_of_the_same_text_leaves_a_held_one_alone() {
    let (app, puts) = held().await;
    app.dispatch(save(COMPOSER, "words", false)).await;
    assert_eq!(status(&app), DraftStatus::Unconfirmed);

    app.dispatch(save(COMPOSER, "words", true)).await;

    assert!(puts.lock().unwrap().is_empty());
    let rows = outbox(&app);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].state, QueuedState::DraftUnconfirmed);
}

#[tokio::test]
async fn an_edited_save_takes_the_place_of_a_held_one() {
    let (app, puts) = held().await;

    app.dispatch(save(COMPOSER, "other words", false)).await;

    assert_eq!(puts.lock().unwrap().len(), 1);
    assert!(outbox(&app).is_empty());
    assert_eq!(status(&app), DraftStatus::Saved);
}

/// Once the person has given the held save up, the same text is a new request.
#[tokio::test]
async fn the_same_text_is_saved_again_once_the_held_save_was_given_up() {
    let (app, puts) = held().await;
    let row = outbox(&app).remove(0);
    app.dispatch(Intent::Outbox(OutboxIntent::Cancel(target(&row))))
        .await;

    app.dispatch(save(COMPOSER, "words", false)).await;

    assert_eq!(puts.lock().unwrap().len(), 1);
    assert_eq!(status(&app), DraftStatus::Saved);
}

#[tokio::test(start_paused = true)]
async fn a_send_takes_the_place_of_its_own_held_save() {
    let provider = SubmitProvider::answering_saves([unanswered()]);
    let (puts, sent) = (provider.draft_puts(), provider.submissions());
    let app = app_over(provider);
    app.dispatch(save(COMPOSER, "words", false)).await;
    assert_eq!(outbox(&app).len(), 1);

    app.dispatch(Intent::SubmitRichMail {
        from: None,
        to: "you@test.local".to_owned(),
        cc: String::new(),
        bcc: String::new(),
        subject: "Later".to_owned(),
        document: document("words"),
        blobs: Vec::new(),
        composition: Some(composition(COMPOSER)),
    })
    .await;

    assert_eq!(sent.lock().unwrap().len(), 1);
    assert_eq!(app.send_status(), SendStatus::Idle, "its hint has ended");
    assert_eq!(outbox(&app), []);
    assert!(puts.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_waiting_save_that_goes_unanswered_is_held_and_logged_as_a_draft() {
    crate::tests_log_capture::install();
    let app = app_over(SubmitProvider::answering_saves([
        unreachable(),
        unanswered(),
    ]));
    app.dispatch(save(COMPOSER, "words", false)).await;
    assert_eq!(status(&app), DraftStatus::Queued);

    app.flush_outboxes().await;

    assert_eq!(status(&app), DraftStatus::Unconfirmed);
    assert_eq!(outbox(&app)[0].state, QueuedState::DraftUnconfirmed);
    app.dispatch(save(COMPOSER, "words", false)).await;
    assert_eq!(outbox(&app).len(), 1, "the same text asks for nothing");
    let lines = crate::tests_log_capture::lines_from(&["mailcal_app::outbox_ops::outbox_log"]);
    assert!(
        lines
            .iter()
            .any(|line| line.contains("draft save") && line.contains("may have been stored")),
        "{}",
        lines.join("\n")
    );
}

#[tokio::test]
async fn a_waiting_save_the_server_refuses_says_so_in_its_composer() {
    let app = app_over(SubmitProvider::answering_saves([
        unreachable(),
        ProviderError::permanent("552 over quota"),
    ]));
    app.dispatch(save(COMPOSER, "words", false)).await;

    app.flush_outboxes().await;

    assert_eq!(status(&app), DraftStatus::Failed);
    assert!(!app.draft_is_stored(&composition(COMPOSER)));
}

/// Discarding the message gives its held save up; closing its composer keeps the words in the
/// Outbox, which may be the only place that has them.
#[tokio::test]
async fn a_discard_gives_a_held_save_up_and_closing_the_composer_does_not() {
    for (leave, rows) in [
        (
            DraftsIntent::Discard {
                composition: composition(COMPOSER),
            },
            0,
        ),
        (
            DraftsIntent::Close {
                composition: composition(COMPOSER),
            },
            1,
        ),
    ] {
        let (app, _puts) = held().await;
        app.dispatch(Intent::Drafts(leave)).await;
        assert_eq!(outbox(&app).len(), rows);
    }
}

/// A save a drain stored is not the text the last landed save compared itself with, so going back
/// to that text is a change the server has to hear of.
#[tokio::test]
async fn going_back_to_the_landed_text_after_a_drain_stored_an_edit_is_written() {
    let provider = SubmitProvider::new();
    let (puts, answers) = (provider.draft_puts(), provider.save_answers());
    let app = app_over(provider);
    app.dispatch(save(COMPOSER, "the text", false)).await;
    answers.lock().unwrap().push_back(unreachable());
    app.dispatch(save(COMPOSER, "an edit", false)).await;
    app.flush_outboxes().await;
    assert_eq!(status(&app), DraftStatus::Saved);

    app.dispatch(save(COMPOSER, "the text", false)).await;

    assert_eq!(puts.lock().unwrap().len(), 3);
}
