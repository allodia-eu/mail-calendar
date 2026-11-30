// Settings → Automatic replies as a person meets it (docs/automatic-replies.md rules 1 to 4 and 13),
// drawn from what the core decided: the picker, each state of the selected account, Refresh and
// Sign in again, what the last change came to, and the call that tells the core the app is back.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.LifecycleRegistry
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import uniffi.mailcal_bindings.AutomaticRepliesAccount
import uniffi.mailcal_bindings.AutomaticRepliesChangeKind
import uniffi.mailcal_bindings.AutomaticRepliesFailure
import uniffi.mailcal_bindings.AutomaticRepliesIntent
import uniffi.mailcal_bindings.AutomaticRepliesOffer
import uniffi.mailcal_bindings.AutomaticRepliesOutcome
import uniffi.mailcal_bindings.AutomaticRepliesPage
import uniffi.mailcal_bindings.AutomaticRepliesRemedy
import uniffi.mailcal_bindings.AutomaticRepliesState
import uniffi.mailcal_bindings.AutomaticReplyBody
import uniffi.mailcal_bindings.AutomaticReplyForm
import uniffi.mailcal_bindings.AutomaticReplyMessage
import uniffi.mailcal_bindings.AutomaticReplyMoment
import uniffi.mailcal_bindings.AutomaticReplyResult
import uniffi.mailcal_bindings.AutomaticReplyRulesEffect
import uniffi.mailcal_bindings.AutomaticReplyWindow

internal val REPLY_ADA = AutomaticRepliesAccount("acc-ada", "ada@test.local", AutomaticRepliesOffer.OFFERED)
internal val REPLY_GRACE = AutomaticRepliesAccount("acc-grace", "grace@test.local", AutomaticRepliesOffer.NOT_OFFERED)

/** A form as an account that keeps either end and nothing else would answer it, before any change. */
internal fun replyForm(
    enabled: Boolean = false,
    message: String = "<p>Away until Monday.</p>",
    preview: String = "Away until Monday.",
    window: AutomaticReplyWindow? = AutomaticReplyWindow.EITHER_END,
    seed: ULong = 1u,
) = AutomaticReplyForm(
    enabled = enabled,
    switch = FREE,
    sendingNow = false,
    window = window,
    start = window?.let { AutomaticReplyMoment(date = null, time = null, control = FREE) },
    end = window?.let { AutomaticReplyMoment(date = null, time = null, control = FREE) },
    subject = null,
    message = AutomaticReplyMessage(body = AutomaticReplyBody.Html(message), preview = preview, seed = seed, control = FREE),
    audience = null,
    refusal = null,
    save = HELD,
    discard = null,
)

internal fun repliesPage(
    state: AutomaticRepliesState = AutomaticRepliesState.Read,
    form: AutomaticReplyForm? = replyForm(),
    accounts: List<AutomaticRepliesAccount> = listOf(REPLY_ADA, REPLY_GRACE),
    remedy: AutomaticRepliesRemedy? = null,
    readFailed: AutomaticRepliesFailure? = null,
    outcome: AutomaticRepliesOutcome? = null,
) = AutomaticRepliesPage(
    accounts = accounts,
    selected = accounts.firstOrNull()?.accountId,
    picker = FREE,
    state = state,
    form = form.takeIf { state == AutomaticRepliesState.Read },
    refresh = FREE,
    readFailed = readFailed,
    remedy = remedy,
    outcome = outcome,
)

private fun saved(serial: ULong, change: AutomaticRepliesChangeKind, rules: AutomaticReplyRulesEffect? = null) =
    AutomaticRepliesOutcome(serial, REPLY_ADA.accountId, change, AutomaticReplyResult.Saved(rules), transient = rules == null)

@RunWith(RobolectricTestRunner::class)
class SettingsAutomaticRepliesTest {
    @get:Rule val compose = createComposeRule()

