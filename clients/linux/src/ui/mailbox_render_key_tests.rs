//! What makes a drawn message row draw again: its rendering key.

use mailcal_bindings::SnapshotRow;

use super::tests::fixture;
use crate::ui::{mailbox_display::display_row, mailbox_entries::flatten, timestamps::MailClock};

#[test]
fn flat_snapshot_projects_without_losing_state() {
    let display = display_row(
        &SnapshotRow::Flat {
            row: fixture("Quarterly planning"),
        },
        &MailClock::new("Europe/Amsterdam", true),
    );
    assert_eq!(display.title, "Quarterly planning");
    assert_eq!(display.subtitle, "sender");
    assert_eq!(display.date, "2026-07-20");
    assert!(display.unread);
    assert!(!display.flagged);
    assert!(display.has_attachment);
    assert_eq!(display.clock, MailClock::new("Europe/Amsterdam", true));
}

#[test]
fn a_flag_change_is_part_of_the_row_rendering_key() {
    let mut row = fixture("Flagged");
    row.flagged = true;
    let display = display_row(&SnapshotRow::Flat { row }, &MailClock::new("UTC", true));
    assert!(display.flagged);
}

/// What the list would draw for `snapshot` on `clock`, which is what decides whether a row is
/// drawn again.
fn drawn(
    snapshot: &mailcal_bindings::MailboxListSnapshot,
    clock: &MailClock,
) -> Vec<crate::ui::mailbox_entries::Entry> {
    flatten(snapshot, &std::collections::HashSet::new(), clock, None).entries
}

#[test]
fn a_time_zone_change_is_part_of_the_row_rendering_key() {
    let mut snapshot = crate::ui::model::empty_mailbox();
    snapshot.rows = vec![SnapshotRow::Flat {
        row: fixture("Time zone"),
    }];

    assert_ne!(
        drawn(&snapshot, &MailClock::new("UTC", true)),
        drawn(&snapshot, &MailClock::new("Europe/Amsterdam", true))
    );
}

#[test]
fn a_clock_setting_change_is_part_of_the_row_rendering_key() {
    let mut snapshot = crate::ui::model::empty_mailbox();
    snapshot.rows = vec![SnapshotRow::Flat {
        row: fixture("Clock"),
    }];

    assert_ne!(
        drawn(&snapshot, &MailClock::new("UTC", true)),
        drawn(&snapshot, &MailClock::new("UTC", false))
    );
}

#[test]
fn a_photo_arriving_is_part_of_the_row_rendering_key() {
    let mut snapshot = crate::ui::model::empty_mailbox();
    snapshot.rows = vec![SnapshotRow::Flat {
        row: fixture("Photo"),
    }];
    let before = drawn(&snapshot, &MailClock::new("UTC", true));
    let SnapshotRow::Flat { row } = &mut snapshot.rows[0] else {
        unreachable!("the fixture is flat")
    };
    row.avatar.image_path = Some("/tmp/content-addressed-photo.png".to_owned());

    assert_ne!(before, drawn(&snapshot, &MailClock::new("UTC", true)));
}
