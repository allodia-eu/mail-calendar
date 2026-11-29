//! The reply's message (`docs/automatic-replies.md` rule 8): written in the composer as HTML,
//! sanitised on its way in and out of the editor, written with a text beside it where the account
//! keeps both, opened as text where the reply was read as text, written back as read untouched,
//! and loaded into the editor again only when the core changed it.

use engine_api::{AutoReply, VacationResponse};
use mailcal_viewmodel::automatic_replies::{ReplyBody, ReplyRefusal};

use super::{
    C, I, act, at, change, fixture, form, gmail_vacation, holiday, html, reply, type_message,
};
use crate::{
    App,
    tests_fakes::{FakeProvider, FakeVacation, jmap_vacation},
};

/// A reply that is on, saying `markup` and nothing else, as Gmail's own editor writes one.
fn html_only(markup: &str) -> VacationResponse {
    VacationResponse::default()
        .turned_on()
        .with_reply(AutoReply::default().with_subject("Away").with_html(markup))
}

fn seed(app: &App<FakeProvider>) -> u64 {
    form(&app.automatic_replies_page()).message.seed
}

#[tokio::test]
async fn a_reply_read_with_html_opens_with_it_sanitised_and_untouched_is_written_back_as_read() {
    let markup = "<p onclick=\"steal()\">Away until <b>Monday</b>.</p><script>steal()</script>";
    let gmail = FakeVacation::new(html_only(markup), gmail_vacation());
    let (app, _) = fixture(&gmail);
    act(&app, I::Opened).await;

    let shown = form(&app.automatic_replies_page()).message.body.clone();
    assert_eq!(shown, html("<p>Away until <b>Monday</b>.</p>"));

    // What the editor was given, sent back, is no change.
    let ReplyBody::Html(given) = shown else {
        unreachable!()
    };
    type_message(&app, &given).await;
    assert!(!form(&app.automatic_replies_page()).changed);
    let subject = "Out".to_owned();
    change(&app, C::SetSubject { subject }).await;
    act(&app, I::Save).await;

    let stored = gmail.held().reply.reply.clone();
    assert_eq!(stored.html.as_deref(), Some(markup), "exactly as read");
    assert_eq!(stored.text, None);
}

#[tokio::test]
async fn a_reply_read_as_text_opens_as_text_and_untouched_stays_text() {
    let held = holiday();
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;
    assert_eq!(
        form(&app.automatic_replies_page()).message.body,
        ReplyBody::Text("Back on the 11th.".to_owned())
    );

    let subject = "Out".to_owned();
    change(&app, C::SetSubject { subject }).await;
    act(&app, I::Save).await;

    let stored = held.held().reply.reply.clone();
    assert_eq!(stored.text.as_deref(), Some("Back on the 11th."));
    assert_eq!(stored.html, None);
}

#[tokio::test]
async fn a_reply_with_no_message_opens_as_empty_html_so_the_editor_shows_its_placeholder() {
    for text in [None, Some(""), Some(" \n")] {
        let mut reply = AutoReply::default();
        reply.text = text.map(str::to_owned);
        let empty = VacationResponse::default().with_reply(reply);
        let held = FakeVacation::new(empty, jmap_vacation());
        let (app, _) = fixture(&held);
        act(&app, I::Opened).await;
        assert_eq!(
            form(&app.automatic_replies_page()).message.body,
            html(""),
            "{text:?}"
        );

        // The empty editor, sent back, is no change.
        type_message(&app, "").await;
        assert!(!form(&app.automatic_replies_page()).changed, "{text:?}");
    }
}

#[tokio::test]
async fn an_edited_message_is_html_with_its_text_beside_it_where_the_account_keeps_both() {
    let held = holiday();
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;

    type_message(&app, "<p>Back on the <b>12th</b>.</p><p>Ask Sam.</p>").await;
    act(&app, I::Save).await;

    let stored = held.held().reply.reply.clone();
    assert_eq!(
        stored.html.as_deref(),
        Some("<p>Back on the <b>12th</b>.</p><p>Ask Sam.</p>")
    );
    assert_eq!(
        stored.text.as_deref(),
        Some("Back on the 12th.\nAsk Sam."),
        "the engine's text for it"
    );
    assert_eq!(
        form(&app.automatic_replies_page()).message.body,
        html("<p>Back on the <b>12th</b>.</p><p>Ask Sam.</p>"),
        "read again, it opens with its HTML"
    );
}

