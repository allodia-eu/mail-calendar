//! A message attached to another, opened read-only in a reading window of its own: offered by its
//! row, checked by its bytes, and opened from a mailbox message or from a message file
//! (`docs/reading-window.md`).

use std::sync::{Arc, Mutex};

use fakes::{FakeProvider, account, app, message, msg};
use mailcal_viewmodel::{AttachmentRow, ReadingOrigin};

use crate::{
    Intent, ReaderId, Surface,
    message_file::{MessageFileRefusal, opens_as_message, read_bytes},
    tests_fakes as fakes,
};

/// A message forwarded as an attachment (`message/rfc822`), a `.eml` sent as plain bytes, a PDF,
/// and a picture someone named `.eml`.
const FORWARD: &str = concat!(
    "From: Kim <kim@example.com>\r\n",
    "Date: Wed, 02 Dec 2026 10:00:00 +0000\r\n",
    "Subject: Fwd: Plans\r\n",
    "Content-Type: multipart/mixed; boundary=\"m\"\r\n\r\n",
    "--m\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nSee below.\r\n",
    "--m\r\nContent-Type: message/rfc822\r\n",
    "Content-Disposition: attachment; filename=\"Plans.eml\"\r\n\r\n",
    "From: Sam <sam@example.com>\r\n",
    "Date: Tue, 01 Dec 2026 09:30:00 +0000\r\n",
    "Subject: Plans\r\n",
    "Content-Type: multipart/mixed; boundary=\"n\"\r\n\r\n",
    "--n\r\nContent-Type: text/plain\r\n\r\nThe plans.\r\n",
    "--n\r\nContent-Type: text/plain; name=\"notes.txt\"\r\n",
    "Content-Disposition: attachment; filename=\"notes.txt\"\r\n\r\nNotes\r\n",
    "--n--\r\n",
    "--m\r\nContent-Type: application/octet-stream; name=\"saved.eml\"\r\n",
    "Content-Disposition: attachment; filename=\"saved.eml\"\r\n",
    "Content-Transfer-Encoding: base64\r\n\r\n",
    // "From: Lou <lou@example.com>\r\nSubject: Saved\r\n\r\nHello\r\n"
    "RnJvbTogTG91IDxsb3VAZXhhbXBsZS5jb20+DQpTdWJqZWN0OiBTYXZlZA0KDQpIZWxsbw0K\r\n",
    "--m\r\nContent-Type: application/pdf; name=\"report.pdf\"\r\n",
    "Content-Disposition: attachment; filename=\"report.pdf\"\r\n",
    "Content-Transfer-Encoding: base64\r\n\r\nUERG\r\n",
    "--m\r\nContent-Type: application/octet-stream; name=\"picture.eml\"\r\n",
    "Content-Disposition: attachment; filename=\"picture.eml\"\r\n",
    "Content-Transfer-Encoding: base64\r\n\r\niVBORw0KGgo=\r\n",
    "--m--\r\n",
);

fn window(name: &str) -> ReaderId {
    ReaderId::Window(name.to_owned())
}

/// The forward, opened in the pane of an app with one account.
async fn opened_forward() -> (crate::App<FakeProvider>, Arc<Mutex<Vec<Surface>>>) {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let provider =
        FakeProvider::with(vec![message("m1", "a", "Fwd: Plans")]).with_source(FORWARD.as_bytes());
    let app = app(vec![account("acct-1", provider)], &surfaces);
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::OpenMessage {
        reader: ReaderId::Pane,
        message: msg("acct-1", "m1"),
    })
    .await;
    (app, surfaces)
}

fn row<'a>(rows: &'a [AttachmentRow], name: &str) -> &'a AttachmentRow {
    rows.iter()
        .find(|row| row.file_name == name)
        .unwrap_or_else(|| panic!("no attachment {name}"))
}

#[tokio::test]
async fn a_forwarded_message_and_an_eml_are_offered_as_messages() {
    let (app, _) = opened_forward().await;
    let rows = app.reading_view().attachments;

    assert!(row(&rows, "Plans.eml").opens_as_message);
    assert!(row(&rows, "saved.eml").opens_as_message);
    assert!(!row(&rows, "report.pdf").opens_as_message);
}

#[test]
fn the_offer_reads_the_type_or_the_extension_in_any_case() {
    assert!(opens_as_message("Message/RFC822", ""));
    assert!(opens_as_message("application/octet-stream", "Old mail.EML"));
    assert!(!opens_as_message("text/plain", "eml"));
    assert!(!opens_as_message("application/pdf", "report.eml.pdf"));
}

