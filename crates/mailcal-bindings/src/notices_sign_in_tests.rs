//! A notice the account's own page mends (`docs/notices.md` rule 7): it says what to do there,
//! and that page does not offer a button that opens it again.

use super::{mail_address, quiet};
use crate::{
    AccountProvider, ConnectivitySnapshot, NoticeAction, UseOutage, UseProblem,
    notices::{NoticeBook, NoticeFacts, Questions, raise},
};

/// A password, a password or API token and a Nextcloud sign-in are each mended in a different
/// section of the page, which the detail names; a browser sign-in needs none, its button being
/// the remedy wherever the notice is drawn.
#[test]
fn a_dead_sign_in_the_page_mends_says_where_and_the_page_offers_no_way_to_itself() {
    let connectivity = ConnectivitySnapshot {
        signin_expired_accounts: ["nextcloud", "jmap", "google", "dav"]
            .map(str::to_owned)
            .to_vec(),
        ..quiet()
    };
    let provider = |id: &str| {
        Some(match id {
            "google" => AccountProvider::Google,
            "jmap" => AccountProvider::Jmap,
            _ => AccountProvider::Password,
        })
    };
    let facts = NoticeFacts {
        connectivity: &connectivity,
        skipped_at_launch: 0,
        folder_notice: None,
        provider: &provider,
        edits_servers: &|id| id == "dav",
        address: &mail_address,
        questions: &Questions::default(),
        replies_sending: &[],
        signing_in: None,
        zoom_sign_ins_ended: &[],
        zoom_signing_in: false,
        update: None,
        settings_not_saved: false,
        sign_ins_not_saved: &[],
    };
    let notices = NoticeBook::default().snapshot(raise(&facts)).notices;
    let said: Vec<_> = notices
        .iter()
        .map(|notice| {
            (
                notice.account.as_deref(),
                notice.action,
                notice.action_on_page,
                notice.detail.as_ref().map(|text| text.key.as_str()),
            )
        })
        .collect();
    let opens = Some(NoticeAction::OpenAccountSettings);
    assert_eq!(
        said,
        [
            (
                Some("dav"),
                opens,
                false,
                Some("notice_detail_signin_expired_password")
            ),
            (Some("google"), Some(NoticeAction::SignInAgain), true, None),
            (
                Some("jmap"),
                opens,
                false,
                Some("notice_detail_signin_expired_token")
            ),
            (
                Some("nextcloud"),
                opens,
                false,
                Some("notice_detail_signin_expired_nextcloud")
            ),
        ]
    );
}

/// Every notice whose button opens the account's page leaves it off that page; one that does
/// something there keeps it.
#[test]
fn only_a_button_that_opens_the_account_page_is_left_off_it() {
    let outage = |account: &str, problem| UseOutage {
        account_id: account.to_owned(),
        problem,
    };
    let connectivity = ConnectivitySnapshot {
        calendar_outages: vec![
            outage("refused", UseProblem::SignInRefused),
            outage("unreachable", UseProblem::Unreachable),
            outage("moved", UseProblem::ServerChanged),
        ],
        ..quiet()
    };
    let facts = NoticeFacts {
        connectivity: &connectivity,
        skipped_at_launch: 0,
        folder_notice: None,
        provider: &|_| None,
        edits_servers: &|_| true,
        address: &mail_address,
        questions: &Questions::default(),
        replies_sending: &[],
        signing_in: None,
        zoom_sign_ins_ended: &[],
        zoom_signing_in: false,
        update: None,
        settings_not_saved: false,
        sign_ins_not_saved: &[],
    };
    let notices = NoticeBook::default().snapshot(raise(&facts)).notices;
    let offered: Vec<_> = notices
        .iter()
        .map(|notice| (notice.action, notice.action_on_page))
        .collect();
    assert_eq!(
        offered,
        [
            (Some(NoticeAction::Review), true),
            (Some(NoticeAction::OpenAccountSettings), false),
            (Some(NoticeAction::Retry), true),
        ]
    );
}
