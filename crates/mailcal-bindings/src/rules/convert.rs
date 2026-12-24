//! Putting Settings → Rules together from what the core holds (`docs/mail-rules.md`,
//! `docs/waiting.md`): while the editor is open or a change is written, every control on the page
//! is held, and the one that started the change runs.

use mailcal_rules::mail_rules as vm;

use super::{
    records::{
        RuleActionKind, RuleActionSummary, RuleConditionKind, RuleConditionSummary, RuleElsewhere,
        RuleFolder, RuleKept, RuleLabel, RuleLoss, RuleLossReason, RulePart, RuleReceiptRow,
        RuleRow, RuleSizeUnit, RuleSummary, RuleTextOperator, RulesAccount, RulesChangeKind,
        RulesFailure, RulesListState, RulesOffer, RulesOutcome, RulesPage, RulesRemedy,
        RulesResult,
    },
    records_editor::{
        RuleActionRow, RuleConditionRow, RuleEditor, RuleSaveQuestion, RuleValue, RuleValueRefusal,
    },
};
use crate::ControlState;

fn control(enabled: bool, running: bool) -> ControlState {
    ControlState {
        enabled: enabled && !running,
        running,
    }
}

/// The page for `view`; `remedy` is what a client offers beside a failed read.
pub(super) fn page(view: vm::RulesView, remedy: Option<RulesRemedy>) -> RulesPage {
    let held = view.held;
    let runs = |change: vm::RulesChangeKind, id: &str| {
        matches!(&view.work, Some(vm::RulesWork::Writing { change: c, rule: Some(rule) })
            if *c == change && rule == id)
    };
    let offered = |offered: bool, running: bool, enabled: bool| {
        offered.then(|| control(!held && enabled, running))
    };
    RulesPage {
        accounts: view
            .accounts
            .into_iter()
            .map(|account| RulesAccount {
                account_id: account.account_id,
                email: account.email,
                offer: account.offer.into(),
            })
            .collect(),
        selected: view.selected,
        picker: control(!view.picker_held, false),
        state: view.state.into(),
        rules: view
            .rules
            .iter()
            .map(|row| RuleRow {
                id: row.id.clone(),
                key: row.key.clone(),
                name: row.name.clone(),
                summary: row.summary.clone().map(Into::into),
                enabled: row.enabled,
                in_error: row.in_error,
                made_elsewhere: row.made_elsewhere,
                read_only: row.read_only,
                toggle: offered(
                    row.can_toggle,
                    runs(vm::RulesChangeKind::Toggle, &row.id),
                    true,
                ),
                edit: offered(row.can_edit, false, true),
                move_up: offered(
                    row.can_reorder,
                    runs(vm::RulesChangeKind::MoveUp, &row.id),
                    !row.first,
                ),
                move_down: offered(
                    row.can_reorder,
                    runs(vm::RulesChangeKind::MoveDown, &row.id),
                    !row.last,
                ),
                delete: offered(
                    row.can_delete,
                    runs(vm::RulesChangeKind::Delete, &row.id),
                    true,
                ),
            })
            .collect(),
        inactive: view.inactive,
        add: offered(view.can_add, false, true),
        refresh: control(!held, matches!(view.work, Some(vm::RulesWork::Reading))),
        remedy,
        outcome: view.outcome.map(Into::into),
        editor_open: view.editor_open,
        focus_after_editor: view.focus_after_editor,
        focus_pending: view.focus_pending,
    }
}

/// The editor for `view`.
pub(super) fn editor(view: vm::RuleEditorView) -> RuleEditor {
    let rows = |rows: Vec<vm::RuleConditionRowView>| rows.into_iter().map(Into::into).collect();
    RuleEditor {
        account_id: view.account_id,
        is_new: view.is_new,
        name: view.name,
        name_refusal: view.name_refusal.map(Into::into),
        enabled: view.enabled,
        stop: view.stop,
        stop_expert: view.stop_expert,
        match_any: view.match_any,
        conditions: rows(view.conditions),
        exceptions: view.exceptions.map(rows),
        actions: view
            .actions
            .into_iter()
            .map(|row| RuleActionRow {
                kind: row.kind.into(),
                takes_folder: row.takes_folder,
                folder: row.folder,
                needs_folder: row.needs_folder,
                folder_name: row.folder_name,
                folder_path: row.folder_path,
                folder_role: row.folder_role.map(Into::into),
                folder_gone: row.folder_gone,
                takes_labels: row.takes_labels,
                labels: row.labels.into_iter().map(Into::into).collect(),
                needs_label: row.needs_label,
                can_add_label: row.can_add_label,
                can_remove_label: row.can_remove_label,
                addresses: row.addresses.into_iter().map(Into::into).collect(),
                can_add_address: row.can_add_address,
                can_remove_address: row.can_remove_address,
                destructive: row.destructive,
                kinds: row.kinds.into_iter().map(Into::into).collect(),
            })
            .collect(),
        condition_kinds: view.condition_kinds.into_iter().map(Into::into).collect(),
        exception_kinds: view.exception_kinds.into_iter().map(Into::into).collect(),
        action_kinds: view.action_kinds.into_iter().map(Into::into).collect(),
        expert_condition_kinds: view
            .expert_condition_kinds
            .into_iter()
            .map(Into::into)
            .collect(),
        expert_action_kinds: view
            .expert_action_kinds
            .into_iter()
            .map(Into::into)
            .collect(),
        preview: view.preview.into(),
        save_asks: view.save_asks.map(|question| match question {
            vm::RuleSaveQuestion::DeletesMail => RuleSaveQuestion::DeletesMail,
        }),
        labels: view
            .labels
            .into_iter()
            .map(|look| RuleLabel::from(vm::RuleLabel::listed(look)))
            .collect(),
        folders: view.folders.into_iter().map(Into::into).collect(),
        problems: view.problems.into_iter().map(Into::into).collect(),
        no_action: view.no_action,
        add_condition: view.can_add_condition.then(|| control(!view.saving, false)),
        add_exception: view.can_add_exception.then(|| control(!view.saving, false)),
        add_action: view.can_add_action.then(|| control(!view.saving, false)),
        fields: control(!view.saving, false),
        save: control(view.can_save, view.saving),
        cancel: control(true, view.closing),
        outcome: view.outcome.map(Into::into),
        read_failure: view.read_failure.map(Into::into),
    }
}

