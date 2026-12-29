//! The automatic reply's notice (`docs/notices.md`, its table row and rule 9): Informational, on
//! Mail, about its account with Turn off, closed by the core remembering the reply, and a new
//! notice for a reply that changed.

use mailcal_rules::automatic_replies::ReplySending;

use super::super::{Dismissal, NoticeBook, NoticeFacts, Questions, raise};
use crate::{
    ConnectivitySnapshot, Notice, NoticeAction, NoticeKind, NoticeScreens, NoticeSeverity,
};

fn sending(account: &str, fingerprint: &str, turning_off: bool) -> ReplySending {
    ReplySending {
        account_id: account.to_owned(),
        fingerprint: fingerprint.to_owned(),
        turning_off,
        turn_off_failed: false,
    }
}

fn pull(book: &mut NoticeBook, replies: &[ReplySending]) -> Vec<Notice> {
    let connectivity = ConnectivitySnapshot::default();
    let address = |account: &str| format!("{account}@example.org");
    let facts = NoticeFacts {
        connectivity: &connectivity,
        skipped_at_launch: 0,
        folder_notice: None,
        provider: &|_| None,
        edits_servers: &|_| false,
        address: &address,
        questions: &Questions::default(),
        replies_sending: replies,
        signing_in: None,
        zoom_sign_ins_ended: &[],
        zoom_signing_in: false,
        update: None,
        settings_not_saved: false,
        sign_ins_not_saved: &[],
    };
    book.snapshot(raise(&facts)).notices
}

#[test]
fn a_reply_being_sent_is_an_informational_mail_notice_with_turn_off() {
    let mut book = NoticeBook::default();

    let [notice] = pull(&mut book, &[sending("anna", "f1", false)])
        .try_into()
        .unwrap();

    assert_eq!(notice.kind, NoticeKind::AutomaticRepliesOn);
    assert_eq!(notice.severity, NoticeSeverity::Informational);
    assert_eq!(notice.screens, NoticeScreens::Mail);
    assert_eq!(notice.account.as_deref(), Some("anna"));
    assert_eq!(notice.title.key, "notice_automatic_replies_on");
    assert_eq!(notice.title.args["address"], "anna@example.org");
    assert_eq!(
        notice.mark.map(|mark| mark.key).as_deref(),
        Some("notice_mark_automatic_replies_on")
    );
    assert_eq!(notice.action, Some(NoticeAction::TurnOffAutomaticReplies));
    assert!(notice.action_on_page);
    assert!(notice.dismissible, "the reply is the person's own choice");
    assert!(!notice.running);
}

#[test]
fn turn_off_runs_while_it_is_written() {
    let mut book = NoticeBook::default();

    let [notice] = pull(&mut book, &[sending("anna", "f1", true)])
        .try_into()
        .unwrap();

    assert!(notice.running);
}

#[test]
fn closing_it_is_the_core_s_to_remember_and_a_changed_reply_is_a_new_notice() {
    let mut book = NoticeBook::default();
    let [first] = pull(&mut book, &[sending("anna", "f1", false)])
        .try_into()
        .unwrap();

    assert_eq!(
        book.dismiss(&first.id),
        Some(Dismissal::AutomaticReply {
            account: "anna".to_owned(),
            fingerprint: "f1".to_owned(),
        })
    );

    let [changed] = pull(&mut book, &[sending("anna", "f2", false)])
        .try_into()
        .unwrap();
    assert_ne!(changed.id, first.id, "announced as a new notice");
}

#[test]
fn a_turn_off_that_did_not_take_is_said_on_the_notice() {
    let mut book = NoticeBook::default();
    let mut failed = sending("anna", "f1", false);
    failed.turn_off_failed = true;

    let [notice] = pull(&mut book, &[failed]).try_into().unwrap();

    assert!(notice.remedy_failed);
    let [asked_again] = pull(&mut book, &[sending("anna", "f1", true)])
        .try_into()
        .unwrap();
    assert!(!asked_again.remedy_failed);
}

#[test]
fn a_notice_whose_turn_off_runs_cannot_be_closed_meanwhile() {
    let mut book = NoticeBook::default();
    let [running] = pull(&mut book, &[sending("anna", "f1", true)])
        .try_into()
        .unwrap();

    assert_eq!(book.dismiss(&running.id), None, "held with its actions");

    pull(&mut book, &[sending("anna", "f1", false)]);
    assert!(book.dismiss(&running.id).is_some());
}
