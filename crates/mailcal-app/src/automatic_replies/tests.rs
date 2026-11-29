//! Settings → Automatic replies over a fake account's reply: which accounts offer one, what the
//! form offers by the account's vocabulary, and Save and Discard. The days are in
//! `tests_dates.rs`, the writes' outcomes in `tests_writes.rs`, the notice in `tests_notice.rs`.

use std::sync::{Arc, Mutex};

use engine_api::{
    AutoReply, ProviderError, ReplyAudience, UtcDateTime, VacationResponse, VacationVocabulary,
    VacationWindow, WindowSupport,
};
use mailcal_viewmodel::automatic_replies::{
    AutomaticRepliesView, ReplyAudienceView, ReplyDates, ReplyFailure, ReplyFormView,
    ReplyFormatting, ReplyListState, ReplyOffer, ReplyRefusal, ReplyResult,
};

use super::{AutomaticRepliesIntent as I, AutomaticReplyChange as C};
use crate::{
    App, Surface,
    tests_fakes::{FakeProvider, FakeVacation, account, app, jmap_vacation},
};

#[path = "tests_dates.rs"]
mod dates;
#[path = "tests_details.rs"]
mod details;
#[path = "tests_foreground.rs"]
mod foreground;
#[path = "tests_gone.rs"]
mod gone;
#[path = "tests_notice.rs"]
mod notice;
#[path = "tests_turn_off.rs"]
mod turn_off;
#[path = "tests_writes.rs"]
mod writes;

/// An instant in UTC.
pub(super) fn at(year: i32, month: u8, day: u8, hour: u8, minute: u8) -> UtcDateTime {
    UtcDateTime::new(year, month, day, hour, minute, 0).unwrap()
}

/// A reply that is on, saying `text` under `subject`, from `start` until before `end`.
pub(super) fn reply(
    subject: &str,
    text: &str,
    start: UtcDateTime,
    end: UtcDateTime,
) -> VacationResponse {
    VacationResponse::default()
        .turned_on()
        .with_window(VacationWindow::default().with_start(start).with_end(end))
        .with_reply(AutoReply::default().with_subject(subject).with_text(text))
}

/// Gmail's vocabulary on a Workspace account: either end, a subject, one body, and the narrower
/// audiences.
pub(super) fn gmail_vacation() -> VacationVocabulary {
    VacationVocabulary::everyone()
        .with_window(WindowSupport::EitherEnd)
        .with_subject()
        .with_audience(ReplyAudience::Contacts)
        .with_audience(ReplyAudience::Organization)
        .with_audience(ReplyAudience::ContactsInOrganization)
}

/// An app over an account without a reply (`plain`) and one holding `held` (`jmap`), its clock
/// stopped at the first of June 2026, and the surfaces it signalled.
pub(super) fn fixture(held: &Arc<FakeVacation>) -> (App<FakeProvider>, Arc<Mutex<Vec<Surface>>>) {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![
            account("plain", FakeProvider::new()),
            account("jmap", FakeProvider::new().with_vacation(Arc::clone(held))),
        ],
        &surfaces,
    );
    app.set_automatic_replies_clock(|| Some(at(2026, 6, 1, 12, 0)));
    (app, surfaces)
}

/// Applies `intent` and runs what it queued to its end.
pub(super) async fn act(app: &App<FakeProvider>, intent: I) {
    if app.automatic_replies_intent(intent) {
        app.run_automatic_replies().await;
    }
}

pub(super) async fn change(app: &App<FakeProvider>, change: C) {
    act(app, I::Change(change)).await;
}

pub(super) fn form(page: &AutomaticRepliesView) -> &ReplyFormView {
    page.form.as_ref().expect("the reply is read")
}

/// The holiday reply, from the 1st of July until the 11th, as JMAP holds it.
pub(super) fn holiday() -> Arc<FakeVacation> {
    FakeVacation::new(
        reply(
            "Away",
            "Back on the 11th.",
            at(2026, 7, 1, 0, 0),
            at(2026, 7, 11, 0, 0),
        ),
        jmap_vacation(),
    )
}

#[tokio::test]
async fn the_first_account_offering_a_reply_is_shown_with_its_reply() {
    let held = holiday();
    let (app, surfaces) = fixture(&held);
    assert_eq!(app.automatic_replies_page().state, ReplyListState::Loading);

    act(&app, I::Opened).await;

    let page = app.automatic_replies_page();
    assert!(
        surfaces
            .lock()
            .unwrap()
            .contains(&Surface::AutomaticReplies)
    );
    let offers: Vec<_> = page.accounts.iter().map(|a| a.offer).collect();
    assert_eq!(offers, [ReplyOffer::NotOffered, ReplyOffer::Offered]);
    assert_eq!(page.selected.as_deref(), Some("jmap"));
    assert_eq!(page.state, ReplyListState::Read);
    assert_eq!(page.work, None);
    let form = form(&page);
    assert!(form.enabled);
    assert!(!form.sending_now, "the first of June is before the window");
    assert_eq!(form.dates, Some(ReplyDates::EitherDay));
    assert_eq!(form.first_day.date.as_deref(), Some("2026-07-01"));
    assert_eq!(form.last_day.date.as_deref(), Some("2026-07-10"));
    assert_eq!(
        (form.first_day.time.as_ref(), form.last_day.time.as_ref()),
        (None, None)
    );
    assert_eq!(form.subject.as_deref(), Some("Away"));
    assert_eq!(form.message, "Back on the 11th.");
    assert_eq!(form.formatting, None);
    assert_eq!(form.audiences, [ReplyAudienceView::Everyone]);
    assert!(!form.changed && !form.can_save);
}

