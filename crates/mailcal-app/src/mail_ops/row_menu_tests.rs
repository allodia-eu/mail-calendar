//! Tests for what an action on a conversation row reaches (`docs/row-actions.md`): the batch
//! write the selection bar and a conversation's menu both dispatch, and the menu
//! [`App::row_menu`](crate::App::row_menu) answers from the published snapshot.
//!
//! Every conversation here is account `acct-1`'s, whose owner is `me@acct-1.local`: a message
//! from that address is the owner's own, and one carrying the draft keyword is a draft.

use std::sync::{Arc, Mutex};

use engine_core::{
    mail::{Keyword, Message, SystemKeyword},
    membership::Memberships,
};
use engine_provider::MailEdit;
use fakes::{FakeProvider, account, app, msg, thread_ref, threaded};
use mailcal_rules::{MessageKind, RowAction, RowMenu, SearchScope};
use mailcal_viewmodel::ViewMode;

use crate::{App, BulkAction, Intent, MessageRef, RowRef, tests_fakes as fakes};

/// One message on thread `t`, in `mailbox`, at minute `minute`, of `kind`; `marks` holds `u`
/// for unread and `f` for flagged, and anything without `u` is read.
fn mail(key: &str, mailbox: &str, minute: u8, kind: MessageKind, marks: &str) -> Message {
    let mut message = threaded(key, mailbox, "Test thread", "t");
    message.received_at = Some(format!("2026-10-30T09:{minute:02}:00Z").parse().unwrap());
    let from = match kind {
        MessageKind::Received => "bob@example.test",
        MessageKind::Sent | MessageKind::Draft => "me@acct-1.local",
    };
    message.envelope.from = vec![engine_api::EmailAddress::new(from)];
    let mut mark = |keyword| {
        message.keywords.insert(Keyword::system(keyword));
    };
    if !marks.contains('u') {
        mark(SystemKeyword::Seen);
    }
    if marks.contains('f') {
        mark(SystemKeyword::Flagged);
    }
    if kind == MessageKind::Draft {
        mark(SystemKeyword::Draft);
    }
    message
}

/// The app over one account holding `messages`, synced and showing conversations.
async fn conversation_app(
    messages: Vec<Message>,
) -> (App<FakeProvider>, Arc<Mutex<Vec<MailEdit>>>) {
    let provider = FakeProvider::with_sent_and_archive(messages);
    let edits = provider.edits();
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(vec![account("acct-1", provider)], &surfaces);
    // Boxed, so the futures of the tests awaiting this one stay within the lint's size.
    Box::pin(app.dispatch(Intent::RefreshMail)).await;
    Box::pin(app.dispatch(Intent::SetViewMode(ViewMode::Threaded))).await;
    (app, edits)
}

fn conversation() -> Vec<RowRef> {
    vec![RowRef::Thread(thread_ref("acct-1", "t"))]
}

/// The keys the keyword edits touched, sorted.
fn edited(edits: &[MailEdit]) -> Vec<String> {
    let mut keys: Vec<String> = edits
        .iter()
        .map(|edit| match edit {
            MailEdit::SetKeywords { target, .. } => target.as_str().to_owned(),
            other => panic!("expected only keyword edits, got {other:?}"),
        })
        .collect();
    keys.sort();
    keys
}

#[tokio::test]
async fn marking_a_conversation_read_reaches_only_what_was_received() {
    let (app, edits) = conversation_app(vec![
        mail("r1", "a", 0, MessageKind::Received, "u"),
        mail("s1", "sent", 10, MessageKind::Sent, "u"),
        mail("r2", "a", 20, MessageKind::Received, ""),
    ])
    .await;

    app.dispatch(Intent::ActOnSelection {
        rows: conversation(),
        action: BulkAction::MarkRead,
    })
    .await;

    assert_eq!(edited(&edits.lock().unwrap()), ["r1", "r2"]);
}

#[tokio::test]
async fn flagging_a_conversation_flags_its_newest_received_message() {
    let (app, edits) = conversation_app(vec![
        mail("r1", "a", 0, MessageKind::Received, ""),
        mail("r2", "a", 20, MessageKind::Received, ""),
        mail("s1", "sent", 30, MessageKind::Sent, ""),
    ])
    .await;

    app.dispatch(Intent::ActOnSelection {
        rows: conversation(),
        action: BulkAction::Flag,
    })
    .await;

    assert_eq!(edited(&edits.lock().unwrap()), ["r2"]);
}

