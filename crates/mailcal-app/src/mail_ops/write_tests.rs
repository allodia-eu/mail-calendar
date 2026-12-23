//! What the list shows of a change that waits, that was refused, or whose answer was lost.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use crate::{
    App, BulkAction, Intent, RowRef,
    tests_fakes::{self as fakes, FakeProvider, message, msg},
};

const ACCOUNT: &str = "acct-1";

/// How the server answers a change, and what reached it.
struct Server {
    down: Arc<AtomicBool>,
    refusing: Arc<AtomicBool>,
    unanswered: Arc<AtomicBool>,
    reports: Arc<Mutex<Vec<engine_api::MessageReport>>>,
    edits: Arc<Mutex<Vec<engine_api::MailEdit>>>,
}

/// One account with `m1` and `m2` in its Inbox, synced.
async fn mailbox(provider: FakeProvider) -> (App<FakeProvider>, Server) {
    let server = Server {
        down: provider.failure_switch(),
        refusing: provider.refusal_switch(),
        unanswered: provider.unanswered_switch(),
        reports: provider.reports(),
        edits: provider.edits(),
    };
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = fakes::app(vec![fakes::account(ACCOUNT, provider)], &surfaces);
    app.dispatch(Intent::RefreshMail).await;
    (app, server)
}

fn mail() -> Vec<engine_api::Message> {
    vec![message("m1", "a", "First"), message("m2", "a", "Second")]
}

/// How many of the two messages the list shows.
fn listed(app: &App<FakeProvider>) -> usize {
    app.mailbox_list().rows.len()
}

fn on(switch: &AtomicBool) {
    switch.store(true, Ordering::SeqCst);
}

fn off(switch: &AtomicBool) {
    switch.store(false, Ordering::SeqCst);
}

#[tokio::test]
async fn a_move_whose_answer_was_lost_stays_off_the_list_until_the_account_has_synced() {
    let (app, server) = mailbox(FakeProvider::with_archive(mail())).await;
    // The answer is lost with the connection, so the follow-up sync reads nothing either.
    on(&server.unanswered);
    on(&server.down);

    app.dispatch(Intent::Archive {
        message: msg(ACCOUNT, "m1"),
    })
    .await;
    assert_eq!(listed(&app), 1, "it may have been archived");

    // The server still has it in the Inbox: it was not archived after all.
    off(&server.unanswered);
    off(&server.down);
    app.dispatch(Intent::RefreshMail).await;
    assert_eq!(listed(&app), 2, "the sync says it was not");
    assert!(
        server.edits.lock().unwrap().is_empty(),
        "and it is never repeated"
    );
}

#[tokio::test]
async fn a_selection_whose_answers_were_lost_stays_off_the_list_until_the_account_has_synced() {
    let (app, server) = mailbox(FakeProvider::with_archive(mail())).await;
    on(&server.unanswered);
    on(&server.down);

    app.dispatch(Intent::ActOnSelection {
        rows: vec![
            RowRef::Message(msg(ACCOUNT, "m1")),
            RowRef::Message(msg(ACCOUNT, "m2")),
        ],
        action: BulkAction::Archive,
    })
    .await;
    assert_eq!(listed(&app), 0);

    off(&server.unanswered);
    off(&server.down);
    app.dispatch(Intent::RefreshMail).await;
    assert_eq!(listed(&app), 2);
}

#[tokio::test]
async fn a_report_made_offline_waits_and_goes_out_when_the_server_answers() {
    let (app, server) = mailbox(FakeProvider::with(mail()).with_junk_folder()).await;
    on(&server.down);

    app.dispatch(Intent::MarkAsSpam {
        message: msg(ACCOUNT, "m1"),
    })
    .await;
    assert_eq!(listed(&app), 1, "a waiting report has not failed");

    off(&server.down);
    app.flush_outboxes().await;
    assert_eq!(server.reports.lock().unwrap().len(), 1);
    assert_eq!(listed(&app), 1);
}

