// The rule editor as a person meets it (docs/mail-rules.md rules 12 to 21), drawn from the core's
// record: each field and row control reaches its one `RuleEditorChange`, a field the account cannot
// keep is drawn nowhere, refusals and problems are said where they belong, and a field keeps what
// was typed while the record catches up with it.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import uniffi.mailcal_bindings.FolderRole
import uniffi.mailcal_bindings.RuleActionKind
import uniffi.mailcal_bindings.RuleActionRow
import uniffi.mailcal_bindings.RuleConditionKind
import uniffi.mailcal_bindings.RuleConditionList
import uniffi.mailcal_bindings.RuleConditionRow
import uniffi.mailcal_bindings.RuleEditor
import uniffi.mailcal_bindings.RuleEditorChange
import uniffi.mailcal_bindings.RuleLabel
import uniffi.mailcal_bindings.RuleLoss
import uniffi.mailcal_bindings.RuleLossReason
import uniffi.mailcal_bindings.RuleSizeUnit
import uniffi.mailcal_bindings.RuleSummary
import uniffi.mailcal_bindings.RulePart
import uniffi.mailcal_bindings.RuleTextOperator
import uniffi.mailcal_bindings.RuleValue
import uniffi.mailcal_bindings.RuleValueRefusal
import uniffi.mailcal_bindings.RulesFailure
import uniffi.mailcal_bindings.RulesIntent

internal fun subjectRow(vararg values: String) = RuleConditionRow(
    kind = RuleConditionKind.SUBJECT,
    operator = RuleTextOperator.CONTAINS,
    operators = listOf(RuleTextOperator.CONTAINS, RuleTextOperator.IS),
    header = null,
    values = values.map { RuleValue(it, null) },
    sizeUnit = null,
    sizeAmount = null,
    canAddValue = true,
    canRemoveValue = values.size > 1,
)

internal fun moveRow(
    folder: String?,
    needsFolder: Boolean = folder == null,
    folderPath: String? = null,
    folderRole: FolderRole? = null,
    folderName: String? = null,
    folderGone: Boolean = false,
) = RuleActionRow(
    kind = RuleActionKind.MOVE_TO_FOLDER,
    takesFolder = true,
    folder = folder,
    folderName = folderName,
    needsFolder = needsFolder,
    folderPath = folderPath,
    folderRole = folderRole,
    folderGone = folderGone,
    takesLabels = false,
    labels = emptyList(),
    needsLabel = false,
    canAddLabel = false,
    canRemoveLabel = false,
    addresses = emptyList(),
    canAddAddress = false,
    canRemoveAddress = false,
    destructive = false,
    kinds = ACTION_KINDS,
)

internal val ACTION_KINDS = listOf(RuleActionKind.MOVE_TO_FOLDER, RuleActionKind.FORWARD, RuleActionKind.MARK_READ)

internal fun forwardRow(vararg addresses: String) = RuleActionRow(
    kind = RuleActionKind.FORWARD,
    takesFolder = false,
    folder = null,
    folderName = null,
    needsFolder = false,
    folderPath = null,
    folderRole = null,
    folderGone = false,
    takesLabels = false,
    labels = emptyList(),
    needsLabel = false,
    canAddLabel = false,
    canRemoveLabel = false,
    addresses = addresses.map { RuleValue(it, null) },
    canAddAddress = true,
    canRemoveAddress = addresses.size > 1,
    destructive = false,
    kinds = ACTION_KINDS,
)

