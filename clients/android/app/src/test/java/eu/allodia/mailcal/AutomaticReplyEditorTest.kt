// The automatic reply's message in the app's composer (docs/automatic-replies.md rule 8): the
// form's preview row, the editor it opens, what the editor is seeded with and when it is seeded
// again, what is written reaching the form as it is written, and the editor outliving a form absent
// for a moment. The bundle never runs under Robolectric, so each script's answer is given here the
// way the bundle would give it.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Column
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import uniffi.mailcal_bindings.AutomaticRepliesFailure
import uniffi.mailcal_bindings.AutomaticRepliesIntent
import uniffi.mailcal_bindings.AutomaticRepliesState
import uniffi.mailcal_bindings.AutomaticReplyBody
import uniffi.mailcal_bindings.AutomaticReplyChange

private const val REVISION = "window.composerRevision()"
private const val BODY = "window.signatureBody()"

@RunWith(RobolectricTestRunner::class)
@Config(shadows = [RecordingWebViewShadow::class])
class AutomaticReplyEditorTest {
    @get:Rule val compose = createComposeRule()

    private val ctx = RuntimeEnvironment.getApplication()
    private val tag = AUTOMATIC_REPLIES_TAG
    private val sent = mutableListOf<AutomaticRepliesIntent>()
    private var form by mutableStateOf(replyForm())
    private var state by mutableStateOf<AutomaticRepliesState>(AutomaticRepliesState.Read)
    private var accounts by mutableStateOf(listOf(REPLY_ADA, REPLY_GRACE))
    private var readFailed by mutableStateOf<AutomaticRepliesFailure?>(null)

    private fun show() {
        compose.setContent {
            Column {
                AutomaticRepliesCategory(
                    AutomaticRepliesUi(
                        page = repliesPage(state = state, form = form, accounts = accounts, readFailed = readFailed),
                        onIntent = { sent += it },
                    ),
                )
            }
        }
        compose.waitForIdle()
    }

    /** Answers the script the editor ran last, which must be [script], as the bundle would. */
    private fun answer(script: String, value: String) {
        val (_, shadow) = dialogEditor()
        assertEquals(script, shadow.lastEvaluatedJavascript)
        shadow.lastEvaluatedJavascriptCallback.onReceiveValue(value)
        compose.waitForIdle()
    }

    private fun answerBody(html: String) =
        answer(BODY, JSONObject.quote(JSONObject().put("body_html", html).put("body_plain", html).toString()))

    /** The next read of the change count, answered with [revision]. */
    private fun sampled(revision: Int) {
        compose.mainClock.advanceTimeBy(REPLY_EDITOR_SAMPLE_MS)
        compose.waitForIdle()
        answer(REVISION, revision.toString())
    }

    /** Opens the editor from the preview row and lets the bundle parse; the seed leaves [revision]. */
    private fun open(revision: Int = 3) {
        compose.onNodeWithTag("$tag-message").performClick()
        compose.waitForIdle()
        val (view, shadow) = dialogEditor()
        finishEditorPage(view, shadow)
        compose.waitForIdle()
        answer(REVISION, revision.toString())
    }

    private fun editorIsOpen() = runCatching { compose.onNodeWithTag(BODY_EDITOR_CLOSE_TAG).assertExists() }.isSuccess

    private fun message(html: String, seed: ULong = 1u) =
        AutomaticRepliesIntent.Change(AutomaticReplyChange.SetMessage(html, seed))

    @Test
    fun the_preview_row_draws_the_core_s_text_and_the_placeholder_while_it_is_empty() {
        form = replyForm(message = "<p><br></p>", preview = "")
        show()
        compose.onNodeWithTag("$tag-message").assertTextContains(L10n.automatic_replies_message_placeholder(ctx))
        // The core's text, not the HTML beside it: the row never reads markup.
        form = replyForm(message = "<p>Not this</p>", preview = "Away until Monday.")
        compose.waitForIdle()
        compose.onNodeWithTag("$tag-message").assertTextContains("Away until Monday.")
        compose.onNodeWithText("Not this", substring = true).assertDoesNotExist()
    }

    @Test
    fun the_editor_is_seeded_with_the_message_s_html_or_its_text() {
        val placeholder = "Write"
        assertEquals(BodyEditorSeed("<p>Away</p>"), replyEditorSeed(AutomaticReplyBody.Html("<p>Away</p>")))
        assertEquals(BodyEditorSeed(html = "", text = "Away"), replyEditorSeed(AutomaticReplyBody.Text("Away")))
        assertEquals(
            listOf("window.setSignatureBody(\"<p>Away<\\/p>\", \"Write\")"),
            bodyEditorSeedScripts(BodyEditorSeed("<p>Away</p>"), placeholder),
        )
        assertEquals(
            listOf("window.setSignatureBody(\"\", \"Write\")", "window.setPlainText(\"Away\\nBack\")"),
            bodyEditorSeedScripts(BodyEditorSeed(html = "", text = "Away\nBack"), placeholder),
        )
    }

    @Test
    fun an_edit_is_counted_from_the_seed_it_belongs_to_and_sent_once_the_typing_pauses() {
        val edits = ReplyEditorEdits()
        edits.loading(1u)
        assertFalse("nothing is an edit while a seed loads", edits.sample(7))
        edits.loaded(1u, 3)
        assertFalse(edits.sample(3))
        assertFalse("still typing", edits.sample(5))
        assertTrue("paused past what was sent", edits.sample(5))
        edits.sent(5)
        assertFalse(edits.sample(5))
        assertFalse("a count that could not be read is no edit", edits.sample(-1))
        assertTrue(edits.unsent(6))
        assertFalse(edits.unsent(5))
        // Another seed: the old load's answer, arriving late, is not this load's baseline.
        edits.loading(2u)
        edits.loaded(1u, 3)
        assertNull(edits.baseline)
        assertFalse(edits.unsent(9))
        // A baseline that could not be read is taken from the first count that can.
        edits.loaded(2u, -1)
        assertFalse(edits.sample(9))
        assertFalse(edits.unsent(9))
        assertFalse(edits.sample(11))
        assertTrue(edits.sample(11))
    }

