// The automatic reply's message, written in the app's composer as Settings → Signatures writes a
// signature (docs/automatic-replies.md rule 8): the body editor's window (BodyEditorWindow.kt),
// opened from the form's preview row. Done sends what was written as one `SetMessage` where the
// editor was written in; Close and back send nothing. Unlike the signature editor it takes no
// picture: the bundle is told so and drops a pasted one, and no picker is offered.
package eu.allodia.mailcal

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import uniffi.mailcal_bindings.AutomaticReplyBody
import uniffi.mailcal_bindings.AutomaticReplyChange
import uniffi.mailcal_bindings.AutomaticReplyMessage

internal const val AUTOMATIC_REPLY_EDITOR_TAG = "automatic-replies-editor"

/** What the editor opens with for the form's [body]: its HTML, or its text over an empty body. */
internal fun replyEditorSeed(body: AutomaticReplyBody): BodyEditorSeed = when (body) {
    is AutomaticReplyBody.Html -> BodyEditorSeed(body.html)
    is AutomaticReplyBody.Text -> BodyEditorSeed(html = "", text = body.text)
}

/**
 * Whether the editor was written in since its seed was loaded: its change count [now] against the
 * count the load left ([seeded], null until it is loaded). A count that could not be read now says
 * nothing was; a baseline that could not be read takes any count as an edit, so typing is never lost.
 */
internal fun replyMessageEdited(seeded: Int?, now: Int): Boolean = when {
    seeded == null || now < 0 -> false
    seeded < 0 -> true
    else -> now != seeded
}

/**
 * The editor for the form's [message]. It loads the message when it opens and again whenever the
 * core's `seed` moves. Done is the message's own control: held, it sends nothing.
 */
@Composable
internal fun AutomaticReplyMessageEditor(message: AutomaticReplyMessage, ui: AutomaticRepliesUi, onClose: () -> Unit) {
    val ctx = LocalContext.current
    val editor = remember { BodyEditorHandle() }
    var seeded by remember { mutableStateOf<Int?>(null) }
    val close by rememberUpdatedState(onClose)
    BodyEditorWindow(
        title = L10n.automatic_replies_message(ctx),
        placeholder = L10n.automatic_replies_message_placeholder(ctx),
        seed = replyEditorSeed(message.body),
        seedKey = message.seed,
        editor = editor,
        picturesAllowed = false,
        onCancel = onClose,
        onSeeded = { seeded = it },
    ) {
        ControlIconButton(
            icon = R.drawable.ic_check,
            label = L10n.action_done(ctx),
            control = message.control,
            tag = "$AUTOMATIC_REPLY_EDITOR_TAG-done",
        ) {
            val view = editor.view ?: return@ControlIconButton close()
            val baseline = seeded
            view.evaluateJavascript("window.composerRevision()") { encoded ->
                if (!replyMessageEdited(baseline, encoded?.toIntOrNull() ?: -1)) {
                    close()
                    return@evaluateJavascript
                }
                view.readEditorBody { html, _ ->
                    ui.change(AutomaticReplyChange.SetMessage(html))
                    close()
                }
            }
        }
    }
}
