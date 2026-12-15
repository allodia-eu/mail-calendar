//! Settings → Labels on [`MailcalApp`] (`docs/labels.md`): the page, read from memory, the name
//! check, and what an `Intent::Labels` does. Whatever reaches the store or the network runs on the
//! runtime, never on the caller's thread.

use std::sync::Arc;

use mailcal_app::labels_page::LabelsIntent as AppIntent;

use crate::MailcalApp;

mod convert;
mod intent;
mod records;

pub use intent::LabelsIntent;
pub use records::*;

impl MailcalApp {
    /// Handles an `Intent::Labels`. Returns at once.
    pub(crate) fn dispatch_labels(&self, intent: LabelsIntent) {
        self.run_labels_intent(intent.into());
    }

    fn run_labels_intent(&self, intent: AppIntent) {
        if self.app.labels_intent(intent) {
            let app = Arc::clone(&self.app);
            self.runtime.spawn(async move { app.run_labels().await });
        }
    }

    /// Lets the core start its own queued work (an account connecting while the page is open) on
    /// the runtime, as an intent's work starts. It holds the core weakly and the runtime by its
    /// handle, never this object: the last handle on this object, which owns the runtime, must not
    /// be dropped on a thread of that runtime.
    pub(crate) fn install_labels_runner(&self) {
        let core = Arc::downgrade(&self.app);
        let runtime = self.runtime.handle().clone();
        self.app.set_labels_runner(move || {
            if let Some(core) = core.upgrade() {
                runtime.spawn(async move { core.run_labels().await });
            }
        });
    }
}

#[uniffi::export]
impl MailcalApp {
    /// Settings → Labels: every account used for mail, the selected account's labels with every
    /// control on them, and what the last change came to (pulled after `Surface::Labels` and
    /// `Surface::Settings`). Read from memory, so a UI thread may ask it.
    pub fn labels_page(&self) -> LabelsPage {
        convert::page(self.app.labels_page())
    }

    /// Whether `name` may be given to a new label of `account`, or to its label `renaming` (its
    /// id): ask on each keystroke and enable Save only on `Valid`. The write checks the same
    /// again. Read from memory, so a UI thread may ask.
    pub fn label_name_check(
        &self,
        account: String,
        name: String,
        renaming: Option<String>,
    ) -> LabelNameCheck {
        convert::name_check(
            self.app
                .label_name_check(&account, &name, renaming.as_deref()),
        )
    }

    /// The page opened: every account is asked again whether it offers labels, and the selected
    /// account's labels are read again, in the background; `Surface::Labels` is signalled as each
    /// answers. What was read before is drawn meanwhile.
    pub fn labels_page_opened(&self) {
        self.run_labels_intent(AppIntent::Opened);
    }

    /// The page was left (another category chosen) or Settings closed: a client calls it then, so
    /// an account that connects meanwhile is not asked for its labels until the page opens again.
    pub fn labels_page_closed(&self) {
        self.app.labels_page_closed();
    }
}

#[cfg(test)]
mod tests;
