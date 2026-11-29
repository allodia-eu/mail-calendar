// The form on Settings → Automatic replies (docs/automatic-replies.md rules 5 to 11, docs/waiting.md
// rule 8): exactly the fields the record holds, each edit sent as one change, the days and their
// times, the formatting hint, the refusal, Save and Discard, and fields held while work runs that
// keep their look until the held look is due.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import java.util.Locale
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import uniffi.mailcal_bindings.AutomaticRepliesIntent
import uniffi.mailcal_bindings.AutomaticReplyAudience
import uniffi.mailcal_bindings.AutomaticReplyAudiencePicker
import uniffi.mailcal_bindings.AutomaticReplyChange
import uniffi.mailcal_bindings.AutomaticReplyDay
import uniffi.mailcal_bindings.AutomaticReplyForm
import uniffi.mailcal_bindings.AutomaticReplyFormatting
import uniffi.mailcal_bindings.AutomaticReplyRefusal
import uniffi.mailcal_bindings.AutomaticReplyText
import uniffi.mailcal_bindings.ControlState

/** The core's threshold as a test states it: what the page is told, not what the core says today. */
private const val HELD_LOOK_AFTER_MS = 300L

private val RUNNING = ControlState(enabled = false, running = true)

@RunWith(RobolectricTestRunner::class)
class SettingsAutomaticRepliesFormTest {
    @get:Rule val compose = createComposeRule()

    private val ctx = RuntimeEnvironment.getApplication()
    private val tag = AUTOMATIC_REPLIES_TAG
    private val sent = mutableListOf<AutomaticRepliesIntent>()
    private var form by mutableStateOf(replyForm())

    private fun show(shown: AutomaticReplyForm, heldLookAfterMs: Long? = null, use24Hour: Boolean = true) {
        form = shown
        compose.setContent {
            CompositionLocalProvider(LocalUse24Hour provides use24Hour) {
                Column(modifier = Modifier.verticalScroll(rememberScrollState())) {
                    AutomaticRepliesCategory(
                        AutomaticRepliesUi(page = repliesPage(form = form), onIntent = { sent += it }, heldLookAfterMs = heldLookAfterMs),
                    )
                }
            }
        }
        compose.waitForIdle()
    }

    private fun changes() = sent.map { (it as AutomaticRepliesIntent.Change).change }

    /** Everything a Gmail account holds, changed so Save and Discard are offered. */
    private fun everything() = replyForm(enabled = true).copy(
        sendingNow = true,
        firstDay = AutomaticReplyDay(date = "2026-12-21", time = "09:30", control = FREE),
        lastDay = AutomaticReplyDay(date = "2027-01-04", time = null, control = FREE),
        subject = AutomaticReplyText(text = "Away", control = FREE),
        audience = AutomaticReplyAudiencePicker(
            selected = AutomaticReplyAudience.EVERYONE,
            offered = listOf(AutomaticReplyAudience.EVERYONE, AutomaticReplyAudience.CONTACTS),
            control = FREE,
        ),
        save = FREE,
        discard = FREE,
    )

    @Test
    fun a_field_the_record_leaves_out_is_not_drawn() {
        show(replyForm(dates = null))
        compose.onNodeWithTag("$tag-switch").assertExists()
        compose.onNodeWithTag("$tag-message").assertExists()
        for (absent in listOf("first-day", "last-day", "subject", "audience", "refusal", "discard")) {
            compose.onNodeWithTag("$tag-$absent").assertDoesNotExist()
        }
        compose.onNodeWithText(L10n.automatic_replies_sending_now(ctx)).assertDoesNotExist()
        compose.onNodeWithTag("$tag-save").assertIsNotEnabled()
    }

    @Test
    fun every_field_the_record_holds_is_drawn_with_what_it_holds() {
        show(everything())
        compose.onNodeWithTag("$tag-switch").assertIsOn()
        compose.onNodeWithText(L10n.automatic_replies_sending_now(ctx)).assertExists()
        val locale = catalogLocale(ctx)
        val first = "${dayText("2026-12-21", locale)} ${L10n.automatic_replies_from_time(ctx, "09:30")}"
        compose.onNodeWithTag("$tag-first-day").assertTextContains(first)
        // The person who reads it hears what it is as well as what it holds.
        compose.onNodeWithContentDescription("${L10n.automatic_replies_first_day(ctx)}, $first").assertExists()
        compose.onNodeWithTag("$tag-last-day").assertTextContains(dayText("2027-01-04", locale))
        compose.onNodeWithTag("$tag-subject").assertTextContains("Away")
        compose.onNodeWithText(L10n.automatic_replies_subject_hint(ctx)).assertExists()
        compose.onNodeWithTag("$tag-message").assertTextContains("Away until Monday.")
        compose.onNodeWithTag("$tag-audience").assertTextContains(L10n.automatic_replies_audience_everyone(ctx))
        compose.onNodeWithTag("$tag-discard").performScrollTo().assertIsEnabled()
        compose.onNodeWithTag("$tag-save").assertIsEnabled()
    }

