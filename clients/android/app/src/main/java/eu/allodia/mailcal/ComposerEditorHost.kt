// Hosting the shared editor bundle in the composer's WebView: what is injected once the page has
// parsed, how the WebView is configured, and the two seams the composer drives afterwards (the
// signature swap, the caret+keyboard focus). Split out of RichComposeScreen.kt so that file stays
// the composer *screen* and this one is the editor *host*, the same split the Apple client makes
// between RichComposerView and RichComposerEditor.
package eu.allodia.mailcal

import android.content.Context
import android.view.inputmethod.InputMethodManager
import android.webkit.WebView
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.viewinterop.AndroidView
import org.json.JSONArray
import org.json.JSONObject
import uniffi.mailcal_bindings.SignatureBody
import uniffi.mailcal_bindings.composerPageScript

// Seeds, replaces, or removes THIS message's signature region. Null removes it ("None", or an
// account with no signature); the editor keeps the user's typed text and their trimming of the
// quote either way, and only ever touches the region that is a direct child of the editor (a quoted
// original may carry its sender's signature, see docs/signatures.md).
internal fun WebView.setComposerSignature(body: SignatureBody?) {
    val seed = signatureSeedJson(body)
    val argument = if (seed == null) "null" else JSONObject.quote(seed)
    evaluateJavascript("window.setComposerSignature($argument)", null)
}

// Shows a picture at the caret. The shared editor records the inline attachment behind it and
// carries the bytes in the document, so the core can turn it into the `cid:` part the sent body
// points at; the same path a pasted screenshot takes, so a dropped and a pasted picture cannot
// behave differently.
internal fun WebView.insertComposerImage(dataUrl: String, fileName: String) {
    val payload = JSONObject().apply {
        put("data_url", dataUrl)
        put("file_name", fileName)
    }
    evaluateJavascript("window.insertComposerImage($payload)", null)
}

// The editor's localised chrome, as a JSON object literal for setComposerLabels. Built from the
// l10n catalog so it follows the app's UI language; the keys mirror setComposerLabels in editor.html.
internal fun composerLabelsJson(ctx: android.content.Context): String = JSONObject().apply {
    put("placeholder", L10n.editor_placeholder(ctx))
    put("bold", L10n.editor_bold(ctx))
    put("italic", L10n.editor_italic(ctx))
    put("underline", L10n.editor_underline(ctx))
    put("fontSize", L10n.editor_font_size(ctx))
    put("sizeNormal", L10n.editor_size_normal(ctx))
    put("sizeSmall", L10n.editor_size_small(ctx))
    put("sizeLarge", L10n.editor_size_large(ctx))
    put("sizeHuge", L10n.editor_size_huge(ctx))
    put("fontFamily", L10n.editor_font_family(ctx))
    put("fontDefault", L10n.editor_font_default(ctx))
    put("blockStyle", L10n.editor_block_style(ctx))
    put("blockNormal", L10n.editor_block_normal(ctx))
    put("heading1", L10n.editor_heading(ctx, "1"))
    put("heading2", L10n.editor_heading(ctx, "2"))
    put("heading3", L10n.editor_heading(ctx, "3"))
    put("heading4", L10n.editor_heading(ctx, "4"))
    put("heading5", L10n.editor_heading(ctx, "5"))
    put("heading6", L10n.editor_heading(ctx, "6"))
    put("bulletedList", L10n.editor_bulleted_list(ctx))
    put("numberedList", L10n.editor_numbered_list(ctx))
    put("indent", L10n.editor_indent(ctx))
    put("outdent", L10n.editor_outdent(ctx))
    put("align", L10n.editor_align(ctx))
    put("alignLeft", L10n.editor_align_left(ctx))
    put("alignCentre", L10n.editor_align_centre(ctx))
    put("alignRight", L10n.editor_align_right(ctx))
    put("alignJustify", L10n.editor_align_justify(ctx))
    put("horizontalRule", L10n.editor_horizontal_rule(ctx))
    put("textColour", L10n.editor_text_colour(ctx))
    put("colourAutomatic", L10n.editor_colour_automatic(ctx))
    put("highlight", L10n.editor_highlight(ctx))
    put("highlightNone", L10n.editor_highlight_none(ctx))
    put("table", L10n.editor_table(ctx))
    put("insertTable", L10n.editor_insert_table(ctx))
    put("insertRowAbove", L10n.editor_insert_row_above(ctx))
    put("insertRowBelow", L10n.editor_insert_row_below(ctx))
    put("insertColumnLeft", L10n.editor_insert_column_left(ctx))
    put("insertColumnRight", L10n.editor_insert_column_right(ctx))
    put("deleteRow", L10n.editor_delete_row(ctx))
    put("deleteColumn", L10n.editor_delete_column(ctx))
    put("deleteTable", L10n.editor_delete_table(ctx))
    put("link", L10n.editor_link(ctx))
    put("linkText", L10n.editor_link_text(ctx))
    put("linkAddress", L10n.editor_link_address(ctx))
    put("linkApply", L10n.editor_link_apply(ctx))
    put("linkRemove", L10n.editor_link_remove(ctx))
    put("moreFormatting", L10n.editor_more_formatting(ctx))
    put("lightBackground", L10n.reading_show_light_background(ctx))
    put("darkBackground", L10n.reading_show_dark_background(ctx))
}.toString()

