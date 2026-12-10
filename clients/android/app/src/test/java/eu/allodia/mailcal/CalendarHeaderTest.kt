// The phone's way back to today (CalendarChrome.kt, docs/calendar.md §3).
package eu.allodia.mailcal

import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasScrollAction
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.performScrollToIndex
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import java.time.LocalDate
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import uniffi.mailcal_bindings.CalendarWriteStatus
import uniffi.mailcal_bindings.EventRow
import uniffi.mailcal_bindings.ResponseStatus

@RunWith(RobolectricTestRunner::class)
class CalendarHeaderTest {
    @get:Rule val rule = createComposeRule()

    private fun agendaEvents() = (1..60).map { day ->
        EventRow(
            account = "acct-1",
            key = "evt-$day",
            title = "Event $day",
            start = "2026-12-%02dT09:00:00Z".format(1 + day % 28),
            canWrite = true,
            participation = ResponseStatus.ACCEPTED,
        )
    }

    private fun show(todayVisible: Boolean, onBackToToday: () -> Unit = {}) {
        rule.setContent {
            CalendarHeader(
                title = "December 2026",
                mode = CalendarMode.THREE_DAY,
                onModeChange = {},
                today = LocalDate.of(2026, 12, 10),
                todayVisible = todayVisible,
                writeStatus = CalendarWriteStatus.IDLE,
                canCreateEvent = true,
                onBackToToday = onBackToToday,
                onNewEvent = {},
                onRefresh = {},
                onManageCalendars = {},
                onOpenCalendarSettings = {},
            )
        }
    }

    @Test
    fun todayOutOfViewShowsTheDateGlyphThatGoesBack() {
        var pressed = 0
        show(todayVisible = false) { pressed += 1 }
        rule.onNodeWithText("December 2026").assertIsDisplayed()
        rule.onNodeWithTag(BACK_TO_TODAY_TAG).assertIsDisplayed()
        rule.onNodeWithText("10", useUnmergedTree = true).assertIsDisplayed()
        rule.onNodeWithTag(BACK_TO_TODAY_TAG).performClick()
        assertEquals(1, pressed)
    }

    @Test
    fun theAgendaReportsTodayOutOfViewOnceItsFirstRowIsScrolledOff() {
        val reports = mutableListOf<Boolean>()
        rule.setContent {
            AgendaList(
                events = agendaEvents(),
                activeZoneId = "Europe/Amsterdam",
                use24Hour = true,
                onDeleteEvent = { _, _ -> },
                onOpenEvent = {},
                onTodayInView = { reports += it },
            )
        }
        rule.waitForIdle()
        assertEquals(listOf(true), reports)
        rule.onNode(hasScrollAction()).performScrollToIndex(40)
        rule.waitForIdle()
        assertEquals(listOf(true, false), reports)
    }

    @Test
    fun anAgendaThatEmptiesAfterAScrollReportsTodayInViewAgain() {
        val reports = mutableListOf<Boolean>()
        val events = mutableStateOf(agendaEvents())
        rule.setContent {
            AgendaList(
                events = events.value,
                activeZoneId = "Europe/Amsterdam",
                use24Hour = true,
                onDeleteEvent = { _, _ -> },
                onOpenEvent = {},
                onTodayInView = { reports += it },
            )
        }
        rule.onNode(hasScrollAction()).performScrollToIndex(40)
        rule.waitForIdle()
        events.value = emptyList()
        rule.waitForIdle()
        assertEquals("nothing to go back to", true, reports.last())
    }

    @Test
    fun todayInViewShowsNoWayBack() {
        show(todayVisible = true)
        rule.onNodeWithText("December 2026").assertIsDisplayed()
        rule.onNodeWithTag(BACK_TO_TODAY_TAG).assertDoesNotExist()
    }
}
