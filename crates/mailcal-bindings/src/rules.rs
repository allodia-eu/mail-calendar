//! Settings → Rules on [`MailcalApp`] (`docs/mail-rules.md`): the page and the editor, read from
//! memory, and what an `Intent::Rules` does. Whatever reaches the network runs on the runtime,
//! never on the caller's thread.

use std::sync::Arc;

use mailcal_app::rules::RulesIntent as AppIntent;

use crate::MailcalApp;

mod convert;
mod intent;
mod records;
mod records_editor;

pub use intent::{RuleConditionList, RuleEditorChange, RulesIntent};
pub use records::*;
pub use records_editor::*;

impl MailcalApp {
    /// Handles an `Intent::Rules`. Returns at once.
    pub(crate) fn dispatch_rules(&self, intent: RulesIntent) {
        self.run_rules_intent(intent.into());
    }

    fn run_rules_intent(&self, intent: AppIntent) {
        if self.app.rules_intent(intent) {
            let app = Arc::clone(&self.app);
            self.runtime.spawn(async move { app.run_rules().await });
        }
    }
}

impl MailcalApp {
    /// What a failed read offers besides Try again: signing in again, for an account that signs
    /// in through its provider and whose grant lacks the permission its rules need. One door,
    /// the account page's own sign-in.
    fn rules_remedy(&self, view: &mailcal_rules::mail_rules::RulesView) -> Option<RulesRemedy> {
        use mailcal_rules::mail_rules::{RulesFailure, RulesListState};
        if view.state != RulesListState::Failed(RulesFailure::NotPermitted) {
            return None;
        }
        let selected = view.selected.as_deref()?;
        self.signs_in_through_provider(selected)
            .then_some(RulesRemedy::SignInAgain)
    }

    /// Whether `account` signs in through its provider, whose grant a sign-in again widens: what
    /// a page offers beside a read refused for want of a permission.
    pub(crate) fn signs_in_through_provider(&self, account: &str) -> bool {
        self.registry
            .facts()
            .into_iter()
            .find(|facts| facts.id == account)
            .is_some_and(|facts| {
                matches!(
                    facts.kind,
                    crate::AccountKind::Google | crate::AccountKind::Microsoft
                )
            })
    }

    /// Lets the core start its own queued work (an account connecting while the page is open)
    /// on the runtime, as an intent's work starts. It holds the core weakly and the runtime by its
    /// handle, never this object: the last handle on this object, which owns the runtime, must not
    /// be dropped on a thread of that runtime.
    pub(crate) fn install_rules_runner(&self) {
        let core = Arc::downgrade(&self.app);
        let runtime = self.runtime.handle().clone();
        self.app.set_rules_runner(move || {
            if let Some(core) = core.upgrade() {
                runtime.spawn(async move { core.run_rules().await });
            }
        });
        let core = Arc::downgrade(&self.app);
        let runtime = self.runtime.handle().clone();
        self.app.set_rules_offer_runner(move || {
            if let Some(core) = core.upgrade() {
                runtime.spawn(async move { core.run_offer_asks().await });
            }
        });
    }
}

#[uniffi::export]
impl MailcalApp {
    /// Whether `account` offers mail rules, as Settings → Rules says it: what puts Create rule on
    /// a message's menus (`docs/mail-rules.md`, rule 23). Read from memory.
    pub fn rules_offered(&self, account: String) -> bool {
        self.app.rules_offered(&account)
    }

    /// Settings → Rules: every account used for mail, the selected account's rules with every
    /// control on them, and what the last change came to (pulled after `Surface::Rules` and
    /// `Surface::Settings`). Read from memory, so a UI thread may ask it.
    pub fn rules_page(&self) -> RulesPage {
        let view = self.app.rules_page();
        let remedy = self.rules_remedy(&view);
        convert::page(view, remedy)
    }

    /// The rule editor while one is open, else `None` (pulled after `Surface::Rules`). Read from
    /// memory.
    pub fn rule_editor(&self) -> Option<RuleEditor> {
        self.app.rule_editor().map(convert::editor)
    }

    /// The page opened: every account is asked again whether it offers rules, and the selected
    /// account's rules are read again, in the background; `Surface::Rules` is signalled as each
    /// answers. What was read before is drawn meanwhile.
    pub fn rules_page_opened(&self) {
        self.run_rules_intent(AppIntent::Opened);
    }

    /// The page was left (another category chosen) or Settings closed: a client calls it then, so
    /// an account that connects meanwhile is not asked for its rules until the page opens again.
    pub fn rules_page_closed(&self) {
        self.app.rules_page_closed();
    }
}

#[cfg(test)]
mod tests;
