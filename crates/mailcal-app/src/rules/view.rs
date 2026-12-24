//! Settings → Rules and its editor as the page draws them, read from memory, so a UI thread may
//! ask (`docs/waiting.md` rule 4).

use engine_api::{Kept, MailRule, PlanMode, Provider, RuleBody, RulesActivation, plan_rules};
use mailcal_rules::mail_rules::{
    RuleActionKind, RuleActionRowView, RuleConditionKind, RuleConditionRowView, RuleEditorView,
    RuleRowView, RuleSaveQuestion, RuleValueView, RulesAccountRow, RulesChangeKind, RulesListState,
    RulesOffer, RulesView, RulesWork,
};

use super::{
    Change, Job, Listed, Listing, RuleRowId, RulesState,
    draft::{self, ConditionRow},
    folders, keys, model,
    offer::{self, Offers},
};
use crate::App;

/// What a rule's row offers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one control of a row each, offered on its own"
)]
pub(super) struct Controls {
    pub(super) edit: bool,
    pub(super) toggle: bool,
    pub(super) reorder: bool,
    pub(super) delete: bool,
    pub(super) last: bool,
}

/// What the row of the rule at `index` offers: nothing for a rule the server will not let change;
/// the editor only for a rule it can show whole; the switch only where the account stores a rule
/// switched off and would keep this one whole switched; the order only where the account keeps
/// one.
pub(super) fn controls(listed: &Listed, index: usize) -> Controls {
    let Some(rule) = listed.set.rules.get(index) else {
        return Controls::default();
    };
    if rule.read_only {
        return Controls::default();
    }
    let count = listed.set.rules.len();
    Controls {
        edit: model::draft_of(rule, &listed.folders, &listed.vocabulary).is_some(),
        toggle: listed.offers.disabled && toggles(rule, listed),
        reorder: listed.offers.order && count > 1,
        delete: true,
        last: index + 1 == count,
    }
}

/// Whether the account keeps `rule` whole switched the other way.
fn toggles(rule: &MailRule, listed: &Listed) -> bool {
    if !matches!(rule.body, RuleBody::Typed(_)) {
        return false;
    }
    let mut switched = rule.clone();
    switched.enabled = !rule.enabled;
    let plan = plan_rules(&[switched], &listed.vocabulary, PlanMode::Edit);
    plan.outcomes
        .first()
        .is_some_and(|outcome| outcome.kept == Kept::Whole)
}

impl<P: Provider> App<P> {
    /// Settings → Rules: every account used for mail with whether it offers rules, the selected
    /// account's rules and every control on them, and what the last change came to. Read from
    /// memory; pulled after [`crate::Surface::Rules`] and [`crate::Surface::Settings`].
    #[must_use]
    pub fn rules_page(&self) -> RulesView {
        let senders = self.accounts.senders();
        let state = self.rules_state();
        // The picker always names an account while one is used for mail: before the page has
        // first opened, that is the first.
        let selected = state
            .selected
            .clone()
            .filter(|id| senders.iter().any(|(sender, _)| sender == id))
            .or_else(|| senders.first().map(|(id, _)| id.clone()));
        let listing = selected.as_ref().and_then(|id| state.lists.get(id));
        let listed = match listing {
            Some(Listing::Listed(listed)) => Some(listed.as_ref()),
            _ => None,
        };
        let focus_pending =
            state.editor.is_none() && state.focus.is_some() && state.work().next().is_some();
        RulesView {
            accounts: senders
                .iter()
                .map(|(id, email)| RulesAccountRow {
                    account_id: id.as_str().to_owned(),
                    email: email.clone(),
                    offer: state
                        .offers
                        .get(id)
                        .copied()
                        .unwrap_or(RulesOffer::NotKnownYet),
                })
                .collect(),
            selected: selected.as_ref().map(|id| id.as_str().to_owned()),
            state: match listing {
                _ if senders.is_empty() => RulesListState::NoAccounts,
                None | Some(Listing::NotKnownYet) => RulesListState::Loading,
                Some(Listing::NotConnected) => RulesListState::NotConnected,
                Some(Listing::NotOffered) => RulesListState::NotOffered,
                Some(Listing::Failed(failure)) => RulesListState::Failed(*failure),
                Some(Listing::Listed(_)) => RulesListState::Listed,
            },
            rules: listed.map_or_default(|listed| switched(&state, listed, rows(listed))),
            inactive: listed
                .is_some_and(|listed| listed.set.activation == RulesActivation::Inactive),
            can_add: listed.is_some_and(|listed| !listed.offers.actions.is_empty()),
            work: work(&state),
            held: state.held(),
            picker_held: state.picker_held(),
            outcome: state.outcome.clone(),
            editor_open: state.editor.is_some(),
            // The editor closes when its write lands, before the rules it wrote are read again:
            // until that read ends, where focus goes is not known.
            focus_pending,
            focus_after_editor: listed
                .filter(|_| state.editor.is_none() && !focus_pending)
                .and_then(|listed| focus(listed, state.focus.as_ref()?)),
        }
    }