#[tokio::test]
async fn unflagging_a_conversation_clears_every_flag_on_it() {
    let (app, edits) = conversation_app(vec![
        mail("r1", "a", 0, MessageKind::Received, "f"),
        mail("s1", "sent", 10, MessageKind::Sent, "f"),
        mail("r2", "a", 20, MessageKind::Received, ""),
    ])
    .await;

    app.dispatch(Intent::ActOnSelection {
        rows: conversation(),
        action: BulkAction::Unflag,
    })
    .await;

    assert_eq!(edited(&edits.lock().unwrap()), ["r1", "s1"]);
}

#[tokio::test]
async fn a_conversation_move_leaves_its_draft_and_its_sent_copy() {
    let (app, edits) = conversation_app(vec![
        mail("r1", "a", 0, MessageKind::Received, ""),
        mail("s1", "sent", 10, MessageKind::Sent, ""),
        mail("d1", "a", 20, MessageKind::Draft, ""),
    ])
    .await;

    app.dispatch(Intent::ActOnSelection {
        rows: conversation(),
        action: BulkAction::Archive,
    })
    .await;

    let moved: Vec<String> = edits
        .lock()
        .unwrap()
        .iter()
        .map(|edit| match edit {
            MailEdit::MoveTo { target, .. } => target.as_str().to_owned(),
            other => panic!("expected only moves, got {other:?}"),
        })
        .collect();
    assert_eq!(
        moved,
        ["r1"],
        "unfinished writing is never archived with the thread"
    );
}

#[tokio::test]
async fn a_draft_named_by_itself_still_moves() {
    let (app, edits) = conversation_app(vec![
        mail("r1", "a", 0, MessageKind::Received, ""),
        mail("d1", "a", 20, MessageKind::Draft, ""),
    ])
    .await;

    app.dispatch(Intent::ActOnSelection {
        rows: vec![RowRef::Message(msg("acct-1", "d1"))],
        action: BulkAction::Archive,
    })
    .await;

    assert_eq!(
        edits.lock().unwrap().len(),
        1,
        "the user named the draft itself"
    );
}

fn item(menu: &RowMenu, action: RowAction) -> (bool, Option<(String, MessageKind)>) {
    let item = menu
        .sections
        .iter()
        .flatten()
        .find(|item| item.action == action)
        .unwrap_or_else(|| panic!("no {action:?} in {menu:?}"));
    (
        item.enabled,
        item.target.as_ref().map(|m| (m.key.clone(), m.kind)),
    )
}

#[tokio::test]
async fn the_menu_answers_a_conversation_from_the_published_snapshot() {
    // Newest is the owner's reply, filed only in Sent: what Reply answers, and what the
    // folder-resolved Archive can still take the received side of.
    let (app, _) = conversation_app(vec![
        mail("r1", "a", 0, MessageKind::Received, ""),
        mail("s1", "sent", 10, MessageKind::Sent, ""),
    ])
    .await;

    let menu = app.row_menu(&conversation());
    assert_eq!(
        item(&menu, RowAction::Reply),
        (true, Some(("s1".to_owned(), MessageKind::Sent)))
    );
    assert_eq!(
        item(&menu, RowAction::Flag),
        (true, Some(("r1".to_owned(), MessageKind::Received)))
    );
    assert_eq!(item(&menu, RowAction::Archive), (true, None));
}

/// The live path rebuilds rows from the cached list and reads no folders, so it must carry over
/// where each account's moves land; without them the menu would disable every move and report
/// until the authoritative rebuild lands.
#[tokio::test]
async fn a_live_commit_keeps_where_the_menu_s_moves_land() {
    let received = mail("r1", "a", 0, MessageKind::Received, "");
    let (app, _) = conversation_app(vec![
        received.clone(),
        mail("s1", "sent", 10, MessageKind::Sent, ""),
    ])
    .await;

    let account = engine_api::AccountId::try_from("acct-1").unwrap();
    app.apply_live_mail_delta(&account, &[received], &[], 0);

    let menu = app.row_menu(&conversation());
    assert_eq!(item(&menu, RowAction::Archive), (true, None));
}

#[tokio::test]
async fn the_menu_will_not_answer_a_draft() {
    let (app, _) = conversation_app(vec![
        mail("r1", "a", 0, MessageKind::Received, ""),
        mail("d1", "a", 20, MessageKind::Draft, ""),
    ])
    .await;

    let menu = app.row_menu(&conversation());
    assert_eq!(
        item(&menu, RowAction::Open),
        (true, Some(("d1".to_owned(), MessageKind::Draft)))
    );
    assert!(!item(&menu, RowAction::Reply).0);
}