// The exact JS the host injects once the editor bundle has parsed and its `window.*` hooks exist,
// in order. This list is the whole open-time contract, and it has to be *complete*: a hook called
// any earlier lands on an undefined function and fails silently, leaving the editor in its default
// state with no error anywhere.
//
// `setComposerTopInset` is the one that bites. Sending it only from a layout-time effect loses the
// race with the page parse, and the editor then keeps its 14px CSS default padding, which puts the
// entire typing area underneath the opaque header overlay, where it is untappable and anything
// typed is invisible.
//
// One body seed, whichever way the composer was reached: a stored message's own HTML, else a fresh
// reply's or forward's quote, else the text a mail link or a share brought. Each assigns the WHOLE
// body, so exactly one is sent, and before the signature: anything seeded ahead of it would be
// overwritten. The text is seeded as text, never markup (docs/composer-security.md, Gate 12), and a
// stored message's text rides beside its HTML for when it has none.
//
// The signature comes after the body because the editor decides where to place it on first insert:
// above the quoted original when there is one, so seeding it before the quote exists would put a
// reply's signature at the bottom, under the message it is replying to. Last of all, a reopened
// quote's missing attribution is completed from its original, so the style picker can switch it to
// a full one (docs/drafts.md).
internal fun composerPageFinishedScripts(
    labelsJson: String,
    quote: String?,
    topInsetDp: Float,
    signature: String? = null,
    body: String = "",
    storedHtml: String = "",
    quoteAttribution: String? = null,
    dark: Boolean = false,
    // `composerPageScript` for the page in force, or null where no page is named (ComposerPage.kt).
    page: String? = null,
): List<String> = buildList {
    add("window.useNativeComposerChrome()")
    if (topInsetDp > 0f) {
        add("window.setComposerTopInset($topInsetDp)")
    }
    add("window.setComposerLabels($labelsJson)")
    add(composerSchemeScript(dark))
    if (page != null) {
        add(page)
    }
    if (storedHtml.isNotBlank()) {
        add("window.setComposerBody(${JSONObject.quote(reopenedBodySeed(storedHtml, body))})")
    } else if (quote != null) {
        add("window.setComposerQuote(${JSONObject.quote(quote)})")
    } else if (body.isNotEmpty()) {
        add("window.setPlainText(${JSONObject.quote(body)})")
    }
    if (signature != null) {
        add("window.setComposerSignature(${JSONObject.quote(signature)})")
    }
    if (quoteAttribution != null) {
        add("window.completeComposerQuoteAttribution(${JSONObject.quote(quoteAttribution)})")
    }
}