#[tokio::test]
async fn an_account_without_a_reply_says_so() {
    let held = holiday();
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;

    act(
        &app,
        I::SelectAccount {
            account: "plain".to_owned(),
        },
    )
    .await;

    let page = app.automatic_replies_page();
    assert_eq!(page.state, ReplyListState::NotOffered);
    assert_eq!(page.form, None);
}

#[tokio::test]
async fn the_form_offers_only_what_the_account_holds() {
    // The least a transport holds: on or off and one body, to everyone, with no window and no
    // subject of its own.
    let least = FakeVacation::new(
        VacationResponse::default().with_reply(AutoReply::default().with_text("Away")),
        VacationVocabulary::everyone(),
    );
    let (app, _) = fixture(&least);
    act(&app, I::Opened).await;
    let page = app.automatic_replies_page();
    let shown = form(&page);
    assert_eq!(shown.dates, None, "no day is offered");
    assert_eq!(shown.subject, None, "no subject is offered");
    assert_eq!(shown.audiences, [ReplyAudienceView::Everyone]);
    change(
        &app,
        C::SetAudience {
            audience: ReplyAudienceView::Contacts,
        },
    )
    .await;
    assert_eq!(
        form(&app.automatic_replies_page()).audience,
        ReplyAudienceView::Everyone
    );

    let gmail = FakeVacation::new(VacationResponse::default(), gmail_vacation());
    let (app, _) = fixture(&gmail);
    act(&app, I::Opened).await;
    assert_eq!(
        form(&app.automatic_replies_page()).audiences,
        [
            ReplyAudienceView::Everyone,
            ReplyAudienceView::Contacts,
            ReplyAudienceView::Organization,
            ReplyAudienceView::ContactsInOrganization,
        ]
    );
    change(
        &app,
        C::SetAudience {
            audience: ReplyAudienceView::Contacts,
        },
    )
    .await;
    change(
        &app,
        C::SetMessage {
            text: "Away".to_owned(),
        },
    )
    .await;
    change(&app, C::SetEnabled { enabled: true }).await;
    act(&app, I::Save).await;
    assert_eq!(gmail.held().reply.audience, ReplyAudience::Contacts);
}

#[tokio::test]
async fn an_account_keeping_both_days_or_neither_holds_save_on_one() {
    let graph_like = FakeVacation::new(
        VacationResponse::default().with_reply(AutoReply::default().with_text("Away")),
        VacationVocabulary::everyone().with_window(WindowSupport::BothEnds),
    );
    let (app, _) = fixture(&graph_like);
    act(&app, I::Opened).await;
    assert_eq!(
        form(&app.automatic_replies_page()).dates,
        Some(ReplyDates::BothDays)
    );

    change(
        &app,
        C::SetFirstDay {
            date: Some("2026-07-01".to_owned()),
        },
    )
    .await;

    let page = app.automatic_replies_page();
    assert_eq!(form(&page).refusal, Some(ReplyRefusal::NeedsBothDays));
    assert!(!form(&page).can_save);
    act(&app, I::Save).await;
    assert_eq!(
        graph_like.held().writes.len(),
        0,
        "the core refuses what the page holds"
    );

    change(
        &app,
        C::SetLastDay {
            date: Some("2026-07-03".to_owned()),
        },
    )
    .await;
    assert!(form(&app.automatic_replies_page()).can_save);
}

#[tokio::test]
async fn a_reply_with_nothing_to_say_holds_save_on_or_off() {
    let empty = FakeVacation::new(VacationResponse::default(), jmap_vacation());
    let (app, _) = fixture(&empty);
    act(&app, I::Opened).await;

    // Off too: a Sieve server refuses to keep a reply with no body.
    change(
        &app,
        C::SetFirstDay {
            date: Some("2026-07-01".to_owned()),
        },
    )
    .await;
    assert_eq!(
        form(&app.automatic_replies_page()).refusal,
        Some(ReplyRefusal::NoMessage)
    );
    change(&app, C::SetEnabled { enabled: true }).await;
    assert_eq!(
        form(&app.automatic_replies_page()).refusal,
        Some(ReplyRefusal::NoMessage)
    );
    change(
        &app,
        C::SetMessage {
            text: "  ".to_owned(),
        },
    )
    .await;
    assert_eq!(
        form(&app.automatic_replies_page()).refusal,
        Some(ReplyRefusal::NoMessage)
    );

    change(
        &app,
        C::SetMessage {
            text: "Away until Monday.".to_owned(),
        },
    )
    .await;
    assert_eq!(form(&app.automatic_replies_page()).refusal, None);
}

