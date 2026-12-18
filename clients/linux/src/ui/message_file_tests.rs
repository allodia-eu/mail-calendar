//! A message file's window and where its attachments come from
//! (`docs/os-integration.md`, "Opening a message file").

use std::{collections::HashMap, path::Path};

use mailcal_bindings::{AttachmentRow, LogLevel, Logger, MailcalApp, save::MessageFileError};

use super::{AttachmentOpen, AttachmentOrigin, refusal_text};
use crate::ui::{
    AppInput,
    avatar::AvatarData,
    model::{OpenedMessage, ReadingState, blank_avatar, empty_reading},
    reader::ReadingSource,
};

struct Quiet;
impl Logger for Quiet {
    fn log(&self, _level: LogLevel, _target: String, _message: String) {}
}

fn demo_app() -> std::sync::Arc<MailcalApp> {
    let (sender, _receiver) = relm4::channel::<AppInput>();
    MailcalApp::new_demo(
        Box::new(crate::observer::SurfaceObserver::new(sender)),
        Box::new(Quiet),
        LogLevel::Error,
        "UTC".to_owned(),
    )
}

fn seed_message() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docker/stalwart/seed/mail/04-attachment.eml")
}

/// A forward carrying a forwarded message, a `.eml` sent as plain bytes and a picture named `.eml`.
fn forward_fixture() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/forward-with-messages.eml")
}

fn row(id: u32, file_name: &str, opens_as_message: bool) -> AttachmentRow {
    AttachmentRow {
        id,
        file_name: file_name.to_owned(),
        media_type: "application/octet-stream".to_owned(),
        size: 64,
        opens_as_message,
    }
}

fn opened(state: &mut ReadingState, account: &str, key: &str) {
    state.open(OpenedMessage {
        account: account.to_owned(),
        key: key.to_owned(),
        subject: String::new(),
        from: String::new(),
        date: String::new(),
        avatar: AvatarData::from(&blank_avatar()),
    });
}

#[test]
fn a_window_showing_a_file_saves_from_the_file_and_a_mailbox_message_from_its_account() {
    let window = ReadingSource::Window("file:/saved.eml".to_owned());
    let mut state = ReadingState::new(empty_reading());
    state.snapshot.key = "file:/saved.eml".to_owned();
    state.snapshot.from_file = true;
    opened(&mut state, "", "file:/saved.eml");
    assert_eq!(
        AttachmentOrigin::of(&window, &state),
        Some(AttachmentOrigin::File {
            window: "file:/saved.eml".to_owned()
        })
    );

    // The core's mark decides, not the window it is drawn in.
    let mailbox = ReadingSource::Window("account/key".to_owned());
    let mut state = ReadingState::new(empty_reading());
    state.snapshot.key = "key".to_owned();
    opened(&mut state, "account", "key");
    assert_eq!(
        AttachmentOrigin::of(&mailbox, &state),
        Some(AttachmentOrigin::Mailbox {
            account: "account".to_owned(),
            key: "key".to_owned()
        })
    );
}

#[test]
fn an_attachment_of_an_opened_file_is_decoded_from_it() {
    let app = demo_app();
    let window = crate::message_file::window_id(&seed_message());
    app.open_message_file(
        window.clone(),
        seed_message().to_string_lossy().into_owned(),
    )
    .expect("the seed message opens");
    let body = app.reading_window_view(window.clone());
    assert!(body.from_file);
    assert_eq!(body.subject, "Message with a text attachment");
    assert_eq!(body.attachments.len(), 1);

    let scratch = tempfile::tempdir().expect("a scratch directory");
    let destination = scratch.path().join("report.csv");
    AttachmentOrigin::File {
        window: window.clone(),
    }
    .save(
        &app,
        body.attachments[0].id,
        destination.to_string_lossy().into_owned(),
    )
    .expect("the attachment saves");
    assert_eq!(
        std::fs::read_to_string(&destination).expect("the saved file"),
        "quarter,revenue\n1,100\n2,150\n"
    );
    let folder = scratch.path().join("all");
    std::fs::create_dir(&folder).expect("a folder to save into");
    let written = AttachmentOrigin::File { window }
        .save_all(&app, folder.to_string_lossy().into_owned())
        .expect("every attachment saves");
    assert_eq!(written.len(), 1);
    assert!(written[0].ends_with("report.csv"));
}