internal fun WebView.configureComposerWebView(
    quote: String?,
    // The plain-text body the composer opens with (a mail link's or a share's), or a stored
    // message's text beside its HTML; empty otherwise.
    body: String = "",
    // The HTML of a message the composer reopens, empty otherwise.
    storedHtml: String = "",
    // The attribution a reopened quote is completed with, or null.
    quoteAttribution: String? = null,
    labelsJson: String,
    focusBody: Boolean,
    topInsetDp: () -> Float,
    // Read at page-finished time rather than captured now, for the same reason as the top inset:
    // the From account (and so the signature it resolves to) settles during composition, and the
    // factory that builds this WebView runs only once.
    signature: () -> String?,
    // The app's light or dark, read at page-finished time like the inset.
    dark: () -> Boolean,
    // The page's host, read at page-finished time too.
    page: () -> ComposerPageHost?,
    onScroll: (Int) -> Unit,
    // The document as it stood once the seeds were in, the "nothing written yet" baseline the
    // discard prompt compares against (the macOS/Windows rule), null if the editor never answered,
    // which reads as "no draft to lose"; and the change count the seeds left, the autosave's
    // baseline ([EditorRevisionWatch]), -1 if it could not be read.
    onSeeded: (document: String?, revision: Int) -> Unit = { _, _ -> },
) {
    // The shared hardening (EditorWebView.kt), the same gates the Settings signature editor gets.
    applyEditorSecuritySettings()
    installEditorLinkMenu()
    // No inner scrollbar: the page scrolls as one and the native header overlay tracks this offset.
    isVerticalScrollBarEnabled = false
    setOnScrollChangeListener { _, _, scrollYNew, _, _ -> onScroll(scrollYNew) }
    webViewClient = object : EditorWebViewClient() {
        // The editor bundle has finished loading, so its window.* hooks now exist. Doing this here
        // not right after loadDataWithBaseURL, and not from a layout-time effect, is what
        // guarantees they are defined. See composerPageFinishedScripts for the contract.
        override fun onPageFinished(view: WebView?, url: String?) {
            val pageScript = page()?.let { composerPageScript(messageScheme(dark(), it.darkMessages)) }
            val scripts = composerPageFinishedScripts(
                labelsJson, quote, topInsetDp(), signature(), body, storedHtml, quoteAttribution,
                dark = dark(),
                page = pageScript,
            )
            for (script in scripts) {
                view?.evaluateJavascript(script, null)
            }
            view?.announceComposerHost()
            // Snapshot the seeded document and the change count as the baselines. Queued AFTER the
            // seeds (the WebView runs these in order, and answers them in order) so a reply that
            // merely carries its quoted original and a signature does not open already "dirty"
            // or save itself, and BEFORE the focus call, for the same reason: moving the caret is
            // not the user having written something.
            var seededDocument: String? = null
            view?.evaluateJavascript("composerDocument()") { encoded ->
                seededDocument = decodeJsString(encoded)
            }
            view?.evaluateJavascript("window.composerRevision()") { encoded ->
                onSeeded(seededDocument, encoded?.toIntOrNull() ?: -1)
            }
            if (focusBody) {
                view?.focusEditorAndShowKeyboard()
            }
        }
    }
}

/**
 * Makes the composer's editor. A JVM test supplies one whose page has a height, which a WebView
 * without a renderer never has.
 */
internal val LocalComposerEditorFactory = staticCompositionLocalOf<(Context) -> ComposerWebView> {
    ::ComposerWebView
}

/**
 * The editor itself: the hardened WebView, loading only the bundled asset, filling its parent and
 * owning the one scroll (its toolbar pins above the keyboard via `position: fixed`). It reports
 * its scroll offset so the address-field overlay above can track it.
 *
 * A composable here rather than an `AndroidView` inline in RichComposeScreen.kt, which is at the
 * 500-line limit; everything it configures is `configureComposerWebView` above.
 */