    @Test
    fun a_day_s_time_follows_the_twelve_hour_setting() {
        show(everything(), use24Hour = false)
        val first = "${dayText("2026-12-21", catalogLocale(ctx))} ${L10n.automatic_replies_from_time(ctx, "9:30 AM")}"
        compose.onNodeWithTag("$tag-first-day").assertTextContains(first)
        val until = AutomaticReplyDay(date = "2027-01-04", time = "17:00", control = FREE)
        assertEquals(
            "${dayText("2027-01-04", Locale.UK)} ${L10n.automatic_replies_until_time(ctx, "5:00 PM")}",
            AutomaticRepliesWords.lastDay(ctx, until, Locale.UK, use24Hour = false),
        )
    }

    @Test
    fun a_day_left_empty_says_what_no_day_means() {
        show(replyForm())
        compose.onNodeWithTag("$tag-first-day").assertTextContains(L10n.automatic_replies_no_first_day(ctx))
        compose.onNodeWithTag("$tag-last-day").assertTextContains(L10n.automatic_replies_no_last_day(ctx))
        val until = AutomaticReplyDay(date = "2027-01-04", time = "17:00", control = FREE)
        assertEquals(
            "${dayText("2027-01-04", Locale.UK)} ${L10n.automatic_replies_until_time(ctx, "17:00")}",
            AutomaticRepliesWords.lastDay(ctx, until, Locale.UK, use24Hour = true),
        )
    }

    @Test
    fun each_edit_is_one_change_and_save_and_discard_send_theirs() {
        show(everything())
        compose.onNodeWithTag("$tag-switch").performClick()
        compose.onNodeWithTag("$tag-subject").performTextInput("!")
        compose.onNodeWithTag("$tag-message").performTextInput(" Back soon.")
        compose.onNodeWithTag("$tag-audience").performScrollTo().performClick()
        compose.onNodeWithText(L10n.automatic_replies_audience_contacts(ctx)).performClick()
        compose.onNodeWithTag("$tag-discard").performScrollTo().performClick()
        compose.onNodeWithTag("$tag-save").performClick()
        assertEquals(
            listOf(
                AutomaticRepliesIntent.Change(AutomaticReplyChange.SetEnabled(false)),
                AutomaticRepliesIntent.Change(AutomaticReplyChange.SetSubject("Away!")),
                AutomaticRepliesIntent.Change(AutomaticReplyChange.SetMessage("Away until Monday. Back soon.")),
                AutomaticRepliesIntent.Change(AutomaticReplyChange.SetAudience(AutomaticReplyAudience.CONTACTS)),
                AutomaticRepliesIntent.Discard,
                AutomaticRepliesIntent.Save,
            ),
            sent,
        )
    }

    @Test
    fun a_day_is_cleared_from_its_picker_and_done_on_the_same_day_sends_nothing() {
        show(everything())
        compose.onNodeWithTag("$tag-first-day").performClick()
        compose.onNodeWithTag("$tag-first-day-done").performClick()
        assertEquals("the day already shown changes nothing", emptyList<AutomaticRepliesIntent>(), sent)
        compose.onNodeWithTag("$tag-last-day").performClick()
        compose.onNodeWithTag("$tag-last-day-cancel").performClick()
        compose.onNodeWithTag("$tag-last-day").performClick()
        compose.onNodeWithTag("$tag-last-day-clear").assertTextContains(L10n.automatic_replies_no_last_day(ctx)).performClick()
        assertEquals(listOf<AutomaticReplyChange>(AutomaticReplyChange.SetLastDay(null)), changes())
    }

    @Test
    fun an_empty_day_offers_no_clearing_and_a_picked_day_is_sent_as_the_core_reads_one() {
        show(replyForm())
        compose.onNodeWithTag("$tag-first-day").performClick()
        compose.onNodeWithTag("$tag-first-day-clear").assertDoesNotExist()
        compose.onNodeWithTag("$tag-first-day-done").performClick()
        assertEquals("nothing picked sends nothing", emptyList<AutomaticRepliesIntent>(), sent)
        val picked = dayMillis("2026-12-21")
        assertEquals("the picker counts a day from midnight UTC", 1_797_811_200_000L, picked)
        assertEquals("2026-12-21", pickedDay(picked, null))
        assertEquals("2026-12-21", pickedDay(picked, "2026-12-20"))
        assertNull(pickedDay(picked, "2026-12-21"))
        assertNull(pickedDay(null, "2026-12-21"))
    }

    @Test
    fun the_formatting_hint_is_said_before_and_after_the_person_types() {
        val kept = replyForm().let { it.copy(message = it.message.copy(formatting = AutomaticReplyFormatting.KEPT_UNTIL_EDITED)) }
        show(kept)
        compose.onNodeWithText(L10n.automatic_replies_formatting_kept(ctx)).assertExists()
        form = kept.copy(message = kept.message.copy(formatting = AutomaticReplyFormatting.PLAIN_TEXT))
        compose.waitForIdle()
        compose.onNodeWithText(L10n.automatic_replies_formatting_plain(ctx)).assertExists()
        compose.onNodeWithText(L10n.automatic_replies_formatting_kept(ctx)).assertDoesNotExist()
    }

