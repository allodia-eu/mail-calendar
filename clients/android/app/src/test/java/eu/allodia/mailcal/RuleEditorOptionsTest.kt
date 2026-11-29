// What the rule editor shows up front and what it keeps under "More options" (docs/mail-rules.md
// rules 12 to 18): the rule as a sentence, the mode as the When heading's choice, expert kinds after
// a divider, stop folded away while off, an empty exception list as its button alone, and a rule that
// deletes mail asking before it is saved.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import uniffi.mailcal_bindings.RuleActionKind
import uniffi.mailcal_bindings.RuleConditionKind
import uniffi.mailcal_bindings.RuleConditionList
import uniffi.mailcal_bindings.RuleEditor
import uniffi.mailcal_bindings.RuleEditorChange
import uniffi.mailcal_bindings.RuleSaveQuestion
import uniffi.mailcal_bindings.RuleSummary
import uniffi.mailcal_bindings.RuleTextOperator
import uniffi.mailcal_bindings.RulesIntent

@RunWith(RobolectricTestRunner::class)
class RuleEditorOptionsTest {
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
    fun the_rule_is_said_as_a_sentence_above_the_fields() {
        val preview = RuleSummary(
            matchAny = false,
            conditions = listOf(ruleCondition(RuleConditionKind.FROM, "ada@test.local")),
            exceptions = emptyList(),
            actions = listOf(ruleAction(RuleActionKind.MARK_READ)),
            stop = false,
        )
        show(ruleEditor().copy(preview = preview))
        compose.onNodeWithText("When: From contains ada@test.local").assertExists()
        compose.onNodeWithText("Then: Mark as read").assertExists()
    }

    @Test
    fun the_mode_is_the_when_heading_s_choice_and_only_where_the_record_asks_it() {
        show(ruleEditor(matchAny = null))
        compose.onNodeWithTag("$RULE_EDITOR_TAG-mode").assertDoesNotExist()
        editor = ruleEditor(matchAny = false)
        compose.waitForIdle()
        compose.onNode(hasTestTag("$RULE_EDITOR_TAG-mode") and hasAnyAncestor(hasTestTag("$RULE_EDITOR_TAG-when")))
            .performClick()
        compose.onNodeWithText(L10n.rules_match_any(ctx)).performClick()
        assertEquals(listOf<RuleEditorChange>(RuleEditorChange.SetMatchAny(true)), changes)
    }

    @Test
    fun expert_kinds_come_after_more_options_in_the_kind_menu() {
        show(
            ruleEditor().copy(
                conditionKinds = listOf(RuleConditionKind.HEADER, RuleConditionKind.FROM, RuleConditionKind.SUBJECT),
                expertConditionKinds = listOf(RuleConditionKind.HEADER),
            ),
        )
        compose.onNodeWithTag("${ruleConditionTag(RuleConditionList.CONDITIONS, 0)}-kind").performClick()
        val top = { text: String -> compose.onNodeWithText(text).getUnclippedBoundsInRoot().top }
        // From, not the row's own Subject, which the closed picker shows too.
        val from = top(L10n.rules_condition_from(ctx))
        val more = top(L10n.rules_more_options(ctx))
        val header = top(L10n.rules_condition_header(ctx))
        assertTrue("$from < $more < $header", from < more && more < header)
        compose.onNodeWithText(L10n.rules_condition_header(ctx)).performClick()
        assertEquals(
            listOf<RuleEditorChange>(RuleEditorChange.SetConditionKind(RuleConditionList.CONDITIONS, 0u, RuleConditionKind.HEADER)),
            changes,
        )
    }

    @Test
    fun stop_is_folded_under_more_options_while_the_record_says_so() {
        show(ruleEditor(stop = false).copy(stopExpert = true))
        compose.onNodeWithTag("$RULE_EDITOR_TAG-stop").assertDoesNotExist()
        compose.onNodeWithTag("$RULE_EDITOR_TAG-more-options").performScrollTo().performClick()
        compose.onNodeWithTag("$RULE_EDITOR_TAG-stop").performScrollTo().performClick()
        assertEquals(listOf<RuleEditorChange>(RuleEditorChange.SetStop(true)), changes)

        editor = ruleEditor(stop = true).copy(stopExpert = false)
        compose.waitForIdle()
        compose.onNodeWithTag("$RULE_EDITOR_TAG-more-options").assertDoesNotExist()
        compose.onNodeWithTag("$RULE_EDITOR_TAG-stop").assertExists()
    }

    @Test
    fun an_empty_exception_list_is_its_add_button_alone() {
        show(ruleEditor(exceptions = emptyList()))
        compose.onNodeWithTag("$RULE_EDITOR_TAG-except").assertDoesNotExist()
        compose.onNodeWithTag("$RULE_EDITOR_TAG-add-exception").assertExists()
        editor = ruleEditor(exceptions = listOf(subjectRow("newsletter")))
        compose.waitForIdle()
        compose.onNodeWithTag("$RULE_EDITOR_TAG-except").assertExists()
    }

    @Test
    fun has_the_words_is_offered_where_the_account_matches_whole_words() {
        val row = subjectRow("bob").copy(operators = listOf(RuleTextOperator.CONTAINS, RuleTextOperator.IS, RuleTextOperator.WORDS))
        show(ruleEditor(conditions = listOf(row)))
        compose.onNodeWithTag("${ruleConditionTag(RuleConditionList.CONDITIONS, 0)}-operator").performClick()
        compose.onNodeWithText(L10n.rules_operator_words(ctx)).performClick()
        assertEquals(
            listOf<RuleEditorChange>(RuleEditorChange.SetOperator(RuleConditionList.CONDITIONS, 0u, RuleTextOperator.WORDS)),
            changes,
        )
    }

    @Test
    fun an_action_that_deletes_mail_says_so_and_save_asks_first() {
        val delete = moveRow(null, needsFolder = false).copy(kind = RuleActionKind.DELETE, takesFolder = false, destructive = true)
        show(ruleEditor(actions = listOf(delete)).copy(saveAsks = RuleSaveQuestion.DELETES_MAIL), dialog = true)
        compose.onNodeWithTag("${ruleActionTag(0)}-delete-warning").performScrollTo().assertExists()
        compose.onNodeWithTag("$RULE_EDITOR_TAG-save").performClick()
        compose.onNodeWithText(L10n.rules_delete_permanently_confirm_title(ctx)).assertExists()
        assertEquals("nothing is sent before the answer", emptyList<RulesIntent>(), sent)
        compose.onNodeWithTag("$RULE_EDITOR_TAG-save-asks-confirm").performClick()
        assertEquals(listOf<RulesIntent>(RulesIntent.Save(confirmed = true)), sent)
    }

    @Test
    fun a_rule_that_asks_nothing_is_saved_unconfirmed() {
        show(ruleEditor(), dialog = true)
        compose.onNodeWithTag("$RULE_EDITOR_TAG-save").performClick()
        compose.onNodeWithText(L10n.rules_delete_permanently_confirm_title(ctx)).assertDoesNotExist()
        assertEquals(listOf<RulesIntent>(RulesIntent.Save(confirmed = false)), sent)
    }
}
