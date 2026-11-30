// Switching a rule on Settings → Rules without a flash (docs/mail-rules.md rules 8, 11 and 21,
// docs/waiting.md rule 8): every other control keeps its look while quick work runs, the switch moves
// at once with its progress inside the thumb, "Off" keeps the card's height, and a confirmation is a
// snackbar that takes no room on the page.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import kotlin.math.abs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import uniffi.mailcal_bindings.ControlState
import uniffi.mailcal_bindings.RulesChangeKind
import uniffi.mailcal_bindings.RulesIntent
import uniffi.mailcal_bindings.RulesOutcome
import uniffi.mailcal_bindings.RulesPage
import uniffi.mailcal_bindings.RulesResult

/** The core's threshold as a test states it: what the page is told, not what the core says today. */
private const val HELD_LOOK_AFTER_MS = 300L

@RunWith(RobolectricTestRunner::class)
class SettingsRulesSwitchTest {
    @get:Rule val compose = createComposeRule()

    private val ctx = RuntimeEnvironment.getApplication()
    private val sent = mutableListOf<RulesIntent>()
    private var page by mutableStateOf(rulesPage())

    private fun show(shown: RulesPage) {
        page = shown
        compose.setContent {
            Column(modifier = Modifier.verticalScroll(rememberScrollState())) {
                RulesCategory(RulesUi(page = page, editor = null, onIntent = { sent += it }, heldLookAfterMs = HELD_LOOK_AFTER_MS))
            }
        }
    }

    /** The page while a switch is written: that switch runs, every other control is held. */
    private fun switching(): RulesPage {
        val running = ControlState(enabled = false, running = true)
        val switched = ruleRow("r1", key = "lists", enabled = false, controls = HELD).copy(toggle = running)
        return rulesPage(rules = listOf(switched, ruleRow("r2", key = "spam", controls = HELD)), add = HELD)
            .copy(refresh = HELD, picker = HELD)
    }

    @Test
    fun a_quick_switch_draws_no_other_control_disabled_and_refuses_presses_at_once() {
        show(rulesPage(rules = listOf(ruleRow("r1", key = "lists"), ruleRow("r2", key = "spam"))))
        compose.waitForIdle()
        compose.mainClock.autoAdvance = false
        page = switching()
        Snapshot.sendApplyNotifications()
        compose.mainClock.advanceTimeByFrame()
        compose.mainClock.advanceTimeByFrame()
        val spamEdit = compose.onNodeWithTag("${ruleRowTag("spam")}-edit")
        for (tag in listOf("${ruleRowTag("spam")}-edit", "${ruleRowTag("spam")}-toggle", "$RULES_TAG-new", "$RULES_TAG-refresh")) {
            compose.onNodeWithTag(tag).assertIsEnabled()
        }
        spamEdit.performClick()
        compose.mainClock.advanceTimeByFrame()
        assertEquals("a held control refuses a press however it looks", emptyList<RulesIntent>(), sent)

        // Work that runs past the threshold draws what it holds held.
        compose.mainClock.advanceTimeBy(HELD_LOOK_AFTER_MS + 100)
        spamEdit.assertIsNotEnabled()
        compose.onNodeWithTag("$RULES_TAG-new").assertIsNotEnabled()
        compose.mainClock.autoAdvance = true
    }

    @Test
    fun a_control_held_when_the_page_is_first_drawn_looks_held_at_once() {
        compose.mainClock.autoAdvance = false
        val first = ruleRow("r1", key = "lists").copy(moveUp = HELD)
        show(rulesPage(rules = listOf(first, ruleRow("r2", key = "spam"))))
        compose.mainClock.advanceTimeByFrame()
        compose.onNodeWithTag("${ruleRowTag("lists")}-up").assertIsNotEnabled()
        compose.onNodeWithTag("${ruleRowTag("spam")}-up").assertIsEnabled()
        compose.mainClock.autoAdvance = true
    }

