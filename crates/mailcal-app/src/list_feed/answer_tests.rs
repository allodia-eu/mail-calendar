//! What an answer says beside its rows: which list it is about, why that list is empty, and the
//! accounts of the pane. And the one order of rows whose dates are equal.

use engine_core::mail::Message;
use mailcal_viewmodel::{EmptyReason, ViewMode};

use super::{
    ListName, ListUpdate,
    host_fake::{Host, at, drawn, key, name},
};
use crate::{
    App, Intent,
    tests_fakes::{FakeProvider, account, message, open_folder, threaded},
};

const ACCOUNT: &str = "acct-1";
const OTHER: &str = "acct-2";

fn provider(messages: Vec<Message>) -> FakeProvider {
    FakeProvider::with_sent_and_archive(messages)
}

fn on_screen(app: &App<FakeProvider>) -> Vec<String> {
    app.mailbox_list().rows.iter().map(name).collect()
}

#[tokio::test(start_paused = true)]
async fn rows_of_one_date_are_in_one_order_in_the_feed_and_on_screen() {
    // The thread ids run against the keys: a conversation stands where its message does.
    let mail = |own: &str| {
        let one = |id: &str, thread: &str| at(threaded(id, "a", "Subject", thread), 5);
        vec![
            one(&format!("{own}1"), "t9"),
            one(&format!("{own}2"), "t8"),
            at(threaded(&format!("{own}0"), "a", "Subject", "t8"), 5),
            at(threaded(&format!("{own}s"), "sent", "Re: Subject", "t8"), 5),
            at(message(&format!("{own}3"), "a", "Alone"), 5),
        ]
    };
    let app = drawn(vec![
        account(ACCOUNT, provider(mail("x"))),
        account(OTHER, provider(mail("m"))),
    ]);
    let mut host = Host::default();
    for (mode, expected) in [
        (
            ViewMode::Flat,
            &["m3", "m2", "m1", "m0", "x3", "x2", "x1", "x0"][..],
        ),
        (
            ViewMode::Threaded,
            &["m3", "t8(3)", "m1", "x3", "t8(3)", "x1"][..],
        ),
    ] {
        app.dispatch(Intent::SetViewMode(mode)).await;
        app.dispatch(Intent::RefreshMail).await;
        host.follow(&app).await;
        assert_eq!(host.names(), expected, "{mode:?}");
        assert_eq!(on_screen(&app), expected, "{mode:?}");
    }
    app.dispatch(Intent::SetViewMode(ViewMode::Flat)).await;
    app.dispatch(Intent::Search(Some("Subject".to_owned())))
        .await;
    assert_eq!(on_screen(&app)[..3], ["ms", "m2", "m1"], "a search as well");
}

/// What the snapshot says is selected.
fn selected(app: &App<FakeProvider>) -> ListName {
    let list = app.mailbox_list();
    ListName {
        selected_account: list.selected_account,
        selected: list.selected,
        showing_outbox: list.showing_outbox,
        mode: list.mode,
    }
}

#[tokio::test(start_paused = true)]
async fn an_update_names_the_list_it_is_about() {
    let app = drawn(vec![account(
        ACCOUNT,
        provider(vec![at(message("m1", "a", "One"), 1)]),
    )]);
    let mut host = Host::default();
    host.follow(&app).await;
    let mut named = vec![host.name.clone()];
    for open in [
        open_folder(ACCOUNT, "a"),
        open_folder(ACCOUNT, "sent"),
        Intent::SetViewMode(ViewMode::Flat),
        Intent::SelectAccount(Some(ACCOUNT.to_owned())),
        Intent::Outbox(crate::OutboxIntent::Show),
        Intent::SelectAccount(None),
    ] {
        app.dispatch(open).await;
        host.follow(&app).await;
        assert_eq!(host.name, selected(&app));
        assert!(!named.contains(&host.name), "{:?}", host.name);
        named.push(host.name.clone());
    }
}

