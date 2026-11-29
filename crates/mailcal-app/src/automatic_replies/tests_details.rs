//! What a review of the first cut found: whether the form says a reply is being sent follows the
//! latest read, a reply's fingerprint names its audience in words of its own, a read asked again
//! while one runs is not lost, and a line break from any platform is one line break.

use engine_api::{AccountId, AutoReply, ReplyAudience, VacationResponse};
use mailcal_viewmodel::automatic_replies::ReplyFormatting;

use super::{C, I, act, at, change, fixture, form, gmail_vacation, holiday, reply};
use crate::{preferences_file::ScratchPreferences, tests_fakes::FakeVacation};

#[tokio::test]
async fn sending_now_follows_the_latest_read_while_the_form_holds_a_change() {
    let held = holiday();
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;
    change(
        &app,
        C::SetSubject {
            subject: "Typed".to_owned(),
        },
    )
    .await;
    assert!(!form(&app.automatic_replies_page()).sending_now);

    // Moved elsewhere to run today, the first of June.
    held.changed_elsewhere(reply(
        "Away",
        "Back soon.",
        at(2026, 5, 30, 0, 0),
        at(2026, 6, 10, 0, 0),
    ));
    act(&app, I::Refresh).await;

    assert!(form(&app.automatic_replies_page()).sending_now);
}

#[test]
fn a_fingerprint_names_the_audience_in_words_of_its_own() {
    let mut on = reply(
        "Away",
        "Back soon.",
        at(2026, 7, 1, 0, 0),
        at(2026, 7, 11, 0, 0),
    );
    on.audience = ReplyAudience::Contacts;

    assert_eq!(super::super::notice::fingerprint(&on), "ffcff261a4fca2b8");
}

#[test]
fn a_read_asked_while_the_same_read_runs_waits_its_turn() {
    let prefs = ScratchPreferences::new();
    let mut state = super::super::RepliesState::new(prefs.open());
    let account = AccountId::try_from("jmap").unwrap();
    state.running = Some(super::super::Job::Read(account.clone()));

    state.queue(super::super::Job::Read(account.clone()));

    assert_eq!(state.jobs, [super::super::Job::Read(account)]);
}

#[tokio::test]
async fn a_line_break_from_any_platform_is_one_line_break() {
    let held = holiday();
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;
    change(
        &app,
        C::SetMessage {
            text: "Back on the 11th.\r\nAsk Sam.".to_owned(),
        },
    )
    .await;
    assert_eq!(
        form(&app.automatic_replies_page()).message,
        "Back on the 11th.\r\nAsk Sam.",
        "the field's own text, which it echoes back unchanged"
    );
    act(&app, I::Save).await;
    assert_eq!(
        held.held().reply.reply.text.as_deref(),
        Some("Back on the 11th.\nAsk Sam.")
    );

    // The text shown sent back with WinUI's line breaks changes nothing.
    change(
        &app,
        C::SetMessage {
            text: "Back on the 11th.\rAsk Sam.".to_owned(),
        },
    )
    .await;
    change(
        &app,
        C::SetSubject {
            subject: "Away".to_owned(),
        },
    )
    .await;
    assert!(!form(&app.automatic_replies_page()).changed);
}

#[tokio::test]
async fn a_paste_over_the_whole_text_that_comes_back_to_it_keeps_the_formatting() {
    let html = "<p>Away until Monday.</p>";
    let gmail = FakeVacation::new(
        VacationResponse::default()
            .turned_on()
            .with_reply(AutoReply::default().with_subject("Away").with_html(html)),
        gmail_vacation(),
    );
    let (app, _) = fixture(&gmail);
    act(&app, I::Opened).await;
    let shown = form(&app.automatic_replies_page()).message.clone();

    // A paste over a selection reaches the core as two edits: the text emptied, then the new one.
    change(
        &app,
        C::SetMessage {
            text: String::new(),
        },
    )
    .await;
    change(
        &app,
        C::SetMessage {
            text: shown.clone(),
        },
    )
    .await;

    let page = app.automatic_replies_page();
    assert!(!form(&page).changed, "back as it was read");
    assert_eq!(
        form(&page).formatting,
        Some(ReplyFormatting::KeptUntilEdited)
    );
    change(
        &app,
        C::SetSubject {
            subject: "Out".to_owned(),
        },
    )
    .await;
    act(&app, I::Save).await;
    assert_eq!(gmail.held().reply.reply.html.as_deref(), Some(html));
}
