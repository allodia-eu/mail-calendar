// The modifier every WebView the app hosts in Compose is drawn through: the reading body
// (ReadingScreenBody.kt), the composer (ComposerEditorHost.kt) and the signature editor
// (BodyEditorWindow.kt).
package eu.allodia.mailcal

import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer

/**
 * A layer of the WebView's own, clipped to its bounds. Compose draws an AndroidView without
 * clipping it, and a WebView that has no frame of its document yet draws by filling its canvas with
 * its background colour, which fills the whole clip it is handed: unclipped, that covers whatever
 * shares the WebView's container, a reading page's header or a composer's address fields, which stay
 * laid out and tappable underneath.
 *
 * `alpha` hides the WebView until it has something to show.
 */
internal fun Modifier.hostedWebView(alpha: () -> Float = { 1f }): Modifier = graphicsLayer {
    this.alpha = alpha()
    clip = true
}