#[tokio::test]
async fn an_edited_message_is_html_alone_where_the_account_keeps_one_body() {
    let gmail = FakeVacation::new(
        reply(
            "Away",
            "Back soon.",
            at(2026, 7, 1, 0, 0),
            at(2026, 7, 3, 0, 0),
        ),
        gmail_vacation(),
    );
    let (app, _) = fixture(&gmail);
    act(&app, I::Opened).await;

    type_message(&app, "<p>Back <i>soon</i>.</p>").await;
    act(&app, I::Save).await;

    let stored = gmail.held().reply.reply.clone();
    assert_eq!(stored.html.as_deref(), Some("<p>Back <i>soon</i>.</p>"));
    assert_eq!(stored.text, None);
}

/// A one-pixel PNG.
const PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

/// A message with a script, a picture and a CSS background, as a server or an editor may hold it.
fn with_pictures() -> String {
    format!(
        "<p onclick=\"steal()\">Away<img src=\"{PNG}\"></p>\
         <div style=\"background-image: url({PNG}); color: #336699\">Back on Monday.</div>\
         <script>steal()</script>"
    )
}

#[tokio::test]
async fn what_the_editor_sends_is_kept_without_scripts_or_pictures() {
    let held = holiday();
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;

    type_message(&app, &with_pictures()).await;

    let page = app.automatic_replies_page();
    let ReplyBody::Html(kept) = form(&page).message.body.clone() else {
        panic!("an edited message is HTML")
    };
    for gone in ["script", "onclick", "<img", "url(", "data:"] {
        assert!(!kept.contains(gone), "{gone} in {kept}");
    }
    assert!(kept.contains("Back on Monday.") && kept.contains("color"));
    assert_eq!(form(&page).message.preview, "Away\nBack on Monday.");
    act(&app, I::Save).await;
    let stored = held.held().reply.reply.clone();
    assert_eq!(stored.html.as_deref(), Some(kept.as_str()));
    assert_eq!(stored.text.as_deref(), Some("Away\nBack on Monday."));
}

#[tokio::test]
async fn a_reply_read_with_pictures_opens_without_them_and_untouched_keeps_them() {
    let markup = with_pictures();
    let jmap = FakeVacation::new(html_only(&markup), jmap_vacation());
    let (app, _) = fixture(&jmap);
    act(&app, I::Opened).await;

    let ReplyBody::Html(given) = form(&app.automatic_replies_page()).message.body.clone() else {
        panic!("a reply read with HTML opens with it")
    };
    for gone in ["script", "<img", "url(", "data:"] {
        assert!(!given.contains(gone), "{gone} in {given}");
    }

    // The editor sends back what it was given: no change, so nothing is rewritten.
    type_message(&app, &given).await;
    let subject = "Out".to_owned();
    change(&app, C::SetSubject { subject }).await;
    act(&app, I::Save).await;
    assert_eq!(
        jmap.held().reply.reply.html.as_deref(),
        Some(markup.as_str()),
        "written back exactly as read, pictures and all"
    );
}

#[tokio::test]
async fn an_html_message_of_empty_lines_is_no_message() {
    let empty = FakeVacation::new(html_only("<p><br></p>"), jmap_vacation());
    let (app, _) = fixture(&empty);
    act(&app, I::Opened).await;
    let subject = "Out".to_owned();
    change(&app, C::SetSubject { subject }).await;

    assert_eq!(
        form(&app.automatic_replies_page()).refusal,
        Some(ReplyRefusal::NoMessage),
        "judged by its text, as read too"
    );
}

