//! What a review of the first cut found: whether the form says a reply is being sent follows the
//! latest read, a reply's fingerprint names its audience in words of its own, and a read asked
//! again while one runs is not lost.

use engine_api::{AccountId, ReplyAudience};

use super::{C, I, act, at, change, fixture, form, holiday, reply};
use crate::preferences_file::ScratchPreferences;

#[tokio::test]
async fn sending_now_follows_the_latest_read_while_the_form_holds_a_change() {
    let held = holiday();
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;
    change(
        &app,
        C::SetSubject {
            subject: "Typed".to_owned(),
        },
    )
    .await;
    assert!(!form(&app.automatic_replies_page()).sending_now);

    // Moved elsewhere to run today, the first of June.
    held.changed_elsewhere(reply(
        "Away",
        "Back soon.",
        at(2026, 5, 30, 0, 0),
        at(2026, 6, 10, 0, 0),
    ));
    act(&app, I::Refresh).await;

    assert!(form(&app.automatic_replies_page()).sending_now);
}

#[test]
fn a_fingerprint_names_the_audience_in_words_of_its_own() {
    let mut on = reply(
        "Away",
        "Back soon.",
        at(2026, 7, 1, 0, 0),
        at(2026, 7, 11, 0, 0),
    );
    on.audience = ReplyAudience::Contacts;

    assert_eq!(super::super::notice::fingerprint(&on), "ffcff261a4fca2b8");
}

#[test]
fn a_read_asked_while_the_same_read_runs_waits_its_turn() {
    let prefs = ScratchPreferences::new();
    let mut state = super::super::RepliesState::new(prefs.open());
    let account = AccountId::try_from("jmap").unwrap();
    state.running = Some(super::super::Job::Read(account.clone()));

    state.queue(super::super::Job::Read(account.clone()));

    assert_eq!(state.jobs, [super::super::Job::Read(account)]);
}
