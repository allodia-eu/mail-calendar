// The phone's way back to today (CalendarChrome.kt, docs/calendar.md §3).
package eu.allodia.mailcal

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createComposeRule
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

@RunWith(RobolectricTestRunner::class)
class CalendarHeaderTest {
    @get:Rule val rule = createComposeRule()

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
    fun todayInViewShowsNoWayBack() {
        show(todayVisible = true)
        rule.onNodeWithText("December 2026").assertIsDisplayed()
        rule.onNodeWithTag(BACK_TO_TODAY_TAG).assertDoesNotExist()
    }
}
