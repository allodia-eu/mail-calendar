//! Labels in words: every refusal, outcome and state the core's records carry
//! (`docs/labels.md`), worded from the catalog. The core decides what each one is; this file only
//! says it. Shared by Settings → Labels and the label picker, which refuse a name for the same
//! reasons.

use mailcal_bindings::{
    LabelChangeKind, LabelDeleteNote, LabelNameProblem, LabelsFailure, LabelsOffer, LabelsOutcome,
    LabelsResult,
};

use crate::l10n;

/// Why a name cannot be given to a label.
pub(crate) fn name_problem(problem: LabelNameProblem) -> String {
    match problem {
        LabelNameProblem::Blank => l10n::labels_name_blank().to_owned(),
        LabelNameProblem::Padded => l10n::labels_name_padded().to_owned(),
        LabelNameProblem::TooLong { max } => l10n::labels_name_too_long(&max.to_string()),
        LabelNameProblem::Taken => l10n::labels_name_taken().to_owned(),
        LabelNameProblem::CaseOnly => l10n::labels_name_case_only().to_owned(),
        LabelNameProblem::Reserved => l10n::labels_name_reserved().to_owned(),
        LabelNameProblem::Unusable => l10n::labels_name_unusable().to_owned(),
    }
}

/// What the account picker says beside an account that does not offer labels; nothing for one
/// that does.
pub(crate) fn offer(offer: LabelsOffer) -> Option<&'static str> {
    match offer {
        LabelsOffer::Offered => None,
        LabelsOffer::NotOffered => Some(l10n::labels_offer_not_offered()),
        LabelsOffer::NotConnected => Some(l10n::labels_offer_not_connected()),
        LabelsOffer::NotKnownYet => Some(l10n::labels_offer_not_known_yet()),
    }
}

fn failure(failure: LabelsFailure) -> &'static str {
    match failure {
        LabelsFailure::Unreachable => l10n::labels_outcome_unreachable(),
        LabelsFailure::SignIn => l10n::labels_outcome_sign_in(),
        LabelsFailure::NotPermitted => l10n::labels_outcome_not_permitted(),
        LabelsFailure::Failed => l10n::labels_outcome_failed(),
    }
}

/// What a change came to.
pub(crate) fn outcome(outcome: &LabelsOutcome) -> String {
    match outcome.result {
        LabelsResult::Done => match outcome.change {
            LabelChangeKind::Create => l10n::labels_outcome_created(),
            LabelChangeKind::Rename => l10n::labels_outcome_renamed(),
            LabelChangeKind::Recolour => l10n::labels_outcome_recoloured(),
            LabelChangeKind::Delete => l10n::labels_outcome_deleted(),
        }
        .to_owned(),
        LabelsResult::Queued => l10n::labels_outcome_queued().to_owned(),
        LabelsResult::MayHaveSaved => l10n::labels_outcome_may_have_saved().to_owned(),
        LabelsResult::Refused { problem } => name_problem(problem),
        LabelsResult::NameTaken => l10n::labels_name_taken().to_owned(),
        LabelsResult::ChangedElsewhere => l10n::labels_outcome_changed_elsewhere().to_owned(),
        LabelsResult::Failed { failure: why } => failure(why).to_owned(),
        LabelsResult::AccountGone => l10n::labels_outcome_account_gone().to_owned(),
    }
}

/// Whether an outcome reports something that did not go as asked, which is drawn as an error.
pub(crate) fn is_failure(outcome: &LabelsOutcome) -> bool {
    !matches!(outcome.result, LabelsResult::Done | LabelsResult::Queued)
}

/// What a delete says besides that the label comes off every message and the mail stays.
pub(crate) fn delete_note(note: LabelDeleteNote) -> Option<&'static str> {
    match note {
        LabelDeleteNote::Plain => None,
        LabelDeleteNote::SublabelsStay => Some(l10n::labels_delete_sublabels_stay()),
        LabelDeleteNote::EventsAndContacts => Some(l10n::labels_delete_events_contacts()),
        LabelDeleteNote::ForgetsDeviceName => Some(l10n::labels_delete_device()),
    }
}

#[cfg(test)]
mod tests {
    use mailcal_bindings::{
        LabelChangeKind, LabelDeleteNote, LabelNameProblem, LabelsFailure, LabelsOutcome,
        LabelsResult,
    };

    use super::{delete_note, is_failure, name_problem, outcome};
    use crate::l10n;

    fn came_to(change: LabelChangeKind, result: LabelsResult) -> LabelsOutcome {
        LabelsOutcome {
            serial: 1,
            change,
            result,
            transient: true,
            from_picker: false,
        }
    }

    #[test]
    fn a_name_too_long_says_how_long_it_may_be() {
        assert_eq!(
            name_problem(LabelNameProblem::TooLong { max: 40 }),
            l10n::labels_name_too_long("40")
        );
        assert_eq!(
            name_problem(LabelNameProblem::Reserved),
            l10n::labels_name_reserved()
        );
    }

    #[test]
    fn a_change_that_was_made_says_which_one_and_is_no_failure() {
        let done = |change| came_to(change, LabelsResult::Done);
        assert_eq!(
            outcome(&done(LabelChangeKind::Create)),
            l10n::labels_outcome_created()
        );
        assert_eq!(
            outcome(&done(LabelChangeKind::Delete)),
            l10n::labels_outcome_deleted()
        );
        assert!(!is_failure(&done(LabelChangeKind::Rename)));
        assert!(!is_failure(&came_to(
            LabelChangeKind::Rename,
            LabelsResult::Queued
        )));
    }

    #[test]
    fn a_change_the_account_would_not_take_is_an_error_in_its_own_words() {
        let refused = came_to(
            LabelChangeKind::Rename,
            LabelsResult::Failed {
                failure: LabelsFailure::SignIn,
            },
        );
        assert_eq!(outcome(&refused), l10n::labels_outcome_sign_in());
        assert!(is_failure(&refused));
        let taken = came_to(LabelChangeKind::Create, LabelsResult::NameTaken);
        assert_eq!(outcome(&taken), l10n::labels_name_taken());
        assert!(is_failure(&taken));
        let unknown = came_to(LabelChangeKind::Create, LabelsResult::MayHaveSaved);
        assert_eq!(outcome(&unknown), l10n::labels_outcome_may_have_saved());
        assert!(is_failure(&unknown), "it stays until it is read");
    }

    #[test]
    fn a_delete_adds_only_the_note_the_core_names() {
        assert_eq!(delete_note(LabelDeleteNote::Plain), None);
        assert_eq!(
            delete_note(LabelDeleteNote::ForgetsDeviceName),
            Some(l10n::labels_delete_device())
        );
    }
}