    /// The editor, while one is open: every field as typed and why one is refused, what the
    /// account offers, and what it would not keep. Read from memory.
    #[must_use]
    pub fn rule_editor(&self) -> Option<RuleEditorView> {
        editor_view(&self.rules_state())
    }
}

/// The editor open in `state`, as [`App::rule_editor`] answers it.
pub(super) fn editor_view(state: &RulesState) -> Option<RuleEditorView> {
    let editor = state.editor.as_ref()?;
    // The listing the editor works on, kept while a later read fails.
    let listed = &editor.base;
    let read_failure = match state.lists.get(&editor.account) {
        Some(Listing::Failed(failure)) => Some(*failure),
        _ => None,
    };
    let (offers, draft) = (&listed.offers, &editor.draft);
    let conditions = |rows: &[ConditionRow], list: &[(RuleConditionKind, Vec<_>)]| {
        rows.iter()
            .map(|row| condition_row(row, list, editor.reveal))
            .collect::<Vec<_>>()
    };
    // A row that needs a folder holds Save; a row just added and not touched yet does not say so.
    let offered_labels: Vec<String> = offers.labels.iter().map(|look| look.id.clone()).collect();
    let mut needs_folder = false;
    let mut needs_label = false;
    let action_kinds = with_rows_kinds(&offers.actions, draft);
    let mut actions: Vec<RuleActionRowView> = draft
        .actions
        .iter()
        .map(|row| {
            (
                row,
                folders::row_folder(row, &listed.folders, &listed.vocabulary),
            )
        })
        .map(|(row, shown)| {
            let needs = row.kind.names_folder() && row.original.is_none() && shown.key.is_none();
            needs_folder |= needs;
            (row, shown, needs && (editor.reveal || !row.pristine))
        })
        .map(|(row, shown, needs_folder)| {
            let needs = row.original.is_none() && row.labels.iter().any(String::is_empty);
            needs_label |= needs;
            (
                row,
                shown,
                needs_folder,
                needs && (editor.reveal || !row.pristine),
            )
        })
        .map(
            |(row, shown, needs_folder, needs_label)| RuleActionRowView {
                kind: row.kind,
                takes_labels: row.kind.names_label(),
                labels: row
                    .labels
                    .iter()
                    .map(|id| super::labels::shown(id, &listed.labels))
                    .collect(),
                needs_label,
                can_add_label: row.kind.names_label()
                    && super::labels::can_add(&row.labels, &offered_labels, offers.one_label),
                can_remove_label: row.labels.len() > 1,
                takes_folder: row.kind.names_folder(),
                needs_folder,
                folder: shown.key,
                folder_name: shown.name,
                folder_path: shown.path,
                folder_role: shown.role,
                folder_gone: shown.gone,
                addresses: row
                    .addresses
                    .iter()
                    .enumerate()
                    .map(|(at, text)| {
                        let shown =
                            row.original.is_none() && (editor.reveal || !row.fresh.is_fresh(at));
                        value(text, shown, draft::address_refusal)
                    })
                    .collect(),
                can_add_address: row.kind.sends_on(),
                can_remove_address: row.addresses.len() > 1,
                destructive: row.kind.is_destructive(),
                kinds: Vec::new(),
            },
        )
        .collect();
    for (at, row) in actions.iter_mut().enumerate() {
        row.kinds = action_kinds
            .iter()
            .copied()
            .filter(|kind| !draft.refuses_kind(*kind, Some(at)))
            .collect();
    }
    let conditions_view = conditions(&draft.conditions, &offers.conditions);
    let exceptions_view = conditions(&draft.exceptions, &offers.exceptions);
    let name_refusal = draft::name_refusal(&draft.name);
    // A field not typed in yet holds back its refusal, not the refusal of Save.
    let refused = name_refusal.is_some() || draft::refused(draft) || needs_folder || needs_label;
    let rule = model::rule_of(draft, &listed.folders, &listed.vocabulary);
    let (problems, whole) = rule.as_ref().map_or((Vec::new(), false), |rule| {
        offer::problems(rule, &listed.vocabulary)
    });
    let saving = state.work().any(|job| {
        matches!(
            job,
            Job::Write {
                change: Change::Save,
                ..
            }
        )
    });
    // Said once the person removed the last action (a new rule starts with one where any is
    // offered), or a held Save asked for every refusal.
    let no_action = draft.actions.is_empty();
    let no_action_shown = no_action && (editor.reveal || !offers.actions.is_empty());
    let first_kind = |list: &[(RuleConditionKind, Vec<_>)]| list.iter().map(|(k, _)| *k).collect();
    Some(RuleEditorView {
        account_id: editor.account.as_str().to_owned(),
        is_new: editor.editing.is_none(),
        name: offers.name.then(|| draft.name.clone()),
        name_refusal,
        // A new rule starts on; one switched off still shows its switch.
        enabled: (offers.disabled && (editor.editing.is_some() || !draft.enabled))
            .then_some(draft.enabled),
        stop: offers.stop.then_some(draft.stop),
        stop_expert: offers.stop && !draft.stop,
        match_any: (offers.match_any && draft.conditions.len() > 1).then_some(draft.match_any),
        conditions: conditions_view,
        // A rule read with exceptions shows them, so none is written back unseen.
        exceptions: (!offers.exceptions.is_empty() || !draft.exceptions.is_empty())
            .then_some(exceptions_view),
        actions,
        condition_kinds: first_kind(&offers.conditions),
        exception_kinds: first_kind(&offers.exceptions),
        action_kinds,
        expert_condition_kinds: offers
            .conditions
            .iter()
            .chain(&offers.exceptions)
            .map(|(kind, _)| *kind)
            .filter(|kind| kind.is_expert())
            .fold(Vec::new(), |mut kinds, kind| {
                if !kinds.contains(&kind) {
                    kinds.push(kind);
                }
                kinds
            }),
        expert_action_kinds: offers
            .actions
            .iter()
            .copied()
            .filter(|kind| kind.is_expert())
            .collect(),
        preview: super::preview::preview(
            draft,
            &listed.folders,
            &listed.vocabulary,
            &listed.labels,
        ),
        labels: offers.labels.clone(),
        save_asks: save_question(editor),
        folders: folders::offered(&listed.folders, &listed.vocabulary),
        problems,
        no_action: no_action_shown,
        can_add_condition: !offers.conditions.is_empty(),
        can_add_exception: !offers.exceptions.is_empty(),
        can_add_action: !offers.actions.is_empty(),
        closing: editor.closing,
        can_save: !saving && !refused && !no_action && rule.is_some() && whole,
        saving,
        read_failure,
        outcome: editor.outcome.clone(),
    })
}

