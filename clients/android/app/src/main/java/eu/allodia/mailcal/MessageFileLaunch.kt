// Deciding whether an incoming Intent is a message file to open read-only, such as a saved `.eml`
// tapped in a file manager (docs/os-integration.md, "Opening a message file"). Kept as a plain
// object, apart from the Activity, so the JVM suite can gate it directly (MessageFileLaunchTest);
// whether the bytes are a message is the shared core's to say, so nothing here reads the file.
package eu.allodia.mailcal

import android.content.Intent
import android.net.Uri

internal object MessageFileLaunch {

    // Whether this launch opens a message file.
    //
    // The manifest offers ACTION_VIEW on `message/rfc822` for a `content:` URI, which is how a file
    // manager hands a file over: a `file:` URI between apps is refused by the platform. The scheme
    // keeps this off the mail links (`mailto:`) and the OAuth redirects, which arrive as
    // ACTION_VIEW too. An open is a file and a share is an attachment, so ACTION_SEND never reaches
    // here.
    fun carriesMessageFile(action: String?, scheme: String?): Boolean =
        action == Intent.ACTION_VIEW && scheme.equals(ContentScheme, ignoreCase = true)

    // The reading window a message file opens in: the URI it was handed over by, which is all a
    // `content:` URI has for a path. The same file opened again from the same app is the same
    // URI, and reaches the screen already up.
    fun windowId(uri: Uri): String = "file:$uri"

    private const val ContentScheme = "content"
}