#[tokio::test]
async fn a_forwarded_message_opens_in_its_own_window_and_leaves_the_pane() {
    let (app, surfaces) = opened_forward().await;
    let id = row(&app.reading_view().attachments, "Plans.eml").id;
    surfaces.lock().unwrap().clear();

    app.open_message_attachment("a1".to_owned(), msg("acct-1", "m1"), id)
        .await
        .expect("opens");

    let reading = app.reading_view_in(&window("a1"));
    assert_eq!(reading.key, "a1");
    assert_eq!(reading.origin, ReadingOrigin::File);
    assert_eq!(reading.subject, "Plans");
    assert_eq!(reading.plain.as_deref().map(str::trim), Some("The plans."));
    assert_eq!(reading.attachments.len(), 1);
    assert_eq!(reading.attachments[0].file_name, "notes.txt");
    assert_eq!(app.reading_view().subject, "Fwd: Plans");
    assert!(surfaces.lock().unwrap().contains(&Surface::Reading));
}

#[tokio::test]
async fn an_eml_sent_as_plain_bytes_opens_as_a_message() {
    let (app, _) = opened_forward().await;
    let id = row(&app.reading_view().attachments, "saved.eml").id;

    app.open_message_attachment("a1".to_owned(), msg("acct-1", "m1"), id)
        .await
        .expect("opens");

    assert_eq!(app.reading_view_in(&window("a1")).subject, "Saved");
}

#[tokio::test]
async fn what_is_not_a_message_is_refused_and_no_window_opens() {
    let (app, _) = opened_forward().await;
    let rows = app.reading_view().attachments;

    for (name, refusal) in [
        ("report.pdf", MessageFileRefusal::NotAMessage),
        ("picture.eml", MessageFileRefusal::NotAMessage),
    ] {
        let id = row(&rows, name).id;
        assert_eq!(
            app.open_message_attachment("a1".to_owned(), msg("acct-1", "m1"), id)
                .await,
            Err(refusal),
            "{name}"
        );
    }
    assert_eq!(
        app.open_message_attachment("a1".to_owned(), msg("acct-1", "gone"), 1)
            .await,
        Err(MessageFileRefusal::Unreadable)
    );
    assert_eq!(app.reading_view_in(&window("a1")).key, "");
}

#[tokio::test]
async fn a_message_within_an_opened_message_opens_and_saves_from_its_bytes() {
    let (app, _) = opened_forward().await;
    let id = row(&app.reading_view().attachments, "Plans.eml").id;
    app.open_message_attachment("a1".to_owned(), msg("acct-1", "m1"), id)
        .await
        .expect("opens");
    let notes = app.reading_view_in(&window("a1")).attachments[0].id;

    // The window holds the attached message's bytes, so its own attachment saves with no fetch.
    let scratch = tempfile::tempdir().unwrap();
    let path = scratch.path().join("notes.txt");
    app.save_message_file_attachment("a1", notes, path.to_str().unwrap())
        .expect("saves");
    assert_eq!(std::fs::read(&path).unwrap(), b"Notes");

    // A message file's attachment opens by the same check: here not a message.
    assert_eq!(
        app.open_message_file_attachment("a2".to_owned(), "a1", notes),
        Err(MessageFileRefusal::NotAMessage)
    );
    assert_eq!(
        app.open_message_file_attachment("a2".to_owned(), "closed", notes),
        Err(MessageFileRefusal::Unreadable)
    );
}

#[test]
fn a_message_file_attachment_that_is_a_message_opens_in_another_window() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(vec![], &surfaces);
    let scratch = tempfile::tempdir().unwrap();
    let path = scratch.path().join("forward.eml");
    std::fs::write(&path, FORWARD).unwrap();
    app.open_message_file("f1".to_owned(), &path)
        .expect("opens");
    let id = row(&app.reading_view_in(&window("f1")).attachments, "Plans.eml").id;

    app.open_message_file_attachment("f2".to_owned(), "f1", id)
        .expect("opens");

    let reading = app.reading_view_in(&window("f2"));
    assert_eq!(reading.subject, "Plans");
    assert_eq!(reading.origin, ReadingOrigin::File);
    assert_eq!(app.reading_view_in(&window("f1")).subject, "Fwd: Plans");
}

#[test]
fn an_attachment_over_the_cap_is_refused_before_it_is_read() {
    assert_eq!(
        read_bytes(FORWARD.as_bytes().to_vec(), 10).map(|_| ()),
        Err(MessageFileRefusal::TooLarge)
    );
}