internal fun ruleEditor(
    name: String? = "",
    enabled: Boolean? = true,
    stop: Boolean? = false,
    matchAny: Boolean? = false,
    conditions: List<RuleConditionRow> = listOf(subjectRow("invoice")),
    exceptions: List<RuleConditionRow>? = emptyList(),
    actions: List<RuleActionRow> = listOf(moveRow("archive")),
    problems: List<RuleLoss> = emptyList(),
    labels: List<RuleLabel> = emptyList(),
) = RuleEditor(
    accountId = ADA.accountId,
    isNew = false,
    name = name,
    nameRefusal = null,
    enabled = enabled,
    stop = stop,
    stopExpert = false,
    matchAny = matchAny,
    conditions = conditions,
    exceptions = exceptions,
    actions = actions,
    conditionKinds = listOf(RuleConditionKind.FROM, RuleConditionKind.SUBJECT),
    exceptionKinds = listOf(RuleConditionKind.SUBJECT),
    actionKinds = listOf(RuleActionKind.MOVE_TO_FOLDER, RuleActionKind.FORWARD, RuleActionKind.MARK_READ),
    expertConditionKinds = emptyList(),
    expertActionKinds = emptyList(),
    preview = RuleSummary(matchAny = false, conditions = emptyList(), exceptions = emptyList(), actions = emptyList(), stop = false),
    saveAsks = null,
    labels = labels,
    folders = listOf(ARCHIVE_FOLDER, RECEIPTS_FOLDER),
    problems = problems,
    noAction = actions.isEmpty(),
    addCondition = FREE,
    addException = FREE.takeIf { exceptions != null },
    addAction = FREE,
    fields = FREE,
    save = FREE,
    cancel = FREE,
    outcome = null,
    readFailure = null,
)

@RunWith(RobolectricTestRunner::class)
class RuleEditorTest {
    @get:Rule val compose = createComposeRule()

    private val ctx = RuntimeEnvironment.getApplication()
    private val sent = mutableListOf<RulesIntent>()
    private var editor by mutableStateOf(ruleEditor())

    private val changes get() = sent.filterIsInstance<RulesIntent.Change>().map { it.change }

    private fun show(shown: RuleEditor, dialog: Boolean = false) {
        editor = shown
        compose.setContent {
            val ui = RulesUi(page = null, editor = editor, onIntent = { sent += it })
            if (dialog) {
                RuleEditorDialog(editor, ui)
            } else {
                Column(modifier = Modifier.verticalScroll(rememberScrollState())) { RuleEditorContent(editor, ui) }
            }
        }
        compose.waitForIdle()
    }

    @Test
    fun a_field_the_account_cannot_keep_is_drawn_nowhere() {
        show(ruleEditor(name = null, enabled = null, stop = null, matchAny = null, exceptions = null))
        for (field in listOf("name", "enabled", "stop", "mode", "add-exception")) {
            compose.onNodeWithTag("$RULE_EDITOR_TAG-$field").assertDoesNotExist()
        }
        compose.onNodeWithText(L10n.rules_exceptions_heading(ctx)).assertDoesNotExist()
    }

    @Test
    fun the_switches_and_the_mode_each_send_their_change() {
        show(ruleEditor())
        compose.onNodeWithTag("$RULE_EDITOR_TAG-enabled").performClick()
        compose.onNodeWithTag("$RULE_EDITOR_TAG-mode").performClick()
        compose.onNodeWithText(L10n.rules_match_any(ctx)).performClick()
        compose.onNodeWithTag("$RULE_EDITOR_TAG-stop").performScrollTo().performClick()
        assertEquals(
            listOf(
                RuleEditorChange.SetEnabled(false),
                RuleEditorChange.SetMatchAny(true),
                RuleEditorChange.SetStop(true),
            ),
            changes,
        )
    }

    @Test
    fun each_condition_control_sends_its_change() {
        show(ruleEditor(conditions = listOf(subjectRow("invoice", "receipt"))))
        val tag = ruleConditionTag(RuleConditionList.CONDITIONS, 0)
        compose.onNodeWithTag("$tag-kind").performScrollTo().performClick()
        compose.onNodeWithText(L10n.rules_condition_from(ctx)).performClick()
        compose.onNodeWithTag("$tag-operator-1").performScrollTo().performClick()
        compose.onNodeWithTag("$tag-value-1").performScrollTo().performTextInput("s")
        compose.onNodeWithContentDescription("Remove value 2").performScrollTo().performClick()
        compose.onNodeWithTag("$tag-add-value").performScrollTo().performClick()
        compose.onNodeWithContentDescription("Remove condition 1").performScrollTo().performClick()
        compose.onNodeWithTag("$RULE_EDITOR_TAG-add-condition").performScrollTo().performClick()
        val list = RuleConditionList.CONDITIONS
        assertEquals(
            listOf(
                RuleEditorChange.SetConditionKind(list, 0u, RuleConditionKind.FROM),
                RuleEditorChange.SetOperator(list, 0u, RuleTextOperator.IS),
                RuleEditorChange.SetValue(list, 0u, 1u, "receipts"),
                RuleEditorChange.RemoveValue(list, 0u, 1u),
                RuleEditorChange.AddValue(list, 0u),
                RuleEditorChange.RemoveCondition(list, 0u),
                RuleEditorChange.AddCondition(list),
            ),
            changes,
        )
    }

