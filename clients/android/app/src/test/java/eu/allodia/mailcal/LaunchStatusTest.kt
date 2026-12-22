// The launch view (docs/boot-sequence.md): while the core opens the mailbox, a blank page until
// the threshold has passed, then the progress indicator and what it is waiting for. A label raised
// and removed inside the threshold reads as flicker, so nothing may show before it. A launch that
// ended without a mailbox says why over Retry, which runs while its attempt does.
package eu.allodia.mailcal

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

private const val AFTER_MS = 500L
private const val OPENING = "Opening your mailbox…"
private const val UNREADABLE =
    "Your stored accounts couldn’t be read from this device’s secure storage."
private const val RETRY = "launch-retry"

@RunWith(RobolectricTestRunner::class)
class LaunchStatusTest {
    @get:Rule val compose = createComposeRule()

    @Test
    fun the_page_stays_blank_until_the_threshold_then_says_what_it_waits_for() {
        compose.mainClock.autoAdvance = false
        compose.setContent { LaunchStatus(AFTER_MS) }

        compose.mainClock.advanceTimeBy(AFTER_MS - 100)
        compose.onNodeWithText(OPENING).assertDoesNotExist()

        compose.mainClock.advanceTimeBy(200)
        compose.onNodeWithText(OPENING).assertIsDisplayed()
    }

    @Test
    fun a_failed_launch_says_why_and_retry_cannot_be_pressed_while_it_runs() {
        var failure by mutableStateOf<LaunchFailure>(LaunchFailure.AccountsUnreadable)
        var retrying by mutableStateOf(false)
        var presses = 0
        compose.setContent {
            LaunchFailureView(failure, retrying) {
                presses++
                retrying = true
            }
        }
        compose.onNodeWithText(UNREADABLE).assertIsDisplayed()
        compose.onNodeWithTag(RETRY).assertIsEnabled().performClick()

        compose.onNodeWithText(UNREADABLE).assertIsDisplayed()
        compose.onNodeWithTag(RETRY).assertIsNotEnabled().performClick()
        assertEquals(1, presses)

        failure = LaunchFailure.CoreFailed("the disk is full")
        retrying = false
        compose.onNodeWithText("Couldn't connect: the disk is full").assertIsDisplayed()
        compose.onNodeWithTag(RETRY).assertIsEnabled()
    }
}
