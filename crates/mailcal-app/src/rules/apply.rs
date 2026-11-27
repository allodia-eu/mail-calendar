//! What an intent on Settings → Rules does at once: the selection, the editor and its draft
//! change in memory, and work that reaches the network is queued for [`App::run_rules`].
//!
//! A row's control and the intent it sends ask one function ([`view::controls`]), so a control
//! drawn as offered is a change the core makes, and one drawn otherwise is refused here too.
//! While a change is written or waits to be, no other is accepted (`docs/waiting.md` rule 2).

use engine_api::Provider;

use super::{
    Change, Editor, Job, RulesIntent, RulesState,
    draft::{ActionRow, ConditionRow, Defaults, Draft},
    model,
    offer::Offers,
    view,
};
use crate::App;

impl<P: Provider> App<P> {
    /// Applies `intent`; `true` when work was queued and nothing runs the queue.
    pub(super) fn apply_rules_intent(&self, intent: RulesIntent) -> bool {
        let senders = self.accounts.senders();
        let mut state = self.rules_state();
        match intent {
            RulesIntent::Opened => state.queue(Job::Survey),
            RulesIntent::SelectAccount { account } => {
                let Some(account) = senders
                    .into_iter()
                    .map(|(id, _)| id)
                    .find(|id| id.as_str() == account)
                else {
                    return false;
                };
                state.selected = Some(account.clone());
                !state.lists.contains_key(&account) && state.queue(Job::Read(account))
            }
            RulesIntent::Refresh => match state.selected.clone() {
                Some(account) if !state.writing() => state.queue(Job::Read(account)),
                _ => false,
            },
            RulesIntent::Toggle { rule } => write(&mut state, &rule, |controls, index| {
                controls.toggle.then_some(Change::Toggle(index))
            }),
            RulesIntent::MoveUp { rule } => write(&mut state, &rule, |controls, index| {
                (controls.reorder && index > 0).then(|| Change::Move {
                    from: index,
                    to: index - 1,
                })
            }),
            RulesIntent::MoveDown { rule } => write(&mut state, &rule, |controls, index| {
                (controls.reorder && !controls.last).then_some(Change::Move {
                    from: index,
                    to: index + 1,
                })
            }),
            RulesIntent::Delete { rule } => write(&mut state, &rule, |controls, index| {
                controls.delete.then_some(Change::Delete(index))
            }),
            RulesIntent::Edit { rule } => {
                if state.editor.is_none()
                    && let Some((account, listed, index)) = state.row(&rule)
                    && view::controls(listed, index).edit
                {
                    let read = &listed.set.rules[index];
                    let draft = model::draft_of(read, &listed.folders, &listed.vocabulary);
                    let editor = draft.map(|draft| Editor {
                        account,
                        listing: listed.serial,
                        editing: Some(index),
                        original: Some(read.clone()),
                        draft,
                        outcome: None,
                    });
                    state.editor = editor;
                }
                false
            }
            RulesIntent::New => {
                if let Some(account) = state.selected.clone()
                    && state.editor.is_none()
                    && let Some(listed) = state.listed(&account)
                    && !listed.offers.actions.is_empty()
                {
                    let editor = Editor {
                        account,
                        listing: listed.serial,
                        editing: None,
                        original: None,
                        draft: new_draft(&listed.offers),
                        outcome: None,
                    };
                    state.editor = Some(editor);
                }
                false
            }
            RulesIntent::Change(change) => {
                if !state.writing()
                    && let Some(editor) = state.editor.as_ref()
                {
                    let offers = state
                        .listed(&editor.account)
                        .map(|listed| listed.offers.clone())
                        .unwrap_or_default();
                    if let Some(editor) = state.editor.as_mut() {
                        editor.draft.apply(change, &defaults(offers));
                    }
                }
                false
            }
            RulesIntent::Save => {
                let ready = !state.writing()
                    && view::editor_view(&state).is_some_and(|editor| editor.can_save);
                match state.editor.as_ref() {
                    Some(editor) if ready => {
                        let job = Job::Write {
                            account: editor.account.clone(),
                            listing: editor.listing,
                            change: Change::Save,
                        };
                        state.queue(job)
                    }
                    _ => false,
                }
            }
            RulesIntent::Cancel => {
                if !state.writing() {
                    state.editor = None;
                }
                false
            }
        }
    }
}

/// Queues the change `change` makes of the row `rule` names, where the row's controls allow it
/// and nothing else is being written.
fn write(
    state: &mut RulesState,
    rule: &str,
    change: impl FnOnce(view::Controls, usize) -> Option<Change>,
) -> bool {
    if state.writing() || state.editor.is_some() {
        return false;
    }
    let Some((account, listed, index)) = state.row(rule) else {
        return false;
    };
    let listing = listed.serial;
    match change(view::controls(listed, index), index) {
        Some(change) => state.queue(Job::Write {
            account,
            listing,
            change,
        }),
        None => false,
    }
}

/// What a new row starts as on an account offering `offers`.
pub(super) fn defaults(offers: Offers) -> Defaults {
    let first = |list: &[(mailcal_viewmodel::rules::RuleConditionKind, Vec<_>)]| {
        list.first().map(|(kind, ops)| {
            let op = ops
                .first()
                .copied()
                .unwrap_or(mailcal_viewmodel::rules::RuleTextOperator::Contains);
            (*kind, op)
        })
    };
    Defaults {
        condition: first(&offers.conditions),
        exception: first(&offers.exceptions),
        action: offers.actions.first().copied(),
        operator: Box::new(move |kind| {
            Offers::operators(&offers.conditions, kind)
                .into_iter()
                .chain(Offers::operators(&offers.exceptions, kind))
                .next()
                .unwrap_or(mailcal_viewmodel::rules::RuleTextOperator::Contains)
        }),
    }
}

/// A new rule: enabled, one condition and one action of the first kinds offered.
fn new_draft(offers: &Offers) -> Draft {
    let defaults = defaults(offers.clone());
    Draft {
        enabled: true,
        conditions: defaults
            .condition
            .map(|(kind, op)| ConditionRow::new(kind, op))
            .into_iter()
            .collect(),
        actions: defaults.action.map(ActionRow::new).into_iter().collect(),
        ..Draft::default()
    }
}