/// The action kinds the editor offers: the account's, and the kind of any row the rule holds that
/// the account does not offer now (a label action once its last label is deleted), so a row's
/// own kind is always among them.
fn with_rows_kinds(offered: &[RuleActionKind], draft: &draft::Draft) -> Vec<RuleActionKind> {
    RuleActionKind::ALL
        .into_iter()
        .filter(|kind| offered.contains(kind) || draft.actions.iter().any(|row| row.kind == *kind))
        .collect()
}

/// What a save of `editor`'s rule asks first: whether to write a delete for good the editor
/// added, until the person confirmed one. One answer behind the editor's `save_asks` and the
/// refusal of an unconfirmed save.
pub(super) fn save_question(editor: &super::Editor) -> Option<RuleSaveQuestion> {
    let adds_delete = editor
        .draft
        .actions
        .iter()
        .any(|row| row.kind.is_destructive() && row.original.is_none());
    (adds_delete && !editor.deletes_confirmed).then_some(RuleSaveQuestion::DeletesMail)
}

/// A value as the editor shows it, its refusal only where `shown`: not on a value read from the
/// server and not changed, nor on one not typed in yet.
fn value(
    text: &str,
    shown: bool,
    refusal: impl Fn(&str) -> Option<mailcal_rules::mail_rules::RuleValueRefusal>,
) -> RuleValueView {
    RuleValueView {
        text: text.to_owned(),
        refusal: if shown { refusal(text) } else { None },
    }
}

