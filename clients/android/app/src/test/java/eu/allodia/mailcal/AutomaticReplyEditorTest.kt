// The automatic reply's message in the app's composer (docs/automatic-replies.md rule 8): the
// form's preview row, the editor it opens, what the editor is seeded with and when it is seeded
// again, and that Done sends the editor's HTML only once it was written in. The bundle never runs
// under Robolectric, so each script's answer is given here the way the bundle would give it.
package eu.allodia.mailcal

import android.view.View
import android.view.ViewGroup
import android.webkit.ValueCallback
import android.webkit.WebView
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
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.shadows.ShadowDialog
import org.robolectric.annotation.Config
import org.robolectric.annotation.Implementation
import org.robolectric.annotation.Implements
import org.robolectric.shadow.api.Shadow
import org.robolectric.shadows.ShadowWebView
import uniffi.mailcal_bindings.AutomaticRepliesIntent
import uniffi.mailcal_bindings.AutomaticReplyBody
import uniffi.mailcal_bindings.AutomaticReplyChange
import uniffi.mailcal_bindings.AutomaticReplyText

/** Every script a WebView was asked to run, in order: the stock shadow keeps only the last. */
@Implements(WebView::class)
class RecordingWebViewShadow : ShadowWebView() {
    val scripts = mutableListOf<String>()

    @Implementation
    override fun evaluateJavascript(script: String, callback: ValueCallback<String>?) {
        scripts += script
        super.evaluateJavascript(script, callback)
    }
}

@RunWith(RobolectricTestRunner::class)
@Config(shadows = [RecordingWebViewShadow::class])
class AutomaticReplyEditorTest {
    @get:Rule val compose = createComposeRule()

    private val ctx = RuntimeEnvironment.getApplication()
    private val tag = AUTOMATIC_REPLIES_TAG
    private val done = "$AUTOMATIC_REPLY_EDITOR_TAG-done"
    private val sent = mutableListOf<AutomaticRepliesIntent>()
    private var form by mutableStateOf(replyForm())

    private fun show() {
        compose.setContent {
            Column {
                AutomaticRepliesCategory(
                    AutomaticRepliesUi(
                        page = repliesPage(form = form),
                        onIntent = { sent += it },
                    ),
                )
            }
        }
        compose.waitForIdle()
    }

    private fun webViewIn(view: View): WebView? = when (view) {
        is WebView -> view
        is ViewGroup -> (0 until view.childCount).firstNotNullOfOrNull { webViewIn(view.getChildAt(it)) }
        else -> null
    }

    private fun editor(): Pair<WebView, RecordingWebViewShadow> {
        val view = checkNotNull(webViewIn(checkNotNull(ShadowDialog.getLatestDialog().window).decorView)) {
            "the message's window holds no editor"
        }
        return view to Shadow.extract(view)
    }

    /** Answers the script the editor ran last, which must be [script], as the bundle would. */
    private fun answer(script: String, value: String) {
        val (_, shadow) = editor()
        assertEquals(script, shadow.lastEvaluatedJavascript)
        shadow.lastEvaluatedJavascriptCallback.onReceiveValue(value)
        compose.waitForIdle()
    }

    /** Opens the editor from the preview row and lets the bundle parse; the seed leaves [revision]. */
    private fun open(revision: Int = 3) {
        compose.onNodeWithTag("$tag-message").performClick()
        compose.waitForIdle()
        val (view, shadow) = editor()
        // Announcing the host's requests asks the native library, which the JVM suite never
        // loads; everything the editor needs from the page finishing happens before that.
        runCatching { shadow.webViewClient.onPageFinished(view, "https://composer.local/") }
        compose.waitForIdle()
        answer(REVISION, revision.toString())
    }

    private fun editorIsOpen() = runCatching { compose.onNodeWithTag(done).assertExists() }.isSuccess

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
    fun an_edit_is_counted_from_the_seed_only() {
        assertFalse("not loaded yet, nothing typed", replyMessageEdited(null, 5))
        assertFalse(replyMessageEdited(3, 3))
        assertTrue(replyMessageEdited(3, 4))
        assertFalse("a count that could not be read is no edit", replyMessageEdited(3, -1))
        assertTrue("a baseline that could not be read loses no typing", replyMessageEdited(-1, 3))
    }