    private val ctx = RuntimeEnvironment.getApplication()
    private val sent = mutableListOf<AutomaticRepliesIntent>()
    private var opened = 0
    private val signedIn = mutableListOf<String>()
    private var page by mutableStateOf<AutomaticRepliesPage?>(repliesPage())

    private fun show(shown: AutomaticRepliesPage) {
        page = shown
        compose.setContent {
            Column(modifier = Modifier.verticalScroll(rememberScrollState())) {
                AutomaticRepliesCategory(
                    AutomaticRepliesUi(
                        page = page,
                        onIntent = { sent += it },
                        onOpened = { opened += 1 },
                        onSignInAgain = { signedIn += it },
                    ),
                )
            }
        }
        compose.waitForIdle()
    }

    @Test
    fun opening_the_page_asks_the_core_once() {
        show(repliesPage(state = AutomaticRepliesState.Loading))
        page = repliesPage()
        compose.waitForIdle()
        assertEquals(1, opened)
    }

    @Test
    fun the_picker_lists_every_account_with_its_offer_and_selects_one() {
        show(repliesPage())
        compose.onNodeWithTag("$AUTOMATIC_REPLIES_TAG-account").performClick()
        compose.onNodeWithText("grace@test.local · ${L10n.automatic_replies_offer_not_offered(ctx)}").performClick()
        assertEquals(listOf<AutomaticRepliesIntent>(AutomaticRepliesIntent.SelectAccount(REPLY_GRACE.accountId)), sent)
    }

    @Test
    fun each_state_says_what_it_is_and_draws_no_form() {
        show(repliesPage(state = AutomaticRepliesState.Loading))
        compose.onNodeWithText(L10n.automatic_replies_loading(ctx)).assertExists()
        compose.onNodeWithTag("$AUTOMATIC_REPLIES_TAG-switch").assertDoesNotExist()
        page = repliesPage(state = AutomaticRepliesState.NotConnected)
        compose.onNodeWithText(L10n.automatic_replies_not_connected(ctx)).assertExists()
        page = repliesPage(state = AutomaticRepliesState.NotOffered)
        compose.onNodeWithText(L10n.automatic_replies_not_offered(ctx)).assertExists()
        compose.onNodeWithTag("$AUTOMATIC_REPLIES_TAG-switch").assertDoesNotExist()
        compose.onNodeWithTag("$AUTOMATIC_REPLIES_TAG-save").assertDoesNotExist()
        page = repliesPage()
        compose.onNodeWithTag("$AUTOMATIC_REPLIES_TAG-switch").assertExists()
    }

    @Test
    fun no_account_used_for_mail_says_so_and_draws_no_picker() {
        show(repliesPage(accounts = emptyList(), state = AutomaticRepliesState.NoAccounts))
        compose.onNodeWithText(L10n.automatic_replies_no_accounts(ctx)).assertExists()
        compose.onNodeWithTag("$AUTOMATIC_REPLIES_TAG-account").assertDoesNotExist()
    }

    @Test
    fun a_failed_read_says_why_and_try_again_refreshes() {
        show(repliesPage(state = AutomaticRepliesState.Failed(AutomaticRepliesFailure.UNREACHABLE)))
        compose.onNodeWithText(L10n.automatic_replies_read_failed(ctx)).assertExists()
        compose.onNodeWithText(L10n.automatic_replies_failure_unreachable(ctx)).assertExists()
        compose.onNodeWithTag("$AUTOMATIC_REPLIES_TAG-try-again").performClick()
        assertEquals(listOf<AutomaticRepliesIntent>(AutomaticRepliesIntent.Refresh), sent)
    }

