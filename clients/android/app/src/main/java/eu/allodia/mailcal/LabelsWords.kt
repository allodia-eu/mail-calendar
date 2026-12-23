// Labels in words: every offer, refusal, outcome and delete note the core's records carry, worded
// from the catalog (docs/labels.md). The core decides what each one is; this file only says it.
package eu.allodia.mailcal

import android.content.Context
import uniffi.mailcal_bindings.LabelChangeKind
import uniffi.mailcal_bindings.LabelDeleteNote
import uniffi.mailcal_bindings.LabelNameProblem
import uniffi.mailcal_bindings.LabelsAccount
import uniffi.mailcal_bindings.LabelsFailure
import uniffi.mailcal_bindings.LabelsOffer
import uniffi.mailcal_bindings.LabelsOutcome
import uniffi.mailcal_bindings.LabelsResult

internal object LabelsWords {
    /** Between parts of one line: an account and its offer. */
    private const val BETWEEN = " · "

    /** What the picker says beside an account that offers no labels now; nothing for one that does. */
    fun offer(ctx: Context, offer: LabelsOffer): String? = when (offer) {
        LabelsOffer.OFFERED -> null
        LabelsOffer.NOT_OFFERED -> L10n.labels_offer_not_offered(ctx)
        LabelsOffer.NOT_CONNECTED -> L10n.labels_offer_not_connected(ctx)
        LabelsOffer.NOT_KNOWN_YET -> L10n.labels_offer_not_known_yet(ctx)
    }

    /** An account as the picker lists it: its address, and what it offers where that is not labels. */
    fun account(ctx: Context, account: LabelsAccount): String =
        offer(ctx, account.offer)?.let { "${account.email}$BETWEEN$it" } ?: account.email

    /** Why a name cannot be given to a label (docs/labels.md rule 16). */
    fun problem(ctx: Context, problem: LabelNameProblem): String = when (problem) {
        LabelNameProblem.Blank -> L10n.labels_name_blank(ctx)
        LabelNameProblem.Padded -> L10n.labels_name_padded(ctx)
        is LabelNameProblem.TooLong -> L10n.labels_name_too_long(ctx, problem.max.toString())
        LabelNameProblem.Taken -> L10n.labels_name_taken(ctx)
        LabelNameProblem.CaseOnly -> L10n.labels_name_case_only(ctx)
        LabelNameProblem.Reserved -> L10n.labels_name_reserved(ctx)
        LabelNameProblem.Unusable -> L10n.labels_name_unusable(ctx)
    }

    private fun failure(ctx: Context, failure: LabelsFailure): String = when (failure) {
        LabelsFailure.UNREACHABLE -> L10n.labels_outcome_unreachable(ctx)
        LabelsFailure.SIGN_IN -> L10n.labels_outcome_sign_in(ctx)
        LabelsFailure.NOT_PERMITTED -> L10n.labels_outcome_not_permitted(ctx)
        LabelsFailure.FAILED -> L10n.labels_outcome_failed(ctx)
    }

    /** What a change came to, a line. */
    fun outcome(ctx: Context, outcome: LabelsOutcome): String = when (val result = outcome.result) {
        LabelsResult.Done -> when (outcome.change) {
            LabelChangeKind.CREATE -> L10n.labels_outcome_created(ctx)
            LabelChangeKind.RENAME -> L10n.labels_outcome_renamed(ctx)
            LabelChangeKind.RECOLOUR -> L10n.labels_outcome_recoloured(ctx)
            LabelChangeKind.DELETE -> L10n.labels_outcome_deleted(ctx)
        }
        LabelsResult.Queued -> L10n.labels_outcome_queued(ctx)
        LabelsResult.MayHaveSaved -> L10n.labels_outcome_may_have_saved(ctx)
        is LabelsResult.Refused -> problem(ctx, result.problem)
        LabelsResult.NameTaken -> L10n.labels_name_taken(ctx)
        LabelsResult.ChangedElsewhere -> L10n.labels_outcome_changed_elsewhere(ctx)
        is LabelsResult.Failed -> failure(ctx, result.failure)
        LabelsResult.AccountGone -> L10n.labels_outcome_account_gone(ctx)
    }

    fun said(ctx: Context, outcome: LabelsOutcome) =
        SaidOutcome(outcome.serial, listOf(outcome(ctx, outcome)), outcome.transient, isFailure(outcome))

    /** Whether an outcome reports something that did not go as asked, which is drawn as an error. */
    fun isFailure(outcome: LabelsOutcome): Boolean = when (outcome.result) {
        LabelsResult.Done, LabelsResult.Queued -> false
        is LabelsResult.Refused, LabelsResult.NameTaken, LabelsResult.ChangedElsewhere,
        LabelsResult.MayHaveSaved, is LabelsResult.Failed, LabelsResult.AccountGone,
        -> true
    }

    /** The question before a delete: the label comes off every message, then what the account adds. */
    fun deleteMessage(ctx: Context, note: LabelDeleteNote): String {
        val more = when (note) {
            LabelDeleteNote.PLAIN -> null
            LabelDeleteNote.SUBLABELS_STAY -> L10n.labels_delete_sublabels_stay(ctx)
            LabelDeleteNote.EVENTS_AND_CONTACTS -> L10n.labels_delete_events_contacts(ctx)
            LabelDeleteNote.FORGETS_DEVICE_NAME -> L10n.labels_delete_device(ctx)
        }
        return listOfNotNull(L10n.labels_delete_message(ctx), more).joinToString(" ")
    }
}
