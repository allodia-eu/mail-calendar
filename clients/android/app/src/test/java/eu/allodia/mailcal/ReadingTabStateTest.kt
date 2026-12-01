// The open message's saveable state (its place on the page, the remote-images choice) belongs to
// that message: kept across a visit to another tab, never handed to the next message opened.
package eu.allodia.mailcal

import androidx.compose.foundation.clickable
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class ReadingTabStateTest {
    @get:Rule val compose = createComposeRule()

    private fun message(key: String) = OpenedMessage(
        account = "a",
        key = key,
        subject = "",
        from = "",
        avatar = stubAvatar(),
        date = "",
    )

    // What the Mail tab draws: the list (nothing here), or the open message, whose saveable count
    // stands in for the reading screen's place on the page. `reading` false is another tab, or the
    // list with nothing open.
    private var opened by mutableStateOf<OpenedMessage?>(null)
    private var reading by mutableStateOf(false)

    @Composable
    private fun MailTab() {
        val holder = rememberSaveableStateHolder()
        val open = opened
        ForgetLeftReadingState(holder, open?.let(::readingStateKey))
        if (reading && open != null) {
            holder.SaveableStateProvider(readingStateKey(open)) {
                var place by rememberSaveable(open.key) { mutableIntStateOf(0) }
                Text(
                    text = place.toString(),
                    modifier = Modifier.testTag("place").clickable { place += 1 },
                )
            }
        }
    }

    private fun open(key: String) {
        opened = message(key)
        reading = true
        compose.waitForIdle()
    }

    private fun scrollDown() {
        compose.onNodeWithTag("place").performClick()
        compose.waitForIdle()
    }

    private fun backToList() {
        opened = null
        reading = false
        compose.waitForIdle()
    }

    private fun assertPlace(expected: Int) {
        compose.onNodeWithTag("place").assertTextEquals(expected.toString())
    }

    @Test
    fun theNextMessageOpenedFromTheListOpensAtItsTop() {
        compose.setContent { MailTab() }
        open("first")
        scrollDown()
        assertPlace(1)
        backToList()
        open("second")
        assertPlace(0)
    }

    @Test
    fun aMessageOpenedAgainOpensAtItsTop() {
        compose.setContent { MailTab() }
        open("first")
        scrollDown()
        backToList()
        open("first")
        assertPlace(0)
    }

    @Test
    fun aVisitToAnotherTabKeepsThePlace() {
        compose.setContent { MailTab() }
        open("first")
        scrollDown()
        reading = false
        compose.waitForIdle()
        reading = true
        compose.waitForIdle()
        assertPlace(1)
    }

    @Test
    fun anotherMessageOfTheConversationOpensAtItsTop() {
        compose.setContent { MailTab() }
        open("first")
        scrollDown()
        open("second")
        assertPlace(0)
        open("first")
        assertPlace(0)
    }
}
