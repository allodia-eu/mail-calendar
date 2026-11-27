// Settings → Rules as a person meets it (docs/mail-rules.md rules 1 to 11), drawn from what the core
// decided: the picker, each state of the selected account, and each rule with exactly the controls
// its record offers, every one reaching its intent and one the record leaves out drawn nowhere.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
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
import uniffi.mailcal_bindings.ControlState
import uniffi.mailcal_bindings.RuleActionKind
import uniffi.mailcal_bindings.RuleConditionKind
import uniffi.mailcal_bindings.RuleRow
import uniffi.mailcal_bindings.RuleSummary
import uniffi.mailcal_bindings.RulesAccount
import uniffi.mailcal_bindings.RulesChangeKind
import uniffi.mailcal_bindings.RulesFailure
import uniffi.mailcal_bindings.RulesIntent
import uniffi.mailcal_bindings.RulesListState
import uniffi.mailcal_bindings.RulesOffer
import uniffi.mailcal_bindings.RulesOutcome
import uniffi.mailcal_bindings.RulesPage
import uniffi.mailcal_bindings.RulesResult

private val RUNNING = ControlState(enabled = false, running = true)

internal val ADA = RulesAccount("acc-ada", "ada@test.local", RulesOffer.OFFERED)
internal val GRACE = RulesAccount("acc-grace", "grace@test.local", RulesOffer.NOT_OFFERED)

internal fun rulesPage(
    state: RulesListState = RulesListState.Listed,
    rules: List<RuleRow> = emptyList(),
    accounts: List<RulesAccount> = listOf(ADA, GRACE),
    add: ControlState? = FREE,
    inactive: Boolean = false,
    outcome: RulesOutcome? = null,
) = RulesPage(
    accounts = accounts,
    selected = accounts.firstOrNull()?.accountId,
    picker = FREE,
    state = state,
    rules = rules,
    inactive = inactive,
    add = add,
    refresh = FREE,
    outcome = outcome,
    editorOpen = false,
)

internal fun ruleRow(
    id: String,
    name: String? = null,
    summary: RuleSummary? = RuleSummary(
        matchAny = false,
        conditions = listOf(ruleCondition(RuleConditionKind.FROM, "ada@test.local")),
        exceptions = emptyList(),
        actions = listOf(ruleAction(RuleActionKind.MOVE_TO_FOLDER, ARCHIVE_FOLDER)),
        stop = false,
    ),
    enabled: Boolean = true,
    inError: Boolean = false,
    madeElsewhere: Boolean = false,
    readOnly: Boolean = false,
    controls: ControlState? = FREE,
) = RuleRow(
    id = id,
    name = name,
    summary = summary,
    enabled = enabled,
    inError = inError,
    madeElsewhere = madeElsewhere,
    readOnly = readOnly,
    toggle = controls,
    edit = controls,
    moveUp = controls,
    moveDown = controls,
    delete = controls,
)

@RunWith(RobolectricTestRunner::class)
class SettingsRulesTest {
    @get:Rule val compose = createComposeRule()

    private val ctx = RuntimeEnvironment.getApplication()
    private val sent = mutableListOf<RulesIntent>()
    private var opened = 0
    private var page by mutableStateOf<RulesPage?>(rulesPage())

    private fun show(shown: RulesPage) {
        page = shown
        compose.setContent {
            Column(modifier = Modifier.verticalScroll(rememberScrollState())) {
                RulesCategory(RulesUi(page = page, editor = null, onIntent = { sent += it }, onOpened = { opened += 1 }))
            }
        }
        compose.waitForIdle()
    }

    @Test
    fun opening_the_page_asks_the_core_once() {
        show(rulesPage())
        page = rulesPage(rules = listOf(ruleRow("r1")))
        compose.waitForIdle()
        assertEquals(1, opened)
    }

    @Test
    fun the_picker_lists_every_account_with_its_offer_and_selects_one() {
        show(rulesPage())
        compose.onNodeWithTag("$RULES_TAG-account").performClick()
        compose.onNodeWithText("grace@test.local · No rules").performClick()
        assertEquals(listOf<RulesIntent>(RulesIntent.SelectAccount(GRACE.accountId)), sent)
    }

    @Test
    fun each_state_says_what_it_is() {
        show(rulesPage(state = RulesListState.Loading))
        compose.onNodeWithText(L10n.rules_loading(ctx)).assertExists()
        page = rulesPage(state = RulesListState.NotConnected)
        compose.onNodeWithText(L10n.rules_not_connected(ctx)).assertExists()
        page = rulesPage(state = RulesListState.NotOffered)
        compose.onNodeWithText(L10n.rules_not_offered(ctx)).assertExists()
        compose.onNodeWithTag("$RULES_TAG-new").assertDoesNotExist()
        page = rulesPage(state = RulesListState.Listed)
        compose.onNodeWithText(L10n.rules_empty(ctx)).assertExists()
    }

    @Test
    fun a_failed_read_says_why_and_try_again_refreshes() {
        show(rulesPage(state = RulesListState.Failed(RulesFailure.SIGN_IN)))
        compose.onNodeWithText(L10n.rules_read_failed(ctx)).assertExists()
        compose.onNodeWithText(L10n.rules_failure_sign_in(ctx)).assertExists()
        compose.onNodeWithTag("$RULES_TAG-try-again").performClick()
        assertEquals(listOf<RulesIntent>(RulesIntent.Refresh), sent)
    }

