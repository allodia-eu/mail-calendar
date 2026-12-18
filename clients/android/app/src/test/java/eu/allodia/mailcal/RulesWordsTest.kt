// Settings → Rules in words (docs/mail-rules.md rule 5): each part of a summary is a kind with its
// values, never a sentence, worded from the catalog in the shape the Linux client gives it, and
// every reason and outcome the core can carry has words. Plain functions over the core's records;
// nothing loads the cdylib.
package eu.allodia.mailcal

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import uniffi.mailcal_bindings.FolderRole
import uniffi.mailcal_bindings.RuleActionKind
import uniffi.mailcal_bindings.RuleActionSummary
import uniffi.mailcal_bindings.RuleConditionKind
import uniffi.mailcal_bindings.RuleConditionSummary
import uniffi.mailcal_bindings.RuleElsewhere
import uniffi.mailcal_bindings.RuleFolder
import uniffi.mailcal_bindings.RuleKept
import uniffi.mailcal_bindings.RuleLabel
import uniffi.mailcal_bindings.RuleLoss
import uniffi.mailcal_bindings.RuleLossReason
import uniffi.mailcal_bindings.RulePart
import uniffi.mailcal_bindings.RuleReceiptRow
import uniffi.mailcal_bindings.RuleSizeUnit
import uniffi.mailcal_bindings.RuleSummary
import uniffi.mailcal_bindings.RuleTextOperator
import uniffi.mailcal_bindings.RuleValueRefusal
import uniffi.mailcal_bindings.RulesAccount
import uniffi.mailcal_bindings.RulesChangeKind
import uniffi.mailcal_bindings.RulesFailure
import uniffi.mailcal_bindings.RulesOffer
import uniffi.mailcal_bindings.RulesOutcome
import uniffi.mailcal_bindings.RulesResult
import uniffi.mailcal_bindings.Swatch

internal fun ruleCondition(
    kind: RuleConditionKind?,
    vararg values: String,
    operator: RuleTextOperator? = RuleTextOperator.CONTAINS,
    header: String? = null,
    sizeAmount: ULong? = null,
    sizeUnit: RuleSizeUnit? = if (sizeAmount != null) RuleSizeUnit.KB else null,
) = RuleConditionSummary(
    kind = kind,
    operator = operator,
    header = header,
    values = values.toList(),
    sizeUnit = sizeUnit,
    sizeAmount = sizeAmount,
)

internal fun ruleLabel(name: String) = RuleLabel(
    id = "category:$name",
    name = name,
    known = true,
    chosen = true,
    coloured = false,
    colour = null,
    light = Swatch("#eeeeee", "#111111", "#cccccc"),
    dark = Swatch("#eeeeee", "#111111", "#cccccc"),
)

internal fun ruleAction(
    kind: RuleActionKind?,
    folder: RuleFolder? = null,
    folderPath: String? = null,
    addresses: List<String> = emptyList(),
    takesFolder: Boolean = folder != null || folderPath != null,
    folderRole: FolderRole? = null,
    labels: List<RuleLabel> = emptyList(),
) = RuleActionSummary(
    kind = kind,
    takesFolder = takesFolder,
    folder = folder,
    folderPath = folderPath,
    folderRole = folderRole,
    addresses = addresses,
    labels = labels,
)

internal val ARCHIVE_FOLDER =
    RuleFolder(key = "archive", name = "Archief", path = "Archief", role = FolderRole.ARCHIVE, depth = 0u)
internal val RECEIPTS_FOLDER =
    RuleFolder(key = "receipts", name = "Receipts", path = "Finance / Receipts", role = null, depth = 1u)

@RunWith(RobolectricTestRunner::class)
class RulesWordsTest {
    private val ctx = RuntimeEnvironment.getApplication()

    private fun summary(
        conditions: List<RuleConditionSummary> = emptyList(),
        exceptions: List<RuleConditionSummary> = emptyList(),
        actions: List<RuleActionSummary> = listOf(ruleAction(RuleActionKind.MARK_READ)),
        matchAny: Boolean = false,
        stop: Boolean = false,
    ) = RuleSummary(matchAny = matchAny, conditions = conditions, exceptions = exceptions, actions = actions, stop = stop)

