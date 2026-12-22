// A preferences file read from disk, past SharedPreferences: that answers a file it could not read
// as an empty one, for as long as the process lives, which is no answer to "is anything stored?".
package eu.allodia.mailcal

import android.content.Context
import android.util.Xml
import java.io.File
import java.io.IOException
import java.nio.file.Files
import org.xmlpull.v1.XmlPullParser
import org.xmlpull.v1.XmlPullParserException

internal class PreferencesFile(context: Context, name: String) {
    private val file = File(context.dataDir, "shared_prefs/$name.xml")

    // The whole previous file, there only while a new one is being written, and what the platform
    // restores after a write that was cut off. It is gone once the platform takes the new one for
    // written, which some builds do before that has reached the disk.
    private val backup = File("${file.path}.bak")

    /** Whether there is one, or this cannot be told: [texts] then says why. */
    fun exists(): Boolean = !Files.notExists(file.toPath()) || !Files.notExists(backup.toPath())

    /**
     * Every text in it by its name; none when there is no file. Throws [VaultUnreadable] when it was
     * read and is not whole, as a write that was cut off can leave it, and `IOException`
     * when it could not be read.
     */
    fun texts(): Map<String, String> {
        val whole = listOf(backup, file).firstOrNull { !Files.notExists(it.toPath()) } ?: return emptyMap()
        val bytes = whole.readBytes()
        // From here on nothing is read from disk, so a failure is the file's own.
        val texts = try {
            parsed(bytes)
        } catch (_: XmlPullParserException) {
            null
        } catch (_: IOException) {
            null
        }
        return texts ?: throw VaultUnreadable("its file is not whole")
    }

    // Null when the file ends before its map does, which a parser may take for its end.
    private fun parsed(bytes: ByteArray): Map<String, String>? {
        val parser = Xml.newPullParser()
        parser.setInput(bytes.inputStream(), null)
        val texts = mutableMapOf<String, String>()
        var closed = false
        while (parser.next() != XmlPullParser.END_DOCUMENT) {
            if (parser.eventType == XmlPullParser.START_TAG && parser.name == "string") {
                val name = parser.getAttributeValue(null, "name")
                texts[name] = parser.nextText()
            }
            closed = closed || (parser.eventType == XmlPullParser.END_TAG && parser.name == "map")
        }
        return texts.takeIf { closed }
    }
}
