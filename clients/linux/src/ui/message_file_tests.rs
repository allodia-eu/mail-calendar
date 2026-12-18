//! A message file's window and where its attachments come from
//! (`docs/os-integration.md`, "Opening a message file").

use std::path::Path;

use mailcal_bindings::{LogLevel, Logger, MailcalApp, save::MessageFileError};

use super::{AttachmentOrigin, refusal_text};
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