    @Test
    fun no_account_used_for_mail_draws_no_picker() {
        show(rulesPage(accounts = emptyList()))
        compose.onNodeWithTag("$RULES_TAG-no-account").assertExists()
        compose.onNodeWithTag("$RULES_TAG-account").assertDoesNotExist()
    }

    @Test
    fun a_rule_reads_its_name_or_none_whether_it_runs_and_its_summary() {
        show(rulesPage(rules = listOf(ruleRow("r1", name = "Lists"), ruleRow("r2", enabled = false))))
        compose.onNodeWithText("Lists").assertExists()
        compose.onNodeWithText(L10n.rules_unnamed(ctx)).assertExists()
        compose.onNodeWithText(L10n.rules_off(ctx)).assertExists()
        compose.onAllNodesWithText("When: From contains ada@test.local").assertCountEquals(2)
    }

    @Test
    fun what_the_server_says_of_a_rule_is_on_its_row() {
        show(
            rulesPage(
                inactive = true,
                rules = listOf(
                    ruleRow("r1", summary = null, madeElsewhere = true),
                    ruleRow("r2", inError = true),
                    ruleRow("r3", readOnly = true, controls = null),
                ),
            ),
        )
        compose.onNodeWithTag("$RULES_TAG-inactive").assertExists()
        compose.onNodeWithTag("${ruleRowTag("r1")}-made-elsewhere").assertExists()
        compose.onNodeWithTag("${ruleRowTag("r1")}-summary").assertDoesNotExist()
        compose.onNodeWithContentDescription(L10n.rules_in_error(ctx)).assertExists()
        compose.onNodeWithTag("${ruleRowTag("r3")}-read-only").assertExists()
    }

    @Test
    fun each_control_reaches_its_intent() {
        show(rulesPage(rules = listOf(ruleRow("r1"))))
        val tag = ruleRowTag("r1")
        compose.onNodeWithTag("$tag-toggle").performClick()
        compose.onNodeWithTag("$tag-edit").performClick()
        compose.onNodeWithTag("$tag-up").performClick()
        compose.onNodeWithTag("$tag-down").performClick()
        compose.onNodeWithTag("$RULES_TAG-refresh").performClick()
        compose.onNodeWithTag("$RULES_TAG-new").performScrollTo().performClick()
        assertEquals(
            listOf(
                RulesIntent.Toggle("r1"),
                RulesIntent.Edit("r1"),
                RulesIntent.MoveUp("r1"),
                RulesIntent.MoveDown("r1"),
                RulesIntent.Refresh,
                RulesIntent.New,
            ),
            sent,
        )
    }

    @Test
    fun delete_asks_first_and_sends_only_when_confirmed() {
        show(rulesPage(rules = listOf(ruleRow("r1"))))
        val tag = ruleRowTag("r1")
        compose.onNodeWithTag("$tag-delete").performClick()
        compose.onNodeWithText(L10n.rules_delete_title(ctx)).assertExists()
        compose.onNodeWithText(L10n.action_cancel(ctx)).performClick()
        assertEquals(emptyList<RulesIntent>(), sent)
        compose.onNodeWithTag("$tag-delete").performClick()
        compose.onNodeWithTag("$RULES_TAG-delete-confirm").performClick()
        assertEquals(listOf<RulesIntent>(RulesIntent.Delete("r1")), sent)
    }

    @Test
    fun a_control_the_record_leaves_out_is_not_drawn() {
        show(rulesPage(add = null, rules = listOf(ruleRow("r1", controls = null))))
        val tag = ruleRowTag("r1")
        for (control in listOf("toggle", "edit", "up", "down", "delete")) {
            compose.onNodeWithTag("$tag-$control").assertDoesNotExist()
        }
        compose.onNodeWithTag("$RULES_TAG-new").assertDoesNotExist()
        compose.onNodeWithText(L10n.rules_unnamed(ctx)).assertExists()
    }

    @Test
    fun a_held_control_cannot_be_pressed_and_a_running_one_shows_its_spinner() {
        show(rulesPage(rules = listOf(ruleRow("r1", controls = HELD).copy(toggle = RUNNING))))
        val tag = ruleRowTag("r1")
        compose.onNodeWithTag("$tag-edit").assertIsNotEnabled()
        compose.onNodeWithTag("$tag-toggle-running", useUnmergedTree = true).assertExists()
        compose.onNodeWithTag("$tag-edit").performClick()
        assertEquals(emptyList<RulesIntent>(), sent)
    }

    @Test
    fun the_last_outcome_is_said_on_the_page() {
        val refused = RulesOutcome(3uL, RulesChangeKind.DELETE, RulesResult.Refused(RulesFailure.STORAGE_FULL))
        show(rulesPage(outcome = refused))
        compose.onNodeWithText(L10n.rules_outcome_not_saved(ctx)).assertExists()
        compose.onNodeWithText(L10n.rules_failure_storage_full(ctx)).assertExists()
    }
}