#[test]
fn a_file_that_is_not_a_message_is_refused_and_said_so() {
    let app = demo_app();
    let scratch = tempfile::tempdir().expect("a scratch directory");
    let picture = scratch.path().join("picture.eml");
    std::fs::write(&picture, b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR").expect("seed a picture");
    let refused = app.open_message_file(
        crate::message_file::window_id(&picture),
        picture.to_string_lossy().into_owned(),
    );
    assert_eq!(refused, Err(MessageFileError::NotAMessage));

    let words = [
        MessageFileError::TooLarge,
        MessageFileError::Unreadable,
        MessageFileError::NotAMessage,
    ]
    .map(refusal_text);
    assert!(words.iter().all(|text| !text.is_empty()));
    assert_ne!(words[0], words[1]);
    assert_ne!(words[1], words[2]);
}

#[test]
fn open_on_a_message_attachment_opens_it_in_the_app_and_finds_its_window_again() {
    let pane = ReadingSource::Pane;
    let mut state = ReadingState::new(empty_reading());
    state.snapshot.key = "key".to_owned();
    state.snapshot.attachments = vec![row(1, "report.pdf", false), row(2, "Plans.eml", true)];
    opened(&mut state, "account", "key");
    let mut windows = HashMap::new();

    // The core's mark decides: the PDF goes to the desktop, the message stays in the app.
    assert_eq!(
        AttachmentOpen::decide(&pane, &state, 1, &windows),
        Some(AttachmentOpen::System)
    );
    let window = "attachment:account/key#2".to_owned();
    assert_eq!(
        AttachmentOpen::decide(&pane, &state, 2, &windows),
        Some(AttachmentOpen::Message {
            window: window.clone(),
            origin: AttachmentOrigin::Mailbox {
                account: "account".to_owned(),
                key: "key".to_owned(),
            },
        })
    );
    // A second Open answers the window the first one made, without the core.
    windows.insert(window.clone(), ReadingState::new(empty_reading()));
    assert_eq!(
        AttachmentOpen::decide(&pane, &state, 2, &windows),
        Some(AttachmentOpen::Forward(window))
    );
    assert_eq!(AttachmentOpen::decide(&pane, &state, 9, &windows), None);

    // A message within a message is keyed by the window it was opened from.
    let file = ReadingSource::Window("file:/forward.eml".to_owned());
    let mut state = ReadingState::new(empty_reading());
    state.snapshot.key = "file:/forward.eml".to_owned();
    state.snapshot.from_file = true;
    state.snapshot.attachments = vec![row(2, "Plans.eml", true)];
    opened(&mut state, "", "file:/forward.eml");
    assert_eq!(
        AttachmentOpen::decide(&file, &state, 2, &windows),
        Some(AttachmentOpen::Message {
            window: "file:/forward.eml#2".to_owned(),
            origin: AttachmentOrigin::File {
                window: "file:/forward.eml".to_owned()
            },
        })
    );
}

#[test]
fn an_attachment_of_an_opened_file_opens_as_a_message_and_a_picture_is_refused() {
    let app = demo_app();
    let window = crate::message_file::window_id(&forward_fixture());
    app.open_message_file(
        window.clone(),
        forward_fixture().to_string_lossy().into_owned(),
    )
    .expect("the forward opens");
    let forward = app.reading_window_view(window.clone());
    let attachment = |name: &str| {
        forward
            .attachments
            .iter()
            .find(|row| row.file_name == name)
            .unwrap_or_else(|| panic!("no attachment {name}"))
    };
    let origin = AttachmentOrigin::File {
        window: window.clone(),
    };

    let plans = attachment("Quarterly plans.eml");
    assert!(plans.opens_as_message);
    let inner = origin.message_window(plans.id);
    origin
        .open_as_message(&app, inner.clone(), plans.id)
        .expect("the forwarded message opens");
    let body = app.reading_window_view(inner.clone());
    assert!(body.from_file);
    assert_eq!(body.subject, "Quarterly plans");
    let names: Vec<_> = body
        .attachments
        .iter()
        .map(|row| (row.file_name.as_str(), row.opens_as_message))
        .collect();
    assert_eq!(names, [("notes.txt", false), ("Agenda.eml", true)]);

    // A message within that message opens from the bytes its window holds.
    let nested = AttachmentOrigin::File { window: inner };
    let agenda = &body.attachments[1];
    let agenda_window = nested.message_window(agenda.id);
    nested
        .open_as_message(&app, agenda_window.clone(), agenda.id)
        .expect("the message within the message opens");
    assert_eq!(app.reading_window_view(agenda_window).subject, "Agenda");

    let saved = attachment("saved.eml");
    assert!(saved.opens_as_message, "a .eml sent as plain bytes");
    let saved_window = origin.message_window(saved.id);
    origin
        .open_as_message(&app, saved_window.clone(), saved.id)
        .expect("the saved message opens");
    assert_eq!(app.reading_window_view(saved_window).subject, "Saved");

    let picture = attachment("picture.eml");
    assert!(
        picture.opens_as_message,
        "offered by its name; refused by its bytes"
    );
    assert_eq!(
        origin.open_as_message(&app, origin.message_window(picture.id), picture.id),
        Err(MessageFileError::NotAMessage)
    );
}
