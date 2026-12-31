//! The feed beside the list on screen: the same rows, and no part in what is drawn.

use std::sync::atomic::Ordering;

use engine_api::Engine;
use engine_core::mail::Message;
use mailcal_viewmodel::ViewMode;

use super::{
    ListFeedMode, Seen,
    check::Compared,
    host_fake::{at, feeding, key},
};
use crate::{
    App, Intent, PAGE,
    tests_fakes::{FakeProvider, account, message, msg, open_folder, threaded},
};

const ACCOUNT: &str = "acct-1";

/// Two hundred and fifty messages: conversations of one to four, some answered from Sent, some
/// rows of one date, and one conversation of sixty.
fn mail() -> Vec<Message> {
    let mut mail = Vec::new();
    for n in 0..190 {
        let (id, thread) = (format!("m{n}"), format!("t{}", n / 4 * 4 + n % 4 % 3));
        // Every seventh shares its minute with the next.
        let minute = 100 + n - usize::from(n % 7 == 0);
        mail.push(at(threaded(&id, "a", "Subject", &thread), minute));
        if n % 9 == 0 {
            let answer = threaded(&format!("s{n}"), "sent", "Re: Subject", &thread);
            mail.push(at(answer, 100 + n + 3));
        }
    }
    mail.extend((0..60).map(|n| {
        at(
            threaded(&format!("long{n}"), "a", "Long", "long"),
            200 + n / 2,
        )
    }));
    mail.push(at(message("alone", "a", "Alone"), 250));
    mail
}

fn shadowed(provider: FakeProvider, other: Option<FakeProvider>) -> App<FakeProvider> {
    let mut accounts = vec![account(ACCOUNT, provider)];
    accounts.extend(other.map(|other| account("acct-2", other)));
    let engine = Engine::open_in_memory().unwrap();
    feeding(engine, accounts, ListFeedMode::Shadow)
}

fn all_fetched(app: &App<FakeProvider>) -> bool {
    let list = app.mailbox_list();
    list.rows.len() >= list.total && list.total_is_exact
}

#[tokio::test(start_paused = true)]
async fn both_lists_are_the_same_through_a_session() {
    let provider = FakeProvider::with_sent_and_archive(mail());
    let (late, deleted) = (provider.late_delivery(), provider.late_deletions());
    let app = shadowed(provider, Some(FakeProvider::with_sent_and_archive(mail())));
    for mode in [ViewMode::Threaded, ViewMode::Flat] {
        app.dispatch(Intent::SetViewMode(mode)).await;
        app.dispatch(Intent::RefreshMail).await;
        for folder in ["a", "sent", "archive"] {
            app.dispatch(open_folder(ACCOUNT, folder)).await;
        }
        app.dispatch(Intent::SelectAccount(None)).await;
        while !all_fetched(&app) {
            app.dispatch(Intent::ShowMore).await;
        }
        assert!(app.mailbox_list().rows.len() > PAGE);
        app.dispatch(Intent::SetFlagged {
            message: msg(ACCOUNT, "m150"),
            flagged: mode == ViewMode::Threaded,
        })
        .await;
        late.lock().unwrap().extend([
            at(threaded("late", "a", "Re: Subject", "t0"), 700),
            at(message("fresh", "a", "Fresh"), 710),
        ]);
        deleted.lock().unwrap().push(key("long59"));
        app.dispatch(Intent::RefreshMail).await;
    }

    let checked = app.checked();
    println!("{checked:?}");
    assert_eq!((checked.rows.differ, checked.rows.removal), (0, 0));
    assert!(checked.rows.agree > 2000, "{checked:?}");
    assert!(checked.rows.tied > 0, "equal dates were among them");
}

/// The comparison is left to the task that counts folders, so the work a rebuild is part of, sends
/// included, goes on without it.
#[tokio::test(start_paused = true)]
async fn a_rebuild_does_not_wait_for_the_comparison() {
    let provider = FakeProvider::with_sent_and_archive(mail());
    let edits = provider.edits();
    let app = shadowed(provider, None);
    app.set_list_count_runner(|| {});
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::Archive {
        message: msg(ACCOUNT, "alone"),
    })
    .await;
    assert!(!edits.lock().unwrap().is_empty(), "sent");
    assert_eq!(app.checked().lists, 0);
    assert!(app.list_feed.out().current().is_none(), "and nothing read");

    app.run_list_counts().await;
    let checked = app.checked();
    assert_eq!((checked.lists, checked.rows.differ), (1, 0), "{checked:?}");
}

/// The list on screen hides a removal the moment it is asked for and forgets it at a restart; the
/// feed follows the queue. Both are counted as what they are.
#[tokio::test]
async fn a_removal_the_list_on_screen_forgot_is_explained_and_not_a_fault() {
    // By itself, and the newest of a conversation, which then stands lower.
    for gone in ["alone", "m188"] {
        Box::pin(forgotten(gone)).await;
    }
}

async fn forgotten(gone: &str) {
    let dir = tempfile::tempdir().unwrap();
    let open = |provider: FakeProvider| {
        let engine = Engine::open(dir.path().join("mail.sqlite")).unwrap();
        feeding(
            engine,
            vec![account(ACCOUNT, provider)],
            ListFeedMode::Shadow,
        )
    };
    let provider = FakeProvider::with_sent_and_archive(mail());
    let down = provider.failure_switch();
    let app = open(provider);
    app.dispatch(Intent::RefreshMail).await;
    down.store(true, Ordering::SeqCst);
    app.dispatch(Intent::Archive {
        message: msg(ACCOUNT, gone),
    })
    .await;
    assert_eq!(app.checked().rows.differ, 0);
    drop(app);

    let provider = FakeProvider::with_sent_and_archive(Vec::new());
    provider.failure_switch().store(true, Ordering::SeqCst);
    let app = open(provider);
    app.prime_snapshot().await;
    let rows = app.checked().rows;
    assert_eq!((rows.differ, rows.removal), (0, 1), "{gone}: {rows:?}");
}

#[tokio::test(start_paused = true)]
async fn what_it_does_not_feed_is_not_compared_and_nobody_draws_from_it() {
    let app = shadowed(FakeProvider::with_sent_and_archive(mail()), None);
    app.dispatch(Intent::RefreshMail).await;
    let before = app.checked();
    assert!(before.lists > 0);

    app.dispatch(Intent::Search(Some("Alone".to_owned()))).await;
    app.dispatch(Intent::Search(None)).await;
    let account = Some(ACCOUNT.to_owned());
    app.dispatch(Intent::SelectAccount(account)).await;
    let after = app.checked();
    assert_eq!(
        after.lists,
        before.lists + 1,
        "only the list the search left"
    );
    assert_eq!(app.list_feed_next(Seen::default()).await, None);
    assert_eq!(after.rows.differ, Compared::default().differ);
}

/// The diagnostic log carries counts, and nothing of the mail or of whose it is.
#[tokio::test(start_paused = true)]
async fn the_log_counts_rows_and_names_nothing() {
    crate::tests_log_capture::install();
    let app = shadowed(FakeProvider::with_sent_and_archive(mail()), None);
    app.dispatch(Intent::RefreshMail).await;
    let lines = crate::tests_log_capture::lines_from(&["mailcal_app::list_feed::check"]);
    assert!(lines.iter().any(|line| line.contains("row(s) agree")));
    for private in ["Subject", "Alone", ACCOUNT, "m150", "local"] {
        assert!(!lines.iter().any(|line| line.contains(private)));
    }
}
