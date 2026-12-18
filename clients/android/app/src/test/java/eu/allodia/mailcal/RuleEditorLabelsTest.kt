// An Apply label action in the rule editor (docs/mail-rules.md rules 25 to 27): the kinds a row is
// offered are the record's, a picker is drawn for each label the row holds, and each control sends
// its change. Plain records and no core: nothing loads the cdylib.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import uniffi.mailcal_bindings.RuleActionKind
import uniffi.mailcal_bindings.RuleActionRow
import uniffi.mailcal_bindings.RuleEditor
import uniffi.mailcal_bindings.RuleEditorChange
import uniffi.mailcal_bindings.RuleLabel
import uniffi.mailcal_bindings.RulesIntent

/** An Apply label row holding [held], which may be offered more labels and removed from. */
internal fun labelRow(
    vararg held: RuleLabel,
    needsLabel: Boolean = false,
    canAddLabel: Boolean = false,
    kinds: List<RuleActionKind> = ACTION_KINDS + RuleActionKind.APPLY_LABEL,
) = RuleActionRow(
    kind = RuleActionKind.APPLY_LABEL,
    takesFolder = false,
    folder = null,
    folderName = null,
    needsFolder = false,
    folderPath = null,
    folderRole = null,
    folderGone = false,
    takesLabels = true,
    labels = held.toList(),
    needsLabel = needsLabel,
    canAddLabel = canAddLabel,
    canRemoveLabel = held.size > 1,
    addresses = emptyList(),
    canAddAddress = false,
    canRemoveAddress = false,
    destructive = false,
    kinds = kinds,
)

/** A picker with no label chosen yet. */
private fun waiting() = ruleLabel("").copy(id = "", chosen = false)

@RunWith(RobolectricTestRunner::class)
class RuleEditorLabelsTest {
    @get:Rule val compose = createComposeRule()

    private val ctx = RuntimeEnvironment.getApplication()
    private val sent = mutableListOf<RulesIntent>()
    private val changes get() = sent.filterIsInstance<RulesIntent.Change>().map { it.change }
    private val offered = listOf(ruleLabel("Receipts"), ruleLabel("Work"))

    private fun show(editor: RuleEditor) {
        compose.setContent {
            val ui = RulesUi(page = null, editor = editor, onIntent = { sent += it })
            Column(modifier = Modifier.verticalScroll(rememberScrollState())) { RuleEditorContent(editor, ui) }
        }
        compose.waitForIdle()
    }

    @Test
    fun a_row_draws_a_picker_for_each_label_it_holds_and_sends_the_pick() {
        show(ruleEditor(actions = listOf(labelRow(ruleLabel("Work"), waiting())), labels = offered))
        val tag = ruleActionTag(0)
        compose.onNodeWithTag("$tag-label-0").performScrollTo().assert(hasText("Work", substring = true))
        compose.onNodeWithTag("$tag-label-1").performScrollTo()
            .assert(hasText(L10n.rules_choose_label(ctx), substring = true))
        compose.onNodeWithTag("$tag-label-1").performClick()
        compose.onNodeWithText("Receipts").performClick()
        assertEquals(listOf<RuleEditorChange>(RuleEditorChange.SetLabel(0u, 1u, "category:Receipts")), changes)
    }

    @Test
    fun add_and_remove_are_drawn_only_where_the_record_offers_them() {
        show(ruleEditor(actions = listOf(labelRow(ruleLabel("Work"))), labels = offered))
        val tag = ruleActionTag(0)
        compose.onNodeWithTag("$tag-add-label").assertDoesNotExist()
        compose.onNodeWithTag("$tag-remove-label-0").assertDoesNotExist()
    }

    @Test
    fun add_label_and_remove_label_send_their_changes() {
        show(
            ruleEditor(
                actions = listOf(labelRow(ruleLabel("Work"), ruleLabel("Receipts"), canAddLabel = true)),
                labels = offered,
            ),
        )
        val tag = ruleActionTag(0)
        compose.onNodeWithTag("$tag-add-label").performScrollTo().performClick()
        compose.onNodeWithTag("$tag-remove-label-1").performScrollTo().performClick()
        assertEquals(listOf(RuleEditorChange.AddLabel(0u), RuleEditorChange.RemoveLabel(0u, 1u)), changes)
    }

    @Test
    fun a_picker_with_no_label_says_so_beside_it() {
        show(ruleEditor(actions = listOf(labelRow(waiting(), needsLabel = true)), labels = offered))
        compose.onNodeWithTag("${ruleActionTag(0)}-needs-label").performScrollTo()
            .assert(hasText(L10n.rules_needs_label(ctx)))
    }

    @Test
    fun a_label_the_account_does_not_list_is_named_in_its_picker() {
        val gone = ruleLabel("Old").copy(known = false)
        show(ruleEditor(actions = listOf(labelRow(gone)), labels = offered))
        compose.onNodeWithTag("${ruleActionTag(0)}-label-0").performScrollTo()
            .assert(hasText("Old", substring = true))
    }

    @Test
    fun the_kinds_a_row_may_take_are_exactly_the_records() {
        // Apply label is offered to a row that may take it and to no other: the first row's kinds
        // leave it out, whatever the editor lists.
        show(
            ruleEditor(
                actions = listOf(moveRow("archive"), labelRow(ruleLabel("Work"))),
                labels = offered,
            ),
        )
        compose.onNodeWithTag("${ruleActionTag(0)}-kind").performScrollTo().performClick()
        // Only the second row's own picker says Apply label: the open list offers it nowhere.
        compose.onAllNodesWithText(L10n.rules_action_apply_label(ctx)).assertCountEquals(1)
    }
}
