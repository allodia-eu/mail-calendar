//! Archiving a selection in a list the feed draws: which messages go, and what each came to.

use std::{collections::BTreeMap, sync::atomic::Ordering};

use engine_core::mail::{Keyword, Message, SystemKeyword};
use engine_provider::MailEdit;

use super::*;
use crate::{
    BulkAction, Intent, MessageRef, ThreadRef,
    list_feed::host_fake::{Host, at, drawn, key},
    tests_fakes::{
        EditAnswer, FakeProvider, account, message, msg, open_folder, thread_ref, threaded,
    },
};

const ACCOUNT: &str = "acct-1";

fn acct() -> AccountId {
    AccountId::try_from(ACCOUNT).unwrap()
}

fn draft(id: &str, thread: &str) -> Message {
    let mut draft = threaded(id, "a", "Draft", thread);
    draft.keywords.insert(Keyword::system(SystemKeyword::Draft));
    draft
}

/// The conversation `big` of 201 messages: 190 received, 8 sent, 3 drafts in the Inbox. Beside it
/// `t1` (two received, one sent) and a message by itself.
fn mail() -> Vec<Message> {
    let received = (0..190).map(|n| threaded(&format!("r{n}"), "a", "Big", "big"));
    let sent = (0..8).map(|n| threaded(&format!("s{n}"), "sent", "Re: Big", "big"));
    let drafts = (0..3).map(|n| draft(&format!("d{n}"), "big"));
    let big = received.chain(sent).chain(drafts).enumerate();
    let mut mail: Vec<Message> = big.map(|(n, message)| at(message, 100 + n)).collect();
    assert_eq!(mail.len(), 201);
    mail.extend([
        at(threaded("m1", "a", "One", "t1"), 1),
        at(threaded("m2", "a", "Re: One", "t1"), 2),
        at(threaded("x1", "sent", "Re: One", "t1"), 3),
        at(message("m3", "a", "Alone"), 4),
    ]);
    mail
}

/// The targets of `edits`, each moved out of the folder it was in to Archive.
fn archived(edits: &[MailEdit]) -> BTreeMap<String, Option<String>> {
    let target = |edit: &MailEdit| match edit {
        MailEdit::MoveTo {
            target,
            destination,
            source,
        } => {
            assert_eq!(destination.as_str(), "archive");
            let source = source.as_ref().map(|id| id.as_str().to_owned());
            (target.as_str().to_owned(), source)
        }
        other => panic!("not a move: {other:?}"),
    };
    let targets: BTreeMap<_, _> = edits.iter().map(target).collect();
    assert_eq!(targets.len(), edits.len(), "no message is moved twice");
    targets
}

fn select(rows: Vec<RowRef>) -> Intent {
    let action = BulkAction::Archive;
    Intent::ActOnSelection { rows, action }
}

fn conversation(id: &str) -> RowRef {
    RowRef::Thread(thread_ref(ACCOUNT, id))
}

fn single(key: &str) -> RowRef {
    RowRef::Message(msg(ACCOUNT, key))
}

#[tokio::test(start_paused = true)]
async fn a_long_conversation_goes_whole_but_for_its_sent_copies_and_drafts() {
    let provider = FakeProvider::with_sent_and_archive(mail());
    let (edits, syncs) = (provider.edits(), provider.syncs());
    let app = drawn(vec![account(ACCOUNT, provider)]);
    app.dispatch(Intent::RefreshMail).await;
    let mut host = Host::default();
    host.follow(&app).await;
    assert_eq!(host.names(), ["big(201)", "m3", "t1(3)"]);

    // One sent copy is selected by itself as well, and so is a message its conversation holds.
    let before = syncs.load(Ordering::SeqCst);
    let rows = vec![
        conversation("big"),
        single("s3"),
        single("r7"),
        single("m3"),
    ];
    app.dispatch(select(rows)).await;

    let mut expected: BTreeMap<String, Option<String>> = (0..190)
        .map(|n| (format!("r{n}"), Some("a".to_owned())))
        .collect();
    expected.insert("m3".to_owned(), Some("a".to_owned()));
    expected.insert("s3".to_owned(), Some("sent".to_owned()));
    assert_eq!(archived(&edits.lock().unwrap()), expected);
    assert_eq!(syncs.load(Ordering::SeqCst), before + 1, "one sync for all");
}

#[tokio::test(start_paused = true)]
async fn the_rows_leave_together_before_the_server_answers() {
    let provider = FakeProvider::with_sent_and_archive(mail());
    let down = provider.failure_switch();
    let app = drawn(vec![account(ACCOUNT, provider)]);
    app.dispatch(Intent::RefreshMail).await;
    down.store(true, Ordering::SeqCst);
    let mut host = Host::default();
    host.follow(&app).await;

    app.dispatch(select(vec![conversation("t1"), single("m3")]))
        .await;
    host.follow(&app).await;
    assert_eq!(host.names(), ["big(201)"]);
    app.dispatch(select(vec![conversation("big")])).await;
    host.follow(&app).await;
    // The drafts are in the Inbox and stay there, with what was sent beside them.
    assert_eq!(host.names(), ["big(11)"]);
}