    @Test
    fun an_exception_row_names_its_own_list() {
        show(ruleEditor(exceptions = listOf(subjectRow("newsletter"))))
        compose.onNodeWithContentDescription("Remove exception 1").performScrollTo().performClick()
        compose.onNodeWithTag("$RULE_EDITOR_TAG-add-exception").performScrollTo().performClick()
        assertEquals(
            listOf(
                RuleEditorChange.RemoveCondition(RuleConditionList.EXCEPTIONS, 0u),
                RuleEditorChange.AddCondition(RuleConditionList.EXCEPTIONS),
            ),
            changes,
        )
    }

    @Test
    fun each_action_control_sends_its_change() {
        show(ruleEditor(actions = listOf(moveRow(null), forwardRow("ada@test.local", "grace@test.local"))))
        compose.onNodeWithTag("${ruleActionTag(0)}-needs-folder").assertExists()
        compose.onNodeWithTag("${ruleActionTag(0)}-folder").performScrollTo().performClick()
        compose.onNodeWithText(" Receipts").performClick()
        compose.onNodeWithTag("${ruleActionTag(1)}-address-0").performScrollTo().performTextInput("x")
        compose.onNodeWithContentDescription("Remove address 1").performScrollTo().performClick()
        compose.onNodeWithTag("${ruleActionTag(1)}-add-address").performScrollTo().performClick()
        compose.onNodeWithTag("${ruleActionTag(1)}-kind").performScrollTo().performClick()
        compose.onNodeWithText(L10n.rules_action_mark_read(ctx)).performClick()
        compose.onNodeWithContentDescription("Remove action 1").performScrollTo().performClick()
        compose.onNodeWithTag("$RULE_EDITOR_TAG-add-action").performScrollTo().performClick()
        assertEquals(
            listOf(
                RuleEditorChange.SetFolder(0u, RECEIPTS_FOLDER.key),
                RuleEditorChange.SetAddress(1u, 0u, "ada@test.localx"),
                RuleEditorChange.RemoveAddress(1u, 0u),
                RuleEditorChange.AddAddress(1u),
                RuleEditorChange.SetActionKind(1u, RuleActionKind.MARK_READ),
                RuleEditorChange.RemoveAction(0u),
                RuleEditorChange.AddAction,
            ),
            changes,
        )
    }

    @Test
    fun an_add_button_the_record_leaves_out_is_not_drawn() {
        show(ruleEditor().copy(addCondition = null, addException = null, addAction = null))
        for (add in listOf("add-condition", "add-exception", "add-action")) {
            compose.onNodeWithTag("$RULE_EDITOR_TAG-$add").assertDoesNotExist()
        }
    }

    @Test
    fun a_folder_the_picker_does_not_offer_is_shown_by_name_role_path_or_as_gone() {
        show(
            ruleEditor(
                actions = listOf(
                    moveRow(null, needsFolder = false, folderPath = "Old/Lists"),
                    moveRow(null, needsFolder = false, folderRole = FolderRole.ARCHIVE),
                    moveRow(null, needsFolder = false),
                    moveRow(null),
                    moveRow(null, needsFolder = false, folderName = "All Mail"),
                    moveRow(null, needsFolder = false, folderGone = true),
                ),
            ),
        )
        compose.onNodeWithTag("${ruleActionTag(4)}-folder").performScrollTo().assert(hasText("All Mail", substring = true))
        compose.onNodeWithTag("${ruleActionTag(0)}-folder").assert(hasText("Old/Lists", substring = true))
        compose.onNodeWithTag("${ruleActionTag(1)}-folder").assert(hasText("Archive", substring = true))
        // A new rule's untouched row is asked for a folder, and not as an error.
        compose.onNodeWithTag("${ruleActionTag(2)}-folder").performScrollTo()
            .assert(hasText(L10n.rules_choose_folder(ctx), substring = true))
        compose.onNodeWithTag("${ruleActionTag(2)}-needs-folder").assertDoesNotExist()
        // A row read from the server whose folder is gone says so.
        compose.onNodeWithTag("${ruleActionTag(5)}-folder").performScrollTo()
            .assert(hasText(L10n.rules_summary_unknown_folder(ctx), substring = true))
        compose.onNodeWithTag("${ruleActionTag(3)}-folder").performScrollTo()
            .assert(hasText(L10n.rules_choose_folder(ctx), substring = true))
    }

