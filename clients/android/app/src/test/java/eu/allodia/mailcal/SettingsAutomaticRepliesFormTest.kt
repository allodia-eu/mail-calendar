// The form on Settings → Automatic replies (docs/automatic-replies.md rules 5 to 11, docs/waiting.md
// rule 8): exactly the fields the record holds, each edit sent as one change, the start and the end
// as a day and a time on the person's clock, the refusal, Save and Discard, and fields held while
// work runs that keep their look until the held look is due. The message's editor is
// AutomaticReplyEditorTest.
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
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.text.TextRange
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
import uniffi.mailcal_bindings.AutomaticReplyBound
import uniffi.mailcal_bindings.AutomaticReplyChange
import uniffi.mailcal_bindings.AutomaticReplyForm
import uniffi.mailcal_bindings.AutomaticReplyMoment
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
    private var clock24 by mutableStateOf(true)

    private fun show(shown: AutomaticReplyForm, heldLookAfterMs: Long? = null, use24Hour: Boolean = true) {
        form = shown
        clock24 = use24Hour
        compose.setContent {
            CompositionLocalProvider(LocalUse24Hour provides clock24) {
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
        start = AutomaticReplyMoment(date = "2026-12-21", time = "09:30", control = FREE),
        end = AutomaticReplyMoment(date = "2027-01-04", time = "17:00", control = FREE),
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
        show(replyForm(window = null))
        compose.onNodeWithTag("$tag-switch").assertExists()
        compose.onNodeWithTag("$tag-message").assertExists()
        for (absent in listOf("start-date", "start-time", "end-date", "end-time", "subject", "audience", "refusal", "discard")) {
            compose.onNodeWithTag("$tag-$absent").assertDoesNotExist()
        }
        compose.onNodeWithText(L10n.automatic_replies_start(ctx)).assertDoesNotExist()
        compose.onNodeWithText(L10n.automatic_replies_sending_now(ctx)).assertDoesNotExist()
        compose.onNodeWithTag("$tag-save").assertIsNotEnabled()
    }

    @Test
    fun every_field_the_record_holds_is_drawn_with_what_it_holds() {
        show(everything())
        compose.onNodeWithTag("$tag-switch").assertIsOn()
        compose.onNodeWithText(L10n.automatic_replies_sending_now(ctx)).assertExists()
        compose.onNodeWithText(L10n.automatic_replies_start(ctx)).assertExists()
        compose.onNodeWithText(L10n.automatic_replies_end(ctx)).assertExists()
        val start = dayText("2026-12-21", catalogLocale(ctx))
        compose.onNodeWithTag("$tag-start-date").assertTextContains(start)
        compose.onNodeWithTag("$tag-start-time").assertTextContains("09:30")
        compose.onNodeWithTag("$tag-end-date").assertTextContains(dayText("2027-01-04", catalogLocale(ctx)))
        compose.onNodeWithTag("$tag-end-time").assertTextContains("17:00")
        // The person who reads it hears which picker it is as well as what it holds.
        compose.onNodeWithContentDescription("${L10n.automatic_replies_start_date(ctx)}, $start").assertExists()
        compose.onNodeWithContentDescription("${L10n.automatic_replies_start_time(ctx)}, 09:30").assertExists()
        compose.onNodeWithContentDescription("${L10n.automatic_replies_end_time(ctx)}, 17:00").assertExists()
        compose.onNodeWithTag("$tag-subject").assertTextContains("Away")
        compose.onNodeWithText(L10n.automatic_replies_subject_hint(ctx)).assertExists()
        compose.onNodeWithTag("$tag-message").assertTextContains(L10n.automatic_replies_message(ctx))
        compose.onNodeWithTag("$tag-message").assertTextContains("Away until Monday.")
        compose.onNodeWithTag("$tag-audience").assertTextContains(L10n.automatic_replies_audience_everyone(ctx))
        compose.onNodeWithTag("$tag-discard").performScrollTo().assertIsEnabled()
        compose.onNodeWithTag("$tag-save").assertIsEnabled()
    }

    @Test
    fun a_time_follows_the_twelve_hour_setting() {
        show(everything(), use24Hour = false)
        compose.onNodeWithTag("$tag-start-time").assertTextContains("9:30 AM")
        compose.onNodeWithTag("$tag-end-time").assertTextContains("5:00 PM")
        compose.onNodeWithContentDescription("${L10n.automatic_replies_end_time(ctx)}, 5:00 PM").assertExists()
        assertEquals("12:00 AM", AutomaticRepliesWords.clock("00:00", use24Hour = false))
        assertEquals("12:05 PM", AutomaticRepliesWords.clock("12:05", use24Hour = false))
        assertEquals("00:00", AutomaticRepliesWords.clock("00:00", use24Hour = true))
        assertEquals("not a time is said as given", "9", AutomaticRepliesWords.clock("9", use24Hour = false))
    }

    @Test
    fun an_end_left_empty_says_what_no_end_means_and_has_no_time() {
        show(replyForm())
        compose.onNodeWithTag("$tag-start-date").assertTextContains(L10n.automatic_replies_no_start(ctx))
        compose.onNodeWithTag("$tag-end-date").assertTextContains(L10n.automatic_replies_no_end(ctx))
        compose.onNodeWithTag("$tag-start-time").assertDoesNotExist()
        compose.onNodeWithTag("$tag-end-time").assertDoesNotExist()
        val stray = AutomaticReplyMoment(date = null, time = "09:30", control = FREE)
        assertNull("a time is said only beside a day", AutomaticRepliesWords.time(stray, use24Hour = true))
    }

    @Test
    fun each_edit_is_one_change_and_save_and_discard_send_theirs() {
        show(everything())
        compose.onNodeWithTag("$tag-switch").performClick()
        compose.onNodeWithTag("$tag-subject").performTextInput("!")
        compose.onNodeWithTag("$tag-audience").performScrollTo().performClick()
        compose.onNodeWithText(L10n.automatic_replies_audience_contacts(ctx)).performClick()
        compose.onNodeWithTag("$tag-discard").performScrollTo().performClick()
        compose.onNodeWithTag("$tag-save").performClick()
        assertEquals(
            listOf(
                AutomaticRepliesIntent.Change(AutomaticReplyChange.SetEnabled(false)),
                AutomaticRepliesIntent.Change(AutomaticReplyChange.SetSubject("Away!")),
                AutomaticRepliesIntent.Change(AutomaticReplyChange.SetAudience(AutomaticReplyAudience.CONTACTS)),
                AutomaticRepliesIntent.Discard,
                AutomaticRepliesIntent.Save,
            ),
            sent,
        )
    }

    @Test
    fun an_end_is_cleared_from_its_day_picker_and_done_on_the_same_day_sends_nothing() {
        show(everything())
        compose.onNodeWithTag("$tag-start-date").performClick()
        compose.onNodeWithTag("$tag-start-date-done").performClick()
        assertEquals("the day already shown changes nothing", emptyList<AutomaticRepliesIntent>(), sent)
        compose.onNodeWithTag("$tag-end-date").performClick()
        compose.onNodeWithTag("$tag-end-date-cancel").performClick()
        compose.onNodeWithTag("$tag-end-date").performClick()
        compose.onNodeWithTag("$tag-end-date-clear").assertTextContains(L10n.automatic_replies_no_end(ctx)).performClick()
        assertEquals(listOf<AutomaticReplyChange>(AutomaticReplyChange.SetDate(AutomaticReplyBound.END, null)), changes())
    }

    @Test
    fun an_empty_day_offers_no_clearing_and_a_picked_day_is_sent_as_the_core_reads_one() {
        show(replyForm())
        compose.onNodeWithTag("$tag-start-date").performClick()
        compose.onNodeWithTag("$tag-start-date-clear").assertDoesNotExist()
        compose.onNodeWithTag("$tag-start-date-done").performClick()
        assertEquals("nothing picked sends nothing", emptyList<AutomaticRepliesIntent>(), sent)
        val picked = dayMillis("2026-12-21")
        assertEquals("the picker counts a day from midnight UTC", 1_797_811_200_000L, picked)
        assertEquals("2026-12-21", pickedDay(picked, null))
        assertEquals("2026-12-21", pickedDay(picked, "2026-12-20"))
        assertNull(pickedDay(picked, "2026-12-21"))
        assertNull(pickedDay(null, "2026-12-21"))
    }

    @Test
    fun the_time_picker_sends_a_new_time_as_the_core_reads_one_on_either_clock() {
        show(everything())
        for (use24Hour in listOf(true, false)) {
            clock24 = use24Hour
            compose.waitForIdle()
            compose.onNodeWithTag("$tag-end-time").performClick()
            compose.onNodeWithTag("$tag-end-time-picker").assertExists()
            compose.onNodeWithTag("$tag-end-time-done").performClick()
            compose.onNodeWithTag("$tag-start-time").performClick()
            compose.onNodeWithTag("$tag-start-time-cancel").performClick()
        }
        assertEquals("the time already shown changes nothing, on either clock", emptyList<AutomaticRepliesIntent>(), sent)
        assertEquals("17:05", pickedTime(17, 5, "09:30"))
        assertEquals("00:00", pickedTime(0, 0, null))
        assertNull(pickedTime(9, 30, "09:30"))
        assertEquals(9 to 30, clockParts("09:30"))
        assertEquals(23 to 59, clockParts("23:59"))
        assertNull(clockParts("24:00"))
        assertNull(clockParts("9"))
    }

    @Test
    fun a_picked_time_is_sent_in_ascii_digits_whatever_the_language() {
        val before = Locale.getDefault()
        try {
            Locale.setDefault(Locale.forLanguageTag("ar-EG"))
            assertEquals("17:05", pickedTime(17, 5, null))
            assertEquals("2026-12-21", pickedDay(dayMillis("2026-12-21"), null))
        } finally {
            Locale.setDefault(before)
        }
    }

    @Test
    fun clearing_the_start_sends_the_start() {
        show(everything())
        compose.onNodeWithTag("$tag-start-date").performClick()
        compose.onNodeWithTag("$tag-start-date-picker").assertExists()
        compose.onNodeWithTag("$tag-start-date-clear").assertTextContains(L10n.automatic_replies_no_start(ctx)).performClick()
        assertEquals(listOf<AutomaticReplyChange>(AutomaticReplyChange.SetDate(AutomaticReplyBound.START, null)), changes())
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
    fun a_typed_subject_the_core_has_not_caught_up_with_stays_in_the_field() {
        val withSubject = { text: String -> replyForm().copy(subject = AutomaticReplyText(text = text, control = FREE)) }
        show(withSubject(""))
        val field = compose.onNodeWithTag("$tag-subject")
        field.performTextInput("A")
        field.performTextInput("B")
        form = withSubject("A")
        compose.waitForIdle()
        field.assertTextContains("AB")
        field.assert(SemanticsMatcher.expectValue(SemanticsProperties.TextSelectionRange, TextRange(2)))
        assertEquals(
            listOf<AutomaticReplyChange>(AutomaticReplyChange.SetSubject("A"), AutomaticReplyChange.SetSubject("AB")),
            changes(),
        )
        // Discard: the core moved the text somewhere the field never sent.
        form = withSubject("Away")
        compose.waitForIdle()
        field.assertTextContains("Away")
    }

    /** The form while Save writes: Save runs, every other control is held. */
    private fun saving() = everything().copy(
        switch = HELD,
        start = everything().start?.copy(control = HELD),
        end = everything().end?.copy(control = HELD),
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
        for (field in listOf("switch", "start-date", "start-time", "subject", "message", "discard")) {
            compose.onNodeWithTag("$tag-$field").assertIsEnabled()
        }
        compose.onNodeWithTag("$tag-save-running", useUnmergedTree = true).assertExists()
        compose.onNodeWithTag("$tag-switch").performClick()
        // A held field takes no typing at all, or sends none of what it was given.
        runCatching { compose.onNodeWithTag("$tag-subject").performTextInput("x") }
        compose.onNodeWithTag("$tag-start-date").performClick()
        compose.onNodeWithTag("$tag-start-time").performClick()
        compose.onNodeWithTag("$tag-message").performClick()
        compose.mainClock.advanceTimeByFrame()
        compose.onNodeWithTag("$tag-start-date-done").assertDoesNotExist()
        compose.onNodeWithTag("$tag-start-time-done").assertDoesNotExist()
        compose.onNodeWithTag(BODY_EDITOR_CLOSE_TAG).assertDoesNotExist()
        assertEquals("a held field refuses an edit however it looks", emptyList<AutomaticRepliesIntent>(), sent)

        // Work that runs past the threshold draws what it holds held.
        compose.mainClock.advanceTimeBy(HELD_LOOK_AFTER_MS + 100)
        for (field in listOf("switch", "start-date", "start-time", "subject", "message")) {
            compose.onNodeWithTag("$tag-$field").assertIsNotEnabled()
        }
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
    fun a_picker_closes_when_its_end_is_held_and_stays_closed() {
        show(everything())
        for (picker in listOf("start-date", "start-time")) {
            form = everything()
            compose.waitForIdle()
            compose.onNodeWithTag("$tag-$picker").performClick()
            compose.onNodeWithTag("$tag-$picker-done").assertExists()
            form = saving()
            compose.waitForIdle()
            compose.onNodeWithTag("$tag-$picker-done").assertDoesNotExist()
            form = everything()
            compose.waitForIdle()
            compose.onNodeWithTag("$tag-$picker-done").assertDoesNotExist()
        }
    }
}
