//! The showcase's **faces**: that the people who write to the seeded mailbox draw a photograph on
//! their rows, and that a sender nobody's address book holds keeps the monogram.
//!
//! A screenshot cannot tell these apart from a regression: a row of monograms is a legitimate
//! picture of a mailbox, so the capture of a dataset whose photos stopped resolving looks finished.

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