    @Test
    fun a_failed_re_read_keeps_the_form_says_why_above_it_and_goes_once_a_read_succeeds() {
        show(repliesPage(readFailed = AutomaticRepliesFailure.NOT_PERMITTED, remedy = AutomaticRepliesRemedy.SIGN_IN_AGAIN))
        compose.onNodeWithText(L10n.automatic_replies_read_again_failed(ctx)).assertExists()
        compose.onNodeWithText(L10n.automatic_replies_failure_not_permitted(ctx)).assertExists()
        compose.onNodeWithTag("$AUTOMATIC_REPLIES_TAG-switch").assertExists()
        compose.onNodeWithTag("$AUTOMATIC_REPLIES_TAG-message").assertExists()
        compose.onNodeWithTag("$AUTOMATIC_REPLIES_TAG-sign-in-again").performClick()
        assertEquals(listOf(REPLY_ADA.accountId), signedIn)
        compose.onNodeWithTag("$AUTOMATIC_REPLIES_TAG-try-again").performClick()
        assertEquals(listOf<AutomaticRepliesIntent>(AutomaticRepliesIntent.Refresh), sent)
        // Read again: the line goes, and Refresh is back in its place.
        page = repliesPage()
        compose.waitForIdle()
        compose.onNodeWithText(L10n.automatic_replies_read_again_failed(ctx)).assertDoesNotExist()
        compose.onNodeWithTag("$AUTOMATIC_REPLIES_TAG-try-again").assertDoesNotExist()
        compose.onNodeWithTag("$AUTOMATIC_REPLIES_TAG-refresh").assertExists()
    }

    @Test
    fun refresh_reads_the_shown_reply_again() {
        show(repliesPage())
        compose.onNodeWithTag("$AUTOMATIC_REPLIES_TAG-refresh").performClick()
        assertEquals(listOf<AutomaticRepliesIntent>(AutomaticRepliesIntent.Refresh), sent)
    }

    @Test
    fun sign_in_again_is_offered_only_where_the_page_says_and_opens_the_account_s_sign_in() {
        val failed = AutomaticRepliesState.Failed(AutomaticRepliesFailure.NOT_PERMITTED)
        show(repliesPage(state = failed))
        compose.onNodeWithTag("$AUTOMATIC_REPLIES_TAG-sign-in-again").assertDoesNotExist()
        page = repliesPage(state = failed, remedy = AutomaticRepliesRemedy.SIGN_IN_AGAIN)
        compose.onNodeWithText(L10n.automatic_replies_sign_in_again_hint(ctx)).assertExists()
        compose.onNodeWithTag("$AUTOMATIC_REPLIES_TAG-sign-in-again").performClick()
        assertEquals(listOf(REPLY_ADA.accountId), signedIn)
        assertEquals(emptyList<AutomaticRepliesIntent>(), sent)
    }

