//! What an intent on Settings → Rules does at once: the selection, the editor and its draft
//! change in memory, and work that reaches the network is queued for [`App::run_rules`].
//!
//! A row's control and the intent it sends ask one function ([`view::controls`]), so a control
//! drawn as offered is a change the core makes, and one drawn otherwise is refused here too. What
//! the page draws as held is refused by the same answers: the rows, New and Refresh while a
//! change is written or waits, while the shown account's rules are read or wait to be, or while
//! the editor is open; the picker while a change is written or the editor is open; the editor's
//! fields while its save runs (`docs/waiting.md` rule 2).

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
            RulesIntent::Opened => {
                state.opened = true;
                // The picker names an account from the start: the first used for mail, until
                // the survey finds one that offers rules (rule 3).
                if state.selected.is_none() {
                    state.show(senders.first().map(|(id, _)| id.clone()));
                }
                state.queue(Job::Survey)
            }
            RulesIntent::SelectAccount { account } => {
                let Some(account) = senders
                    .into_iter()
                    .map(|(id, _)| id)
                    .find(|id| id.as_str() == account)
                    .filter(|_| !state.picker_held())
                else {
                    return false;
                };
                // Choosing an account, even the one shown, ends the editor's hand-back of focus.
                state.focus = None;
                state.chosen = true;
                state.show(Some(account.clone()));
                // Read where nothing was, or the account was not dialled when it was asked.
                let unread = matches!(
                    state.lists.get(&account),
                    None | Some(super::Listing::NotKnownYet)
                );
                unread && state.queue(Job::Read(account))
            }
            RulesIntent::Refresh => match state.selected.clone() {
                Some(account) if !state.held() => state.queue(Job::Read(account)),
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
                if !state.held()
                    && let Some((account, listed, index)) = state.row(&rule)
                    && view::controls(listed, index).edit
                {
                    let read = &listed.set.rules[index];
                    let draft = model::draft_of(read, &listed.folders, &listed.vocabulary);
                    let editor = draft.map(|draft| Editor {
                        account,
                        base: Box::new(listed.clone()),
                        editing: Some(index),
                        original: Some(read.clone()),
                        draft,
                        outcome: None,
                        closing: false,
                        reveal: false,
                        deletes_confirmed: false,
                    });
                    if editor.is_some() {
                        state.focus = None;
                    }
                    state.editor = editor;
                }
                false
            }
            RulesIntent::New => {
                if let Some(account) = state.selected.clone()
                    && !state.held()
                    && let Some(listed) = state.listed(&account)
                    && !listed.offers.actions.is_empty()
                {
                    let editor = Editor {
                        account,
                        base: Box::new(listed.clone()),
                        editing: None,
                        original: None,
                        draft: new_draft(&listed.offers),
                        outcome: None,
                        closing: false,
                        reveal: false,
                        deletes_confirmed: false,
                    };
                    state.editor = Some(editor);
                    state.focus = None;
                }
                false
            }
            RulesIntent::NewFromMessage { account, key } => {
                let from = senders
                    .into_iter()
                    .map(|(id, _)| id)
                    .find(|id| id.as_str() == account)
                    .zip(engine_api::ProviderKey::new(key).ok())
                    .filter(|(id, _)| {
                        state.offered(id.as_str()) && state.editor.is_none() && !state.writing()
                    });
                let Some((account, key)) = from else {
                    return false;
                };
                state.chosen = true;
                state.focus = None;
                state.show(Some(account.clone()));
                state.queue(Job::FromMessage { account, key })
            }
            RulesIntent::Change(change) => {
                if !state.writing()
                    && let Some(editor) = state.editor.as_mut()
                {
                    let offers = editor.base.offers.clone();
                    editor.draft.apply(change, &defaults(offers));
                }
                false
            }
            RulesIntent::Save | RulesIntent::SaveConfirmed => {
                if intent_confirms(&intent)
                    && let Some(editor) = state.editor.as_mut()
                {
                    editor.deletes_confirmed = true;
                }
                let writing = state.writing();
                // A save that asks first is refused until the person answered.
                let ready = !writing
                    && view::editor_view(&state)
                        .is_some_and(|editor| editor.can_save && editor.save_asks.is_none());
                let asks = state
                    .editor
                    .as_ref()
                    .and_then(view::save_question)
                    .is_some();
                match state.editor.as_mut() {
                    Some(editor) if ready => {
                        // What the last save came to holds until this one starts.
                        editor.outcome = None;
                        let job = Job::Write {
                            account: editor.account.clone(),
                            listing: editor.base.serial,
                            change: Change::Save,
                        };
                        state.queue(job)
                    }
                    // Save held on a refused rule shows every refusal, typed in or not, so the
                    // person learns what holds it. Nothing is queued, so nothing is started.
                    Some(editor) if !writing && !asks && !editor.reveal => {
                        editor.reveal = true;
                        false
                    }
                    _ => false,
                }
            }
            // Accepted while the save runs, so a window closed meanwhile never leaves an editor to
            // land in later: it closes when the save ends, and the page says what it came to.
            RulesIntent::Cancel => {
                if state.writing() {
                    if let Some(editor) = state.editor.as_mut() {
                        editor.closing = true;
                    }
                } else {
                    state.close_editor();
                }
                false
            }
        }
    }
}

/// Queues the change `change` makes of the row `rule` names, where the row's controls allow it
/// and nothing holds the rows.
fn write(
    state: &mut RulesState,
    rule: &str,
    change: impl FnOnce(view::Controls, usize) -> Option<Change>,
) -> bool {
    if state.held() {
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
    let first = |list: &[(mailcal_rules::mail_rules::RuleConditionKind, Vec<_>)]| {
        list.first().map(|(kind, ops)| {
            let op = ops
                .first()
                .copied()
                .unwrap_or(mailcal_rules::mail_rules::RuleTextOperator::Contains);
            (*kind, op)
        })
    };
    Defaults {
        condition: first(&offers.conditions),
        exception: first(&offers.exceptions),
        action: offers.actions.first().copied(),
        labels: offers.labels.iter().map(|look| look.id.clone()).collect(),
        one_label: offers.one_label,
        operator: Box::new(move |kind| {
            Offers::operators(&offers.conditions, kind)
                .into_iter()
                .chain(Offers::operators(&offers.exceptions, kind))
                .next()
                .unwrap_or(mailcal_rules::mail_rules::RuleTextOperator::Contains)
        }),
    }
}

/// A new rule: enabled, one condition and one action of the first kinds offered.
pub(super) fn new_draft(offers: &Offers) -> Draft {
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

/// Whether `intent` carries the person's answer to what a save asked.
fn intent_confirms(intent: &RulesIntent) -> bool {
    matches!(intent, RulesIntent::SaveConfirmed)
}