fn condition_row(
    row: &ConditionRow,
    offered: &[(
        RuleConditionKind,
        Vec<mailcal_rules::mail_rules::RuleTextOperator>,
    )],
    reveal: bool,
) -> RuleConditionRowView {
    let touched = row.original.is_none();
    RuleConditionRowView {
        kind: row.kind,
        operator: row.kind.is_text().then_some(row.operator),
        operators: Offers::operators(offered, row.kind),
        header: (row.kind == RuleConditionKind::Header).then(|| {
            value(
                &row.header,
                touched && (reveal || !row.header_fresh),
                draft::header_refusal,
            )
        }),
        values: row
            .values
            .iter()
            .enumerate()
            .map(|(at, text)| {
                let shown = touched && (reveal || !row.fresh.is_fresh(at));
                value(text, shown, |text| {
                    draft::value_refusal(row.kind, row.unit, text)
                })
            })
            .collect(),
        size_unit: row.kind.is_size().then_some(row.unit),
        size_amount: model::size_amount(row),
        can_add_value: row.kind.is_text(),
        can_remove_value: row.values.len() > 1,
    }
}

/// `rows` with the switch of a rule whose toggle is written or waits drawn in the position being
/// written; once the write ends, the rules read again say where it is.
fn switched(state: &RulesState, listed: &Listed, mut rows: Vec<RuleRowView>) -> Vec<RuleRowView> {
    for job in state.work() {
        if let Job::Write {
            listing,
            change: Change::Toggle(index),
            ..
        } = job
            && *listing == listed.serial
            && let Some(row) = rows.get_mut(*index)
        {
            row.enabled = !listed.set.rules[*index].enabled;
        }
    }
    rows
}

/// Each rule of `listed` as its row.
fn rows(listed: &Listed) -> Vec<RuleRowView> {
    let keys = keys::keys(&listed.set.rules);
    listed
        .set
        .rules
        .iter()
        .zip(keys)
        .enumerate()
        .map(|(index, (rule, key))| {
            let controls = controls(listed, index);
            let editable = model::draft_of(rule, &listed.folders, &listed.vocabulary).is_some();
            RuleRowView {
                id: RuleRowId {
                    listing: listed.serial,
                    index,
                }
                .to_string(),
                key,
                name: rule.name.as_ref().map(|name| name.as_str().to_owned()),
                summary: model::summary_of(
                    rule,
                    &listed.folders,
                    &listed.vocabulary,
                    &listed.labels,
                ),
                enabled: rule.enabled,
                in_error: rule.in_error,
                made_elsewhere: !editable && !rule.read_only,
                read_only: rule.read_only,
                can_edit: controls.edit,
                can_toggle: controls.toggle,
                can_reorder: controls.reorder,
                can_delete: controls.delete,
                first: index == 0,
                last: index + 1 == listed.set.rules.len(),
            }
        })
        .collect()
}

/// What runs, as the page says it.
fn work(state: &RulesState) -> Option<RulesWork> {
    // Asking other accounts is not work on the page; reading the shown account's rules is.
    let job = state
        .work()
        .find(|job| matches!(job, Job::Write { .. }) || state.reads_shown(job))?;
    Some(match job {
        Job::Survey | Job::Recheck(_) | Job::Read(_) | Job::FromMessage { .. } => {
            RulesWork::Reading
        }
        Job::Write {
            listing, change, ..
        } => {
            let (change, index) = match change {
                Change::Toggle(index) => (RulesChangeKind::Toggle, Some(*index)),
                Change::Move { from, to } if to < from => (RulesChangeKind::MoveUp, Some(*from)),
                Change::Move { from, .. } => (RulesChangeKind::MoveDown, Some(*from)),
                Change::Delete(index) => (RulesChangeKind::Delete, Some(*index)),
                Change::Save => (RulesChangeKind::Save, None),
            };
            RulesWork::Writing {
                change,
                rule: index.map(|index| {
                    RuleRowId {
                        listing: *listing,
                        index,
                    }
                    .to_string()
                }),
            }
        }
    })
}

/// The key of the row focus goes back to: the rule that says what it said, nearest where it was
/// (the earlier of two as near), else the row at that place: a rule the server stored otherwise
/// than written, reduced or approximated. An account that keeps no order of its own (Gmail sorts
/// its filters, and an edit there is a new filter) has no place to fall back to.
fn focus(listed: &Listed, focus: &super::Focus) -> Option<String> {
    let rules = &listed.set.rules;
    let at = focus.at.unwrap_or(0);
    let found = rules
        .iter()
        .enumerate()
        .filter(|(_, read)| model::same_rule(read, &focus.rule))
        .min_by_key(|(index, _)| (index.abs_diff(at), *index))
        .map(|(index, _)| index)
        .or_else(|| {
            focus
                .at
                .filter(|_| listed.offers.order && !rules.is_empty())
                .map(|at| at.min(rules.len() - 1))
        })?;
    keys::keys(rules).into_iter().nth(found)
}