#[tokio::test(start_paused = true)]
async fn a_refusal_and_a_lost_answer_in_one_batch_each_end_as_what_they_are() {
    let provider = FakeProvider::with_sent_and_archive(mail());
    let (edits, answers) = (provider.edits(), provider.answers_to());
    let late = provider.late_delivery();
    let app = drawn(vec![account(ACCOUNT, provider)]);
    app.dispatch(Intent::RefreshMail).await;
    let mut host = Host::default();
    host.follow(&app).await;
    answers.lock().unwrap().extend([
        (key("r5"), EditAnswer::Refused),
        (key("r150"), EditAnswer::Lost),
    ]);

    // The server's own state once it made what it accepted: `r150` was made too, unsaid.
    let landed = (0..190).filter(|n| *n != 5).map(|n| {
        let moved = threaded(&format!("r{n}"), "archive", "Big", "big");
        at(moved, 100 + n)
    });
    late.lock().unwrap().extend(landed);
    let ends = app.archive_from_feed(&acct(), &[conversation("big")]).await;

    let of = |end| -> Vec<&str> {
        let ended = ends.iter().filter(|(_, ended)| *ended == end);
        ended.map(|(key, _)| key.as_str()).collect()
    };
    assert_eq!(ends.len(), 190);
    assert_eq!(of(WriteEnd::Refused), ["r5"]);
    assert_eq!(of(WriteEnd::Unconfirmed), ["r150"]);
    assert_eq!(of(WriteEnd::Made).len(), 188);
    assert_eq!(archived(&edits.lock().unwrap()).len(), 188);

    // The refused one is in the Inbox again and brings its conversation with it; the lost one
    // was made, and nothing was sent twice.
    host.follow(&app).await;
    assert_eq!(host.names(), ["big(201)", "m3", "t1(3)"]);
    app.dispatch(open_folder(ACCOUNT, "archive")).await;
    host.follow(&app).await;
    assert_eq!(host.names(), ["big(201)"]);
    let (account, keys) = (acct(), [key("r5"), key("r150")]);
    let filed = app.engine.mail_by_keys(&account, &keys).await.unwrap();
    let filed: BTreeMap<_, _> = (filed.iter())
        .map(|row| {
            let folder = row.mailboxes[0].as_str().to_owned();
            (row.mail.key.as_str().to_owned(), folder)
        })
        .collect();
    assert_eq!((&*filed["r5"], &*filed["r150"]), ("a", "archive"));
    assert_eq!(archived(&edits.lock().unwrap()).len(), 188);
}

/// Between the click and the write the store moves on: a message went to Archive from another
/// device, one is gone, and a new answer came in.
#[tokio::test(start_paused = true)]
async fn what_moved_since_the_selection_is_left_alone_and_what_arrives_after_it_stays() {
    let provider = FakeProvider::with_sent_and_archive(mail());
    let (edits, late) = (provider.edits(), provider.late_delivery());
    let deleted = provider.late_deletions();
    let app = drawn(vec![account(ACCOUNT, provider)]);
    app.dispatch(Intent::RefreshMail).await;
    let rows = vec![conversation("t1"), single("m3"), single("r0")];

    let elsewhere = at(threaded("m1", "archive", "One", "t1"), 1);
    late.lock().unwrap().push(elsewhere);
    deleted.lock().unwrap().push(key("m3"));
    app.dispatch(Intent::RefreshMail).await;
    let answer = at(threaded("m9", "a", "Re: One", "t1"), 300);
    late.lock().unwrap().push(answer);
    app.dispatch(select(rows)).await;

    let targets = archived(&edits.lock().unwrap());
    assert_eq!(targets.into_keys().collect::<Vec<_>>(), ["m2", "r0"]);
    let mut host = Host::default();
    host.follow(&app).await;
    assert!(
        host.names()[0].starts_with("t1("),
        "the new answer: {:?}",
        host.names()
    );
}

/// Only the messages the store holds can be named: the older ones of a conversation it holds in
/// part are not moved, and are in the Inbox when they arrive.
#[tokio::test(start_paused = true)]
async fn a_conversation_held_in_part_moves_the_part_that_is_held() {
    let held = vec![
        at(threaded("m2", "a", "Re: One", "t1"), 2),
        at(threaded("m3", "a", "Re: One", "t1"), 3),
    ];
    let provider = FakeProvider::with_sent_and_archive(held);
    let (edits, late) = (provider.edits(), provider.late_delivery());
    let app = drawn(vec![account(ACCOUNT, provider)]);
    app.dispatch(Intent::RefreshMail).await;
    let ends = app.archive_from_feed(&acct(), &[conversation("t1")]).await;
    assert_eq!(ends.len(), 2);

    late.lock().unwrap().extend([
        at(threaded("m1", "a", "One", "t1"), 1),
        at(threaded("m2", "archive", "Re: One", "t1"), 2),
        at(threaded("m3", "archive", "Re: One", "t1"), 3),
    ]);
    app.dispatch(Intent::RefreshMail).await;
    let mut host = Host::default();
    host.follow(&app).await;
    assert_eq!(host.names(), ["t1(3)"]);
    let targets = archived(&edits.lock().unwrap());
    assert_eq!(targets.into_keys().collect::<Vec<_>>(), ["m2", "m3"]);
}

/// A selection across two accounts is each account's own, also where they share a key.
#[tokio::test(start_paused = true)]
async fn two_accounts_each_move_their_own() {
    let first = FakeProvider::with_sent_and_archive(mail());
    let second = FakeProvider::with_sent_and_archive(mail());
    let (one, two) = (first.edits(), second.edits());
    let app = drawn(vec![account(ACCOUNT, first), account("acct-2", second)]);
    app.dispatch(Intent::RefreshMail).await;
    let other = MessageRef::from_parts("acct-2", "m3".to_owned()).unwrap();
    let thread: ThreadRef = thread_ref(ACCOUNT, "t1");
    app.dispatch(select(vec![RowRef::Thread(thread), RowRef::Message(other)]))
        .await;
    let targets = |edits: &[MailEdit]| archived(edits).into_keys().collect::<Vec<_>>();
    assert_eq!(targets(&one.lock().unwrap()), ["m1", "m2"]);
    assert_eq!(targets(&two.lock().unwrap()), ["m3"]);
}
