// Labels in words (docs/labels.md rules 16, 17 and 20): every refusal, outcome, offer and delete
// note the core can carry has words, from the catalog. Plain functions over the core's records;
// nothing loads the cdylib.
package eu.allodia.mailcal

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import uniffi.mailcal_bindings.LabelChangeKind
import uniffi.mailcal_bindings.LabelDeleteNote
import uniffi.mailcal_bindings.LabelNameProblem
import uniffi.mailcal_bindings.LabelsAccount
import uniffi.mailcal_bindings.LabelsFailure
import uniffi.mailcal_bindings.LabelsOffer
import uniffi.mailcal_bindings.LabelsOutcome
import uniffi.mailcal_bindings.LabelsResult

@RunWith(RobolectricTestRunner::class)
class LabelsWordsTest {
    private val ctx = RuntimeEnvironment.getApplication()

    private fun outcome(result: LabelsResult, change: LabelChangeKind = LabelChangeKind.CREATE, transient: Boolean = false) =
        LabelsOutcome(serial = 3uL, change = change, result = result, transient = transient, fromPicker = false)

    @Test
    fun an_account_is_its_address_and_what_it_offers_where_that_is_not_labels() {
        fun account(offer: LabelsOffer) = LabelsWords.account(ctx, LabelsAccount("a", "ada@test.local", offer))
        assertEquals("ada@test.local", account(LabelsOffer.OFFERED))
        assertEquals("ada@test.local · ${L10n.labels_offer_not_offered(ctx)}", account(LabelsOffer.NOT_OFFERED))
        assertEquals("ada@test.local · ${L10n.labels_offer_not_connected(ctx)}", account(LabelsOffer.NOT_CONNECTED))
        assertEquals("ada@test.local · ${L10n.labels_offer_not_known_yet(ctx)}", account(LabelsOffer.NOT_KNOWN_YET))
    }

    @Test
    fun each_refusal_of_a_name_has_its_own_words() {
        val said = listOf(
            LabelNameProblem.Blank to L10n.labels_name_blank(ctx),
            LabelNameProblem.Padded to L10n.labels_name_padded(ctx),
            LabelNameProblem.TooLong(40u) to L10n.labels_name_too_long(ctx, "40"),
            LabelNameProblem.Taken to L10n.labels_name_taken(ctx),
            LabelNameProblem.CaseOnly to L10n.labels_name_case_only(ctx),
            LabelNameProblem.Reserved to L10n.labels_name_reserved(ctx),
            LabelNameProblem.Unusable to L10n.labels_name_unusable(ctx),
        )
        said.forEach { (problem, words) -> assertEquals(words, LabelsWords.problem(ctx, problem)) }
        assertEquals(said.size, said.map { it.second }.toSet().size)
    }

    @Test
    fun a_done_change_says_which_change_it_was() {
        assertEquals(L10n.labels_outcome_created(ctx), LabelsWords.outcome(ctx, outcome(LabelsResult.Done)))
        assertEquals(
            L10n.labels_outcome_renamed(ctx),
            LabelsWords.outcome(ctx, outcome(LabelsResult.Done, LabelChangeKind.RENAME)),
        )
        assertEquals(
            L10n.labels_outcome_recoloured(ctx),
            LabelsWords.outcome(ctx, outcome(LabelsResult.Done, LabelChangeKind.RECOLOUR)),
        )
        assertEquals(
            L10n.labels_outcome_deleted(ctx),
            LabelsWords.outcome(ctx, outcome(LabelsResult.Done, LabelChangeKind.DELETE)),
        )
    }

    @Test
    fun a_refused_change_says_what_the_check_would_have() {
        val refused = outcome(LabelsResult.Refused(LabelNameProblem.Reserved))
        assertEquals(L10n.labels_name_reserved(ctx), LabelsWords.outcome(ctx, refused))
        assertEquals(L10n.labels_name_taken(ctx), LabelsWords.outcome(ctx, outcome(LabelsResult.NameTaken)))
    }

    @Test
    fun an_account_that_did_not_take_the_change_says_why() {
        fun failed(failure: LabelsFailure) = LabelsWords.outcome(ctx, outcome(LabelsResult.Failed(failure)))
        assertEquals(L10n.labels_outcome_unreachable(ctx), failed(LabelsFailure.UNREACHABLE))
        assertEquals(L10n.labels_outcome_sign_in(ctx), failed(LabelsFailure.SIGN_IN))
        assertEquals(L10n.labels_outcome_not_permitted(ctx), failed(LabelsFailure.NOT_PERMITTED))
        assertEquals(L10n.labels_outcome_failed(ctx), failed(LabelsFailure.FAILED))
        assertEquals(L10n.labels_outcome_queued(ctx), LabelsWords.outcome(ctx, outcome(LabelsResult.Queued)))
        assertEquals(L10n.labels_outcome_may_have_saved(ctx), LabelsWords.outcome(ctx, outcome(LabelsResult.MayHaveSaved)))
        assertEquals(L10n.labels_outcome_changed_elsewhere(ctx), LabelsWords.outcome(ctx, outcome(LabelsResult.ChangedElsewhere)))
        assertEquals(L10n.labels_outcome_account_gone(ctx), LabelsWords.outcome(ctx, outcome(LabelsResult.AccountGone)))
    }

    @Test
    fun only_a_change_that_did_not_go_as_asked_is_drawn_as_an_error() {
        assertFalse(LabelsWords.isFailure(outcome(LabelsResult.Done)))
        assertFalse(LabelsWords.isFailure(outcome(LabelsResult.Queued)))
        assertTrue(LabelsWords.isFailure(outcome(LabelsResult.NameTaken)))
        assertTrue(LabelsWords.isFailure(outcome(LabelsResult.ChangedElsewhere)))
        assertTrue(LabelsWords.isFailure(outcome(LabelsResult.MayHaveSaved)))
        assertTrue(LabelsWords.isFailure(outcome(LabelsResult.Failed(LabelsFailure.FAILED))))
        val said = LabelsWords.said(ctx, outcome(LabelsResult.Done, transient = true))
        assertEquals(3uL, said.serial)
        assertTrue(said.transient)
    }

    @Test
    fun a_delete_says_the_mail_stays_and_then_what_the_account_adds() {
        val base = L10n.labels_delete_message(ctx)
        assertEquals(base, LabelsWords.deleteMessage(ctx, LabelDeleteNote.PLAIN))
        assertEquals(
            "$base ${L10n.labels_delete_sublabels_stay(ctx)}",
            LabelsWords.deleteMessage(ctx, LabelDeleteNote.SUBLABELS_STAY),
        )
        assertEquals(
            "$base ${L10n.labels_delete_events_contacts(ctx)}",
            LabelsWords.deleteMessage(ctx, LabelDeleteNote.EVENTS_AND_CONTACTS),
        )
        assertEquals(
            "$base ${L10n.labels_delete_device(ctx)}",
            LabelsWords.deleteMessage(ctx, LabelDeleteNote.FORGETS_DEVICE_NAME),
        )
    }
}
