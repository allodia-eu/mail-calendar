// Connecting a Zoom account for meetings alone (docs/conferencing.md rule 17): Connect Zoom binds
// the loopback Zoom returns to (ZoomLoopback.kt) and hands its address to the core, which holds
// the sign-in from there as it holds an account's (MainActivityBrowserSignIn.kt). The listener
// lives while the core's sign-in waits on the browser, and no longer.
package eu.allodia.mailcal

import uniffi.mailcal_bindings.AccountPageIntent
import uniffi.mailcal_bindings.Intent
import uniffi.mailcal_bindings.MeetingServiceIntent
import uniffi.mailcal_bindings.SignInBrowserEnd
import uniffi.mailcal_bindings.isOauthCallback

/** Starts connecting a Zoom account. It supersedes a sign-in still out. */
internal fun MainActivity.connectZoom() {
    val instance = app ?: return
    browserSignIns.zoomLoopback?.close()
    val loopback = runCatching { ZoomLoopback.bind(JmapOAuthConfig.REDIRECT_SCHEME, ::isOauthCallback) }
        .onFailure { logUiWarn("zoom: no loopback could be bound for the browser's return: ${it.message}") }
        .getOrNull()
    browserSignIns.zoomLoopback = loopback
    // An empty address is a browser that did not open, as the core says on the section.
    instance.dispatch(Intent.MeetingServices(MeetingServiceIntent.ConnectZoom(loopback?.redirectUri.orEmpty())))
}

/** Listens for [opening]'s answer and opens its page; throws when no listener waits for it. */
internal fun MainActivity.openZoomSignIn(opening: BrowserOpening) {
    val loopback = browserSignIns.zoomLoopback ?: error("no loopback is listening")
    loopback.attempt = opening.attempt
    loopback.listen { callbackUrl ->
        runOnUiThread {
            logUiInfo("zoom: the browser returned to the sign-in")
            changeAccount(
                AccountPageIntent.SignInBrowserEnded(opening.account, opening.attempt, SignInBrowserEnd.Redirected(callbackUrl)),
            )
        }
    }
    openJmapSignIn(this, opening.url)
}

/** Stops the listener once the core's sign-in no longer waits on its browser. */
internal fun MainActivity.releaseZoomLoopback() {
    val loopback = browserSignIns.zoomLoopback ?: return
    val waiting = app?.browserSignIn()?.attempt
    // Before its browser opens the listener answers for no attempt yet, and is kept.
    if (loopback.attempt != null && loopback.attempt != waiting) {
        loopback.close()
        browserSignIns.zoomLoopback = null
    }
}
