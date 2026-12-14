// The found card for a mail server whose sign-in is closed to this application. Robolectric, no
// device.
package eu.allodia.mailcal

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import uniffi.mailcal_bindings.ConnectionSecurity
import uniffi.mailcal_bindings.DetectedServerRow
import uniffi.mailcal_bindings.SetupRecommendation

private const val FIELD_PASSWORD = "Password"
private const val CONNECT = "Connect"
private const val REGISTRATION_NEEDED =
    "This provider only allows apps it has registered in advance. " +
        "Ask us to add support for it, and use your password in the meantime."
private const val UNSUPPORTED =
    "This provider only allows apps it has registered in advance and doesn't accept a " +
        "password, so this account can't be added here yet."

@RunWith(RobolectricTestRunner::class)
class AccountSetupFoundCardTest {
    @get:Rule val compose = createComposeRule()

    private val recommendation = SetupRecommendation.Imap(
        email = "alice@example.com",
        imapHost = "imap.example.com",
        smtpHost = "smtp.example.com",
        imapSecurity = ConnectionSecurity.IMPLICIT_TLS,
        smtpSecurity = ConnectionSecurity.IMPLICIT_TLS,
        incoming = DetectedServerRow("IMAP", "imap.example.com", 993u, "SSL/TLS", "alice@example.com"),
        outgoing = DetectedServerRow("SMTP", "smtp.example.com", 465u, "SSL/TLS", "alice@example.com"),
        caldavUrl = null,
        oauthIssuer = null,
        isTrusted = true,
        source = "https://autoconfig.example.com/mail/config-v1.1.xml",
    )

    private fun card(state: ImapAuthState) {
        compose.setContent {
            FoundView(
                recommendation = recommendation,
                offer = UseOffer(emptyList()),
                connecting = false,
                signingIn = false,
                signingInGoogle = false,
                externalError = null,
                onSignInMicrosoft = { _, _ -> },
                onSignInGoogle = { _, _ -> },
                onConnect = { null },
                onConnectJmap = { null },
                signInOffered = false,
                onSignInJmap = { _, _ -> },
                signingInJmap = false,
                imapAuth = state,
                onSignInImap = null,
                signingInImap = false,
                onManual = {},
            )
        }
        compose.waitForIdle()
    }

    private fun matching(text: String): Int =
        compose.onAllNodesWithText(text).fetchSemanticsNodes().size

    // A narrow phone breaks one "host:port · SSL/TLS" string at the slash; each piece is a text of
    // its own so it moves to the next line whole.
    @Test
    fun eachServerRowIsMadeOfPiecesThatMoveWhole() {
        card(ImapAuthState.Password)
        assertEquals(2, matching("SSL/TLS"))
        compose.onNodeWithText("IMAP\u00A0·").assertIsDisplayed()
        compose.onNodeWithText("imap.example.com:993\u00A0·").assertIsDisplayed()
        compose.onNodeWithText("SMTP\u00A0·").assertIsDisplayed()
        compose.onNodeWithText("smtp.example.com:465\u00A0·").assertIsDisplayed()
    }

    @Test
    fun aClosedSignInThatRefusesPasswordsSaysSoAndDrawsNoFieldAndNoConnect() {
        card(ImapAuthState.RegistrationNeeded(passwordAlsoWorks = false))
        compose.onNodeWithText(UNSUPPORTED).assertIsDisplayed()
        assertEquals(0, matching(REGISTRATION_NEEDED))
        assertEquals(0, matching(FIELD_PASSWORD))
        assertEquals(0, matching(CONNECT))
    }

    @Test
    fun aClosedSignInThatTakesPasswordsKeepsTheFieldAndConnect() {
        card(ImapAuthState.RegistrationNeeded(passwordAlsoWorks = true))
        compose.onNodeWithText(REGISTRATION_NEEDED).assertIsDisplayed()
        assertEquals(0, matching(UNSUPPORTED))
        compose.onNodeWithText(FIELD_PASSWORD).assertIsDisplayed()
        compose.onNodeWithText(CONNECT).assertIsDisplayed()
    }
}