#[tokio::test]
async fn an_account_with_no_archive_or_trash_disables_archive_and_purges_on_delete() {
    let provider = FakeProvider::with(vec![
        mail("r1", "a", 0, MessageKind::Received, ""),
        mail("r2", "a", 10, MessageKind::Received, ""),
    ]);
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(vec![account("acct-1", provider)], &surfaces);
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::SetViewMode(ViewMode::Threaded)).await;

    let menu = app.row_menu(&conversation());
    assert!(!item(&menu, RowAction::Archive).0, "nowhere to archive to");
    assert!(
        item(&menu, RowAction::PermanentlyDelete).0,
        "with no Trash to move to, Delete deletes for good"
    );
}

/// The message above a conversation leaves, and the pane lands on what clicking the conversation
/// opens: its newest, an unfinished reply, which says it is a draft so the client resumes it.
#[tokio::test]
async fn the_pane_lands_on_the_next_rows_newest_message_and_says_it_is_a_draft() {
    let mut above = threaded("above", "a", "Another thread", "u");
    above.received_at = Some("2026-10-30T09:30:00Z".parse().unwrap());
    above.envelope.from = vec![engine_api::EmailAddress::new("bob@example.test")];
    let (app, _) = conversation_app(vec![
        above,
        mail("r1", "a", 0, MessageKind::Received, ""),
        mail("d1", "a", 20, MessageKind::Draft, ""),
    ])
    .await;

    let removed = MessageRef::from_parts("acct-1", "above".to_owned()).unwrap();
    let stop = app.stop_after_removing(&removed, &[]).expect("a row below");
    assert_eq!((stop.key.as_str(), stop.kind), ("d1", MessageKind::Draft));

    // Expanded, the conversation offers each message; the received one follows the draft.
    let removed = MessageRef::from_parts("acct-1", "d1".to_owned()).unwrap();
    let stop = app.stop_after_removing(&removed, &[thread_ref("acct-1", "t")]);
    assert_eq!(stop.map(|stop| stop.key), Some("r1".to_owned()));
}

/// The app over an account with one message in Trash and in the Inbox, its Trash open.
async fn trash_app() -> App<FakeProvider> {
    let mut both = threaded("both", "trash", "Report", "t");
    both.mailboxes = Memberships::new(["trash", "a"].map(|key| key.try_into().unwrap())).unwrap();
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let provider = FakeProvider::with_trash(vec![both]);
    let app = app(vec![account("acct-1", provider)], &surfaces);
    Box::pin(app.dispatch(Intent::RefreshMail)).await;
    let selected = Some("acct-1".to_owned());
    Box::pin(app.dispatch(Intent::SelectAccount(selected))).await;
    Box::pin(app.dispatch(fakes::open_folder("acct-1", "trash"))).await;
    app
}

/// Which Delete the menu on the message offers, and whether it stays in another folder.
fn delete_offered(app: &App<FakeProvider>) -> (RowAction, bool) {
    let row = RowRef::Message(msg("acct-1", "both"));
    let menu = app.row_menu(&[row]);
    let mut items = menu.sections.into_iter().flatten();
    let item = items
        .find(|item| {
            matches!(
                item.action,
                RowAction::Delete | RowAction::PermanentlyDelete
            )
        })
        .expect("a Delete");
    (item.action, item.stays_elsewhere)
}

/// Only a connected account says whether its folders are labels, which do not keep a message
/// deleted from Trash, so until then nothing promises that it stays anywhere.
#[tokio::test]
async fn an_account_not_connected_promises_no_folder_beside_trash() {
    let app = Box::pin(trash_app()).await;
    assert_eq!(delete_offered(&app), (RowAction::PermanentlyDelete, true));

    app.add_account_deferred(crate::Account {
        providers: Vec::new().into(),
        dialled: false,
        ..account("acct-1", FakeProvider::with_trash(Vec::new()))
    })
    .await;
    app.rebuild_snapshot().await;

    assert_eq!(delete_offered(&app), (RowAction::PermanentlyDelete, false));
}

/// A search from Trash looks everywhere but there; narrowed to Trash, its list is Trash's again.
#[tokio::test]
async fn delete_in_a_search_from_trash_follows_where_the_search_looks() {
    let app = Box::pin(trash_app()).await;

    app.dispatch(Intent::Search(Some("Report".to_owned())))
        .await;
    assert_eq!(app.mailbox_list().rows, []);

    app.dispatch(Intent::SetSearchScope(SearchScope::CurrentFolder))
        .await;
    assert_eq!(delete_offered(&app), (RowAction::PermanentlyDelete, true));
}