@Composable
internal fun ComposerEditorView(
    html: String,
    linkHost: ComposerLinkHost,
    quote: String?,
    body: String,
    storedHtml: String,
    quoteAttribution: String?,
    labelsJson: String,
    focusBody: Boolean,
    topInsetDp: () -> Float,
    signature: () -> String?,
    onScroll: (Int) -> Unit,
    onSeeded: (document: String?, revision: Int) -> Unit,
    onReady: (ComposerWebView) -> Unit,
) {
    val dark = LocalAppDark.current
    val currentDark = rememberUpdatedState(dark)
    val page = LocalComposerPage.current
    val currentPage = rememberUpdatedState(page)
    val makeEditor = LocalComposerEditorFactory.current
    AndroidView(
        modifier = Modifier
            .fillMaxSize()
            // The WebView must draw into a layer of its own. Without one its first paint washes
            // over the header overlay above it, which stays laid out and tappable while invisible,
            // so a tap on what looks like the body lands in a hidden address field, and the typing
            // never reaches the editor.
            .graphicsLayer { clip = true },
        factory = { context ->
            makeEditor(context).apply {
                drawNoCanvasOfItsOwn()
                installComposerHost(linkHost)
                linkHost.onPageMessage = { message -> answerComposerPage(message, currentPage.value) }
                configureComposerWebView(
                    quote = quote,
                    body = body,
                    storedHtml = storedHtml,
                    quoteAttribution = quoteAttribution,
                    labelsJson = labelsJson,
                    focusBody = focusBody,
                    topInsetDp = topInsetDp,
                    signature = signature,
                    dark = { currentDark.value },
                    page = { currentPage.value },
                    onScroll = onScroll,
                    onSeeded = onSeeded,
                )
                val preloaded = composerHtmlWithPreload(html, composerPreloadScript(dark, page))
                loadDataWithBaseURL("https://composer.local/", preloaded, "text/html", "utf-8", null)
                onReady(this)
            }
        },
        update = { view -> view.evaluateJavascript(composerAppearanceScript(dark, page), null) },
    )
}

// Puts the caret in the message body and brings the soft keyboard up, so a reply opens ready to
// type; a body editor's window (BodyEditorWindow.kt) opens the same way. Two separate things have to be true for that, which is why this is more than one call:
// the editor's contenteditable needs *DOM* focus (the editor bundle focuses it on load, but a
// seeded quote replaces the body, so re-assert it), and the WebView needs Android *view* focus:
// the DOM focus alone never raises the IME. showSoftInput is posted because it is a no-op until
// the view is attached and actually holds focus.
internal fun WebView.focusEditorAndShowKeyboard() {
    isFocusableInTouchMode = true
    evaluateJavascript("window.focusComposerBody()", null)
    post {
        if (requestFocus()) {
            // Implicit, because the user did not tap the field: up to Android 15 the IME then
            // stays down while a hardware keyboard is attached and does not open full-screen in
            // landscape. Flags of 0 would be an explicit request, which does both. Android 16
            // ignores the flag.
            @Suppress("DEPRECATION")
            context.getSystemService(InputMethodManager::class.java)
                ?.showSoftInput(this, InputMethodManager.SHOW_IMPLICIT)
        }
    }
}

internal fun loadComposerAsset(ctx: android.content.Context): String = try {
    ctx.assets.open("editor.html").bufferedReader(Charsets.UTF_8).use { it.readText() }
} catch (_: Exception) {
    "<!doctype html><html><body><script>window.composerDocument=function(){return JSON.stringify({blocks:[],attachments:[]});};</script></body></html>"
}

internal fun decodeJsString(encoded: String?): String? {
    if (encoded.isNullOrBlank() || encoded == "null") {
        return null
    }
    return try {
        JSONArray("[$encoded]").getString(0)
    } catch (_: Exception) {
        null
    }
}
