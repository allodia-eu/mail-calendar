//! What a pass over a mail feed makes of the commits that hold no message, and of the messages the
//! server withheld.

use std::sync::{Arc, Mutex};

use engine_api::StreamTuning;

use super::sync_account_providers;
use crate::{
    Surface,
    tests_fakes::{FakeProvider, account, app},
    tests_log_capture,
};

/// The checkpoint and the end are commits of their own, and hold no message: the list is drawn
/// for the one that does. What the server withheld is a warning, by count and position alone.
#[tokio::test]
async fn a_commit_without_a_message_draws_no_list_and_withheld_mail_is_warned_of() {
    tests_log_capture::install();
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let provider = FakeProvider::new().withholding(&["m8", "m9"]);
    let app = app(vec![account("acct-1", provider)], &surfaces);
    let accounts = app.accounts.read().await;
    let progress = app.begin_sync_labeled(false, true, 1, "withheld-test");
    surfaces.lock().unwrap().clear();

    // An ordinal no other test's pass has, since the captured log is shared.
    let tuning = StreamTuning::new(200, 0);
    let outcome =
        sync_account_providers(&app.engine, &accounts[0], None, tuning, &progress, 4711).await;
    app.end_sync(&progress);

    assert!(outcome.complete);
    let logged = |module, line: &str| {
        let lines = tests_log_capture::lines_from(&[module]);
        assert!(lines.iter().any(|logged| logged == line), "{lines:#?}");
    };
    logged(
        "mailcal_app::sync_progress",
        "withheld-test: 3 commit(s) rebuilt the list 1 time(s)",
    );
    let drawn = surfaces
        .lock()
        .unwrap()
        .iter()
        .filter(|s| **s == Surface::MailboxList)
        .count();
    assert_eq!(drawn, 1);
    logged(
        "mailcal_app::sync_account",
        "sync[a4711]: folder[0]: skipped 2 message(s) the server lists but gives no content for",
    );
}