    @Test
    fun a_condition_is_its_kind_header_operator_and_values_joined_by_or() {
        assertEquals(
            "From contains ada@test.local or grace@test.local",
            RulesWords.condition(ctx, ruleCondition(RuleConditionKind.FROM, "ada@test.local", "grace@test.local")),
        )
        assertEquals(
            "Header field X-Spam is yes",
            RulesWords.condition(
                ctx,
                ruleCondition(RuleConditionKind.HEADER, "yes", operator = RuleTextOperator.IS, header = "X-Spam"),
            ),
        )
        assertEquals(
            "Larger than 512 KB",
            RulesWords.condition(ctx, ruleCondition(RuleConditionKind.LARGER_THAN, "512", operator = null, sizeAmount = 512uL)),
        )
        assertEquals(
            "Larger than 5 MB",
            RulesWords.condition(
                ctx,
                ruleCondition(RuleConditionKind.LARGER_THAN, "5", operator = null, sizeAmount = 5uL, sizeUnit = RuleSizeUnit.MB),
            ),
        )
        assertEquals(
            "Has an attachment",
            RulesWords.condition(ctx, ruleCondition(RuleConditionKind.HAS_ATTACHMENT, operator = null)),
        )
        assertEquals(
            "A condition this app cannot show",
            RulesWords.condition(ctx, ruleCondition(null, "anything")),
        )
    }

    @Test
    fun every_condition_kind_and_operator_has_words() {
        for (kind in RuleConditionKind.entries) assertTrue(RulesWords.conditionKind(ctx, kind).isNotBlank())
        for (operator in RuleTextOperator.entries) assertTrue(RulesWords.operator(ctx, operator).isNotBlank())
        for (kind in RuleActionKind.entries) assertTrue(RulesWords.actionKind(ctx, kind).isNotBlank())
    }

    @Test
    fun an_action_names_its_folder_by_role_or_name_else_the_path_the_rule_names() {
        assertEquals("Move to folder Archive", RulesWords.action(ctx, ruleAction(RuleActionKind.MOVE_TO_FOLDER, ARCHIVE_FOLDER)))
        assertEquals(
            "a summary names a folder with the folders it sits inside",
            "Copy to folder Finance / Receipts",
            RulesWords.action(ctx, ruleAction(RuleActionKind.COPY_TO_FOLDER, RECEIPTS_FOLDER)),
        )
        assertEquals(
            "Move to folder Old/Lists",
            RulesWords.action(ctx, ruleAction(RuleActionKind.MOVE_TO_FOLDER, folderPath = "Old/Lists")),
        )
        assertEquals(
            "Forward to ada@test.local, grace@test.local",
            RulesWords.action(ctx, ruleAction(RuleActionKind.FORWARD, addresses = listOf("ada@test.local", "grace@test.local"))),
        )
        assertEquals(
            "Apply label Work, Receipts",
            RulesWords.action(ctx, ruleAction(RuleActionKind.APPLY_LABEL, labels = listOf(ruleLabel("Work"), ruleLabel("Receipts")))),
        )
        assertEquals(
            "Move to folder Archive",
            RulesWords.action(ctx, ruleAction(RuleActionKind.MOVE_TO_FOLDER, folderRole = FolderRole.ARCHIVE, takesFolder = true)),
        )
        assertEquals(
            "Move to folder a folder this account no longer has",
            RulesWords.action(ctx, ruleAction(RuleActionKind.MOVE_TO_FOLDER, takesFolder = true)),
        )
        assertEquals("Mark as read", RulesWords.action(ctx, ruleAction(RuleActionKind.MARK_READ)))
        assertEquals("An action this app cannot show", RulesWords.action(ctx, ruleAction(null)))
    }

    @Test
    fun a_summary_says_every_message_when_and_then() {
        assertEquals(listOf("Every message", "Then: Mark as read"), RulesWords.summary(ctx, summary()))
        assertEquals(
            listOf("When: Subject contains invoice", "Then: Move to folder Archive"),
            RulesWords.summary(
                ctx,
                summary(
                    conditions = listOf(ruleCondition(RuleConditionKind.SUBJECT, "invoice")),
                    actions = listOf(ruleAction(RuleActionKind.MOVE_TO_FOLDER, ARCHIVE_FOLDER)),
                ),
            ),
        )
    }

    @Test
    fun a_summary_says_how_several_conditions_combine_the_exceptions_and_stop() {
        val two = listOf(
            ruleCondition(RuleConditionKind.FROM, "ada@test.local"),
            ruleCondition(RuleConditionKind.SENT_TO_ME, operator = null),
        )
        val actions = listOf(ruleAction(RuleActionKind.FLAG), ruleAction(RuleActionKind.MARK_READ))
        assertEquals(
            listOf(
                "All of these: From contains ada@test.local · Sent to me",
                "Except when: Subject contains newsletter",
                "Then: Flag · Mark as read, then stop",
            ),
            RulesWords.summary(
                ctx,
                summary(
                    conditions = two,
                    exceptions = listOf(ruleCondition(RuleConditionKind.SUBJECT, "newsletter")),
                    actions = actions,
                    stop = true,
                ),
            ),
        )
        assertEquals(
            "Any of these: From contains ada@test.local · Sent to me",
            RulesWords.summary(ctx, summary(conditions = two, matchAny = true)).first(),
        )
    }