    @Test
    fun a_row_just_added_is_not_drawn_as_an_error() {
        // The core withholds a fresh field's refusal until it is typed in or Save is pressed.
        show(ruleEditor(conditions = listOf(subjectRow(""))))
        compose.onNodeWithText(L10n.rules_refusal_empty(ctx)).assertDoesNotExist()
    }

    @Test
    fun a_size_is_entered_with_a_unit_picker_offering_kb_and_mb() {
        val size = subjectRow("512").copy(
            kind = RuleConditionKind.LARGER_THAN,
            sizeUnit = RuleSizeUnit.KB,
            sizeAmount = 512uL,
        )
        show(ruleEditor(conditions = listOf(size)))
        compose.onNodeWithText(L10n.rules_kilobytes(ctx)).assertExists()
        compose.onNodeWithText(L10n.rules_megabytes(ctx)).assertExists()
    }

    @Test
    fun picking_mb_sends_the_unit_and_a_text_row_has_no_unit() {
        val size = subjectRow("5").copy(
            kind = RuleConditionKind.LARGER_THAN,
            sizeUnit = RuleSizeUnit.KB,
            sizeAmount = 5uL,
        )
        show(ruleEditor(conditions = listOf(size)))
        val tag = ruleConditionTag(RuleConditionList.CONDITIONS, 0)
        compose.onNodeWithTag("$tag-unit-1").performScrollTo().performClick()
        assertEquals(
            listOf<RuleEditorChange>(RuleEditorChange.SetSizeUnit(RuleConditionList.CONDITIONS, 0u, RuleSizeUnit.MB)),
            changes,
        )
    }

    @Test
    fun a_text_row_has_no_unit_picker() {
        show(ruleEditor(conditions = listOf(subjectRow("x"))))
        compose.onNodeWithText(L10n.rules_megabytes(ctx)).assertDoesNotExist()
    }

    @Test
    fun a_failed_re_read_is_said_in_the_editor() {
        show(ruleEditor().copy(readFailure = RulesFailure.UNREACHABLE))
        compose.onNodeWithText(L10n.rules_editor_read_failed(ctx)).assertExists()
        compose.onNodeWithText(L10n.rules_failure_unreachable(ctx)).assertExists()
    }

    @Test
    fun a_chosen_folder_is_shown_by_its_role_and_a_single_address_offers_no_remove() {
        show(ruleEditor(actions = listOf(moveRow("archive"), forwardRow("ada@test.local"))))
        compose.onNodeWithTag("${ruleActionTag(0)}-folder").assert(hasText("Archive", substring = true))
        compose.onNodeWithTag("${ruleActionTag(0)}-needs-folder").assertDoesNotExist()
        compose.onNodeWithTag("${ruleActionTag(1)}-remove-address-0").assertDoesNotExist()
    }

    @Test
    fun refusals_and_problems_are_said_where_they_belong() {
        val refused = ruleEditor(
            conditions = listOf(subjectRow("").copy(values = listOf(RuleValue("", RuleValueRefusal.EMPTY)))),
            actions = emptyList(),
            problems = listOf(
                RuleLoss(RulePart.Stop, RuleLossReason.NOT_EXPRESSIBLE),
                RuleLoss(RulePart.Condition(0u), RuleLossReason.APPROXIMATED),
            ),
        ).copy(nameRefusal = RuleValueRefusal.LINE_BREAK)
        show(refused)
        compose.onNodeWithText(L10n.rules_refusal_empty(ctx)).assertExists()
        compose.onNodeWithText(L10n.rules_refusal_line_break(ctx)).assertExists()
        compose.onNodeWithText(L10n.rules_problems_heading(ctx)).assertExists()
        compose.onNodeWithText("${L10n.rules_part_stop(ctx)}: ${L10n.rules_loss_not_expressible(ctx)}").assertExists()
        compose.onNodeWithTag("${ruleConditionTag(RuleConditionList.CONDITIONS, 0)}-problem-0").assertExists()
        compose.onNodeWithTag("$RULE_EDITOR_TAG-no-action").performScrollTo().assertExists()
    }

