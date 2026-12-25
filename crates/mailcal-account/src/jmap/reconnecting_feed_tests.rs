//! A JMAP account's mail through its feed: that the sync reads it there at all, and what becomes
//! of a listing and of a delta whose connection dies partway.

use engine_api::{Engine, IgnoreCommits, MailSyncReport, StreamTuning};
use engine_core::{
    ids::{AccountId, MessageId, ProviderKey},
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

/// The pass hands on `m3`, which is then destroyed. Made again from where it began, it would not
/// hear of `m3`, created and destroyed since; from the page that named it, it does. This is also
/// what fails when the wrapper does not forward the feed, for the plain stream is made again so.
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
    server.hang_up_after(1, |mail| mail.destroy("m3"));
    let died = sync(&engine, &providers).await;
    assert!(!died.is_ok());
    assert_eq!(server.connects(), 1, "not made again");
    assert_eq!(held(&engine).await, unflagged(&["m1", "m2", "m3", "m4"]));

    ended(&sync(&engine, &providers).await);
    assert_eq!(server.connects(), 2, "the dead provider was dropped");
    assert_eq!(held(&engine).await, unflagged(&["m1", "m2", "m4", "m5"]));
    assert_eq!(
        walked_from(&server),
        ["2", "4", "4"],
        "from the page before the one that was lost"
    );
}

/// A listing has no checkpoint, so one that failed would be read from the top by the next pass:
/// it is made again at once. What only the first attempt saw is not in the mailbox any more.
#[tokio::test]
async fn a_listing_that_dies_partway_is_made_again_and_keeps_nothing_destroyed_meanwhile() {
    let server = FakeMail::holding(&["m1", "m2", "m3"]);
    let providers = connected(&server).await;
    let engine = Engine::open_in_memory().unwrap();

    server.hang_up_after(1, |mail| mail.destroy("m1"));
    ended(&sync(&engine, &providers).await);
    assert_eq!(server.connects(), 2);
    assert_eq!(held(&engine).await, unflagged(&["m2", "m3"]));

    ended(&sync(&engine, &providers).await);
    assert_eq!(held(&engine).await, unflagged(&["m2", "m3"]));
}

/// Neither attempt's keys are complete, so the pass removes nothing; the next one lists from the
/// top and does.
#[tokio::test]
async fn a_listing_that_dies_twice_concludes_nothing_and_the_next_one_does() {
    let server = FakeMail::holding(&["m1", "m2", "m3", "m4", "m5"]);
    let providers = connected(&server).await;
    let engine = Engine::open_in_memory().unwrap();

    server.hang_up_after(1, |mail| mail.destroy("m1"));
    server.hang_up_after(1, |mail| mail.destroy("m2"));
    assert!(!sync(&engine, &providers).await.is_ok());
    assert_eq!(server.connects(), 2, "redialled once");
    assert_eq!(held(&engine).await, unflagged(&["m1", "m2", "m3"]));

    ended(&sync(&engine, &providers).await);
    assert_eq!(held(&engine).await, unflagged(&["m3", "m4", "m5"]));
}

/// The server cannot say what changed, so the first attempt lists; by the second it could say
/// again. A delta would leave out `m0`, which came and went since the last pass ended, and which
/// the first attempt handed on.
#[tokio::test]
async fn a_listing_made_again_is_a_listing_though_the_server_could_answer_a_delta() {
    let server = FakeMail::holding(&["m1", "m2", "m3"]);
    let providers = connected(&server).await;
    let engine = Engine::open_in_memory().unwrap();
    ended(&sync(&engine, &providers).await);

    server.change(|mail| {
        mail.arrive("m0");
        mail.forget_once();
    });
    server.hang_up_after(2, |mail| mail.destroy("m0"));
    let first = sync(&engine, &providers).await;
    let second = sync(&engine, &providers).await;

    assert_eq!(held(&engine).await, unflagged(&["m1", "m2", "m3"]));
    ended(&first);
    ended(&second);
    assert_eq!(server.connects(), 2);
}

/// Another request met the dead connection first and the provider was connected again: the pass
/// still reading on the old one goes over to that provider, and does not drop it.
#[tokio::test]
async fn a_listing_whose_provider_was_replaced_meanwhile_goes_on_with_the_new_one() {
    let server = FakeMail::holding(&["m1", "m2", "m3"]);
    let providers = connected(&server).await;
    let feed = providers[0].mail_feed(&account()).expect("a feed");
    let scope = feed.scopes().remove(0);
    let tuning = FeedTuning {
        fetch_batch: 2,
        chunk_size: 0,
    };
    let full = || MailboxWindows::new(SyncWindow::full());

    let mut slow = feed.pass(&scope, None, full(), tuning);
    let first = slow.next().await.unwrap();
    assert!(matches!(first, FeedItem::Changes(..)), "{first:?}");

    server.hang_up_after(0, |_| {});
    let mut other = feed.pass(&scope, None, full(), tuning);
    other.next().await.unwrap();
    assert_eq!(server.connects(), 2);

    server.hang_up_after(0, |_| {});
    let mut present = Vec::new();
    loop {
        match slow.next().await.unwrap() {
            FeedItem::Changes(_, changes) => present.extend(changes.present),
            FeedItem::End(outcome) => {
                assert!(matches!(outcome, PassOutcome::Complete { .. }));
                break;
            }
            FeedItem::Checkpoint(at) => panic!("a listing has no checkpoint: {at:?}"),
        }
    }
    let named: Vec<_> = present.iter().map(ProviderKey::as_str).collect();
    assert_eq!(named, ["m1", "m2", "m3"], "each once");
    assert_eq!(server.connects(), 2, "the new provider was kept");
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
