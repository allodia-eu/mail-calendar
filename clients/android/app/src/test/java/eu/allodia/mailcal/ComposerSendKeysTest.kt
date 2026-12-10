// Ctrl+Enter in the composer (docs/sending.md rule 7): which key is the chord, and that it goes
// through Send's own gate.
package eu.allodia.mailcal

import android.view.KeyEvent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class ComposerSendKeysTest {
    private var sent = 0
    private var enabled = true
    private val keys = ComposerSendKeys(enabled = { enabled }, send = { sent += 1 })

    private fun key(
        code: Int,
        meta: Int = KeyEvent.META_CTRL_ON,
        action: Int = KeyEvent.ACTION_DOWN,
        repeat: Int = 0,
    ) = KeyEvent(0L, 0L, action, code, repeat, meta)

    @Test
    fun ctrl_enter_sends_and_is_taken() {
        assertTrue(keys.take(key(KeyEvent.KEYCODE_ENTER)))
        assertEquals(1, sent)
    }

    @Test
    fun the_keypads_enter_is_enter() {
        assertTrue(keys.take(key(KeyEvent.KEYCODE_NUMPAD_ENTER)))
        assertEquals(1, sent)
    }

    @Test
    fun a_plain_enter_is_typing() {
        assertFalse(keys.take(key(KeyEvent.KEYCODE_ENTER, meta = 0)))
        assertEquals(0, sent)
    }

    @Test
    fun shift_alt_and_meta_make_it_another_chord() {
        for (extra in listOf(KeyEvent.META_SHIFT_ON, KeyEvent.META_ALT_ON, KeyEvent.META_META_ON)) {
            assertFalse(keys.take(key(KeyEvent.KEYCODE_ENTER, meta = KeyEvent.META_CTRL_ON or extra)))
        }
        assertEquals(0, sent)
    }

    @Test
    fun another_key_with_ctrl_is_not_a_send() {
        assertFalse(keys.take(key(KeyEvent.KEYCODE_S)))
        assertEquals(0, sent)
    }

    @Test
    fun a_disabled_send_is_not_sent_but_the_key_is_still_not_typed() {
        enabled = false
        assertTrue(keys.take(key(KeyEvent.KEYCODE_ENTER)))
        assertEquals(0, sent)
    }

    @Test
    fun a_key_held_down_sends_once() {
        keys.take(key(KeyEvent.KEYCODE_ENTER))
        keys.take(key(KeyEvent.KEYCODE_ENTER, repeat = 1))
        keys.take(key(KeyEvent.KEYCODE_ENTER, repeat = 2))
        assertTrue(keys.take(key(KeyEvent.KEYCODE_ENTER, action = KeyEvent.ACTION_UP)))
        assertEquals(1, sent)
    }

    @Test
    fun two_presses_before_the_screen_recomposes_send_once() {
        var sending = false
        val guarded = ComposerSendKeys(
            enabled = { !sending },
            send = {
                if (!sending) {
                    sending = true
                    sent += 1
                }
            },
        )
        guarded.take(key(KeyEvent.KEYCODE_ENTER))
        guarded.take(key(KeyEvent.KEYCODE_ENTER))
        assertEquals(1, sent)
    }
}
