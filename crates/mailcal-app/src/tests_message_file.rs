//! A message file opened in a reading window: read by its bytes, projected as a mailbox message
//! is, held per window, and saved from without an account (`docs/os-integration.md`).

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use engine_api::Importance;
use mailcal_viewmodel::{ReadingOrigin, ReadingSnapshot};

use super::{MAX_MESSAGE_FILE_BYTES, MessageFileRefusal};
use crate::{ReaderId, Surface, tests_fakes as fakes};

const ATTACHMENT: &[u8] = include_bytes!("../../../docker/stalwart/seed/mail/04-attachment.eml");
const HTML: &[u8] = include_bytes!("../../../docker/stalwart/seed/mail/08-html.eml");
const HIGH: &[u8] = include_bytes!("../../../docker/stalwart/seed/mail/20-importance-high.eml");
const PEOPLE: &[u8] = include_bytes!("../../../docker/stalwart/seed/mail/24-header-people.eml");
const INVITATION: &[u8] = include_bytes!("../tests/fixtures/imip/gmail-request.eml");

/// An HTML message whose picture is an inline part, beside a remote one.
const INLINE_IMAGE: &[u8] = b"From: Sam <sam@example.com>\r\n\
    Date: Tue, 01 Dec 2026 09:30:00 +0000\r\n\
    Subject: Picture\r\n\
    Content-Type: multipart/related; boundary=\"b\"\r\n\r\n\
    --b\r\nContent-Type: text/html\r\n\r\n\
    <p><img src=\"cid:logo@example.com\"><img src=\"https://example.com/track.png\"></p>\r\n\
    --b\r\nContent-Type: image/png\r\nContent-ID: <logo@example.com>\r\n\
    Content-Transfer-Encoding: base64\r\n\r\niVBORw0KGgo=\r\n\
    --b--\r\n";

/// A folder of its own for one test, removed when it ends.
struct Scratch(tempfile::TempDir);

impl Scratch {
    fn new(name: &str) -> Self {
        Self(
            tempfile::Builder::new()
                .prefix(&format!("mailcal-message-file-{name}-"))
                .tempdir()
                .unwrap(),
        )
    }

    fn path(&self) -> &Path {
        self.0.path()
    }

    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }
}

/// An app with **no account**: a message file needs none, and with no provider there is nothing
/// it could have asked.
fn no_accounts() -> (crate::App<fakes::FakeProvider>, Arc<Mutex<Vec<Surface>>>) {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    (fakes::app(vec![], &surfaces), surfaces)
}

fn window(name: &str) -> ReaderId {
    ReaderId::Window(name.to_owned())
}

fn open(app: &crate::App<fakes::FakeProvider>, name: &str, path: &Path) -> ReadingSnapshot {
    app.open_message_file(name.to_owned(), path).expect("opens");
    app.reading_view_in(&window(name))
}

#[test]
fn a_file_opens_into_its_window_with_no_account() {
    let scratch = Scratch::new("opens");
    let (app, surfaces) = no_accounts();
    let reading = open(&app, "w1", &scratch.file("a.eml", ATTACHMENT));

    assert_eq!(reading.key, "w1");
    assert_eq!(reading.origin, ReadingOrigin::File);
    assert_eq!(reading.subject, "Message with a text attachment");
    assert_eq!(reading.from, "Reports <reports@example.com>");
    assert_eq!(reading.to, "Alice Tester <alice@test.local>");
    assert_eq!(reading.date, "2026-01-09T14:15:00Z");
    assert!(
        reading
            .plain
            .as_deref()
            .is_some_and(|text| text.starts_with("Body part."))
    );
    assert_eq!(reading.attachments.len(), 1);
    assert_eq!(reading.attachments[0].file_name, "report.csv");
    assert!(!reading.load_error && !reading.pending);
    assert_eq!(
        surfaces.lock().unwrap().as_slice(),
        [Surface::Reading],
        "one signal, for the reading surface"
    );
    // The pane is not where a file goes.
    assert_eq!(app.reading_view().key, "");
}

#[test]
fn the_header_and_importance_are_a_mailbox_message_s() {
    let scratch = Scratch::new("header");
    let (app, _) = no_accounts();
    let high = open(&app, "w1", &scratch.file("high.eml", HIGH));
    assert_eq!(high.importance_banner, Some(Importance::High));

    let people = open(&app, "w2", &scratch.file("people.eml", PEOPLE));
    assert_eq!(people.sender.name, "Carol Example");
    assert_eq!(people.sender.address, "carol@example.org");
    assert_eq!(
        people.sent_by.map(|person| person.address).as_deref(),
        Some("dee@test.local"),
        "sent on behalf of, as a mailbox message says it"
    );
    assert_eq!(people.to_people.len(), 14);
    assert_eq!(people.cc_people.len(), 7);
}

#[test]
fn html_is_sanitised_inline_images_are_inlined_and_remote_ones_held_back() {
    let scratch = Scratch::new("html");
    let (app, _) = no_accounts();
    let reading = open(&app, "w1", &scratch.file("pic.eml", INLINE_IMAGE));
    let html = reading.html.expect("an html body");
    assert!(html.contains("data:image/png;base64,"), "{html}");
    assert!(!html.contains("cid:"), "{html}");
    assert!(reading.has_remote_images);

    let seeded = open(&app, "w2", &scratch.file("html.eml", HTML));
    assert!(seeded.html.is_some());
    assert!(
        seeded.has_remote_images,
        "the newsletter's remote image waits for the reader"
    );
}