#[tokio::test]
async fn the_editor_is_given_the_message_again_only_when_the_core_changed_it() {
    let held = holiday();
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;
    let first = seed(&app);

    // Typing is the editor's own; nor does a read of the same message change the seed.
    type_message(&app, "<p>Mine.</p>").await;
    assert_eq!(seed(&app), first);
    act(&app, I::Discard).await;
    let discarded = seed(&app);
    assert_ne!(discarded, first);
    act(&app, I::Refresh).await;
    assert_eq!(seed(&app), discarded, "read again unchanged");

    // A message changed elsewhere, read while the form holds another change, is loaded.
    let subject = "Typed".to_owned();
    change(&app, C::SetSubject { subject }).await;
    held.changed_elsewhere(reply(
        "Away",
        "Theirs.",
        at(2026, 7, 1, 0, 0),
        at(2026, 7, 11, 0, 0),
    ));
    act(&app, I::Save).await;
    let page = app.automatic_replies_page();
    assert_eq!(
        form(&page).message.body,
        ReplyBody::Text("Theirs.".to_owned())
    );
    assert_ne!(form(&page).message.seed, discarded);
}

#[tokio::test]
async fn the_preview_is_the_message_s_text_and_follows_what_is_typed() {
    let gmail = FakeVacation::new(
        html_only("<p onclick=\"steal()\">Away until <b>Monday</b>.</p><script>steal()</script>"),
        gmail_vacation(),
    );
    let (app, _) = fixture(&gmail);
    act(&app, I::Opened).await;
    let preview = || form(&app.automatic_replies_page()).message.preview.clone();
    assert_eq!(preview(), "Away until Monday.");

    type_message(&app, "<p>Back on <i>Tuesday</i>.</p><p>Ask Sam.</p>").await;
    assert_eq!(preview(), "Back on Tuesday.\nAsk Sam.");

    let held = holiday();
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;
    assert_eq!(
        form(&app.automatic_replies_page()).message.preview,
        "Back on the 11th.",
        "a reply read as text, as it is"
    );
}

/// Sends `markup` from an editor that loaded `seed`.
async fn type_on(app: &App<FakeProvider>, seed: u64, markup: &str) {
    let html = markup.to_owned();
    change(app, C::SetMessage { html, seed }).await;
}

#[tokio::test]
async fn words_from_an_editor_on_an_older_seed_are_ignored_after_discard() {
    let held = holiday();
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;
    let loaded = seed(&app);
    type_message(&app, "<p>Mine.</p>").await;
    act(&app, I::Discard).await;

    // Still in flight from before Discard.
    type_on(&app, loaded, "<p>Mine, more.</p>").await;

    let page = app.automatic_replies_page();
    assert_eq!(
        form(&page).message.body,
        ReplyBody::Text("Back on the 11th.".to_owned())
    );
    assert!(!form(&page).changed);
}

#[tokio::test]
async fn words_from_an_editor_on_an_older_seed_are_ignored_after_a_re_read_with_other_words() {
    let held = holiday();
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;
    let loaded = seed(&app);
    held.changed_elsewhere(reply(
        "Away",
        "Theirs.",
        at(2026, 7, 1, 0, 0),
        at(2026, 7, 11, 0, 0),
    ));
    act(&app, I::Refresh).await;
    assert_ne!(seed(&app), loaded, "the editor is to load the words read");

    type_on(&app, loaded, "<p>Mine.</p>").await;

    let page = app.automatic_replies_page();
    assert_eq!(
        form(&page).message.body,
        ReplyBody::Text("Theirs.".to_owned())
    );
    assert!(!form(&page).changed);
}

#[tokio::test]
async fn words_from_an_editor_on_another_account_s_seed_are_ignored() {
    let surfaces = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let app = crate::tests_fakes::app(
        vec![
            crate::tests_fakes::account("one", FakeProvider::new().with_vacation(holiday())),
            crate::tests_fakes::account("two", FakeProvider::new().with_vacation(holiday())),
        ],
        &surfaces,
    );
    act(&app, I::Opened).await;
    let on_one = seed(&app);
    let account = "two".to_owned();
    act(&app, I::SelectAccount { account }).await;

    type_on(&app, on_one, "<p>Meant for one.</p>").await;

    let page = app.automatic_replies_page();
    assert_eq!(page.selected.as_deref(), Some("two"));
    assert!(
        !form(&page).changed,
        "account one's words never reach two's form"
    );
    type_message(&app, "<p>For two.</p>").await;
    assert_eq!(
        form(&app.automatic_replies_page()).message.body,
        html("<p>For two.</p>")
    );
}