impl From<vm::RuleConditionRowView> for RuleConditionRow {
    fn from(row: vm::RuleConditionRowView) -> Self {
        Self {
            kind: row.kind.into(),
            operator: row.operator.map(Into::into),
            operators: row.operators.into_iter().map(Into::into).collect(),
            header: row.header.map(Into::into),
            values: row.values.into_iter().map(Into::into).collect(),
            size_unit: row.size_unit.map(Into::into),
            size_amount: row.size_amount,
            can_add_value: row.can_add_value,
            can_remove_value: row.can_remove_value,
        }
    }
}

impl From<vm::RuleValueView> for RuleValue {
    fn from(value: vm::RuleValueView) -> Self {
        Self {
            text: value.text,
            refusal: value.refusal.map(Into::into),
        }
    }
}

impl From<vm::RuleValueRefusal> for RuleValueRefusal {
    fn from(refusal: vm::RuleValueRefusal) -> Self {
        match refusal {
            vm::RuleValueRefusal::Empty => Self::Empty,
            vm::RuleValueRefusal::LineBreak => Self::LineBreak,
            vm::RuleValueRefusal::NotAnAddress => Self::NotAnAddress,
            vm::RuleValueRefusal::NotANumber => Self::NotANumber,
            vm::RuleValueRefusal::NotAHeaderName => Self::NotAHeaderName,
        }
    }
}

impl From<vm::RulesOffer> for RulesOffer {
    fn from(offer: vm::RulesOffer) -> Self {
        match offer {
            vm::RulesOffer::Offered => Self::Offered,
            vm::RulesOffer::NotOffered => Self::NotOffered,
            vm::RulesOffer::NotConnected => Self::NotConnected,
            vm::RulesOffer::NotKnownYet => Self::NotKnownYet,
        }
    }
}

impl From<vm::RulesFailure> for RulesFailure {
    fn from(failure: vm::RulesFailure) -> Self {
        match failure {
            vm::RulesFailure::Unreachable => Self::Unreachable,
            vm::RulesFailure::SignIn => Self::SignIn,
            vm::RulesFailure::NotPermitted => Self::NotPermitted,
            vm::RulesFailure::StorageFull => Self::StorageFull,
            vm::RulesFailure::NotAccepted => Self::NotAccepted,
            vm::RulesFailure::Failed => Self::Failed,
        }
    }
}

impl From<vm::RulesListState> for RulesListState {
    fn from(state: vm::RulesListState) -> Self {
        match state {
            vm::RulesListState::NoAccounts => Self::NoAccounts,
            vm::RulesListState::Loading => Self::Loading,
            vm::RulesListState::NotConnected => Self::NotConnected,
            vm::RulesListState::NotOffered => Self::NotOffered,
            vm::RulesListState::Failed(failure) => Self::Failed {
                failure: failure.into(),
            },
            vm::RulesListState::Listed => Self::Listed,
        }
    }
}

/// Defines the two-way conversion of a kind enum whose variants are named alike on both sides.
macro_rules! both_ways {
    ($ours:ident, $theirs:path, [$($variant:ident),+ $(,)?]) => {
        impl From<$theirs> for $ours {
            fn from(kind: $theirs) -> Self {
                use $theirs as T;
                match kind {
                    $(T::$variant => Self::$variant,)+
                }
            }
        }

        impl From<$ours> for $theirs {
            fn from(kind: $ours) -> Self {
                match kind {
                    $($ours::$variant => Self::$variant,)+
                }
            }
        }
    };
}

