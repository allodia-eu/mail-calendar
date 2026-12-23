//! A save and a send that come up behind an older save still on its way to the server. They go out
//! after it, so nothing says that either failed.

use std::sync::{Arc, Mutex};

use engine_api::{AccountId, ProviderKey};
use engine_provider::{Draft, ProviderError};
use mailcal_viewmodel::QueuedState;
use tokio::{sync::Notify, task::JoinHandle};

use super::{SubmitProvider, app_over, composition, save};
use crate::{App, DraftStatus, mail_ops::SendOutcome};

const COMPOSER: &str = "compose-1";

/// Every draft the server was sent, with the copy each one replaces.
type DraftSaves = Arc<Mutex<Vec<(Draft, Option<ProviderKey>)>>>;

/// A composer whose save waited for the network and is now at the server, which has not answered.
struct OnItsWay {
    app: Arc<App<SubmitProvider>>,
    /// Lets the server answer one save.
    answer: Arc<Notify>,
    pass: JoinHandle<()>,
    puts: DraftSaves,
    submissions: Arc<Mutex<Vec<Draft>>>,
}

async fn on_its_way() -> OnItsWay {
    let answer = Arc::new(Notify::new());
    let provider = SubmitProvider::saving_until(&answer);
    let (puts, submissions) = (provider.draft_puts(), provider.submissions());
    let offline = ProviderError::retryable("no route to host");
    provider.save_answers().lock().unwrap().push_back(offline);
    let app = app_over(provider);
    app.dispatch(save(COMPOSER, "words", false)).await;
    assert_eq!(
        app.draft_status(&composition(COMPOSER)),
        DraftStatus::Queued
    );

    let pass = tokio::spawn({
        let app = Arc::clone(&app);
        async move { app.flush_outboxes().await }
    });
    while puts.lock().unwrap().is_empty() {
        tokio::task::yield_now().await;
    }
    OnItsWay {
        app,
        answer,
        pass,
        puts,
        submissions,
    }
}

#[tokio::test(start_paused = true)]
async fn a_save_behind_one_on_its_way_waits_and_goes_out() {
    let held = on_its_way().await;

    held.app.dispatch(save(COMPOSER, "more words", false)).await;
    let status = || held.app.draft_status(&composition(COMPOSER));
    assert_eq!(status(), DraftStatus::Queued);
    assert_eq!(held.app.mailbox_list().outbox, []);

    held.answer.notify_one();
    held.pass.await.unwrap();
    held.answer.notify_one();
    held.app.flush_outboxes().await;

    let puts = held.puts.lock().unwrap().clone();
    assert_eq!(puts.len(), 2);
    assert_ne!(puts[0].0, puts[1].0, "the newer words");
    assert_eq!(status(), DraftStatus::Saved);
    // The second was queued before the first had a key to give, so it names no copy to replace.
    let left = held.app.discard_draft(&composition(COMPOSER)).await;
    assert!(left.is_some(), "a discard looks for the first copy too");
}

/// A message sent under the `Message-ID` of a save on its way. A composer mints a new one for the
/// message, so only a caller that names its own meets this.
#[tokio::test(start_paused = true)]
async fn a_send_behind_a_save_on_its_way_waits_and_goes_out() {
    let held = on_its_way().await;
    let account = AccountId::try_from("acct-1").unwrap();
    let draft = held.puts.lock().unwrap()[0].0.clone();

    let outcome = held.app.send_draft_result(&account, &draft, None).await;
    assert_eq!(outcome, SendOutcome::Queued);
    let rows = held.app.mailbox_list().outbox;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].state, QueuedState::Waiting);

    held.answer.notify_one();
    held.pass.await.unwrap();
    held.app.flush_outboxes().await;
    assert_eq!(held.submissions.lock().unwrap().len(), 1);
    assert_eq!(held.app.mailbox_list().outbox, []);
}
