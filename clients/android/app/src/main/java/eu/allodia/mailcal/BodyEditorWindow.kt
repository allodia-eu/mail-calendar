// The window a body-only editor opens in: the shared `clients/composer/dist/editor.html` bundle
// hosted without the message's header, with the same hardened WebView configuration as the
// composer (EditorWebView.kt, docs/composer-security.md). Settings → Signatures and the automatic
// reply's message (docs/automatic-replies.md rule 8) both open it, so the two cannot drift: what
// they write is mail content, so it gets the composer's gates, not a lighter set.
//
// The window is a full-screen Dialog, like the composer: the body is a live rich-text editor and a
// phone-sized alert box would leave it a few lines tall. Its own window lays itself out under the
// keyboard (`decorFitsSystemWindows = false`), and `imePadding()` on its scaffold is the one
// adjustment. The system back button reaches onDismissRequest, so back cancels exactly like the
// Close button.
package eu.allodia.mailcal

import android.os.Handler
import android.os.Looper
import android.webkit.WebView
import androidx.activity.compose.ManagedActivityResultLauncher
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import android.net.Uri
import kotlin.concurrent.thread
import org.json.JSONObject
import uniffi.mailcal_bindings.SignatureImageRefusal

/**
 * What a body editor opens with: [html] through `setSignatureBody`, then, for a body that is text
 * only, [text] through `setPlainText` over the empty body.
 */
internal data class BodyEditorSeed(val html: String, val text: String? = null)

/** The scripts that load [seed] into the editor, in order, [placeholder] showing while it is empty. */
internal fun bodyEditorSeedScripts(seed: BodyEditorSeed, placeholder: String): List<String> = buildList {
    add("window.setSignatureBody(${JSONObject.quote(seed.html)}, ${JSONObject.quote(placeholder)})")
    seed.text?.let { add("window.setPlainText(${JSONObject.quote(it)})") }
}

/** The button that closes a [BodyEditorWindow], for a test to find. */
internal const val BODY_EDITOR_CLOSE_TAG = "body-editor-close"

/** The editor a [BodyEditorWindow] made, for the actions that read from it or insert into it. */
internal class BodyEditorHandle {
    var view by mutableStateOf<WebView?>(null)
}

/**
 * The editor's window: [title] and a button at the start of its bar, [closeIcon] named
 * [closeLabel], that calls [onClose] as the system's Back does, the [actions] at the end of its bar, [above] between the bar and the editor, and the editor itself, loaded with [seed].
 * Where [picturesAllowed] is false the editor drops a pasted picture and its picture seams do
 * nothing; the caller then offers no picture picker either.
 * The seed is loaded once the bundle has parsed and again whenever [seedKey] changes. [onSeeding]
 * is told the key before each load, and [onSeeded] after it the key and the editor's change count
 * (`composerRevision()`, -1 where it could not be read), the baseline an edit is measured from.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun <K> BodyEditorWindow(
    title: String,
    placeholder: String,
    seed: BodyEditorSeed,
    seedKey: K,
    editor: BodyEditorHandle,
    picturesAllowed: Boolean,
    closeIcon: Int,
    closeLabel: String,
    onClose: () -> Unit,
    onSeeding: (key: K) -> Unit = {},
    onSeeded: (key: K, revision: Int) -> Unit = { _, _ -> },
    above: @Composable ColumnScope.() -> Unit = {},
    actions: @Composable RowScope.() -> Unit = {},
) {
    val ctx = LocalContext.current
    val html = remember(ctx) { loadComposerAsset(ctx) }
    val labelsJson = remember(ctx) { composerLabelsJson(ctx) }
    val linkHost = rememberComposerLinkHost()
    var parsed by remember { mutableStateOf(false) }
    var focused by remember { mutableStateOf(false) }
    val currentSeed by rememberUpdatedState(seed)
    val seeding by rememberUpdatedState(onSeeding)
    val seeded by rememberUpdatedState(onSeeded)

    // The bundle has parsed, and its window.* hooks exist. `setComposerLabels` (sent on page
    // finished) carries the composer's "Write your message" placeholder, so the editor's own lands
    // after it, with the body.
    LaunchedEffect(parsed, seedKey) {
        val view = editor.view
        if (!parsed || view == null) return@LaunchedEffect
        seeding(seedKey)
        for (script in bodyEditorSeedScripts(currentSeed, placeholder)) view.evaluateJavascript(script, null)
        if (!focused) {
            focused = true
            // Writing the body is the only thing this window is for, so the caret opens in it.
            // Asked for rather than assumed: the shared bundle focuses nothing of its own accord,
            // because in the composer the caret belongs in To (docs/contacts.md §4). The WebView
            // takes the window's focus too, or the keyboard stays down until the body is tapped.
            view.focusEditorAndShowKeyboard()
        }
        // Queued after the seed, so it counts loading it and nothing the person typed.
        view.evaluateJavascript("window.composerRevision()") { seeded(seedKey, it?.toIntOrNull() ?: -1) }
    }

    DisposableEffect(Unit) {
        onDispose {
            editor.view?.destroy()
            editor.view = null
        }
    }

    Dialog(
        onDismissRequest = onClose,
        properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false),
    ) {
        SystemBarsMatchTheme()
        Surface(modifier = Modifier.fillMaxSize()) {
            Scaffold(
                modifier = Modifier.imePadding(),
                topBar = {
                    TopAppBar(
                        title = { Text(title) },
                        navigationIcon = {
                            IconButton(onClick = onClose, modifier = Modifier.testTag(BODY_EDITOR_CLOSE_TAG)) {
                                Icon(
                                    painter = painterResource(closeIcon),
                                    contentDescription = closeLabel,
                                )
                            }
                        },
                        actions = actions,
                    )
                },
            ) { padding ->
                Column(modifier = Modifier.fillMaxSize().padding(padding)) {
                    above()
                    Box(modifier = Modifier.fillMaxSize().padding(top = 8.dp)) {
                        val dark = LocalAppDark.current
                        val currentDark = rememberUpdatedState(dark)
                        val page = LocalComposerPage.current
                        val currentPage = rememberUpdatedState(page)
                        AndroidView(
                            modifier = Modifier.fillMaxSize().hostedWebView(),
                            factory = { context ->
                                WebView(context).apply {
                                    drawNoCanvasOfItsOwn()
                                    installComposerHost(linkHost)
                                    linkHost.onPageMessage = { message ->
                                        answerComposerPage(message, currentPage.value)
                                    }
                                    configureBodyEditorWebView(
                                        labelsJson = labelsJson,
                                        picturesAllowed = picturesAllowed,
                                        dark = { currentDark.value },
                                        page = { currentPage.value },
                                        onParsed = { parsed = true },
                                    )
                                    loadDataWithBaseURL(
                                        "https://composer.local/",
                                        composerHtmlWithPreload(html, composerPreloadScript(dark, page)),
                                        "text/html",
                                        "utf-8",
                                        null,
                                    )
                                    editor.view = this
                                }
                            },
                            update = { view ->
                                view.evaluateJavascript(composerAppearanceScript(dark, page), null)
                            },
                        )
                    }
                    ComposerLinkDialogHost(linkHost, editor.view)
                }
            }
        }
    }
}

private fun WebView.configureBodyEditorWebView(
    labelsJson: String,
    picturesAllowed: Boolean,
    dark: () -> Boolean,
    page: () -> ComposerPageHost?,
    onParsed: () -> Unit,
) {
    applyEditorSecuritySettings()
    webViewClient = object : EditorWebViewClient() {
        override fun onPageFinished(view: WebView?, url: String?) {
            // The seed waits for the next frame, so it still lands after everything sent here.
            onParsed()
            // Android's WebView needs the same viewport fill the composer does: it is laid out
            // AFTER the page loads, so `100vh`/`100%` compute to 0 and the editor would collapse to
            // one tappable line (see fillViewport in editor.html).
            view?.evaluateJavascript("window.useNativeComposerChrome()", null)
            view?.evaluateJavascript("window.setComposerLabels($labelsJson)", null)
            view?.evaluateJavascript("window.setComposerPicturesAllowed($picturesAllowed)", null)
            view?.evaluateJavascript(composerAppearanceScript(dark(), page()), null)
            view?.announceComposerHost()
        }
    }
}

/**
 * Reads back what was written: the HTML and its plain-text rendering. Does nothing if the bundle
 * has not parsed yet, so an action that reads is then a no-op rather than taking an empty body for
 * one the person was editing.
 */
