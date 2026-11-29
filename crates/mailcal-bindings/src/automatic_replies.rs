//! Settings → Automatic replies on [`MailcalApp`] (`docs/automatic-replies.md`): the page, read
//! from memory, and what an `Intent::AutomaticReplies` does. Whatever reaches the network runs on
//! the runtime, never on the caller's thread, and so does the timer to the next moment a reply
//! starts or stops being sent.

use std::sync::Arc;

use mailcal_app::automatic_replies::AutomaticRepliesIntent as AppIntent;

use crate::MailcalApp;

mod convert;
mod intent;
mod records;

pub use intent::{AutomaticRepliesIntent, AutomaticReplyChange};
pub use records::*;

impl MailcalApp {
    /// Handles an `Intent::AutomaticReplies`. Returns at once.
    pub(crate) fn dispatch_automatic_replies(&self, intent: AutomaticRepliesIntent) {
        self.run_automatic_replies_intent(intent.into());
    }

    fn run_automatic_replies_intent(&self, intent: AppIntent) {
        if self.app.automatic_replies_intent(intent) {
            let app = Arc::clone(&self.app);
            self.runtime
                .spawn(async move { app.run_automatic_replies().await });
        }
    }

    /// Lets the core start the reads it queues itself (an account connecting, the app returning
    /// to the foreground) and wake itself at the next moment a reply starts or stops being sent,
    /// both on the runtime. Each holds the core weakly and the runtime by its handle, never this
    /// object, whose last handle must not be dropped on a thread of that runtime.
    pub(crate) fn install_automatic_replies(&self) {
        let core = Arc::downgrade(&self.app);
        let runtime = self.runtime.handle().clone();
        self.app.set_automatic_replies_runner(move || {
            if let Some(core) = core.upgrade() {
                runtime.spawn(async move { core.run_automatic_replies().await });
            }
        });
        let core = Arc::downgrade(&self.app);
        let runtime = self.runtime.handle().clone();
        self.app
            .set_automatic_replies_timer(move |after, generation| {
                let core = core.clone();
                runtime.spawn(async move {
                    tokio::time::sleep(after).await;
                    if let Some(core) = core.upgrade() {
                        core.automatic_replies_timer_fired(generation);
                    }
                });
            });
    }
}

#[uniffi::export]
impl MailcalApp {
    /// Settings → Automatic replies: every account used for mail, the selected account's reply
    /// with every control on its form, and what the last change came to (pulled after
    /// `Surface::AutomaticReplies` and `Surface::Settings`). Read from memory, so a UI thread may
    /// ask it.
    pub fn automatic_replies_page(&self) -> AutomaticRepliesPage {
        use mailcal_viewmodel::automatic_replies::{ReplyFailure, ReplyListState};
        let view = self.app.automatic_replies_page();
        let not_permitted = view.state == ReplyListState::Failed(ReplyFailure::NotPermitted)
            || view.read_failed == Some(ReplyFailure::NotPermitted);
        let remedy = not_permitted
            .then_some(view.selected.as_deref())
            .flatten()
            .filter(|account| self.signs_in_through_provider(account))
            .map(|_| AutomaticRepliesRemedy::SignInAgain);
        convert::page(view, remedy)
    }

    /// The page opened: every account's reply is read again, in the background;
    /// `Surface::AutomaticReplies` is signalled as each answers. What was read before is drawn
    /// meanwhile.
    pub fn automatic_replies_page_opened(&self) {
        self.run_automatic_replies_intent(AppIntent::Opened);
    }

    /// The app returned to the foreground: a client calls it then, and every account's automatic
    /// reply is read again, so the notice that one is being sent follows a change made elsewhere.
    pub fn app_returned_to_foreground(&self) {
        self.app.automatic_replies_foregrounded();
    }
}

#[cfg(test)]
mod tests;