    @Test
    fun what_is_written_reaches_the_form_once_the_typing_pauses() {
        show()
        open(revision = 3)
        sampled(3)
        sampled(5)
        assertEquals("nothing goes while the typing goes on", emptyList<AutomaticRepliesIntent>(), sent)
        sampled(5)
        answerBody("<p>Back soon.</p>")
        assertEquals(listOf(message("<p>Back soon.</p>")), sent)
        sampled(5)
        assertEquals("what was sent is not sent again", 1, sent.size)
        assertTrue(editorIsOpen())
    }

    @Test
    fun closing_sends_what_was_not_yet_sent_and_keeps_it() {
        show()
        open(revision = 3)
        compose.onNodeWithContentDescription(L10n.action_close(ctx)).performClick()
        compose.waitForIdle()
        answer(REVISION, "6")
        answerBody("<p>Back soon.</p>")
        assertEquals(listOf(message("<p>Back soon.</p>")), sent)
        assertFalse(editorIsOpen())
    }

    @Test
    fun closing_without_writing_sends_nothing() {
        show()
        open(revision = 3)
        compose.onNodeWithTag(BODY_EDITOR_CLOSE_TAG).performClick()
        compose.waitForIdle()
        answer(REVISION, "3")
        assertEquals(emptyList<AutomaticRepliesIntent>(), sent)
        assertFalse(editorIsOpen())
    }

    @Test
    fun another_seed_loads_its_body_and_loading_it_is_no_edit() {
        form = replyForm(message = "<p>Away</p>")
        show()
        open(revision = 3)
        val (_, shadow) = dialogEditor()
        val placeholder = L10n.automatic_replies_message_placeholder(ctx)
        assertTrue(shadow.scripts.containsAll(bodyEditorSeedScripts(BodyEditorSeed("<p>Away</p>"), placeholder)))
        // Another message in the form (Discard, the reply read again): loaded, and counted afresh.
        form = replyForm(message = "<p>Other words.</p>", seed = 2u)
        compose.waitForIdle()
        assertTrue(shadow.scripts.containsAll(bodyEditorSeedScripts(BodyEditorSeed("<p>Other words.</p>"), placeholder)))
        answer(REVISION, "9")
        sampled(9)
        sampled(9)
        compose.onNodeWithTag(BODY_EDITOR_CLOSE_TAG).performClick()
        compose.waitForIdle()
        answer(REVISION, "9")
        assertEquals("loading another seed is not writing", emptyList<AutomaticRepliesIntent>(), sent)
    }

    @Test
    fun the_editor_and_what_it_holds_outlive_a_form_absent_for_a_moment() {
        show()
        open(revision = 3)
        val (view, _) = dialogEditor()
        sampled(5)
        sampled(5)
        answerBody("<p>Back soon.</p>")
        // A read that failed, then one that succeeded: the form is gone and back.
        state = AutomaticRepliesState.Failed(AutomaticRepliesFailure.UNREACHABLE)
        compose.waitForIdle()
        assertTrue(editorIsOpen())
        state = AutomaticRepliesState.Read
        compose.waitForIdle()
        assertTrue(editorIsOpen())
        // A re-read that failed with the form kept, as the core now draws it.
        readFailed = AutomaticRepliesFailure.UNREACHABLE
        compose.waitForIdle()
        assertTrue(editorIsOpen())
        readFailed = null
        compose.waitForIdle()
        assertSame("the same editor, never built again over the typing", view, dialogEditor().first)
        assertEquals(listOf(message("<p>Back soon.</p>")), sent)
    }

    @Test
    fun choosing_another_account_closes_the_editor() {
        show()
        open()
        accounts = listOf(REPLY_GRACE, REPLY_ADA)
        compose.waitForIdle()
        assertFalse(editorIsOpen())
    }

    @Test
    fun a_held_message_sends_nothing_and_keeps_the_editor_open() {
        show()
        open(revision = 3)
        form = form.copy(message = form.message.copy(control = HELD))
        compose.waitForIdle()
        val (_, shadow) = dialogEditor()
        compose.onNodeWithTag(BODY_EDITOR_CLOSE_TAG).performClick()
        compose.waitForIdle()
        assertTrue("a held message closes nothing", editorIsOpen())
        assertFalse("and reads nothing to send", shadow.scripts.contains(BODY))
        assertEquals(emptyList<AutomaticRepliesIntent>(), sent)
    }

    @Test
    fun the_editor_is_told_it_takes_no_pictures_before_its_seed_and_offers_no_picker() {
        show()
        open()
        val scripts = dialogEditor().second.scripts
        val labels = indexOfScript(scripts, "window.setComposerLabels(")
        val pictures = scripts.indexOf("window.setComposerPicturesAllowed(false)")
        val scheme = indexOfScript(scripts, "window.setComposerScheme(", after = labels)
        val seed = indexOfScript(scripts, "window.setSignatureBody(")
        assertTrue("told once the bundle has loaded, beside its labels", pictures > labels)
        assertTrue("the seed after the labels, the pictures answer and the scheme", seed > maxOf(labels, pictures, scheme))
        compose.onNodeWithContentDescription(L10n.settings_signatures_insert_image(ctx)).assertDoesNotExist()
    }
}