    @Test
    fun done_without_writing_sends_nothing_and_closes() {
        show()
        open(revision = 3)
        assertTrue(editorIsOpen())
        compose.onNodeWithTag(done).performClick()
        answer(REVISION, "3")
        assertEquals(emptyList<AutomaticRepliesIntent>(), sent)
        assertFalse(editorIsOpen())
    }

    @Test
    fun done_after_writing_sends_the_editor_s_html_as_the_message() {
        show()
        open(revision = 3)
        compose.onNodeWithTag(done).performClick()
        answer(REVISION, "5")
        val body = JSONObject().put("body_html", "<p>Back soon.</p>").put("body_plain", "Back soon.").toString()
        answer("window.signatureBody()", JSONObject.quote(body))
        assertEquals(listOf(AutomaticRepliesIntent.Change(AutomaticReplyChange.SetMessage("<p>Back soon.</p>"))), sent)
        assertFalse(editorIsOpen())
    }

    @Test
    fun close_sends_nothing() {
        show()
        open()
        compose.onNodeWithContentDescription(L10n.action_cancel(ctx)).performClick()
        compose.waitForIdle()
        assertFalse(editorIsOpen())
        assertEquals(emptyList<AutomaticRepliesIntent>(), sent)
    }

    @Test
    fun another_seed_loads_the_editor_again_and_a_redraw_with_the_same_seed_does_not() {
        show()
        open(revision = 3)
        val (_, shadow) = editor()
        val seeding = shadow.lastEvaluatedJavascriptCallback
        // The same message, a field beside it changed: nothing is loaded again.
        form = form.copy(subject = AutomaticReplyText(text = "Away", control = FREE))
        compose.waitForIdle()
        val after = shadow.lastEvaluatedJavascriptCallback
        assertTrue("the same seed loads nothing", after == null || after === seeding)
        // Another message in the form (Discard, the reply read again): loaded, and counted afresh.
        form = replyForm(message = "<p>Other words.</p>", seed = 2u)
        compose.waitForIdle()
        assertNotSame(seeding, shadow.lastEvaluatedJavascriptCallback)
        answer(REVISION, "9")
        compose.onNodeWithTag(done).performClick()
        answer(REVISION, "9")
        assertEquals("loading another seed is not writing", emptyList<AutomaticRepliesIntent>(), sent)
    }

    @Test
    fun a_held_message_keeps_the_editor_open_and_done_sends_nothing() {
        show()
        open(revision = 3)
        form = form.copy(message = form.message.copy(control = HELD))
        compose.waitForIdle()
        val (_, shadow) = editor()
        val before = shadow.lastEvaluatedJavascript
        compose.onNodeWithTag(done).performClick()
        compose.waitForIdle()
        assertEquals("a held Done reads nothing", before, shadow.lastEvaluatedJavascript)
        assertTrue(editorIsOpen())
        assertEquals(emptyList<AutomaticRepliesIntent>(), sent)
    }

    @Test
    fun the_editor_is_told_it_takes_no_pictures_and_offers_no_picker() {
        show()
        open()
        val (_, shadow) = editor()
        val labels = shadow.scripts.indexOfFirst { it.startsWith("window.setComposerLabels(") }
        val pictures = shadow.scripts.indexOf("window.setComposerPicturesAllowed(false)")
        assertTrue("told once the bundle has loaded, beside its labels", labels >= 0 && pictures > labels)
        compose.onNodeWithContentDescription(L10n.settings_signatures_insert_image(ctx)).assertDoesNotExist()
    }

    @Test
    fun the_seed_is_loaded_into_the_editor_and_another_seed_loads_its_body() {
        form = replyForm(message = "<p>Away</p>")
        show()
        open()
        val (_, shadow) = editor()
        val placeholder = L10n.automatic_replies_message_placeholder(ctx)
        assertTrue(shadow.scripts.containsAll(bodyEditorSeedScripts(BodyEditorSeed("<p>Away</p>"), placeholder)))
        form = replyForm(message = "<p>Back</p>", seed = 2u)
        compose.waitForIdle()
        assertTrue(shadow.scripts.containsAll(bodyEditorSeedScripts(BodyEditorSeed("<p>Back</p>"), placeholder)))
    }

    private companion object {
        const val REVISION = "window.composerRevision()"
    }
}