#[tokio::test(start_paused = true)]
async fn an_update_on_its_way_when_another_folder_is_opened_names_the_earlier_one() {
    let app = drawn(vec![account(
        ACCOUNT,
        provider(vec![at(message("m1", "a", "One"), 1)]),
    )]);
    app.dispatch(open_folder(ACCOUNT, "a")).await;
    let late = app.list_feed_next(super::Seen::default()).await.unwrap();
    app.dispatch(open_folder(ACCOUNT, "sent")).await;
    assert_eq!(late.name.selected.as_deref(), Some("a"));
    assert_eq!(selected(&app).selected.as_deref(), Some("sent"));
}

#[tokio::test(start_paused = true)]
async fn a_list_without_rows_says_why_as_the_snapshot_does() {
    let provider = provider(vec![at(message("m1", "a", "One"), 1)]);
    let deleted = provider.late_deletions();
    let app = drawn(vec![account(ACCOUNT, provider)]);
    app.dispatch(open_folder(ACCOUNT, "a")).await;
    app.dispatch(Intent::RefreshMail).await;
    let mut host = Host::default();
    host.follow(&app).await;
    assert_eq!((host.names().len(), &host.empty_reason), (1, &None));

    // The change that takes the last row away brings the reason.
    deleted.lock().unwrap().push(key("m1"));
    app.dispatch(Intent::RefreshMail).await;
    host.follow(&app).await;
    assert!(matches!(host.told[..], [ListUpdate::Changes(_)]));
    let reason = app.mailbox_list().empty_reason;
    assert!(reason.is_some());
    assert_eq!(host.empty_reason, reason);

    // A window of nothing does too.
    app.dispatch(open_folder(ACCOUNT, "archive")).await;
    host.follow(&app).await;
    assert!(matches!(host.told[..], [ListUpdate::Window(_)]));
    assert_eq!(host.empty_reason, app.mailbox_list().empty_reason);
    assert!(host.empty_reason.is_some());
}

#[tokio::test(start_paused = true)]
async fn an_empty_list_says_why_once_its_folder_was_looked_at() {
    let app = drawn(vec![account(ACCOUNT, provider(Vec::new()))]);
    let id = ACCOUNT.try_into().unwrap();
    app.note_first_download(&id, true);
    app.dispatch(open_folder(ACCOUNT, "a")).await;
    let mut host = Host::default();
    host.follow(&app).await;
    assert_eq!((host.names().len(), &host.empty_reason), (0, &None));

    app.note_first_download(&id, false);
    app.dispatch(Intent::RefreshMail).await;
    host.follow(&app).await;
    assert_eq!(host.touched(), Some(0), "no row came of it");
    assert!(matches!(
        host.empty_reason,
        Some(EmptyReason::NoMail | EmptyReason::OutsideSyncDepth(_))
    ));
    assert_eq!(host.empty_reason, app.mailbox_list().empty_reason);
}

fn accounts(host: &Host) -> Vec<&str> {
    host.pane
        .accounts
        .iter()
        .map(|row| row.id.as_str())
        .collect()
}

#[tokio::test(start_paused = true)]
async fn the_pane_follows_the_accounts_though_no_mail_changes_and_the_list_cannot_be_read() {
    let app = drawn(vec![account(ACCOUNT, provider(Vec::new()))]);
    let mut host = Host::default();
    host.follow(&app).await;
    for unreadable in [0, usize::MAX] {
        app.list_feed.fail_reads(unreadable);
        let before = host.seen;
        app.add_account_deferred(account(OTHER, provider(Vec::new())))
            .await;
        host.follow(&app).await;
        assert_eq!(accounts(&host), [ACCOUNT, OTHER], "{unreadable}");
        assert!(host.seen.pane > before.pane);
        app.remove_account(&OTHER.try_into().unwrap()).await;
        host.follow(&app).await;
        assert_eq!(accounts(&host), [ACCOUNT], "{unreadable}");
    }
}