#[tokio::test]
async fn a_report_behind_an_older_change_to_the_message_waits_with_it() {
    let (app, server) = mailbox(FakeProvider::with(mail()).with_junk_folder()).await;
    on(&server.down);
    app.dispatch(Intent::SetFlagged {
        message: msg(ACCOUNT, "m1"),
        flagged: true,
    })
    .await;
    // The server answers again, and the flag is still waiting out its backoff.
    off(&server.down);

    app.dispatch(Intent::MarkAsSpam {
        message: msg(ACCOUNT, "m1"),
    })
    .await;
    assert_eq!(listed(&app), 1, "a waiting report has not failed");

    app.flush_outboxes().await;
    app.flush_outboxes().await;
    assert_eq!(server.edits.lock().unwrap().len(), 1);
    assert_eq!(server.reports.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_waiting_move_the_server_refuses_puts_the_message_back() {
    let (app, server) = mailbox(FakeProvider::with_archive(mail())).await;
    on(&server.down);
    app.dispatch(Intent::Archive {
        message: msg(ACCOUNT, "m1"),
    })
    .await;
    assert_eq!(listed(&app), 1);

    off(&server.down);
    on(&server.refusing);
    app.flush_outboxes().await;
    assert_eq!(listed(&app), 2, "it is still in the Inbox");
}

/// The newer change takes the older one out of the queue, so refused, it leaves neither made.
#[tokio::test]
async fn a_change_refused_after_it_replaced_a_waiting_move_puts_the_message_back() {
    for drained in [false, true] {
        let (app, server) = mailbox(FakeProvider::with_trash(mail())).await;
        on(&server.down);
        app.dispatch(Intent::Archive {
            message: msg(ACCOUNT, "m1"),
        })
        .await;
        if !drained {
            off(&server.down);
            on(&server.refusing);
        }
        app.dispatch(Intent::Delete {
            message: msg(ACCOUNT, "m1"),
        })
        .await;
        if drained {
            assert_eq!(listed(&app), 1, "both wait");
            off(&server.down);
            on(&server.refusing);
            app.flush_outboxes().await;
        }
        assert_eq!(listed(&app), 2, "still in the Inbox, drained: {drained}");

        off(&server.refusing);
        app.flush_outboxes().await;
        assert!(server.edits.lock().unwrap().is_empty(), "neither is made");
        assert_eq!(listed(&app), 2);
    }
}

#[tokio::test]
async fn a_waiting_report_the_server_refuses_puts_the_message_back() {
    let (app, server) = mailbox(FakeProvider::with(mail()).with_junk_folder()).await;
    on(&server.down);
    app.dispatch(Intent::MarkAsSpam {
        message: msg(ACCOUNT, "m1"),
    })
    .await;
    off(&server.down);
    on(&server.refusing);
    app.flush_outboxes().await;
    assert_eq!(listed(&app), 2, "it is still in the Inbox");
}

#[tokio::test]
async fn a_waiting_move_whose_answer_was_lost_is_settled_by_the_next_sync() {
    let (app, server) = mailbox(FakeProvider::with_archive(mail())).await;
    on(&server.down);
    app.dispatch(Intent::Archive {
        message: msg(ACCOUNT, "m1"),
    })
    .await;

    on(&server.unanswered);
    app.flush_outboxes().await;
    assert_eq!(listed(&app), 1, "it may have been archived");

    off(&server.unanswered);
    off(&server.down);
    app.dispatch(Intent::RefreshMail).await;
    assert_eq!(listed(&app), 2);
}

#[tokio::test]
async fn a_delete_for_good_the_server_cannot_do_puts_the_message_back() {
    let thrown = vec![message("m1", "trash", "First")];
    let (app, server) = mailbox(FakeProvider::with_trash(thrown).that_cannot_purge()).await;
    app.dispatch(Intent::SelectFolder {
        folder: crate::reference::FolderRef::from_parts(ACCOUNT, "trash".to_owned()).unwrap(),
    })
    .await;
    assert_eq!(listed(&app), 1);

    app.dispatch(Intent::PermanentlyDelete {
        message: msg(ACCOUNT, "m1"),
    })
    .await;
    assert_eq!(listed(&app), 1, "it is still in Trash");

    app.flush_outboxes().await;
    assert!(
        server.edits.lock().unwrap().is_empty(),
        "nothing waits to be tried again"
    );
}