    @Test
    fun an_account_says_what_it_offers_only_when_it_is_not_rules() {
        assertEquals("ada@test.local", RulesWords.account(ctx, RulesAccount("a", "ada@test.local", RulesOffer.OFFERED)))
        assertEquals(
            "ada@test.local · Rules not available",
            RulesWords.account(ctx, RulesAccount("a", "ada@test.local", RulesOffer.NOT_OFFERED)),
        )
        assertEquals(
            "ada@test.local · Not connected",
            RulesWords.account(ctx, RulesAccount("a", "ada@test.local", RulesOffer.NOT_CONNECTED)),
        )
        assertEquals(
            "ada@test.local · Not checked yet",
            RulesWords.account(ctx, RulesAccount("a", "ada@test.local", RulesOffer.NOT_KNOWN_YET)),
        )
    }

    @Test
    fun every_failure_refusal_reason_and_part_has_words_counting_from_one() {
        for (failure in RulesFailure.entries) assertTrue(RulesWords.failure(ctx, failure).isNotBlank())
        for (refusal in RuleValueRefusal.entries) assertTrue(RulesWords.refusal(ctx, refusal).isNotBlank())
        for (reason in RuleLossReason.entries) assertTrue(RulesWords.lossReason(ctx, reason).isNotBlank())
        assertEquals("Condition 1", RulesWords.part(ctx, RulePart.Condition(0u)))
        assertEquals("Exception 2", RulesWords.part(ctx, RulePart.Exception(1u)))
        assertEquals("Action 3", RulesWords.part(ctx, RulePart.Action(2u)))
        assertEquals(
            "Condition 2: This account’s rules cannot do this.",
            RulesWords.loss(ctx, RuleLoss(RulePart.Condition(1u), RuleLossReason.NOT_EXPRESSIBLE)),
        )
        for (part in listOf(RulePart.Rule, RulePart.Mode, RulePart.Stop, RulePart.Enabled, RulePart.Name, RulePart.Order)) {
            assertTrue(RulesWords.part(ctx, part).isNotBlank())
        }
        assertNull(RulesWords.kept(ctx, RuleKept.WHOLE))
    }

    private fun outcome(result: RulesResult) =
        RulesOutcome(serial = 1uL, change = RulesChangeKind.SAVE, result = result, transient = false)

    @Test
    fun a_save_kept_whole_says_saved_and_is_no_failure() {
        val saved = outcome(RulesResult.Saved(emptyList()))
        assertEquals(listOf("Saved."), RulesWords.outcome(ctx, saved))
        assertFalse(RulesWords.isFailure(saved))
    }

    @Test
    fun a_save_not_kept_whole_names_each_rule_by_name_or_place_and_what_it_lost() {
        val lossy = outcome(
            RulesResult.Saved(
                listOf(
                    RuleReceiptRow(2u, null, RuleKept.REDUCED, listOf(RuleLoss(RulePart.Action(0u), RuleLossReason.MISSING_FOLDER))),
                    RuleReceiptRow(0u, "Lists", RuleKept.DISABLED, emptyList()),
                ),
            ),
        )
        assertEquals(
            listOf(
                "Saved, but the account did not keep every rule as written:",
                "Rule 3: Saved without part of it",
                "Action 1: The folder is not on this account.",
                "Lists: Saved switched off",
            ),
            RulesWords.outcome(ctx, lossy),
        )
        assertTrue(RulesWords.isFailure(lossy))
    }

    @Test
    fun the_other_outcomes_say_what_happened() {
        assertEquals(
            listOf(L10n.rules_outcome_changed_elsewhere(ctx)),
            RulesWords.outcome(ctx, outcome(RulesResult.ChangedElsewhere(RuleElsewhere.UNTOUCHED))),
        )
        assertEquals(
            listOf(L10n.rules_outcome_changed_elsewhere(ctx), L10n.rules_elsewhere_changed(ctx)),
            RulesWords.outcome(ctx, outcome(RulesResult.ChangedElsewhere(RuleElsewhere.CHANGED))),
        )
        assertEquals(
            listOf(L10n.rules_outcome_changed_elsewhere(ctx), L10n.rules_outcome_edited_gone(ctx)),
            RulesWords.outcome(ctx, outcome(RulesResult.ChangedElsewhere(RuleElsewhere.REMOVED))),
        )
        assertEquals(listOf(L10n.rules_outcome_may_have_saved(ctx)), RulesWords.outcome(ctx, outcome(RulesResult.MayHaveSaved)))
        assertEquals(
            listOf("The change was not saved.", "The server did not answer."),
            RulesWords.outcome(ctx, outcome(RulesResult.Refused(RulesFailure.UNREACHABLE))),
        )
        assertTrue(RulesWords.isFailure(outcome(RulesResult.MayHaveSaved)))
        assertEquals(listOf(L10n.rules_outcome_account_gone(ctx)), RulesWords.outcome(ctx, outcome(RulesResult.AccountGone)))
        assertTrue(RulesWords.isFailure(outcome(RulesResult.AccountGone)))
    }
}
