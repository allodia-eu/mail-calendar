//! What a send does to the draft the composer was writing (`docs/drafts.md`).
//!
//! A send the Outbox holds takes the stored copy away, whether it went, is waiting or was
//! refused, because the Outbox is then the message's one place; and either way the
//! composition is finished with: the composer was dismissed the moment the submit was accepted,
//! long before the message had been anywhere, so nothing is left that could still save under it.
//!
//! Every test here awaits the send **to completion**, not merely until the hint moves: the draft
//! is taken away after the status says the message went, so asserting on the hint alone would race
//! the removal, and the tests that assert nothing was removed would pass while it was still to
//! come.
//!
//! A child of [`super`], reusing its fixtures; its own file to keep each test module under the
//! 500-line limit.

use std::sync::Arc;

use engine_api::ProviderKey;

use super::{
    Intent, SendStatus, ThreadProvider, app_and_logs, composition, dispatch_until, document,
    draft_ref, staging_dir, stored_draft,
};
use crate::{App, DraftStatus, DraftsIntent, mail_ops_tests::mail_fake::ProviderLogs};

/// A send that was accepted takes the composition's stored draft away.
///
/// Otherwise every message composed over more than half a minute is filed twice: once in
/// Sent, where the user expects it, and once in Drafts, where they find it weeks later and
/// cannot tell whether it went.
#[tokio::test(start_paused = true)]
async fn an_accepted_send_takes_the_stored_draft_away() {
    let scratch = tempfile::tempdir().expect("a staging directory");
    let (app, logs) = app_and_logs(ThreadProvider::with(vec![stored_draft("d1")]));
    app.dispatch(Intent::RefreshMail).await;
    app.open_composer(
        composition("c1"),
        crate::ComposeOrigin::Draft {
            message: draft_ref("d1"),
        },
        None,
        &staging_dir(&scratch, "sent"),
    )
    .await
    .expect("the draft resumes");

    let intent = Intent::SubmitRichMail {
        from: None,
        to: "you@remote.test".to_owned(),
        cc: String::new(),
        bcc: String::new(),
        subject: "Half a subject".to_owned(),
        document: document("Finished at last"),
        blobs: Vec::new(),
        composition: Some(composition("c1")),
    };
    dispatch_until(&app, intent, SendStatus::Sent)
        .await
        .await
        .expect("the send finishes");

    let deletes = logs.draft_deletes.lock().unwrap();
    assert_eq!(
        deletes.as_slice(),
        &[ProviderKey::new("d1").unwrap()],
        "the message has gone out, so the copy waiting in Drafts goes with it"
    );
}

/// A send the server **refused** takes the draft away too: the Outbox keeps the message, whole,
/// until the user sends it again, edits it back into Drafts or discards it, so a copy left in
/// Drafts would be a second place holding it, and sending both would deliver it twice.
#[tokio::test(start_paused = true)]
async fn a_refused_send_moves_the_message_out_of_drafts_and_into_the_outbox() {
    let scratch = tempfile::tempdir().expect("a staging directory");
    let (app, logs) = app_and_logs(ThreadProvider::with(vec![stored_draft("d1")]).failing_send());
    app.dispatch(Intent::RefreshMail).await;
    app.open_composer(
        composition("c1"),
        crate::ComposeOrigin::Draft {
            message: draft_ref("d1"),
        },
        None,
        &staging_dir(&scratch, "failed"),
    )
    .await
    .expect("the draft resumes");

    let intent = Intent::SubmitRichMail {
        from: None,
        to: "you@remote.test".to_owned(),
        cc: String::new(),
        bcc: String::new(),
        subject: "Half a subject".to_owned(),
        document: document("Never got there"),
        blobs: Vec::new(),
        composition: Some(composition("c1")),
    };
    dispatch_until(&app, intent, SendStatus::NotSent)
        .await
        .await
        .expect("the send finishes");

    assert_eq!(
        logs.draft_deletes.lock().unwrap().as_slice(),
        &[ProviderKey::new("d1").unwrap()],
        "the Outbox holds the message now, so the draft is a second copy"
    );
    let outbox = app.mailbox_list().outbox;
    assert_eq!(
        outbox.len(),
        1,
        "and the message is not lost: it is in the Outbox"
    );
    assert_eq!(outbox[0].state, mailcal_viewmodel::QueuedState::NotSent);
}

/// A send from a composer that never saved reaches no server about a draft.
///
/// The ordinary case: most messages are written and sent inside the idle interval, so the
/// cleanup must be a no-op rather than a delete of whatever key happens to be around.
#[tokio::test(start_paused = true)]
async fn a_send_from_a_composer_that_never_saved_removes_nothing() {
    let (app, logs) = app_and_logs(ThreadProvider::with(Vec::new()));
    app.dispatch(Intent::RefreshMail).await;

    let intent = Intent::SubmitRichMail {
        from: None,
        to: "you@remote.test".to_owned(),
        cc: String::new(),
        bcc: String::new(),
        subject: "Quick one".to_owned(),
        document: document("Sent straight away"),
        blobs: Vec::new(),
        composition: Some(composition("c1")),
    };
    dispatch_until(&app, intent, SendStatus::Sent)
        .await
        .await
        .expect("the send finishes");

    assert!(logs.draft_deletes.lock().unwrap().is_empty());
}

