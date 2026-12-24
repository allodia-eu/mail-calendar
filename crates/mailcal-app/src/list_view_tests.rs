use std::sync::{Arc, Mutex};

use engine_api::{AccountId, EmailAddress, Keyword, SystemKeyword};
use engine_core::{mail::Message, time::UtcDateTime};
use mailcal_rules::{ListFilter, ListSort, ListSortDirection, ListSortKey, ListView, SnapshotRow};
use mailcal_viewmodel::{EmptyReason, ViewMode};

use crate::{
    App, Intent, MIN_LOAD_WINDOW, ReaderId,
    tests_fakes::{FakeProvider, account, app, flat_subjects, message, msg, open_folder},
};

/// A message in `mailbox` from `sender`, `hours` hours into June 2026.
fn from(id: &str, mailbox: &str, sender: &str, hours: usize) -> Message {
    let mut message = message(id, mailbox, id);
    message.envelope.from = vec![EmailAddress::named(sender, "sender@example.com")];
    let day = u8::try_from(1 + hours / 24).unwrap();
    let hour = u8::try_from(hours % 24).unwrap();
    message.received_at = Some(UtcDateTime::new(2026, 6, day, hour, 0, 0).unwrap());
    message
}

fn seen(mut message: Message) -> Message {
    message
        .keywords
        .insert(Keyword::system(SystemKeyword::Seen));
    message
}

/// An account whose folder `a` holds more than one load window, all newer than `old`.
async fn opened(extra: Vec<Message>) -> App<FakeProvider> {
    let mut messages: Vec<Message> = (0..MIN_LOAD_WINDOW + 20)
        .map(|index| seen(from(&format!("busy{index}"), "a", "Mia", 48 + index)))
        .collect();
    messages.extend(extra);
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![account("acct-1", FakeProvider::with(messages))],
        &surfaces,
    );
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::SetViewMode(ViewMode::Flat)).await;
    app.dispatch(open_folder("acct-1", "a")).await;
    app
}

#[tokio::test]
async fn a_folder_sorted_by_sender_starts_at_a_however_old_that_mail_is() {
    let app = opened(vec![seen(from("oldest", "a", "Aaron", 0))]).await;
    assert_ne!(flat_subjects(&app.mailbox_list())[0], "oldest");

    app.dispatch(Intent::SetListSort(ListSort::starting(ListSortKey::From)))
        .await;

    let snapshot = app.mailbox_list();
    assert_eq!(flat_subjects(&snapshot)[0], "oldest");
    assert_eq!(
        snapshot.total,
        MIN_LOAD_WINDOW + 21,
        "sorting hides nothing"
    );
    let menu = snapshot.list_menu.expect("a folder offers the menu");
    assert!(
        menu.sort_keys
            .iter()
            .any(|item| item.key == ListSortKey::From && item.checked)
    );
}

#[tokio::test]
async fn a_filter_narrows_the_whole_folder_and_counts_what_it_kept() {
    let app = opened(vec![
        from("unread-old", "a", "Ann", 0),
        from("unread-new", "a", "Bo", 1),
    ])
    .await;

    app.dispatch(Intent::SetListFilter(Some(ListFilter::Unread)))
        .await;

    let snapshot = app.mailbox_list();
    assert_eq!(flat_subjects(&snapshot), vec!["unread-new", "unread-old"]);
    assert_eq!(snapshot.total, 2);
    assert_eq!(snapshot.list_view.filter, Some(ListFilter::Unread));

    app.dispatch(Intent::SetListFilter(None)).await;
    assert_eq!(app.mailbox_list().total, MIN_LOAD_WINDOW + 22);
}

#[tokio::test]
async fn an_empty_filtered_list_says_the_filter_emptied_it() {
    let app = opened(Vec::new()).await;

    app.dispatch(Intent::SetListFilter(Some(ListFilter::Flagged)))
        .await;

    let snapshot = app.mailbox_list();
    assert_eq!(flat_subjects(&snapshot), Vec::<String>::new());
    assert_eq!(
        snapshot.empty_reason,
        Some(EmptyReason::Filtered(ListFilter::Flagged))
    );
}

#[tokio::test]
async fn to_me_keeps_mail_addressed_to_the_accounts_own_address() {
    let mut to_me = seen(from("to-me", "a", "Ann", 0));
    to_me.envelope.cc = vec![EmailAddress::new("ME@acct-1.local")];
    let mut to_other = seen(from("to-other", "a", "Bo", 1));
    to_other.envelope.to = vec![EmailAddress::new("other@example.com")];
    let app = opened(vec![to_me, to_other]).await;

    app.dispatch(Intent::SetListFilter(Some(ListFilter::ToMe)))
        .await;

    assert_eq!(flat_subjects(&app.mailbox_list()), vec!["to-me"]);
}