    @Test
    fun a_field_keeps_what_was_typed_while_the_record_catches_up() {
        show(ruleEditor(name = "Lists"))
        val field = compose.onNodeWithTag("$RULE_EDITOR_TAG-name")
        field.performTextInput("!")
        // The record on screen is still the old one until the core is read again.
        compose.waitForIdle()
        field.assert(hasText("Lists!"))
        editor = editor.copy(name = "Lists!")
        compose.waitForIdle()
        field.assert(hasText("Lists!"))
        // The core moving the text to something the field does not hold is drawn.
        editor = editor.copy(name = "")
        compose.waitForIdle()
        field.assert(hasText(""))
        assertEquals(listOf<RuleEditorChange>(RuleEditorChange.SetName("Lists!")), changes)
    }

    @Test
    fun a_held_editor_takes_no_edits() {
        show(ruleEditor().copy(fields = HELD))
        compose.onNodeWithTag("$RULE_EDITOR_TAG-name").assertIsNotEnabled()
        compose.onNodeWithTag("$RULE_EDITOR_TAG-enabled").performClick()
        assertEquals(emptyList<RuleEditorChange>(), changes)
    }

    @Test
    fun save_and_cancel_are_the_records_controls() {
        show(ruleEditor(), dialog = true)
        compose.onNodeWithTag("$RULE_EDITOR_TAG-save").performClick()
        compose.onNodeWithTag("$RULE_EDITOR_TAG-cancel").performClick()
        assertEquals(listOf(RulesIntent.Save(confirmed = false), RulesIntent.Cancel), sent)
        editor = editor.copy(save = HELD)
        compose.waitForIdle()
        compose.onNodeWithTag("$RULE_EDITOR_TAG-save").assertIsNotEnabled()
    }

    @Test
    fun a_record_read_between_two_keystrokes_does_not_reset_the_field() {
        show(ruleEditor(name = ""))
        val field = compose.onNodeWithTag("$RULE_EDITOR_TAG-name")
        field.performTextInput("a")
        field.performTextInput("b")
        // A pull that read the core between the two keystrokes.
        editor = editor.copy(name = "a")
        compose.waitForIdle()
        field.assert(hasText("ab"))
        editor = editor.copy(name = "ab")
        compose.waitForIdle()
        field.assert(hasText("ab"))
        assertEquals(listOf(RuleEditorChange.SetName("a"), RuleEditorChange.SetName("ab")), changes)
    }

    @Test
    fun the_field_text_follows_the_record_only_when_it_moved_elsewhere() {
        val field = FieldText("ab")
        assertTrue(field.type(TextFieldValue("axb", TextRange(2))))
        field.follow("ab")
        assertEquals("a record not yet caught up leaves the field alone", TextFieldValue("axb", TextRange(2)), field.value)
        field.follow("axb")
        assertEquals("the caret stays where it was", TextRange(2), field.value.selection)
        field.follow("")
        assertEquals("", field.value.text)
        assertFalse(field.type(TextFieldValue("", TextRange(0))))

        // Two sent, the first seen back while the field holds the second: the field stays.
        field.type(TextFieldValue("x", TextRange(1)))
        field.type(TextFieldValue("xy", TextRange(2)))
        field.follow("x")
        assertEquals("xy", field.value.text)
        field.follow("xy")
        assertEquals("xy", field.value.text)
        // Then a text never sent is the core moving the field.
        field.follow("z")
        assertEquals("z", field.value.text)
    }

    @Test
    fun a_record_that_agrees_with_the_field_forgets_what_was_on_its_way() {
        val field = FieldText("x")
        // Typed and taken back before the core drew either: the record never moved.
        field.type(TextFieldValue("xy", TextRange(2)))
        field.type(TextFieldValue("x", TextRange(1)))
        field.follow("x")
        // Later the core moves to that text of its own accord, as a Discard to it would.
        field.follow("xy")
        assertEquals("xy", field.value.text)
    }
}