#[tokio::test]
async fn save_writes_the_form_on_the_reply_as_read_and_shows_it_read_again() {
    let held = holiday();
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;

    change(
        &app,
        C::SetSubject {
            subject: "Out".to_owned(),
        },
    )
    .await;
    change(
        &app,
        C::SetMessage {
            text: "Back later.".to_owned(),
        },
    )
    .await;
    let page = app.automatic_replies_page();
    assert!(form(&page).changed && form(&page).can_save);
    assert!(page.picker_held, "a change not saved holds the picker");
    act(
        &app,
        I::SelectAccount {
            account: "plain".to_owned(),
        },
    )
    .await;
    assert_eq!(
        app.automatic_replies_page().selected.as_deref(),
        Some("jmap")
    );

    act(&app, I::Save).await;

    let stored = held.held().reply.clone();
    assert_eq!(stored.reply.subject.as_deref(), Some("Out"));
    assert_eq!(stored.reply.text.as_deref(), Some("Back later."));
    assert_eq!(
        stored.window.start,
        Some(at(2026, 7, 1, 0, 0)),
        "the window as read"
    );
    let page = app.automatic_replies_page();
    let outcome = page.outcome.clone().unwrap();
    assert_eq!(outcome.result, ReplyResult::Saved { rules: None });
    assert!(outcome.transient);
    assert!(!form(&page).changed, "the form shows the reply read again");
    assert!(!page.picker_held);
}

#[tokio::test]
async fn discard_puts_the_form_back_to_the_reply_as_read() {
    let held = holiday();
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;
    change(
        &app,
        C::SetMessage {
            text: "Something else.".to_owned(),
        },
    )
    .await;

    act(&app, I::Discard).await;

    let page = app.automatic_replies_page();
    assert_eq!(form(&page).message, "Back on the 11th.");
    assert!(!form(&page).changed);
    assert_eq!(held.held().writes.len(), 0);
}

#[tokio::test]
async fn a_reply_held_as_html_only_is_shown_as_text_and_written_back_as_read_untouched() {
    let html = "<p>Away until Monday.</p><p>Ask <b>Sam</b> meanwhile.</p>";
    let gmail = FakeVacation::new(
        VacationResponse::default()
            .turned_on()
            .with_reply(AutoReply::default().with_subject("Away").with_html(html)),
        gmail_vacation(),
    );
    let (app, _) = fixture(&gmail);
    act(&app, I::Opened).await;
    let page = app.automatic_replies_page();
    assert_eq!(form(&page).message, engine_api::html_to_text(html));
    assert!(form(&page).message.contains("Sam"));
    assert_eq!(
        form(&page).formatting,
        Some(ReplyFormatting::KeptUntilEdited)
    );

    // Sending the text shown back, as a field does when it loses focus, is no change.
    change(
        &app,
        C::SetMessage {
            text: form(&page).message.clone(),
        },
    )
    .await;
    change(
        &app,
        C::SetSubject {
            subject: "Out".to_owned(),
        },
    )
    .await;
    act(&app, I::Save).await;

    let stored = gmail.held().reply.reply.clone();
    assert_eq!(
        stored.html.as_deref(),
        Some(html),
        "untouched, its HTML is written back"
    );
    assert_eq!(stored.text, None);
}

#[tokio::test]
async fn an_edited_html_reply_becomes_plain_text_and_the_form_says_so() {
    let gmail = FakeVacation::new(
        VacationResponse::default()
            .turned_on()
            .with_reply(AutoReply::default().with_html("<p>Away</p>")),
        gmail_vacation(),
    );
    let (app, _) = fixture(&gmail);
    act(&app, I::Opened).await;

    change(
        &app,
        C::SetMessage {
            text: "Away until Monday.".to_owned(),
        },
    )
    .await;

    let page = app.automatic_replies_page();
    assert_eq!(form(&page).formatting, Some(ReplyFormatting::PlainText));
    act(&app, I::Save).await;
    let stored = gmail.held().reply.reply.clone();
    assert_eq!(stored.text.as_deref(), Some("Away until Monday."));
    assert_eq!(stored.html, None);
}

#[tokio::test]
async fn a_failed_read_says_why_and_refresh_reads_again() {
    let held = holiday();
    held.held()
        .read_failures
        .push_back(ProviderError::permanent("no permission"));
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;
    assert_eq!(
        app.automatic_replies_page().state,
        ReplyListState::Failed(ReplyFailure::NotPermitted)
    );

    act(&app, I::Refresh).await;

    assert_eq!(app.automatic_replies_page().state, ReplyListState::Read);
}
