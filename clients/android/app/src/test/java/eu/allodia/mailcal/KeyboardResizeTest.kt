package eu.allodia.mailcal

import android.content.ComponentName
import android.content.Context
import android.view.WindowManager.LayoutParams
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/**
 * The app is edge-to-edge and each screen with a text field pads for the keyboard itself
 * (docs/client-traps.md). That is the one adjustment only while the activity window resizes: the
 * default pans the window as well, which leaves a blank band above the keyboard and slides the
 * header under the status bar. Robolectric opens no keyboard, so the manifest is what is pinned.
 */
@RunWith(RobolectricTestRunner::class)
class KeyboardResizeTest {
    private val context: Context = ApplicationProvider.getApplicationContext()

    // The constant is deprecated for code that sets the mode at run time; the manifest's
    // `adjustResize` is still Android's edge-to-edge setup, and this is the value it parses to.
    @Suppress("DEPRECATION")
    @Test
    fun the_main_activity_resizes_for_the_keyboard_rather_than_panning() {
        val info = context.packageManager.getActivityInfo(ComponentName(context, MainActivity::class.java), 0)

        assertEquals(
            LayoutParams.SOFT_INPUT_ADJUST_RESIZE,
            info.softInputMode and LayoutParams.SOFT_INPUT_MASK_ADJUST,
        )
    }
}