#[tokio::test]
async fn a_filter_is_forgotten_when_another_folder_opens_and_a_sort_is_not() {
    let app = opened(vec![seen(from("elsewhere", "b", "Cy", 0))]).await;
    let by_size = ListSort {
        key: ListSortKey::Size,
        direction: ListSortDirection::Ascending,
    };
    app.dispatch(Intent::SetListSort(by_size)).await;
    app.dispatch(Intent::SetListFilter(Some(ListFilter::HasFiles)))
        .await;

    app.dispatch(open_folder("acct-1", "b")).await;
    assert_eq!(app.mailbox_list().list_view, ListView::default());

    app.dispatch(open_folder("acct-1", "a")).await;
    assert_eq!(
        app.mailbox_list().list_view,
        ListView {
            filter: None,
            sort: by_size,
        },
        "the folder keeps its sort, the filter is gone"
    );
}

#[tokio::test]
async fn a_message_read_under_the_unread_filter_stays_listed_until_the_filter_goes() {
    let app = opened(vec![from("unread", "a", "Ann", 0)]).await;
    app.dispatch(Intent::SetListFilter(Some(ListFilter::Unread)))
        .await;
    assert_eq!(flat_subjects(&app.mailbox_list()), vec!["unread"]);

    app.dispatch(Intent::OpenMessage {
        reader: ReaderId::Pane,
        message: msg("acct-1", "unread"),
    })
    .await;
    // A later read of the list, such as the one a sync forces.
    app.drop_list_rows();
    app.dispatch(Intent::ShowMore).await;
    assert_eq!(flat_subjects(&app.mailbox_list()), vec!["unread"]);

    app.dispatch(Intent::SetListFilter(None)).await;
    app.dispatch(Intent::SetListFilter(Some(ListFilter::Unread)))
        .await;
    let snapshot = app.mailbox_list();
    assert_eq!(
        flat_subjects(&snapshot),
        Vec::<String>::new(),
        "read, and the filter set again"
    );
}

#[tokio::test]
async fn a_sorted_list_takes_no_live_splice_and_search_offers_no_menu() {
    let app = opened(Vec::new()).await;
    app.dispatch(Intent::SetListSort(ListSort::starting(
        ListSortKey::Subject,
    )))
    .await;
    let account = AccountId::try_from("acct-1").unwrap();

    assert!(!app.apply_live_mail_delta(&account, &[from("fresh", "a", "Zed", 700)], &[], 0));

    app.dispatch(Intent::Search(Some("busy1".to_owned()))).await;
    assert_eq!(app.mailbox_list().list_menu, None);
}

#[tokio::test]
async fn under_a_filter_a_conversation_is_placed_by_what_the_filter_kept() {
    let thread = |message: Message, id: &str| Message {
        thread: Some(engine_core::mail::ThreadRef::provider_assigned(
            engine_core::ids::ThreadId::try_from(id).unwrap(),
        )),
        ..message
    };
    let messages = vec![
        thread(from("old-unread", "a", "Ann", 0), "t"),
        thread(seen(from("new-read", "a", "Ann", 500)), "t"),
        thread(from("mid-unread", "a", "Bo", 100), "u"),
    ];
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![account("acct-1", FakeProvider::with(messages))],
        &surfaces,
    );
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::SetViewMode(ViewMode::Threaded)).await;
    app.dispatch(open_folder("acct-1", "a")).await;

    app.dispatch(Intent::SetListFilter(Some(ListFilter::Unread)))
        .await;

    // A conversation of one message is a plain row.
    let rows: Vec<String> = app
        .mailbox_list()
        .rows
        .iter()
        .map(|row| match row {
            SnapshotRow::Thread(thread) => thread.thread_id.clone(),
            SnapshotRow::Flat(row) => row.subject.clone(),
        })
        .collect();
    assert_eq!(
        rows,
        vec!["mid-unread", "t"],
        "the read reply does not lift `t`"
    );
}

#[tokio::test]
async fn a_search_forgets_the_filter_of_the_list_it_was_opened_from() {
    let app = opened(Vec::new()).await;
    app.dispatch(Intent::SetListFilter(Some(ListFilter::Unread)))
        .await;

    app.dispatch(Intent::Search(Some("busy1".to_owned()))).await;
    app.dispatch(Intent::Search(None)).await;

    assert_eq!(app.mailbox_list().list_view.filter, None);
}
