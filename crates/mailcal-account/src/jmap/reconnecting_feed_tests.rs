//! A JMAP account's mail through its feed: that the sync reads it there at all, and what becomes
//! of a pass whose connection dies before its first item and after it.

use engine_api::{Engine, IgnoreCommits, MailSyncReport, StreamTuning};
use engine_core::{
    ids::{AccountId, MessageId},
    mail::SystemKeyword,
    sync::{MailboxWindows, SyncWindow},
    time::CalendarDate,
};
use engine_provider::{
    FeedGuarantee, FeedItem, FeedTuning, MailEdit, PassFailure, PassOutcome, Provider,
    RAW_STATE_FEED,
};

use crate::{jmap::fake_mail::FakeMail, load_jmap_str};

type Providers = Vec<Box<dyn Provider>>;

fn account() -> AccountId {
    AccountId::try_from("you@example.net").unwrap()
}

/// The providers the app syncs the account's mail through.
async fn connected(server: &FakeMail) -> Providers {
    let config = load_jmap_str(&format!(
        "[jmap]\nemail = \"you@example.net\"\nbase_url = \"{}\"\npassword = \"hunter2\"\n",
        server.url()
    ))
    .unwrap();
    crate::connect_jmap_mail_providers(&config, None, None)
        .await
        .unwrap()
}

/// One pass, two messages or changes a request and one message a commit.
async fn sync(engine: &Engine, providers: &Providers) -> MailSyncReport {
    let tuning = StreamTuning::new(2, 1);
    engine
        .sync_mail(providers, &account(), tuning, &IgnoreCommits)
        .await
}

fn ended(report: &MailSyncReport) {
    assert!(report.is_ok(), "{:?}", report.first_error());
}

/// The messages stored, each with whether it shows flagged.
async fn held(engine: &Engine) -> Vec<(String, bool)> {
    let messages = engine.messages(&account()).await.unwrap();
    let mut held: Vec<_> = messages
        .iter()
        .map(|message| {
            let shown = message.has_system_keyword(SystemKeyword::Flagged);
            (message.id.as_str().to_owned(), shown)
        })
        .collect();
    held.sort();
    held
}

fn unflagged(ids: &[&str]) -> Vec<(String, bool)> {
    ids.iter().map(|id| ((*id).to_owned(), false)).collect()
}

