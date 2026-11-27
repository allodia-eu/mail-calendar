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

#[uniffi::export]
impl MailcalApp {
    /// Settings → Rules: every account used for mail, the selected account's rules with every
    /// control on them, and what the last change came to (pulled after `Surface::Rules` and
    /// `Surface::Settings`). Read from memory, so a UI thread may ask it.
    pub fn rules_page(&self) -> RulesPage {
        convert::page(self.app.rules_page())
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
}

#[cfg(test)]
mod tests;
