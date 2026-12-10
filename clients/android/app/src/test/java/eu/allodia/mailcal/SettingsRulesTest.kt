// Settings → Rules as a person meets it (docs/mail-rules.md rules 1 to 11), drawn from what the core
// decided: the picker, each state of the selected account, and each rule with exactly the controls
// its record offers, every one reaching its intent and one the record leaves out drawn nowhere.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.input.InputMode
import androidx.compose.ui.test.ComposeUiTestConfig
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.assertIsNotFocused
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.requestFocus
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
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
import uniffi.mailcal_bindings.RulesRemedy
import uniffi.mailcal_bindings.RulesResult
import uniffi.mailcal_bindings.RuleEditor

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
    remedy: RulesRemedy? = null,
    focusAfterEditor: String? = null,
    focusPending: Boolean = false,
) = RulesPage(
    accounts = accounts,
    selected = accounts.firstOrNull()?.accountId,
    picker = FREE,
    state = state,
    rules = rules,
    inactive = inactive,
    add = add,
    refresh = FREE,
    remedy = remedy,
    outcome = outcome,
    editorOpen = false,
    focusAfterEditor = focusAfterEditor,
    focusPending = focusPending,
)

internal fun ruleRow(
    id: String,
    key: String = id,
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
    key = key,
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

private val UNREACHABLE = RulesResult.Refused(RulesFailure.UNREACHABLE)

@RunWith(RobolectricTestRunner::class)
class SettingsRulesTest {
    // Where focus returns is for someone on a keyboard: in touch mode a button or switch takes none.
    @get:Rule val compose = createComposeRule(ComposeUiTestConfig(inputMode = InputMode.Keyboard))

    private val ctx = RuntimeEnvironment.getApplication()
    private val sent = mutableListOf<RulesIntent>()
    private var opened = 0
    private var closed = 0
    private val signedIn = mutableListOf<String>()
    private var page by mutableStateOf<RulesPage?>(rulesPage())
    private var editor by mutableStateOf<RuleEditor?>(null)
    private var onPage by mutableStateOf(true)

    private fun show(shown: RulesPage) {
        page = shown
        compose.setContent {
            Column(modifier = Modifier.verticalScroll(rememberScrollState())) {
                if (onPage) {
                    RulesCategory(
                        RulesUi(
                            page = page,
                            editor = editor,
                            onIntent = { sent += it },
                            onOpened = { opened += 1 },
                            onClosed = { closed += 1 },
                            onSignInAgain = { signedIn += it },
                        ),
                    )
                }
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
        compose.onNodeWithText("grace@test.local · Rules not available").performClick()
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
    fun no_account_used_for_mail_says_so_and_draws_no_picker() {
        show(rulesPage(accounts = emptyList(), state = RulesListState.NoAccounts))
        compose.onNodeWithText(L10n.rules_no_accounts(ctx)).assertExists()
        compose.onNodeWithTag("$RULES_TAG-account").assertDoesNotExist()
    }

    @Test
    fun leaving_the_page_tells_the_core() {
        show(rulesPage())
        assertEquals(0, closed)
        onPage = false
        compose.waitForIdle()
        assertEquals(1, closed)
    }

    @Test
    fun sign_in_again_is_offered_only_where_the_page_says_and_opens_the_account_s_sign_in() {
        show(rulesPage(state = RulesListState.Failed(RulesFailure.NOT_PERMITTED)))
        compose.onNodeWithTag("$RULES_TAG-sign-in-again").assertDoesNotExist()
        page = rulesPage(state = RulesListState.Failed(RulesFailure.NOT_PERMITTED), remedy = RulesRemedy.SIGN_IN_AGAIN)
        compose.onNodeWithText(L10n.rules_sign_in_again_hint(ctx)).assertExists()
        compose.onNodeWithTag("$RULES_TAG-sign-in-again").performClick()
        assertEquals(listOf(ADA.accountId), signedIn)
        assertEquals(emptyList<RulesIntent>(), sent)
    }

    @Test
    fun focus_returns_to_the_rule_the_editor_saved_though_its_id_changed() {
        show(rulesPage(rules = listOf(ruleRow("r1", key = "lists"), ruleRow("r2", key = "spam"))))
        editor = ruleEditor()
        compose.waitForIdle()
        // The save's read gives every row a new id; the key stays, and the page names it.
        page = rulesPage(
            rules = listOf(ruleRow("r7", key = "lists"), ruleRow("r8", key = "spam")),
            focusAfterEditor = "spam",
        )
        editor = null
        compose.waitForIdle()
        compose.onNodeWithTag("${ruleRowTag("spam")}-edit").assertIsFocused()
    }

    @Test
    fun focus_waits_for_the_rules_the_editor_saved_to_be_listed() {
        show(rulesPage(rules = listOf(ruleRow("r1", key = "lists"))))
        editor = ruleEditor()
        compose.waitForIdle()
        // The editor closed before the re-list: the page names neither a row nor New rule yet.
        page = rulesPage(rules = listOf(ruleRow("r1", key = "lists")), focusPending = true)
        editor = null
        compose.waitForIdle()
        compose.onNodeWithTag("$RULES_TAG-new").assertIsNotFocused()
        page = rulesPage(
            rules = listOf(ruleRow("r7", key = "lists"), ruleRow("r8", key = "spam")),
            focusAfterEditor = "spam",
        )
        compose.waitForIdle()
        compose.onNodeWithTag("${ruleRowTag("spam")}-edit").assertIsFocused()
    }

    @Test
    fun focus_stays_on_a_switched_rule_across_the_read_that_follows() {
        show(rulesPage(rules = listOf(ruleRow("r1", key = "lists"), ruleRow("r2", key = "spam"))))
        val toggle = compose.onNodeWithTag("${ruleRowTag("spam")}-toggle")
        toggle.requestFocus()
        toggle.performClick()
        assertEquals(listOf<RulesIntent>(RulesIntent.Toggle("r2")), sent)
        // The write's read gives every row a new id; the switched rule keeps its key.
        page = rulesPage(rules = listOf(ruleRow("r7", key = "lists"), ruleRow("r8", key = "spam", enabled = false)))
        compose.waitForIdle()
        compose.onNodeWithTag("${ruleRowTag("spam")}-toggle").assertIsFocused()
    }

    @Test
    fun focus_returns_to_new_rule_when_the_page_names_no_row() {
        show(rulesPage(rules = listOf(ruleRow("r1"))))
        editor = ruleEditor()
        compose.waitForIdle()
        editor = null
        compose.waitForIdle()
        compose.onNodeWithTag("$RULES_TAG-new").assertIsFocused()
    }

    private fun unreachable() =
        listOf(L10n.rules_outcome_not_saved(ctx), L10n.rules_failure_unreachable(ctx)).joinToString("\n")

    @Test
    fun each_new_outcome_is_announced_even_in_the_same_words() {
        show(rulesPage())
        val announcer = compose.onNodeWithTag("$RULES_TAG-announcer")
        announcer.assert(SemanticsMatcher.keyNotDefined(SemanticsProperties.ContentDescription))
        page = rulesPage(outcome = RulesOutcome(1uL, RulesChangeKind.TOGGLE, UNREACHABLE, transient = false))
        compose.waitForIdle()
        announcer.assert(hasContentDescription(unreachable()))
        // The same words again, from the next change: emptied for a frame, then said again.
        compose.mainClock.autoAdvance = false
        page = rulesPage(outcome = RulesOutcome(2uL, RulesChangeKind.TOGGLE, UNREACHABLE, transient = false))
        val silent = SemanticsMatcher.keyNotDefined(SemanticsProperties.ContentDescription)
        var emptied = false
        repeat(10) {
            compose.mainClock.advanceTimeByFrame()
            if (silent.matches(announcer.fetchSemanticsNode())) emptied = true
        }
        compose.mainClock.autoAdvance = true
        assertTrue("the description is emptied before the same words come back", emptied)
        announcer.assert(hasContentDescription(unreachable()))
    }

    @Test
    fun a_rule_reads_its_name_or_none_whether_it_runs_and_its_summary() {
        show(rulesPage(rules = listOf(ruleRow("r1", name = "Lists"), ruleRow("r2", enabled = false))))
        compose.onNodeWithText("Lists").assertExists()
        // A rule without a name is titled by its first condition and its first action.
        compose.onNodeWithText("From contains ada@test.local → Move to folder Archive").assertExists()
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
        compose.onNodeWithText("From contains ada@test.local → Move to folder Archive").assertExists()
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
        val refused = RulesOutcome(3uL, RulesChangeKind.DELETE, RulesResult.Refused(RulesFailure.STORAGE_FULL), transient = false)
        show(rulesPage(outcome = refused))
        compose.onNodeWithText(L10n.rules_outcome_not_saved(ctx)).assertExists()
        compose.onNodeWithText(L10n.rules_failure_storage_full(ctx)).assertExists()
    }

    @Test
    fun a_rule_saved_at_the_end_of_a_long_list_is_scrolled_into_view_and_focused() {
        val many = (1..14).map { ruleRow("r$it", key = "k$it", name = "Rule $it") }
        page = rulesPage(rules = many)
        editor = ruleEditor()
        compose.setContent {
            Column(modifier = Modifier.height(400.dp).verticalScroll(rememberScrollState())) {
                RulesCategory(RulesUi(page = page, editor = editor, onIntent = { sent += it }))
            }
        }
        compose.waitForIdle()
        page = rulesPage(rules = many + ruleRow("r15", key = "k15", name = "Rule 15"), focusAfterEditor = "k15")
        editor = null
        compose.waitForIdle()
        compose.onNodeWithTag("${ruleRowTag("k15")}-edit").assertIsDisplayed().assertIsFocused()
    }

    @Test
    fun the_delete_question_names_the_rule_where_it_has_a_name() {
        show(rulesPage(rules = listOf(ruleRow("r1", name = "Lists"), ruleRow("r2"))))
        compose.onNodeWithTag("${ruleRowTag("r1")}-delete").performClick()
        compose.onNodeWithText(L10n.rules_delete_title_named(ctx, "Lists")).assertExists()
        compose.onNodeWithText(L10n.action_cancel(ctx)).performClick()
        compose.onNodeWithTag("${ruleRowTag("r2")}-delete").performScrollTo().performClick()
        compose.onNodeWithText(L10n.rules_delete_title(ctx)).assertExists()
    }

    @Test
    fun focus_return_keeps_only_the_rows_listed_and_answers_once_the_editor_closes() {
        val focus = RulesFocusReturn()
        val lists = focus.row("lists")
        focus.row("spam")
        focus.retain(listOf("lists"))
        assertEquals(1, focus.held)
        val listsView = focus.view("lists")
        assertEquals(1, focus.held)
        assertEquals(null, focus.follow(editorOpen = false, pending = false, target = "lists"))
        assertEquals(null, focus.follow(editorOpen = true, pending = false, target = null))
        val back = focus.follow(editorOpen = false, pending = false, target = "lists")
        assertEquals(lists, back?.focus)
        assertEquals("the row is scrolled into view as well", listsView, back?.view)
        assertEquals(null, focus.follow(editorOpen = false, pending = false, target = "lists"))
        focus.follow(editorOpen = true, pending = false, target = null)
        val none = focus.follow(editorOpen = false, pending = false, target = null)
        assertEquals(focus.newRule, none?.focus)
        assertEquals(null, none?.view)
    }
}
