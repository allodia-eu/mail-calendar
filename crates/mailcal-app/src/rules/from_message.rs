//! A rule made from a message in front of the person (`docs/mail-rules.md`, rule 23): the editor
//! opens on a draft the core builds, a From condition on the sender's address and, unless the
//! message is in the Inbox, a Move to folder action on the folder it is in.

use engine_api::{AccountId, Mailbox, MailboxRole, Message, Provider, ProviderKey};
use mailcal_viewmodel::rules::{RuleActionKind, RuleConditionKind, RulesOffer};

use super::{
    Editor, Listing, RulesState,
    apply::{defaults, new_draft},
    draft::{ConditionRow, Draft, Fresh},
    folders,
};
use crate::{App, MessageRef, Surface};

/// The draft for a rule made from `message` on an account holding `folders`: the sender, and the
/// folder the message is in where that is not the Inbox and a rule can file into it. `None` when
/// the account offers no action to start from.
fn draft_from(message: &Message, listed: &super::Listed) -> Option<Draft> {
    let offers = &listed.offers;
    let mut draft = new_draft(offers);
    if draft.actions.is_empty() {
        return None;
    }
    let sender = message
        .envelope
        .from
        .first()
        .map(|from| from.email.trim().to_owned())
        .filter(|email| !email.is_empty());
    if let Some(sender) = sender
        && offers
            .conditions
            .iter()
            .any(|(kind, _)| *kind == RuleConditionKind::From)
    {
        let operator = (defaults(offers.clone()).operator)(RuleConditionKind::From);
        let mut row = ConditionRow::new(RuleConditionKind::From, operator);
        row.values = vec![sender];
        row.fresh = Fresh::default();
        draft.conditions = vec![row];
    }
    if let Some(folder) = filed_in(message, listed)
        && offers.actions.contains(&RuleActionKind::MoveToFolder)
        && let Some(action) = draft.actions.first_mut()
    {
        action.kind = RuleActionKind::MoveToFolder;
        action.folder = Some(folder);
        action.pristine = false;
    }
    Some(draft)
}

/// The key of the folder `message` is filed in that a rule can file into, by the folder pane's
/// order; `None` when it is in the Inbox, or in none a rule can name.
fn filed_in(message: &Message, listed: &super::Listed) -> Option<String> {
    let filed: Vec<&Mailbox> = listed
        .folders
        .iter()
        .filter(|folder| {
            message
                .mailboxes
                .iter()
                .any(|id| id.key() == folder.id.key())
        })
        .collect();
    if filed
        .iter()
        .any(|folder| folder.role == Some(MailboxRole::Inbox))
    {
        return None;
    }
    let offered = folders::offered(&listed.folders, &listed.vocabulary);
    offered
        .into_iter()
        .map(|folder| folder.key)
        .find(|key| filed.iter().any(|folder| folder.id.as_str() == key))
}

impl<P: Provider> App<P> {
    /// Whether `account` offers mail rules, as the page's picker says it: the one answer behind
    /// Create rule in a row menu and in the reading view.
    #[must_use]
    pub fn rules_offered(&self, account: &str) -> bool {
        self.rules_state().offered(account)
    }

    /// Opens the editor on a rule made from `message`: reads the account's rules where they are
    /// not listed, then builds the draft. Nothing is opened where the account stopped offering
    /// rules, the editor is open already, or the message is gone.
    pub(super) async fn open_rule_from_message(&self, account: &AccountId, key: &ProviderKey) {
        let unlisted = !matches!(
            self.rules_state().lists.get(account),
            Some(Listing::Listed(_))
        );
        if unlisted {
            self.read_rules(account).await;
        }
        let message = self
            .find_message_in(&MessageRef {
                account: account.clone(),
                key: key.clone(),
            })
            .await;
        let mut state = self.rules_state();
        let (Some(message), true) = (message, state.selected.as_ref() == Some(account)) else {
            return;
        };
        if state.editor.is_some() || state.writing() {
            return;
        }
        let Some(listed) = state.listed(account) else {
            return;
        };
        let Some(draft) = draft_from(&message, listed) else {
            return;
        };
        let editor = Editor {
            account: account.clone(),
            base: Box::new(listed.clone()),
            editing: None,
            original: None,
            draft,
            outcome: None,
            closing: false,
            reveal: false,
            deletes_confirmed: false,
        };
        state.editor = Some(editor);
        state.focus = None;
        drop(state);
        self.observer.surface_changed(Surface::Rules);
    }
}

impl RulesState {
    /// Whether `account` offers rules.
    pub(super) fn offered(&self, account: &str) -> bool {
        self.offers
            .iter()
            .any(|(id, offer)| id.as_str() == account && *offer == RulesOffer::Offered)
    }
}