    @Test
    fun the_switch_shows_the_position_written_with_its_progress_inside_the_thumb() {
        show(switching())
        compose.waitForIdle()
        val toggle = compose.onNodeWithTag("${ruleRowTag("lists")}-toggle")
        toggle.assertIsOff()
        compose.onNodeWithTag("${ruleRowTag("lists")}-toggle-running", useUnmergedTree = true).assertExists()
        page = rulesPage(rules = listOf(ruleRow("r1", key = "lists", enabled = true), ruleRow("r2", key = "spam")))
        compose.waitForIdle()
        toggle.assertIsOn()
        compose.onNodeWithTag("${ruleRowTag("lists")}-toggle-running", useUnmergedTree = true).assertDoesNotExist()
    }

    @Test
    fun every_switch_ends_at_the_row_s_end_whatever_its_title() {
        show(
            rulesPage(
                rules = listOf(
                    ruleRow("r1", key = "long", name = "Bob to the 2026 folder", enabled = true),
                    ruleRow("r2", key = "short", name = "Bob", enabled = true),
                ),
            ),
        )
        compose.waitForIdle()
        val end = { key: String ->
            compose.onNodeWithTag("${ruleRowTag(key)}-toggle-switch", useUnmergedTree = true)
                .getUnclippedBoundsInRoot().right.value
        }
        assertEquals(end("long"), end("short"), 0.5f)
    }

    @Test
    fun off_sits_beside_the_title_so_a_switched_rule_keeps_its_height() {
        show(rulesPage(rules = listOf(ruleRow("r1", key = "lists", name = "Lists", enabled = true))))
        compose.waitForIdle()
        val on = compose.onNodeWithTag(ruleRowTag("lists")).getUnclippedBoundsInRoot()
        page = rulesPage(rules = listOf(ruleRow("r1", key = "lists", name = "Lists", enabled = false)))
        compose.waitForIdle()
        val off = compose.onNodeWithTag(ruleRowTag("lists")).getUnclippedBoundsInRoot()
        assertEquals(on.bottom - on.top, off.bottom - off.top)
        val title = compose.onNodeWithText("Lists", useUnmergedTree = true).getUnclippedBoundsInRoot()
        val word = compose.onNodeWithText(L10n.rules_off(ctx), useUnmergedTree = true).getUnclippedBoundsInRoot()
        val middle = { top: Float, bottom: Float -> (top + bottom) / 2 }
        assertTrue(
            "Off is on the title's line",
            abs(middle(title.top.value, title.bottom.value) - middle(word.top.value, word.bottom.value)) <= 4f,
        )
    }

    @Test
    fun a_confirmation_is_a_snackbar_that_moves_nothing_on_the_page() {
        show(rulesPage(rules = listOf(ruleRow("r1", key = "lists"))))
        compose.waitForIdle()
        val before = compose.onNodeWithTag("$RULES_TAG-refresh").getUnclippedBoundsInRoot()
        page = rulesPage(
            rules = listOf(ruleRow("r2", key = "lists", enabled = false)),
            outcome = RulesOutcome(4uL, RulesChangeKind.TOGGLE, RulesResult.Saved(emptyList()), transient = true),
        )
        // Caught while it shows, before it times out.
        compose.waitUntil(2_000) { compose.onAllNodesWithText(L10n.rules_outcome_saved(ctx)).fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("$RULES_TAG-outcome").assertDoesNotExist()
        assertEquals(before, compose.onNodeWithTag("$RULES_TAG-refresh").getUnclippedBoundsInRoot())
    }

    @Test
    fun a_lasting_outcome_stays_a_line_on_the_page() {
        show(
            rulesPage(
                outcome = RulesOutcome(5uL, RulesChangeKind.TOGGLE, RulesResult.MayHaveSaved, transient = false),
            ),
        )
        compose.waitForIdle()
        compose.onNodeWithTag("$RULES_TAG-outcome").assertExists()
        compose.onNodeWithTag("$RULES_TAG-snackbar").assertDoesNotExist()
    }
}
