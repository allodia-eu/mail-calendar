// The preferences file as read from disk: what the platform wrote, the copy it restores from, and
// one that was cut off, which must not be taken for one that could not be read.
package eu.allodia.mailcal

import android.content.Context
import java.io.File
import java.io.IOException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment

private const val PREFERENCES = "preferences-file-test"

@RunWith(RobolectricTestRunner::class)
class PreferencesFileTest {
    private val context: Context = RuntimeEnvironment.getApplication()
    private val preferences = PreferencesFile(context, PREFERENCES)
    private val file = File(context.dataDir, "shared_prefs/$PREFERENCES.xml")
    private val backup = File("${file.path}.bak")

    private fun write(vararg texts: Pair<String, String>) {
        val editor = context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE).edit()
        texts.forEach { (name, text) -> editor.putString(name, text) }
        assertTrue(editor.commit())
    }

    @Test
    fun whatThePlatformWroteIsReadBack() {
        assertFalse(preferences.exists())
        assertEquals(emptyMap<String, String>(), preferences.texts())

        write("vault" to "c2VhbGVk+/=", "other" to "<é> & \"more\"")
        assertTrue(preferences.exists())
        assertEquals(mapOf("vault" to "c2VhbGVk+/=", "other" to "<é> & \"more\""), preferences.texts())
    }

    @Test
    fun aWriteThatWasCutOffLeavesThePreviousFile() {
        write("vault" to "whole")
        file.copyTo(backup)
        file.writeText(file.readText().substringBefore("whole"))
        assertEquals(mapOf("vault" to "whole"), preferences.texts())

        file.delete()
        assertTrue(preferences.exists())
        assertEquals(mapOf("vault" to "whole"), preferences.texts())
    }

    @Test
    fun aFirstWriteThatWasCutOffIsNeverWhole() {
        write("vault" to "whole")
        val text = file.readText()
        for (length in listOf(0, 10, text.indexOf("whole") + 3, text.indexOf("</map>"))) {
            file.writeText(text.take(length))
            assertThrows("at $length", VaultUnreadable::class.java) { preferences.texts() }
        }
    }

    @Test
    fun aFileThatCannotBeReadIsNotAnEmptyOne() {
        // A directory in its place: there, and refusing to be read.
        assertTrue(file.mkdirs())
        assertTrue(preferences.exists())
        assertThrows(IOException::class.java) { preferences.texts() }
    }
}