both_ways!(
    RuleConditionKind,
    vm::RuleConditionKind,
    [
        From,
        To,
        Cc,
        ToOrCc,
        Subject,
        Body,
        Header,
        SentToMe,
        HasAttachment,
        LargerThan,
        SmallerThan,
        ImportanceHigh,
        ImportanceLow,
    ]
);
both_ways!(
    RuleTextOperator,
    vm::RuleTextOperator,
    [Contains, Is, Words]
);
both_ways!(RuleSizeUnit, vm::RuleSizeUnit, [Kb, Mb]);
both_ways!(
    RuleActionKind,
    vm::RuleActionKind,
    [
        MoveToFolder,
        CopyToFolder,
        MoveToTrash,
        MarkRead,
        Flag,
        ApplyLabel,
        MarkImportanceHigh,
        MarkImportanceLow,
        Forward,
        Redirect,
        Delete,
    ]
);
both_ways!(
    RulesChangeKind,
    vm::RulesChangeKind,
    [Save, Toggle, MoveUp, MoveDown, Delete]
);
both_ways!(RuleKept, vm::RuleKept, [Whole, Reduced, Disabled, NotKept]);
both_ways!(
    RuleElsewhere,
    vm::RuleElsewhere,
    [Untouched, Changed, Removed]
);
both_ways!(
    RuleLossReason,
    vm::RuleLossReason,
    [
        NotExpressible,
        Approximated,
        MissingFolder,
        ForwardNotAllowed,
        LimitExceeded,
        LabelBesideArchive,
        InError,
        OtherServer,
        NotWritten,
        LeftBeside,
    ]
);

impl From<vm::RuleLabel> for RuleLabel {
    fn from(label: vm::RuleLabel) -> Self {
        Self {
            id: label.look.id,
            name: label.look.name,
            known: label.known,
            chosen: label.chosen,
            coloured: label.look.coloured,
            colour: label.look.colour,
            light: label.look.light.into(),
            dark: label.look.dark.into(),
        }
    }
}

impl From<vm::RuleFolder> for RuleFolder {
    fn from(folder: vm::RuleFolder) -> Self {
        Self {
            key: folder.key,
            name: folder.name,
            path: folder.path,
            role: folder.role.map(Into::into),
            depth: folder.depth,
        }
    }
}

impl From<vm::RuleSummary> for RuleSummary {
    fn from(summary: vm::RuleSummary) -> Self {
        let conditions = |list: Vec<vm::RuleConditionSummary>| {
            list.into_iter()
                .map(|condition| RuleConditionSummary {
                    kind: condition.kind.map(Into::into),
                    operator: condition.operator.map(Into::into),
                    header: condition.header,
                    values: condition.values,
                    size_unit: condition.size_unit.map(Into::into),
                    size_amount: condition.size_amount,
                })
                .collect()
        };
        Self {
            match_any: summary.match_any,
            conditions: conditions(summary.conditions),
            exceptions: conditions(summary.exceptions),
            actions: summary
                .actions
                .into_iter()
                .map(|action| RuleActionSummary {
                    kind: action.kind.map(Into::into),
                    takes_folder: action.takes_folder,
                    folder: action.folder.map(Into::into),
                    folder_path: action.folder_path,
                    folder_role: action.folder_role.map(Into::into),
                    addresses: action.addresses,
                    labels: action.labels.into_iter().map(Into::into).collect(),
                })
                .collect(),
            stop: summary.stop,
        }
    }
}

impl From<vm::RuleLoss> for RuleLoss {
    fn from(loss: vm::RuleLoss) -> Self {
        Self {
            part: match loss.part {
                vm::RulePartView::Rule => RulePart::Rule,
                vm::RulePartView::Mode => RulePart::Mode,
                vm::RulePartView::Condition(index) => RulePart::Condition { index },
                vm::RulePartView::Exception(index) => RulePart::Exception { index },
                vm::RulePartView::Action(index) => RulePart::Action { index },
                vm::RulePartView::Stop => RulePart::Stop,
                vm::RulePartView::Enabled => RulePart::Enabled,
                vm::RulePartView::Name => RulePart::Name,
                vm::RulePartView::Order => RulePart::Order,
            },
            reason: loss.reason.into(),
        }
    }
}

impl From<vm::RulesOutcome> for RulesOutcome {
    fn from(outcome: vm::RulesOutcome) -> Self {
        Self {
            serial: outcome.serial,
            change: outcome.change.into(),
            transient: outcome.transient,
            result: match outcome.result {
                vm::RulesResult::Saved { not_kept } => RulesResult::Saved {
                    not_kept: not_kept
                        .into_iter()
                        .map(|row| RuleReceiptRow {
                            position: row.position,
                            name: row.name,
                            kept: row.kept.into(),
                            losses: row.losses.into_iter().map(Into::into).collect(),
                        })
                        .collect(),
                },
                vm::RulesResult::ChangedElsewhere { edited } => RulesResult::ChangedElsewhere {
                    edited: edited.into(),
                },
                vm::RulesResult::MayHaveSaved => RulesResult::MayHaveSaved,
                vm::RulesResult::AccountGone => RulesResult::AccountGone,
                vm::RulesResult::Refused { failure } => RulesResult::Refused {
                    failure: failure.into(),
                },
            },
        }
    }
}
