//! The reading view's rendering across the FFI: the scheme a message is drawn in, and the
//! preference that chooses it (`docs/reading-dark-mode.md`).

use std::sync::mpsc;

use crate::{
    LogLevel, MailcalApp, MessageScheme, Surface, message_canvas, render_message_html,
    tests::{ChannelObserver, NullLogger},
};

#[test]
fn dark_messages_cross_the_ffi() {
    // The preference behind the reading pane's sun/moon toggle and Settings → Reading: on by
    // default, persisted by the core, and announced as a Settings change so every client
    // re-renders the open message (docs/reading-dark-mode.md).
    let (tx, rx) = mpsc::channel();
    let app = MailcalApp::new_demo(
        Box::new(ChannelObserver { tx }),
        Box::new(NullLogger),
        LogLevel::Info,
        "Etc/UTC".to_owned(),
    );
    assert!(app.display_settings().dark_message_background);
    while rx.try_recv().is_ok() {}
    app.dispatch(crate::Intent::Preferences {
        intent: crate::PreferenceIntent::SetDarkMessageBackground { dark: false },
    });
    assert!(!app.display_settings().dark_message_background);
    assert!(
        rx.try_iter()
            .any(|surface| matches!(surface, Surface::Settings))
    );

    // The document and the canvas a client paints around it agree on the page in each scheme.
    let fragment = r#"<p style="color:#000000">x</p>"#.to_owned();
    for scheme in [MessageScheme::Light, MessageScheme::Dark] {
        let canvas = message_canvas(scheme);
        let doc = render_message_html(fragment.clone(), false, scheme);
        assert!(
            doc.contains(&format!("background:{}", canvas.background)),
            "{doc}"
        );
    }
    assert_ne!(
        message_canvas(MessageScheme::Light).background,
        message_canvas(MessageScheme::Dark).background
    );
    let dark = render_message_html(fragment, false, MessageScheme::Dark);
    assert!(!dark.contains("color:#000000"), "{dark}");
}

#[test]
fn a_message_file_opens_in_its_window_across_the_ffi() {
    // The three calls a client makes for a `.eml` it was handed: open it into a window it named,
    // save an attachment from it, and close the window, which frees the file's bytes.
    let (tx, _rx) = mpsc::channel();
    let app = MailcalApp::new_demo(
        Box::new(ChannelObserver { tx }),
        Box::new(NullLogger),
        LogLevel::Info,
        "Etc/UTC".to_owned(),
    );
    let scratch = tempfile::tempdir().unwrap();
    let dir = scratch.path();
    let file = dir.join("saved.eml");
    std::fs::write(
        &file,
        include_bytes!("../../../docker/stalwart/seed/mail/04-attachment.eml"),
    )
    .unwrap();
    let path = file.to_string_lossy().into_owned();

    app.open_message_file("file-1".to_owned(), path.clone())
        .expect("opens");
    let reading = app.reading_window_view("file-1".to_owned());
    assert_eq!(reading.key, "file-1");
    assert!(reading.from_file);
    assert_eq!(reading.date, "2026-01-09T14:15:00Z");
    assert_eq!(reading.attachments.len(), 1);

    let out = dir.join("report.csv").to_string_lossy().into_owned();
    app.save_message_file_attachment("file-1".to_owned(), reading.attachments[0].id, out.clone())
        .expect("saves");
    assert!(std::fs::metadata(&out).is_ok());

    app.close_reading_window("file-1".to_owned());
    assert!(
        app.save_message_file_attachment("file-1".to_owned(), reading.attachments[0].id, out)
            .is_err()
    );

    let picture = dir.join("picture.eml");
    std::fs::write(&picture, b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR").unwrap();
    assert!(matches!(
        app.open_message_file("file-2".to_owned(), picture.to_string_lossy().into_owned()),
        Err(crate::save::MessageFileError::NotAMessage)
    ));
}

#[test]
fn a_message_attached_to_a_message_file_opens_across_the_ffi() {
    let (tx, _rx) = mpsc::channel();
    let app = MailcalApp::new_demo(
        Box::new(ChannelObserver { tx }),
        Box::new(NullLogger),
        LogLevel::Info,
        "Etc/UTC".to_owned(),
    );
    let scratch = tempfile::tempdir().unwrap();
    let file = scratch.path().join("forward.eml");
    std::fs::write(
        &file,
        "From: Kim <kim@example.com>\r\nSubject: Fwd: Plans\r\n\
         Content-Type: multipart/mixed; boundary=\"m\"\r\n\r\n\
         --m\r\nContent-Type: text/plain\r\n\r\nSee below.\r\n\
         --m\r\nContent-Type: message/rfc822\r\n\r\n\
         From: Sam <sam@example.com>\r\nSubject: Plans\r\n\r\nThe plans.\r\n\
         --m--\r\n",
    )
    .unwrap();
    app.open_message_file("file-1".to_owned(), file.to_string_lossy().into_owned())
        .expect("opens");
    let attachment = &app.reading_window_view("file-1".to_owned()).attachments[0];
    assert!(attachment.opens_as_message);

    app.open_message_file_attachment("file-2".to_owned(), "file-1".to_owned(), attachment.id)
        .expect("opens");
    let inner = app.reading_window_view("file-2".to_owned());
    assert_eq!(inner.subject, "Plans");
    assert!(inner.from_file);

    // A mailbox message that is not there is refused with a reason, not a panic.
    assert!(matches!(
        app.open_message_attachment(
            "attachment-1".to_owned(),
            "demo".to_owned(),
            "gone".to_owned(),
            1
        ),
        Err(crate::save::MessageFileError::Unreadable)
    ));
}