/// A send with no network takes the draft away too: the message is **in the outbox**, which
/// is durable, so the stored copy is already a duplicate of something on its way.
///
/// The rule is "accepted", not "delivered". Waiting for delivery instead would leave a
/// message sent from a train filed in Drafts for good, because nothing revisits the
/// composition once the drain settles it.
#[tokio::test(start_paused = true)]
async fn a_queued_send_takes_the_stored_draft_away_as_well() {
    let scratch = tempfile::tempdir().expect("a staging directory");
    let (app, logs) = app_and_logs(ThreadProvider::with(vec![stored_draft("d1")]).queueing_send());
    app.dispatch(Intent::RefreshMail).await;
    app.open_composer(
        composition("c1"),
        crate::ComposeOrigin::Draft {
            message: draft_ref("d1"),
        },
        None,
        &staging_dir(&scratch, "queued"),
    )
    .await
    .expect("the draft resumes");

    let intent = Intent::SubmitRichMail {
        from: None,
        to: "you@remote.test".to_owned(),
        cc: String::new(),
        bcc: String::new(),
        subject: "Half a subject".to_owned(),
        document: document("On the train"),
        blobs: Vec::new(),
        composition: Some(composition("c1")),
    };
    dispatch_until(&app, intent, SendStatus::Queued)
        .await
        .await
        .expect("the send finishes");

    let deletes = logs.draft_deletes.lock().unwrap();
    assert_eq!(deletes.as_slice(), &[ProviderKey::new("d1").unwrap()]);
}

/// A **refused** send forgets the composition as well as taking its draft.
///
/// The composer was dismissed the moment the submit was accepted, so by the time the send has
/// settled there is nobody left to save under that id. Leaving the record would keep it for the
/// life of the process, and hand it to whatever composer took the id next.
#[tokio::test(start_paused = true)]
async fn a_refused_send_forgets_the_composition() {
    let scratch = tempfile::tempdir().expect("a staging directory");
    let (app, logs) = app_and_logs(ThreadProvider::with(vec![stored_draft("d1")]).failing_send());
    app.dispatch(Intent::RefreshMail).await;
    app.open_composer(
        composition("c1"),
        crate::ComposeOrigin::Draft {
            message: draft_ref("d1"),
        },
        None,
        &staging_dir(&scratch, "failed-forget"),
    )
    .await
    .expect("the draft resumes");

    let intent = Intent::SubmitRichMail {
        from: None,
        to: "you@remote.test".to_owned(),
        cc: String::new(),
        bcc: String::new(),
        subject: "Half a subject".to_owned(),
        document: document("Finished at last"),
        blobs: Vec::new(),
        composition: Some(composition("c1")),
    };
    dispatch_until(&app, intent, SendStatus::NotSent)
        .await
        .await
        .expect("the send finishes");
    assert_eq!(logs.draft_deletes.lock().unwrap().len(), 1);

    // Asked of the record rather than of a field: a discard on a composition the core still
    // held would name its key and take the draft, which is exactly what must no longer be
    // reachable once the send has finished with it.
    app.dispatch(Intent::Drafts(DraftsIntent::Discard {
        composition: composition("c1"),
    }))
    .await;
    assert_eq!(
        logs.draft_deletes.lock().unwrap().len(),
        1,
        "the send finished with the composition, so nothing can still be saving under it"
    );
}

/// A composer whose one save landed without the server saying so, over a mailbox that also holds
/// another draft.
async fn landed_unanswered(provider: ThreadProvider) -> (Arc<App<ThreadProvider>>, ProviderLogs) {
    let (app, logs) = app_and_logs(provider.losing_save_answers());
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::Drafts(DraftsIntent::Save {
        composition: composition("c1"),
        from: None,
        to: "you@remote.test".to_owned(),
        cc: String::new(),
        bcc: String::new(),
        subject: "Half a subject".to_owned(),
        document: document("Saved, unheard"),
        blobs: Vec::new(),
        then_close: false,
    }))
    .await;
    assert_eq!(
        app.draft_status(&composition("c1")),
        DraftStatus::Unconfirmed
    );
    (app, logs)
}

fn send() -> Intent {
    Intent::SubmitRichMail {
        from: None,
        to: "you@remote.test".to_owned(),
        cc: String::new(),
        bcc: String::new(),
        subject: "Half a subject".to_owned(),
        document: document("Finished at last"),
        blobs: Vec::new(),
        composition: Some(composition("c1")),
    }
}

/// The key of a copy the server never confirmed was in the answer that was lost, so the
/// `Message-ID` every save of the composition has is what finds it once a sync has listed it.
#[tokio::test(start_paused = true)]
async fn a_delivered_send_takes_away_a_draft_the_server_never_confirmed() {
    let (app, logs) = landed_unanswered(ThreadProvider::with(vec![stored_draft("other")])).await;

    dispatch_until(&app, send(), SendStatus::Sent)
        .await
        .await
        .expect("the send finishes");

    assert_eq!(
        logs.draft_deletes.lock().unwrap().as_slice(),
        &[ProviderKey::new("draft-1").unwrap()],
        "that draft and no other"
    );
}

/// The Outbox holds the message, so its draft goes as one with a known key does.
#[tokio::test(start_paused = true)]
async fn a_send_that_waits_takes_away_a_draft_the_server_never_confirmed() {
    let (app, logs) =
        landed_unanswered(ThreadProvider::with(vec![stored_draft("other")]).queueing_send()).await;

    dispatch_until(&app, send(), SendStatus::Queued)
        .await
        .await
        .expect("the send finishes");

    assert_eq!(
        logs.draft_deletes.lock().unwrap().as_slice(),
        &[ProviderKey::new("draft-1").unwrap()]
    );
}

#[tokio::test]
async fn a_discard_takes_away_a_draft_the_server_never_confirmed() {
    let (app, logs) = landed_unanswered(ThreadProvider::with(vec![stored_draft("other")])).await;

    app.dispatch(Intent::Drafts(DraftsIntent::Discard {
        composition: composition("c1"),
    }))
    .await;

    assert_eq!(
        logs.draft_deletes.lock().unwrap().as_slice(),
        &[ProviderKey::new("draft-1").unwrap()]
    );
}
