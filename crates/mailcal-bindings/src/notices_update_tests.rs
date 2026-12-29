//! What a waiting update says and offers (`docs/updates.md`), and that it never outranks a fault.

use super::super::{NoticeBook, NoticeFacts, Questions, raise};
use crate::{ConnectivitySnapshot, Notice, NoticeAction, NoticeSeverity, WaitingUpdate};

fn pull(
    book: &mut NoticeBook,
    update: Option<&WaitingUpdate>,
    unreachable: &[&str],
) -> Vec<Notice> {
    let connectivity = ConnectivitySnapshot {
        unreachable_accounts: unreachable.iter().map(|id| (*id).to_owned()).collect(),
        ..ConnectivitySnapshot::default()
    };
    let facts = NoticeFacts {
        connectivity: &connectivity,
        skipped_at_launch: 0,
        folder_notice: None,
        provider: &|_| None,
        edits_servers: &|_| false,
        address: &str::to_owned,
        questions: &Questions::default(),
        replies_sending: &[],
        signing_in: None,
        zoom_sign_ins_ended: &[],
        zoom_signing_in: false,
        update,
        settings_not_saved: false,
        sign_ins_not_saved: &[],
    };
    book.snapshot(raise(&facts)).notices
}

fn on_quit(version: &str, can_restart: bool) -> WaitingUpdate {
    WaitingUpdate::InstallsOnQuit {
        version: version.to_owned(),
        can_restart,
    }
}

fn available(version: &str) -> WaitingUpdate {
    WaitingUpdate::Available {
        version: version.to_owned(),
    }
}

/// Only an update that is already installed is said to be.
#[test]
fn each_stage_says_what_is_true_of_it_and_offers_only_what_the_app_can_do() {
    let said = |update: &WaitingUpdate| {
        let notice = pull(&mut NoticeBook::default(), Some(update), &[]).remove(0);
        assert_eq!(notice.severity, NoticeSeverity::Informational);
        assert!(notice.dismissible);
        (
            notice.title.key,
            notice.detail.map(|detail| detail.key),
            notice.action,
        )
    };
    let words = |title: &str, detail: Option<&str>, action| {
        (title.to_owned(), detail.map(str::to_owned), action)
    };
    assert_eq!(
        said(&available("1.2")),
        words(
            "notice_update_available",
            None,
            Some(NoticeAction::ViewUpdate)
        )
    );
    assert_eq!(
        said(&on_quit("1.2", true)),
        words(
            "notice_update_ready_version",
            Some("notice_detail_update_on_quit"),
            Some(NoticeAction::RestartToUpdate)
        )
    );
    assert_eq!(
        said(&WaitingUpdate::InstallsOnNextStart),
        words(
            "notice_update_ready",
            Some("notice_detail_update_on_next_start"),
            None
        )
    );
    assert_eq!(
        said(&WaitingUpdate::Installed),
        words(
            "notice_update_installed",
            Some("notice_detail_update_installed"),
            None
        )
    );
}

/// A restart would lose what is being written, so it is not offered meanwhile; the notice stays the
/// same one, so it is not announced again when it is offered.
#[test]
fn a_restart_is_offered_only_while_nothing_is_being_written() {
    let mut book = NoticeBook::default();
    let writing = pull(&mut book, Some(&on_quit("1.2", false)), &[]).remove(0);
    let done = pull(&mut book, Some(&on_quit("1.2", true)), &[]).remove(0);
    assert_eq!(writing.action, None);
    assert_eq!(writing.action_label, None);
    assert_eq!(done.action, Some(NoticeAction::RestartToUpdate));
    assert_eq!(writing.id, done.id);
}

#[test]
fn a_closed_notice_stays_closed_for_that_version_and_stage_alone() {
    let mut book = NoticeBook::default();
    let id = pull(&mut book, Some(&available("1.2")), &[]).remove(0).id;
    assert!(book.dismiss(&id).is_some());
    assert!(pull(&mut book, Some(&available("1.2")), &[]).is_empty());
    assert_eq!(pull(&mut book, Some(&on_quit("1.2", true)), &[]).len(), 1);
    assert_eq!(pull(&mut book, Some(&available("1.3")), &[]).len(), 1);
}

#[test]
fn a_fault_raised_later_is_still_drawn_first() {
    let mut book = NoticeBook::default();
    pull(&mut book, Some(&on_quit("1.2", true)), &[]);
    let both = pull(&mut book, Some(&on_quit("1.2", true)), &["acct"]);
    assert_eq!(both[0].title.key, "notice_unreachable");
    assert_eq!(both[1].title.key, "notice_update_ready_version");
}
