// Settings → Videoconferencing's Zoom section (docs/conferencing.md rule 17): drawn only while the
// core gives one; each account with its Disconnect, Connect Zoom where the build offers it, the
// line and Cancel while the browser is out in its place, and what a failure came to.
package eu.allodia.mailcal

import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import uniffi.mailcal_bindings.AccountChangeRefusal
import uniffi.mailcal_bindings.BrowserSignIn
import uniffi.mailcal_bindings.BrowserSignInStage
import uniffi.mailcal_bindings.ControlState
import uniffi.mailcal_bindings.MeetingServiceIntent
import uniffi.mailcal_bindings.ZoomAccount
import uniffi.mailcal_bindings.ZoomFailure
import uniffi.mailcal_bindings.ZoomSection

@RunWith(RobolectricTestRunner::class)
class ZoomCardTest {
    @get:Rule val compose = createComposeRule()

    private val ctx get() = ApplicationProvider.getApplicationContext<android.content.Context>()

    private val idle = ControlState(enabled = true, running = false)

    private val section = ZoomSection(
        accounts = listOf(
            ZoomAccount("zoom-1", "alice@contoso.example", idle),
            ZoomAccount("zoom-2", "bob@contoso.example", idle),
        ),
        connect = idle,
        browser = null,
        failure = null,
    )

    @Test
    fun no_section_draws_no_card() {
        compose.setContent { ZoomCard(null, {}, {}) }
        compose.onAllNodesWithText(L10n.settings_zoom_heading(ctx)).assertCountEquals(0)
    }

    @Test
    fun each_account_has_its_disconnect_and_connect_starts_the_sign_in() {
        val sent = mutableListOf<MeetingServiceIntent>()
        var connects = 0
        compose.setContent { ZoomCard(section, { sent += it }, { connects++ }) }
        compose.onNodeWithText("alice@contoso.example").assertExists()
        compose.onNodeWithContentDescription(L10n.settings_zoom_disconnect_label(ctx, "bob@contoso.example"))
            .performClick()
        assertEquals(listOf<MeetingServiceIntent>(MeetingServiceIntent.Disconnect("zoom-2")), sent)
        compose.onNodeWithTag("zoom-connect").performClick()
        assertEquals(1, connects)
    }

    @Test
    fun a_sign_in_in_the_browser_says_so_with_its_cancel_beneath_a_running_connect() {
        val sent = mutableListOf<MeetingServiceIntent>()
        val waiting = section.copy(
            connect = ControlState(enabled = false, running = true),
            browser = BrowserSignIn(
                7uL,
                "zoom-sign-in",
                BrowserSignInStage.InBrowser("https://zoom.us/oauth/authorize", "http://127.0.0.1:4567/zoom"),
                idle,
            ),
        )
        compose.setContent { ZoomCard(waiting, { sent += it }, {}) }
        compose.onNodeWithText(L10n.settings_zoom_waiting(ctx)).assertExists()
        compose.onNodeWithTag("zoom-connect").assertIsNotEnabled()
        compose.onNodeWithTag("zoom-sign-in-cancel").performClick()
        assertEquals(listOf<MeetingServiceIntent>(MeetingServiceIntent.CancelSignIn(7uL)), sent)
    }

    @Test
    fun a_build_without_zoom_offers_no_connect_and_a_failure_is_said() {
        val failed = section.copy(connect = null, failure = ZoomFailure.Disconnect("alice@contoso.example"))
        compose.setContent { ZoomCard(failed, {}, {}) }
        compose.onAllNodesWithTag("zoom-connect").assertCountEquals(0)
        compose.onNodeWithText(L10n.settings_zoom_disconnect_failed(ctx, "alice@contoso.example")).assertExists()
        assertEquals(
            refusalSaid(ctx, AccountChangeRefusal.NotFinished),
            zoomFailureSaid(ctx, ZoomFailure.SignIn(AccountChangeRefusal.NotFinished)),
        )
    }
}
