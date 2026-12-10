//! The reading header's people: the sender line and the recipient lines.

use mailcal_bindings::{MailPerson, ReadingSnapshot};

use super::{Piece, recipient_lines, sender_pieces};
use crate::ui::model::{OpenedMessage, empty_reading};

fn opened() -> OpenedMessage {
    OpenedMessage {
        account: "account".to_owned(),
        key: "message".to_owned(),
        subject: "Subject".to_owned(),
        from: "Sender".to_owned(),
        date: "2026-07-20".to_owned(),
        avatar: crate::ui::avatar::AvatarData::from(&crate::ui::model::blank_avatar()),
    }
}

fn loaded() -> ReadingSnapshot {
    let mut reading = empty_reading();
    reading.key = "message".to_owned();
    reading.from = "Sender <sender@example.test>".to_owned();
    reading.from_name = "Sender".to_owned();
    reading.from_address = "sender@example.test".to_owned();
    reading
}

fn person(label: &str, address: &str) -> Piece {
    Piece::Person {
        label: label.to_owned(),
        address: address.to_owned(),
    }
}

#[test]
fn loaded_sender_is_a_person_and_loading_falls_back_to_the_rows_name() {
    let mut reading = loaded();
    assert_eq!(
        sender_pieces(&reading, &opened()),
        vec![person(
            "Sender <sender@example.test>",
            "sender@example.test"
        )]
    );
    reading = empty_reading();
    assert_eq!(
        sender_pieces(&reading, &opened()),
        vec![Piece::Text("Sender".to_owned())]
    );
}

#[test]
fn a_delegate_precedes_the_author_with_on_behalf_of_between() {
    let mut reading = loaded();
    reading.sent_by_name = "Dee".to_owned();
    reading.sent_by_address = "dee@example.test".to_owned();
    let pieces = sender_pieces(&reading, &opened());
    assert_eq!(pieces.len(), 3);
    assert_eq!(
        pieces[0],
        person("Dee <dee@example.test>", "dee@example.test")
    );
    assert!(matches!(&pieces[1], Piece::Text(text) if text == crate::l10n::reading_on_behalf_of()));
    assert_eq!(
        pieces[2],
        person("Sender <sender@example.test>", "sender@example.test")
    );
}

#[test]
fn every_recipient_is_its_own_person_and_empty_headers_draw_nothing() {
    let mut reading = loaded();
    reading.to_people = vec![
        MailPerson {
            name: "Bob".to_owned(),
            address: "bob@example.test".to_owned(),
        },
        MailPerson {
            name: String::new(),
            address: "team@example.test".to_owned(),
        },
    ];
    let lines = recipient_lines(&reading);
    assert_eq!(lines.len(), 1);
    assert_eq!(
        lines[0].shown[1..],
        [
            person("Bob <bob@example.test>,", "bob@example.test"),
            person("team@example.test", "team@example.test"),
        ]
    );
}

#[test]
fn a_long_line_folds_everyone_past_the_cores_limit() {
    let mut reading = loaded();
    reading.cc_people = (0..40)
        .map(|n| MailPerson {
            name: String::new(),
            address: format!("p{n}@example.test"),
        })
        .collect();
    let lines = recipient_lines(&reading);
    // The label, then the ten the core shows; the other thirty wait behind "+N more".
    assert_eq!(lines[0].shown.len(), 1 + 10);
    assert_eq!(lines[0].folded.len(), 30);
    assert!(
        matches!(&lines[0].folded[0], Piece::Person { address, .. } if address == "p10@example.test")
    );
}

#[test]
fn an_address_the_composer_refuses_is_drawn_as_text_by_the_core_s_answer() {
    assert_eq!(
        mailcal_bindings::participant::participant_actions("foo".to_owned()),
        Vec::new()
    );
}
