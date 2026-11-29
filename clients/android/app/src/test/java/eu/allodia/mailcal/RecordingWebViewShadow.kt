// A WebView shadow that keeps every script a page was asked to run, in order: the stock shadow
// keeps only the last, which cannot show what came before what. It also counts the requests for
// the window's focus and grants them: Robolectric gives no view inside a Compose dialog the focus
// a device does.
package eu.allodia.mailcal

import android.graphics.Rect
import android.view.View
import android.view.ViewGroup
import android.webkit.ValueCallback
import android.webkit.WebView
import org.robolectric.annotation.Implementation
import org.robolectric.annotation.Implements
import org.robolectric.shadow.api.Shadow
import org.robolectric.shadows.ShadowDialog
import org.robolectric.shadows.ShadowWebView

@Implements(WebView::class)
class RecordingWebViewShadow : ShadowWebView() {
    val scripts = mutableListOf<String>()
    var focusRequests = 0
        private set

    @Implementation
    override fun evaluateJavascript(script: String, callback: ValueCallback<String>?) {
        scripts += script
        super.evaluateJavascript(script, callback)
    }

    @Implementation
    fun requestFocus(direction: Int, previouslyFocusedRect: Rect?): Boolean {
        focusRequests++
        return true
    }
}

private fun webViewIn(view: View): WebView? = when (view) {
    is WebView -> view
    is ViewGroup -> (0 until view.childCount).firstNotNullOfOrNull { webViewIn(view.getChildAt(it)) }
    else -> null
}

/** The editor in the dialog opened last, with its recording shadow. */
internal fun dialogEditor(): Pair<WebView, RecordingWebViewShadow> {
    val view = checkNotNull(webViewIn(checkNotNull(ShadowDialog.getLatestDialog().window).decorView)) {
        "the dialog holds no editor"
    }
    return view to Shadow.extract(view)
}

/**
 * Lets the bundle in [view] finish loading. Announcing the host's requests asks the native library,
 * which the JVM suite never loads; everything an editor needs from the page finishing happens
 * before that.
 */
internal fun finishEditorPage(view: WebView, shadow: RecordingWebViewShadow) {
    runCatching { shadow.webViewClient.onPageFinished(view, "https://composer.local/") }
}

/** Where in [scripts] the first one after [after] starting with [prefix] is, failing where there is none. */
internal fun indexOfScript(scripts: List<String>, prefix: String, after: Int = -1): Int =
    scripts.withIndex().firstOrNull { it.index > after && it.value.startsWith(prefix) }?.index
        ?: error("no script after $after starts with $prefix")