    @Test
    fun a_confirmation_is_a_snackbar_that_moves_nothing_on_the_page() {
        show(repliesPage())
        val before = compose.onNodeWithTag("$AUTOMATIC_REPLIES_TAG-switch").getUnclippedBoundsInRoot()
        page = repliesPage(outcome = saved(1uL, AutomaticRepliesChangeKind.SAVE))
        compose.waitUntil(2_000) {
            compose.onAllNodesWithText(L10n.automatic_replies_outcome_saved(ctx)).fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithTag("$AUTOMATIC_REPLIES_TAG-outcome").assertDoesNotExist()
        assertEquals(before, compose.onNodeWithTag("$AUTOMATIC_REPLIES_TAG-switch").getUnclippedBoundsInRoot())
    }

    @Test
    fun turned_off_from_the_notice_is_said_as_such() {
        show(repliesPage())
        page = repliesPage(outcome = saved(2uL, AutomaticRepliesChangeKind.TURN_OFF))
        compose.waitUntil(2_000) {
            compose.onAllNodesWithText(L10n.automatic_replies_outcome_turned_off(ctx)).fetchSemanticsNodes().isNotEmpty()
        }
    }

    @Test
    fun rules_switched_off_by_the_server_stay_a_line_on_the_page() {
        for ((effect, line) in listOf(
            AutomaticReplyRulesEffect.SWITCHED_OFF to L10n.automatic_replies_rules_switched_off(ctx),
            AutomaticReplyRulesEffect.STILL_OFF to L10n.automatic_replies_rules_still_off(ctx),
            AutomaticReplyRulesEffect.UNKNOWN to L10n.automatic_replies_rules_unknown(ctx),
        )) {
            val outcome = saved(3uL, AutomaticRepliesChangeKind.SAVE, effect)
            assertEquals(listOf(L10n.automatic_replies_outcome_saved(ctx), line), AutomaticRepliesWords.outcome(ctx, outcome))
        }
        show(repliesPage(outcome = saved(3uL, AutomaticRepliesChangeKind.SAVE, AutomaticReplyRulesEffect.SWITCHED_OFF)))
        compose.onNodeWithTag("$AUTOMATIC_REPLIES_TAG-outcome").assertExists()
        compose.onNodeWithText(L10n.automatic_replies_rules_switched_off(ctx)).assertExists()
        compose.onNodeWithTag("$AUTOMATIC_REPLIES_TAG-snackbar").assertDoesNotExist()
    }

    @Test
    fun every_other_outcome_is_worded_on_the_page() {
        fun lasting(result: AutomaticReplyResult) = repliesPage(
            outcome = AutomaticRepliesOutcome(4uL, REPLY_ADA.accountId, AutomaticRepliesChangeKind.SAVE, result, transient = false),
        )
        show(lasting(AutomaticReplyResult.Refused(AutomaticRepliesFailure.STORAGE_FULL)))
        compose.onNodeWithText(L10n.automatic_replies_outcome_not_saved(ctx)).assertExists()
        compose.onNodeWithText(L10n.automatic_replies_failure_storage_full(ctx)).assertExists()
        page = lasting(AutomaticReplyResult.ChangedElsewhere)
        compose.onNodeWithText(L10n.automatic_replies_outcome_changed_elsewhere(ctx)).assertExists()
        page = lasting(AutomaticReplyResult.MayHaveSaved)
        compose.onNodeWithText(L10n.automatic_replies_outcome_may_have_saved(ctx)).assertExists()
        page = lasting(AutomaticReplyResult.AccountGone)
        compose.onNodeWithText(L10n.automatic_replies_outcome_account_gone(ctx)).assertExists()
    }

    @Test
    fun each_new_lasting_outcome_is_announced_and_the_one_standing_at_opening_is_not() {
        val refused = AutomaticReplyResult.Refused(AutomaticRepliesFailure.UNREACHABLE)
        show(repliesPage(outcome = AutomaticRepliesOutcome(5uL, REPLY_ADA.accountId, AutomaticRepliesChangeKind.SAVE, refused, transient = false)))
        val announcer = compose.onNodeWithTag("$AUTOMATIC_REPLIES_TAG-announcer")
        announcer.assert(SemanticsMatcher.keyNotDefined(SemanticsProperties.ContentDescription))
        page = repliesPage(outcome = AutomaticRepliesOutcome(6uL, REPLY_ADA.accountId, AutomaticRepliesChangeKind.SAVE, refused, transient = false))
        compose.waitForIdle()
        val words = listOf(L10n.automatic_replies_outcome_not_saved(ctx), L10n.automatic_replies_failure_unreachable(ctx))
        announcer.assert(hasContentDescription(words.joinToString("\n")))
    }

    @Test
    fun each_return_to_the_front_tells_the_core() {
        var returned = 0
        val owner = object : LifecycleOwner {
            val registry = LifecycleRegistry.createUnsafe(this)
            override val lifecycle: Lifecycle get() = registry
        }
        owner.registry.addObserver(ForegroundReturns { returned += 1 })
        owner.registry.currentState = Lifecycle.State.STARTED
        assertEquals("started is not yet at the front", 0, returned)
        owner.registry.currentState = Lifecycle.State.RESUMED
        assertEquals(1, returned)
        // Every resume is told, however soon: the core decides how often it reads.
        owner.registry.currentState = Lifecycle.State.STARTED
        owner.registry.currentState = Lifecycle.State.RESUMED
        owner.registry.currentState = Lifecycle.State.CREATED
        owner.registry.currentState = Lifecycle.State.RESUMED
        assertEquals(3, returned)
    }
}
