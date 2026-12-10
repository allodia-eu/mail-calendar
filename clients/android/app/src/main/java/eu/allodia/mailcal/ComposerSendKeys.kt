// Ctrl+Enter sends from the composer (`docs/sending.md` rule 7).
//
// Read on the composer window's key dispatch, ahead of every view in it: the message body is a
// WebView and the header fields are Compose text inputs, and each would take Enter for its own
// before a handler placed on either saw the chord. The key then goes through the Send button's own
// lambda, so it is refused while Send is disabled and a press during a send finds it under way.
//
// The chord and its consequence are a plain class, so the JVM suite drives them without composing a
// screen.
package eu.allodia.mailcal

import android.view.KeyEvent
import android.view.KeyboardShortcutGroup
import android.view.KeyboardShortcutInfo
import android.view.Menu
import android.view.Window
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.window.DialogWindowProvider

/** How long a send waits for the page to hand over the document before Send is available again. */
internal const val SEND_READ_TIMEOUT_MS = 10_000L

/**
 * Whether this key is the send chord: Enter, or the keypad's, with Ctrl and nothing else. Shift
 * and Alt make it another chord (Ctrl+Alt is AltGr on many layouts).
 */
internal fun isSendChord(keyCode: Int, ctrl: Boolean, shift: Boolean, alt: Boolean, meta: Boolean): Boolean =
    ctrl && !shift && !alt && !meta &&
        (keyCode == KeyEvent.KEYCODE_ENTER || keyCode == KeyEvent.KEYCODE_NUMPAD_ENTER)

/** What the composer does with a key. [enabled] is Send's own enablement, [send] its click. */
internal class ComposerSendKeys(private val enabled: () -> Boolean, private val send: () -> Unit) {
    /**
     * Whether the composer took [event]. The chord is taken whenever it is pressed, Send disabled
     * or not, so it never types a line into the body where the button would have said no; only a
     * first press sends, so a key held down sends once.
     */
    fun take(event: KeyEvent): Boolean {
        val chord = isSendChord(
            event.keyCode,
            ctrl = event.isCtrlPressed,
            shift = event.isShiftPressed,
            alt = event.isAltPressed,
            meta = event.isMetaPressed,
        )
        if (!chord) return false
        if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0 && enabled()) send()
        return true
    }
}

/**
 * Puts [keys] ahead of the window's own key dispatch while this is in the composition, and lists
 * the chord in the system's keyboard shortcuts screen under [label]. Call inside a `Dialog`.
 */
@Composable
internal fun ComposerSendKeysEffect(keys: ComposerSendKeys, label: String) {
    val window = (LocalView.current.parent as? DialogWindowProvider)?.window ?: return
    val current = rememberUpdatedState(keys)
    DisposableEffect(window) {
        val original = window.callback
        window.callback = object : Window.Callback by original {
            override fun dispatchKeyEvent(event: KeyEvent): Boolean =
                current.value.take(event) || original.dispatchKeyEvent(event)

            override fun onProvideKeyboardShortcuts(
                data: MutableList<KeyboardShortcutGroup>,
                menu: Menu?,
                deviceId: Int,
            ) {
                data += KeyboardShortcutGroup(
                    label,
                    listOf(KeyboardShortcutInfo(label, KeyEvent.KEYCODE_ENTER, KeyEvent.META_CTRL_ON)),
                )
                original.onProvideKeyboardShortcuts(data, menu, deviceId)
            }
        }
        onDispose { window.callback = original }
    }
}