internal fun WebView.readEditorBody(onBody: (html: String, plain: String) -> Unit) {
    evaluateJavascript("window.signatureBody()") { encoded ->
        editorBody(encoded)?.let { (html, plain) -> onBody(html, plain) }
    }
}

/** The HTML and plain text in `signatureBody()`'s answer, or null where it holds none. */
internal fun editorBody(encoded: String?): Pair<String, String>? {
    val json = decodeJsString(encoded) ?: return null
    val parsed = try {
        JSONObject(json)
    } catch (_: Exception) {
        return null
    }
    return parsed.optString("body_html") to parsed.optString("body_plain")
}

/**
 * The picture picker of a body editor: a picked PNG, JPEG or GIF goes into [editor] as a
 * self-contained `data:` URI, as a signature stores it, once [refusal] (the core's check of its
 * type and size) lets it; [onRefused] is told why one was not.
 */
@Composable
internal fun rememberBodyEditorPicturePicker(
    editor: BodyEditorHandle,
    refusal: (mediaType: String, size: Long) -> SignatureImageRefusal?,
    onRefused: (String?) -> Unit,
): ManagedActivityResultLauncher<Array<String>, Uri?> {
    val ctx = LocalContext.current
    val currentRefusal by rememberUpdatedState(refusal)
    val refused by rememberUpdatedState(onRefused)
    return rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        refused(null)
        // Off the main thread: a content-resolver read of up to the core's limit is not work for the
        // frame that handled the tap.
        thread(name = "mailcal-editor-picture") {
            val picked = readSignatureImage(ctx, uri, currentRefusal)
            Handler(Looper.getMainLooper()).post {
                when (picked) {
                    is SignatureImage.DataUrl -> editor.view?.insertEditorPicture(picked.value, altText = picked.altText)
                    is SignatureImage.Refused -> refused(signatureImageRefusalText(ctx, picked.refusal))
                    SignatureImage.Failed -> refused(L10n.settings_signatures_image_failed(ctx))
                }
            }
        }
    }
}

private fun WebView.insertEditorPicture(dataUrl: String, altText: String) {
    val payload = JSONObject().put("data_url", dataUrl).put("alt_text", altText).toString()
    evaluateJavascript("window.insertSignatureImage(${JSONObject.quote(payload)})", null)
}
