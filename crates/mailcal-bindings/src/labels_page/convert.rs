//! Putting Settings → Labels together from what the core holds (`docs/labels.md`,
//! `docs/waiting.md`): while a change is written or a read runs, every control is held; a change
//! to one label holds that label's controls.

use mailcal_viewmodel::{labels::LabelPaletteEntry, labels_page as vm};

use super::records::{
    LabelChangeKind, LabelDeleteNote, LabelNameCheck, LabelNameProblem, LabelPaletteColour,
    LabelRow, LabelsAccount, LabelsFailure, LabelsKept, LabelsListState, LabelsOffer,
    LabelsOutcome, LabelsPage, LabelsResult, LabelsWork,
};
use crate::ControlState;

fn offered(offered: bool, enabled: bool) -> Option<ControlState> {
    offered.then_some(ControlState {
        enabled,
        running: false,
    })
}

/// The page for `view`.
pub(super) fn page(view: vm::LabelsView) -> LabelsPage {
    let held = view.held;
    LabelsPage {
        accounts: view
            .accounts
            .into_iter()
            .map(|account| LabelsAccount {
                account_id: account.account_id,
                email: account.email,
                offer: account.offer.into(),
            })
            .collect(),
        selected: view.selected,
        picker: ControlState {
            enabled: !view.picker_held,
            running: false,
        },
        refresh: ControlState {
            enabled: !held,
            running: view.work == Some(vm::LabelsWork::Reading),
        },
        state: view.state.into(),
        labels: view
            .labels
            .into_iter()
            .map(|row| {
                let free = !held && !row.waiting;
                LabelRow {
                    look: row.look.into(),
                    waiting: row.waiting,
                    rename: offered(row.can_rename, free),
                    recolour: offered(row.can_recolour, free),
                    delete: offered(row.can_delete, free),
                }
            })
            .collect(),
        creating: view.creating,
        add: offered(
            view.can_add || view.state == vm::LabelsListState::Listed,
            view.can_add,
        ),
        colours: view.colours.into_iter().map(palette_colour).collect(),
        max_name_len: view.max_name_len.and_then(|max| u32::try_from(max).ok()),
        kept: view.kept.into(),
        delete_note: view.delete_note.into(),
        work: view.work.map(Into::into),
        outcome: view.outcome.map(Into::into),
    }
}

fn palette_colour(entry: LabelPaletteEntry) -> LabelPaletteColour {
    LabelPaletteColour {
        colour: entry.colour,
        light: entry.light.into(),
        dark: entry.dark.into(),
    }
}

/// The answer to a name check.
pub(super) fn name_check(check: Result<(), vm::LabelNameProblem>) -> LabelNameCheck {
    match check {
        Ok(()) => LabelNameCheck::Valid,
        Err(problem) => LabelNameCheck::Refused {
            problem: problem.into(),
        },
    }
}

impl From<vm::LabelsOffer> for LabelsOffer {
    fn from(offer: vm::LabelsOffer) -> Self {
        match offer {
            vm::LabelsOffer::Offered => Self::Offered,
            vm::LabelsOffer::NotOffered => Self::NotOffered,
            vm::LabelsOffer::NotConnected => Self::NotConnected,
            vm::LabelsOffer::NotKnownYet => Self::NotKnownYet,
        }
    }
}

impl From<vm::LabelsListState> for LabelsListState {
    fn from(state: vm::LabelsListState) -> Self {
        match state {
            vm::LabelsListState::NoAccounts => Self::NoAccounts,
            vm::LabelsListState::Loading => Self::Loading,
            vm::LabelsListState::NotConnected => Self::NotConnected,
            vm::LabelsListState::NotOffered => Self::NotOffered,
            vm::LabelsListState::Failed => Self::Failed,
            vm::LabelsListState::Listed => Self::Listed,
        }
    }
}

impl From<vm::LabelsKept> for LabelsKept {
    fn from(kept: vm::LabelsKept) -> Self {
        match kept {
            vm::LabelsKept::Account => Self::Account,
            vm::LabelsKept::Device => Self::Device,
        }
    }
}

impl From<vm::LabelDeleteNote> for LabelDeleteNote {
    fn from(note: vm::LabelDeleteNote) -> Self {
        match note {
            vm::LabelDeleteNote::Plain => Self::Plain,
            vm::LabelDeleteNote::SublabelsStay => Self::SublabelsStay,
            vm::LabelDeleteNote::EventsAndContacts => Self::EventsAndContacts,
            vm::LabelDeleteNote::ForgetsDeviceName => Self::ForgetsDeviceName,
        }
    }
}

impl From<vm::LabelChangeKind> for LabelChangeKind {
    fn from(kind: vm::LabelChangeKind) -> Self {
        match kind {
            vm::LabelChangeKind::Create => Self::Create,
            vm::LabelChangeKind::Rename => Self::Rename,
            vm::LabelChangeKind::Recolour => Self::Recolour,
            vm::LabelChangeKind::Delete => Self::Delete,
        }
    }
}

impl From<vm::LabelNameProblem> for LabelNameProblem {
    fn from(problem: vm::LabelNameProblem) -> Self {
        match problem {
            vm::LabelNameProblem::Blank => Self::Blank,
            vm::LabelNameProblem::Padded => Self::Padded,
            vm::LabelNameProblem::TooLong { max } => Self::TooLong {
                max: u32::try_from(max).unwrap_or(u32::MAX),
            },
            vm::LabelNameProblem::Taken => Self::Taken,
            vm::LabelNameProblem::CaseOnly => Self::CaseOnly,
            vm::LabelNameProblem::Reserved => Self::Reserved,
            vm::LabelNameProblem::Unusable => Self::Unusable,
        }
    }
}

impl From<vm::LabelsFailure> for LabelsFailure {
    fn from(failure: vm::LabelsFailure) -> Self {
        match failure {
            vm::LabelsFailure::Unreachable => Self::Unreachable,
            vm::LabelsFailure::SignIn => Self::SignIn,
            vm::LabelsFailure::NotPermitted => Self::NotPermitted,
            vm::LabelsFailure::Failed => Self::Failed,
        }
    }
}

impl From<vm::LabelsResult> for LabelsResult {
    fn from(result: vm::LabelsResult) -> Self {
        match result {
            vm::LabelsResult::Done => Self::Done,
            vm::LabelsResult::Queued => Self::Queued,
            vm::LabelsResult::Refused(problem) => Self::Refused {
                problem: problem.into(),
            },
            vm::LabelsResult::NameTaken => Self::NameTaken,
            vm::LabelsResult::ChangedElsewhere => Self::ChangedElsewhere,
            vm::LabelsResult::MayHaveSaved => Self::MayHaveSaved,
            vm::LabelsResult::Failed(failure) => Self::Failed {
                failure: failure.into(),
            },
            vm::LabelsResult::AccountGone => Self::AccountGone,
        }
    }
}

impl From<vm::LabelsOutcome> for LabelsOutcome {
    fn from(outcome: vm::LabelsOutcome) -> Self {
        Self {
            serial: outcome.serial,
            change: outcome.change.into(),
            result: outcome.result.into(),
            transient: outcome.transient,
            from_picker: outcome.from_picker,
        }
    }
}

impl From<vm::LabelsWork> for LabelsWork {
    fn from(work: vm::LabelsWork) -> Self {
        match work {
            vm::LabelsWork::Reading => Self::Reading,
            vm::LabelsWork::Writing(change) => Self::Writing {
                change: change.into(),
            },
        }
    }
}