/// The state each `Email/changes` asked from.
fn walked_from(server: &FakeMail) -> Vec<String> {
    let calls = server.calls("Email/changes");
    calls
        .iter()
        .map(|args| args["sinceState"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn a_connection_dead_before_the_first_item_is_redialled_and_the_pass_completes() {
    let server = FakeMail::holding(&["m1", "m2", "m3"]);
    let providers = connected(&server).await;
    let engine = Engine::open_in_memory().unwrap();

    server.hang_up_after(0, |_| {});
    ended(&sync(&engine, &providers).await);
    assert_eq!(held(&engine).await, unflagged(&["m1", "m2", "m3"]));
    assert_eq!(server.connects(), 2);

    server.change(|mail| mail.destroy("m2"));
    server.hang_up_after(0, |_| {});
    ended(&sync(&engine, &providers).await);
    assert_eq!(held(&engine).await, unflagged(&["m1", "m3"]));
    assert_eq!(server.connects(), 3);
}

/// Were the feed not forwarded, the pass would be redialled and made again from the cursor it
/// began with: nothing else tells that the mail is not read through it.
#[tokio::test]
async fn a_delta_that_dies_partway_fails_and_the_next_pass_goes_on_from_its_last_page() {
    let server = FakeMail::holding(&["m1", "m2"]);
    let providers = connected(&server).await;
    let engine = Engine::open_in_memory().unwrap();
    ended(&sync(&engine, &providers).await);

    server.change(|mail| {
        for id in ["m3", "m4", "m5"] {
            mail.arrive(id);
        }
    });
    server.hang_up_after(1, |mail| mail.destroy("m1"));
    let died = sync(&engine, &providers).await;
    assert!(!died.is_ok());
    assert_eq!(server.connects(), 1, "not made again");
    assert_eq!(held(&engine).await, unflagged(&["m1", "m2", "m3", "m4"]));

    ended(&sync(&engine, &providers).await);
    assert_eq!(server.connects(), 2, "the dead provider was dropped");
    assert_eq!(held(&engine).await, unflagged(&["m2", "m3", "m4", "m5"]));
    assert_eq!(
        walked_from(&server),
        ["2", "4", "4"],
        "from the page before the one that was lost"
    );
}

/// A listing cannot be resumed, so the next pass lists anew, and what was destroyed since the
/// listing that died is not in it.
#[tokio::test]
async fn a_message_destroyed_after_a_listing_died_is_removed_by_the_next_pass() {
    let server = FakeMail::holding(&["m1", "m2", "m3"]);
    let providers = connected(&server).await;
    let engine = Engine::open_in_memory().unwrap();

    server.hang_up_after(1, |mail| mail.destroy("m1"));
    assert!(!sync(&engine, &providers).await.is_ok());
    assert_eq!(server.connects(), 1, "not made again");
    assert_eq!(held(&engine).await, unflagged(&["m1", "m2"]));

    ended(&sync(&engine, &providers).await);
    assert_eq!(held(&engine).await, unflagged(&["m2", "m3"]));
}

/// The server never made the change whose answer was lost. The pass that died cannot say so,
/// and the one that ends does.
#[tokio::test]
async fn a_change_whose_answer_was_lost_is_settled_by_a_pass_that_ends_alone() {
    let server = FakeMail::holding(&["m1", "m2"]);
    let providers = connected(&server).await;
    let engine = Engine::open_in_memory().unwrap();
    ended(&sync(&engine, &providers).await);

    server.hang_up_after(0, |_| {});
    let target = MessageId::try_from("m2").unwrap();
    let flag = MailEdit::set_flagged(target.key().clone(), true);
    let [provider] = providers.as_slice() else {
        panic!("one mail provider");
    };
    let sent = engine.edit_mail(provider, &account(), "flag", &flag).await;
    assert!(sent.unwrap_err().may_have_applied());
    let flagged = |more: &[&str]| {
        let shown = vec![("m1".to_owned(), false), ("m2".to_owned(), true)];
        [shown, unflagged(more)].concat()
    };
    assert_eq!(held(&engine).await, flagged(&[]));

    server.change(|mail| {
        for id in ["m3", "m4", "m5"] {
            mail.arrive(id);
        }
    });
    server.hang_up_after(1, |_| {});
    assert!(!sync(&engine, &providers).await.is_ok());
    assert_eq!(held(&engine).await, flagged(&["m3", "m4"]));

    ended(&sync(&engine, &providers).await);
    let all = unflagged(&["m1", "m2", "m3", "m4", "m5"]);
    assert_eq!(held(&engine).await, all);
}

/// The window reaches the server on both attempts, and the end names it as it was asked, which is
/// what lets a reader remove the mail within it that was not listed.
#[tokio::test]
async fn the_window_asked_and_the_guarantee_are_the_engines_own() {
    let server = FakeMail::holding(&["m1"]);
    let providers = connected(&server).await;
    let [provider] = providers.as_slice() else {
        panic!("one mail provider");
    };
    let feed = provider.mail_feed(&account()).expect("a feed");
    assert_eq!(feed.guarantee(), FeedGuarantee::EndsExplicitly);
    let scopes = feed.scopes();
    let [scope] = scopes.as_slice() else {
        panic!("one scope: {scopes:?}");
    };
    assert_eq!(scope.scope(), &provider.email_scope(&account()));
    assert_eq!(scope.version(), RAW_STATE_FEED);

    let since = SyncWindow::since(CalendarDate::new(2026, 1, 1).unwrap());
    let asked = MailboxWindows::new(since);
    server.hang_up_after(0, |_| {});
    let mut pass = feed.pass(scope, None, asked.clone(), FeedTuning::default());
    let ended = loop {
        if let FeedItem::End(outcome) = pass.next().await.unwrap() {
            break outcome;
        }
    };
    let PassOutcome::Complete { window, .. } = ended else {
        panic!("{ended:?}");
    };
    assert_eq!(window, asked);
    let queries = server.calls("Email/query");
    assert!(queries.len() >= 2, "{queries:?}");
    for query in queries {
        assert!(
            query["filter"].to_string().contains("2026-01-01"),
            "{query}"
        );
    }
}

#[tokio::test]
async fn a_second_dead_connection_ends_the_pass() {
    let server = FakeMail::holding(&["m1"]);
    let providers = connected(&server).await;
    let feed = providers[0].mail_feed(&account()).expect("a feed");
    let scope = feed.scopes().remove(0);
    server.hang_up_after(0, |_| {});
    server.hang_up_after(0, |_| {});

    let full = MailboxWindows::new(SyncWindow::full());
    let mut pass = feed.pass(&scope, None, full, FeedTuning::default());
    let failed = pass.next().await;

    assert!(matches!(failed, Err(PassFailure::Failed(_))), "{failed:?}");
    assert_eq!(server.connects(), 2, "redialled once");
}
