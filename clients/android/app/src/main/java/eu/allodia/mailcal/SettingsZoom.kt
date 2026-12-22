// Settings → Videoconferencing's Zoom section (docs/conferencing.md rule 17, docs/settings.md):
// each Zoom account connected for meetings alone with its Disconnect, then Connect Zoom, and while
// a sign-in waits on the browser, a line saying so with its Cancel. What runs and what a sign-in or
// disconnect came to are the core's (ZoomSection).
package eu.allodia.mailcal

import android.content.Context
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import uniffi.mailcal_bindings.BrowserSignInStage
import uniffi.mailcal_bindings.MeetingServiceIntent
import uniffi.mailcal_bindings.ZoomFailure
import uniffi.mailcal_bindings.ZoomSection

/** What the last sign-in or disconnect came to when it did not work, or null. */
internal fun zoomFailureSaid(ctx: Context, failure: ZoomFailure?): String? = when (failure) {
    is ZoomFailure.SignIn -> refusalSaid(ctx, failure.refusal)
    is ZoomFailure.Disconnect -> L10n.settings_zoom_disconnect_failed(ctx, failure.address)
    null -> null
}

/**
 * The section, drawn only while the core gives one. [onIntent] hands the core a Disconnect or a
 * Cancel; [onConnect] starts Connect Zoom, which needs the loopback this host listens on.
 */
@Composable
internal fun ZoomCard(section: ZoomSection?, onIntent: (MeetingServiceIntent) -> Unit, onConnect: () -> Unit) {
    if (section == null) return
    val ctx = LocalContext.current
    SettingsGroupCard(L10n.settings_zoom_heading(ctx), L10n.settings_zoom_hint(ctx)) {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            section.accounts.forEachIndexed { index, account ->
                if (index > 0) HorizontalDivider()
                Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text(account.address, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f))
                    val label = L10n.settings_zoom_disconnect_label(ctx, account.address)
                    ControlTextButton(
                        L10n.settings_zoom_disconnect(ctx),
                        account.disconnect,
                        "zoom-disconnect-${account.account}",
                        modifier = Modifier.semantics { contentDescription = label },
                    ) { onIntent(MeetingServiceIntent.Disconnect(account.account)) }
                }
            }
            // Connect Zoom runs for the whole sign-in; beneath it, while the browser holds it, a
            // line says so with its Cancel.
            section.connect?.let {
                ControlButton(L10n.settings_zoom_connect(ctx), it, "zoom-connect", onClick = onConnect)
            }
            val browser = section.browser
            if (browser != null && browser.stage is BrowserSignInStage.InBrowser) {
                Text(
                    L10n.settings_zoom_waiting(ctx),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                ControlTextButton(L10n.action_cancel(ctx), browser.cancel, "zoom-sign-in-cancel") {
                    onIntent(MeetingServiceIntent.CancelSignIn(browser.attempt))
                }
            }
            zoomFailureSaid(ctx, section.failure)?.let {
                Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error)
            }
        }
    }
    Spacer(modifier = Modifier.height(8.dp))
}