    @Test
    fun each_refusal_is_said_above_a_held_save() {
        show(replyForm())
        for (refusal in AutomaticReplyRefusal.entries) {
            form = replyForm().copy(refusal = refusal)
            compose.waitForIdle()
            compose.onNodeWithTag("$tag-refusal").assertTextContains(AutomaticRepliesWords.refusal(ctx, refusal))
            compose.onNodeWithTag("$tag-save").assertIsNotEnabled().performClick()
        }
        assertEquals("a held Save sends nothing", emptyList<AutomaticRepliesIntent>(), sent)
    }

    @Test
    fun a_typed_text_the_core_has_not_caught_up_with_stays_in_the_field() {
        show(replyForm(message = ""))
        val field = compose.onNodeWithTag("$tag-message")
        field.performTextInput("A")
        field.performTextInput("B")
        form = replyForm(message = "A")
        compose.waitForIdle()
        field.assertTextContains("AB")
        field.assert(SemanticsMatcher.expectValue(SemanticsProperties.TextSelectionRange, TextRange(2)))
        assertEquals(
            listOf<AutomaticReplyChange>(AutomaticReplyChange.SetMessage("A"), AutomaticReplyChange.SetMessage("AB")),
            changes(),
        )
        // Discard: the core moved the text somewhere the field never sent.
        form = replyForm(message = "Away until Monday.")
        compose.waitForIdle()
        field.assertTextContains("Away until Monday.")
    }

    /** The form while Save writes: Save runs, every other control is held. */
    private fun saving() = everything().copy(
        switch = HELD,
        firstDay = everything().firstDay?.copy(control = HELD),
        lastDay = everything().lastDay?.copy(control = HELD),
        subject = everything().subject?.copy(control = HELD),
        message = everything().message.copy(control = HELD),
        audience = everything().audience?.copy(control = HELD),
        save = RUNNING,
        discard = HELD,
    )

    @Test
    fun quick_work_holds_the_fields_without_greying_them_and_refuses_every_edit() {
        show(everything(), heldLookAfterMs = HELD_LOOK_AFTER_MS)
        compose.mainClock.autoAdvance = false
        form = saving()
        Snapshot.sendApplyNotifications()
        compose.mainClock.advanceTimeByFrame()
        compose.mainClock.advanceTimeByFrame()
        for (field in listOf("switch", "first-day", "subject", "message", "discard")) {
            compose.onNodeWithTag("$tag-$field").assertIsEnabled()
        }
        compose.onNodeWithTag("$tag-save-running", useUnmergedTree = true).assertExists()
        compose.onNodeWithTag("$tag-switch").performClick()
        // A held field takes no typing at all, or sends none of what it was given.
        runCatching { compose.onNodeWithTag("$tag-message").performTextInput("x") }
        compose.onNodeWithTag("$tag-first-day").performClick()
        compose.mainClock.advanceTimeByFrame()
        compose.onNodeWithTag("$tag-first-day-done").assertDoesNotExist()
        assertEquals("a held field refuses an edit however it looks", emptyList<AutomaticRepliesIntent>(), sent)

        // Work that runs past the threshold draws what it holds held.
        compose.mainClock.advanceTimeBy(HELD_LOOK_AFTER_MS + 100)
        compose.onNodeWithTag("$tag-message").assertIsNotEnabled()
        compose.onNodeWithTag("$tag-switch").assertIsNotEnabled()
        compose.mainClock.autoAdvance = true
    }

    @Test
    fun a_control_held_when_first_drawn_or_after_its_own_work_looks_held_at_once() {
        compose.mainClock.autoAdvance = false
        show(replyForm().copy(refusal = AutomaticReplyRefusal.NO_MESSAGE), heldLookAfterMs = HELD_LOOK_AFTER_MS)
        compose.mainClock.advanceTimeByFrame()
        compose.onNodeWithTag("$tag-save").assertIsNotEnabled()
        // Save written: it ends held, nothing left to save, and says so at once.
        form = saving()
        Snapshot.sendApplyNotifications()
        compose.mainClock.advanceTimeByFrame()
        form = everything().copy(save = HELD, discard = null)
        Snapshot.sendApplyNotifications()
        compose.mainClock.advanceTimeByFrame()
        compose.onNodeWithTag("$tag-save").assertIsNotEnabled()
        compose.mainClock.autoAdvance = true
    }

    @Test
    fun the_date_picker_closes_when_its_day_is_held_and_stays_closed() {
        show(everything())
        compose.onNodeWithTag("$tag-first-day").performClick()
        compose.onNodeWithTag("$tag-first-day-done").assertExists()
        form = saving()
        compose.waitForIdle()
        compose.onNodeWithTag("$tag-first-day-done").assertDoesNotExist()
        form = everything()
        compose.waitForIdle()
        compose.onNodeWithTag("$tag-first-day-done").assertDoesNotExist()
    }
}