#[test]
fn a_file_carrying_an_invitation_shows_no_card() {
    let scratch = Scratch::new("invitation");
    let (app, _) = no_accounts();
    let reading = open(&app, "w1", &scratch.file("invite.eml", INVITATION));
    assert_eq!(reading.invitation, None);
    assert_eq!(reading.origin, ReadingOrigin::File);
}

#[test]
fn what_is_not_a_message_is_refused_and_nothing_is_published() {
    let scratch = Scratch::new("refused");
    let (app, surfaces) = no_accounts();
    let png = scratch.file("picture.eml", b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01");
    let empty = scratch.file("empty.eml", b"");
    let missing = scratch.path().join("gone.eml");
    // A sparse file one byte over the cap: refused from its length, never read.
    let large = scratch.path().join("large.eml");
    std::fs::File::create(&large)
        .unwrap()
        .set_len(MAX_MESSAGE_FILE_BYTES + 1)
        .unwrap();

    for (path, refusal) in [
        (&png, MessageFileRefusal::NotAMessage),
        (&empty, MessageFileRefusal::NotAMessage),
        (&missing, MessageFileRefusal::Unreadable),
        (
            &scratch.path().to_path_buf(),
            MessageFileRefusal::Unreadable,
        ),
        (&large, MessageFileRefusal::TooLarge),
    ] {
        assert_eq!(
            app.open_message_file("w1".to_owned(), path),
            Err(refusal),
            "{}",
            path.display()
        );
    }
    assert_eq!(app.reading_view_in(&window("w1")).key, "");
    assert!(surfaces.lock().unwrap().is_empty());
}

#[test]
fn a_message_over_a_smaller_cap_is_refused() {
    let scratch = Scratch::new("cap");
    let (app, _) = no_accounts();
    let path = scratch.file("a.eml", ATTACHMENT);
    assert_eq!(
        app.open_message_file_capped("w1".to_owned(), &path, ATTACHMENT.len() as u64 - 1),
        Err(MessageFileRefusal::TooLarge)
    );
    assert_eq!(
        app.open_message_file_capped("w1".to_owned(), &path, ATTACHMENT.len() as u64),
        Ok(())
    );
}

#[test]
fn an_attachment_saves_its_decoded_bytes() {
    let scratch = Scratch::new("save");
    let (app, _) = no_accounts();
    let reading = open(&app, "w1", &scratch.file("a.eml", ATTACHMENT));
    let destination = scratch.path().join("out.csv");

    app.save_message_file_attachment(
        "w1",
        reading.attachments[0].id,
        destination.to_str().unwrap(),
    )
    .expect("saves");
    assert_eq!(
        std::fs::read(&destination).unwrap(),
        b"quarter,revenue\n1,100\n2,150\n"
    );
    assert!(
        app.save_message_file_attachment("w1", 999, destination.to_str().unwrap())
            .is_err()
    );
}

#[test]
fn save_all_names_and_numbers_as_a_mailbox_message_does() {
    let scratch = Scratch::new("save-all");
    let (app, _) = no_accounts();
    open(&app, "w1", &scratch.file("a.eml", ATTACHMENT));
    let folder = scratch.path().join("out");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("report.csv"), b"already here").unwrap();

    let written = app
        .save_all_message_file_attachments("w1", folder.to_str().unwrap())
        .expect("saves");
    assert_eq!(
        written,
        [folder.join("report (2).csv").to_string_lossy().into_owned()]
    );
    assert_eq!(
        std::fs::read(folder.join("report.csv")).unwrap(),
        b"already here",
        "nothing is written over"
    );
}

#[test]
fn closing_the_window_frees_the_file_and_a_later_save_fails_cleanly() {
    let scratch = Scratch::new("close");
    let (app, _) = no_accounts();
    let reading = open(&app, "w1", &scratch.file("a.eml", ATTACHMENT));
    app.close_reader(&window("w1"));

    assert_eq!(app.reading_view_in(&window("w1")).key, "");
    let destination = scratch.path().join("out.csv");
    assert!(
        app.save_message_file_attachment(
            "w1",
            reading.attachments[0].id,
            destination.to_str().unwrap()
        )
        .is_err()
    );
    assert!(
        app.save_all_message_file_attachments("w1", scratch.path().to_str().unwrap())
            .is_err()
    );
    assert!(!destination.exists());
}

#[test]
fn two_files_in_two_windows_keep_their_own_bytes() {
    let scratch = Scratch::new("two");
    let (app, _) = no_accounts();
    open(&app, "w1", &scratch.file("a.eml", ATTACHMENT));
    open(&app, "w2", &scratch.file("high.eml", HIGH));
    app.close_reader(&window("w2"));

    // Closing one window leaves the other's file where it was.
    assert_eq!(
        app.reading_view_in(&window("w1")).origin,
        ReadingOrigin::File
    );
    let folder = scratch.path().join("out");
    std::fs::create_dir(&folder).unwrap();
    assert_eq!(
        app.save_all_message_file_attachments("w1", folder.to_str().unwrap())
            .map(|paths| paths.len()),
        Ok(1)
    );
}
