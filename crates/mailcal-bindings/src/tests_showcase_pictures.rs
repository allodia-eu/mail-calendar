//! The showcase's **pictures**: that the people who write to the seeded mailbox draw a photograph
//! on their rows (and a sender nobody's address book holds keeps the monogram), and that the
//! welcome mail, the message the list screenshot opens, carries its art inside it.
//!
//! A screenshot cannot tell either apart from a regression. A row of monograms is a legitimate
//! picture of a mailbox, and an unresolved inline picture is hidden rather than drawn broken
//! (`docs/rendering-security.md`), so a capture whose pictures stopped resolving looks finished.

use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

use super::*;
use crate::tests::{ChannelObserver, NullLogger};

/// Each row's sender and the photo it draws, if any.
fn faces(snapshot: &MailboxListSnapshot) -> Vec<(String, Option<String>)> {
    snapshot
        .rows
        .iter()
        .map(|row| match row {
            SnapshotRow::Flat { row } => (row.from.clone(), row.avatar.image_path.clone()),
            SnapshotRow::Thread { row } => (row.latest_from.clone(), row.avatar.image_path.clone()),
        })
        .collect()
}

#[test]
fn the_showcase_senders_draw_their_photographs() {
    let (tx, rx) = mpsc::channel();
    let app = MailcalApp::new_showcase(
        Box::new(ChannelObserver { tx }),
        Box::new(NullLogger),
        LogLevel::Info,
        "Europe/Amsterdam".to_owned(),
        ShowcaseLocale::En,
        crate::DeviceClass::Unknown,
    );
    app.dispatch(Intent::RefreshMail);
    // Photos resolve in a background pass after contacts sync, which publishes one more list.
    let deadline = Instant::now() + Duration::from_secs(20);
    let people = ["Sofia Ruiz", "Tom de Vries", "Amara Mensah", "Daniel Owusu"];
    let mut seen = Vec::new();
    while Instant::now() < deadline {
        let _ = rx.recv_timeout(Duration::from_millis(200));
        seen = faces(&app.mailbox_list());
        let all_drawn = people.iter().all(|person| {
            seen.iter()
                .any(|(from, photo)| from == person && photo.is_some())
        });
        if all_drawn {
            break;
        }
    }
    for person in people {
        let photo = seen
            .iter()
            .find(|(from, _)| from == person)
            .and_then(|(_, photo)| photo.as_deref())
            .unwrap_or_else(|| panic!("{person} has no photo: {seen:?}"));
        assert!(std::path::Path::new(photo).is_file(), "{person}: {photo}");
    }
    // An organisation no address book holds stays a monogram.
    assert!(
        seen.iter()
            .any(|(from, photo)| from == "Example Cloud" && photo.is_none()),
        "{seen:?}"
    );
}

#[test]
fn the_welcome_mail_draws_its_pictures_inline() {
    let (tx, rx) = mpsc::channel();
    let app = MailcalApp::new_showcase(
        Box::new(ChannelObserver { tx }),
        Box::new(NullLogger),
        LogLevel::Info,
        "Europe/Amsterdam".to_owned(),
        ShowcaseLocale::En,
        crate::DeviceClass::Unknown,
    );
    app.dispatch(Intent::SetViewMode {
        mode: ViewMode::Flat,
    });
    let (account, key) = app
        .mailbox_list()
        .rows
        .iter()
        .find_map(|row| match row {
            SnapshotRow::Flat { row } if row.subject.starts_with("Welcome to Allodia") => {
                Some((row.account.clone(), row.key.clone()))
            }
            _ => None,
        })
        .expect("the welcome mail is in the inbox");
    app.dispatch(Intent::OpenMessage { account, key });

    // The body is published first and its inline parts resolved after, in a second snapshot.
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut reading = app.reading_view();
    while Instant::now() < deadline
        && reading
            .html
            .as_deref()
            .unwrap_or("")
            .matches("data:image/webp")
            .count()
            < 5
    {
        let _ = rx.recv_timeout(Duration::from_millis(200));
        reading = app.reading_view();
    }
    let html = reading.html.unwrap_or_default();
    assert_eq!(
        html.matches("data:image/webp").count(),
        5,
        "two hero drawings and three icons, each resolved from its part: {}",
        html.chars().take(400).collect::<String>()
    );
    assert!(!html.contains("cid:"), "no picture is left unresolved");
    assert!(
        !reading.has_remote_images,
        "nothing in it waits on the network"
    );
    assert!(
        reading.attachments.is_empty(),
        "an inline picture is not a paperclip: {:?}",
        reading
            .attachments
            .iter()
            .map(|a| &a.file_name)
            .collect::<Vec<_>>()
    );
}
