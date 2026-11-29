// The automatic reply's message, written in the app's composer as Settings → Signatures writes a
// signature (docs/automatic-replies.md rule 8): the body editor's window (BodyEditorWindow.kt),
// opened from the form's preview row. What is written goes to the form as it is written, once the
// typing pauses, so the core holds it; the window's back arrow and the system's Back close the
// editor with it kept, and the form's Discard undoes it. Unlike the signature editor it takes no
// picture: the bundle is told so and drops a pasted one, and no picker is offered.
package eu.allodia.mailcal

import android.webkit.WebView
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import kotlin.coroutines.resume
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import uniffi.mailcal_bindings.AutomaticReplyBody
import uniffi.mailcal_bindings.AutomaticReplyChange
import uniffi.mailcal_bindings.AutomaticReplyMessage

/** How often the editor's change count is read while it is open; a pause is one unchanged read. */
internal const val REPLY_EDITOR_SAMPLE_MS = 400L

/** What the editor opens with for the form's [body]: its HTML, or its text over an empty body. */
internal fun replyEditorSeed(body: AutomaticReplyBody): BodyEditorSeed = when (body) {
    is AutomaticReplyBody.Html -> BodyEditorSeed(body.html)
    is AutomaticReplyBody.Text -> BodyEditorSeed(html = "", text = body.text)
}

/**
 * Which of the editor's changes the form has: the seed it loaded, the change count that load left,
 * and the count last sent. Loading a seed is never an edit, and a count that could not be read is
 * none; a baseline that could not be read is taken from the first count that can.
 */
internal class ReplyEditorEdits {
    /** The change count the last load left; null while a seed loads. Changing it restarts sampling. */
    var baseline by mutableStateOf<Int?>(null)
        private set

    /** The core's seed the editor last loaded, which every send names. */
    var seed: ULong? = null
        private set
    private var sent: Int? = null
    private var seen: Int? = null

    /** A load of [seed] starts: nothing the editor holds is an edit until it is done. */
    fun loading(seed: ULong) {
        this.seed = seed
        baseline = null
        sent = null
        seen = null
    }

    /** The load of [seed] left the editor at [revision]; a load since then has its own answer. */
    fun loaded(seed: ULong, revision: Int) {
        if (seed != this.seed) return
        baseline = revision
        sent = revision.takeIf { it >= 0 }
        seen = sent
    }

    /** One read of the change count; whether what is written is to be sent now: moved, and paused. */
    fun sample(now: Int): Boolean {
        if (baseline == null || now < 0) return false
        val last = sent ?: run {
            sent = now
            seen = now
            return false
        }
        val paused = now == seen
        seen = now
        return paused && now != last
    }

    /** Whether the editor, at [now] as it closes, holds something not yet sent. */
    fun unsent(now: Int): Boolean = baseline != null && now >= 0 && sent.let { it != null && it != now }

    /** What the editor held at [now] went to the form. */
    fun sent(now: Int) {
        sent = now
        seen = now
    }
}

private suspend fun WebView.editorRevision(): Int = suspendCancellableCoroutine { done ->
    evaluateJavascript("window.composerRevision()") { done.resume(it?.toIntOrNull() ?: -1) }
}

private suspend fun WebView.editorHtml(): String? = suspendCancellableCoroutine { done ->
    evaluateJavascript("window.signatureBody()") { done.resume(editorBody(it)?.first) }
}

/**
 * The editor for [message]. It loads the message when it opens and again whenever the core's `seed`
 * moves, and sends what is written as `SetMessage` once its change count moved and the typing
 * paused. While the message is held nothing is sent and closing waits, as a held control does.
 */
@Composable
internal fun AutomaticReplyMessageEditor(message: AutomaticReplyMessage, ui: AutomaticRepliesUi, onClose: () -> Unit) {
    val ctx = LocalContext.current
    val editor = remember { BodyEditorHandle() }
    val edits = remember { ReplyEditorEdits() }
    val scope = rememberCoroutineScope()
    val current by rememberUpdatedState(message)
    val close by rememberUpdatedState(onClose)

    /** Sends what the editor holds at [now], unless another seed was loaded meanwhile. */
    suspend fun send(view: WebView, now: Int) {
        val seed = edits.seed ?: return
        val html = view.editorHtml() ?: return
        if (edits.seed != seed || !current.control.enabled) return
        ui.change(AutomaticReplyChange.SetMessage(html, seed))
        edits.sent(now)
    }

    val baseline = edits.baseline
    LaunchedEffect(editor.view, baseline) {
        val view = editor.view ?: return@LaunchedEffect
        if (baseline == null) return@LaunchedEffect
        while (true) {
            delay(REPLY_EDITOR_SAMPLE_MS)
            val now = view.editorRevision()
            if (current.control.enabled && edits.sample(now)) send(view, now)
        }
    }

    val finish = {
        if (current.control.enabled) {
            val view = editor.view
            if (view == null) {
                close()
            } else {
                scope.launch {
                    val now = view.editorRevision()
                    if (edits.unsent(now)) send(view, now)
                    close()
                }
            }
        }
    }

    BodyEditorWindow(
        title = L10n.automatic_replies_message(ctx),
        placeholder = L10n.automatic_replies_message_placeholder(ctx),
        seed = replyEditorSeed(message.body),
        seedKey = message.seed,
        editor = editor,
        picturesAllowed = false,
        closeIcon = R.drawable.ic_arrow_back,
        closeLabel = L10n.action_close(ctx),
        onClose = { finish() },
        onSeeding = { edits.loading(it) },
        onSeeded = { seed, revision -> edits.loaded(seed, revision) },
    )
}
