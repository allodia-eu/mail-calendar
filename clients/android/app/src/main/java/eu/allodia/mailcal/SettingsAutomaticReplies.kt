// Settings → Automatic replies (docs/automatic-replies.md), drawn from the core's
// `AutomaticRepliesPage`: the account picker, the selected account's state or its reply's form
// (AutomaticRepliesForm.kt), Refresh, why a reply read before could not be read again, and what
// the last change came to. Every control is the record's, drawn through the control components
// (docs/waiting.md), and sends an `AutomaticRepliesIntent`; a control the record leaves out is not
// drawn.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import uniffi.mailcal_bindings.AutomaticRepliesIntent
import uniffi.mailcal_bindings.AutomaticRepliesPage
import uniffi.mailcal_bindings.AutomaticRepliesRemedy
import uniffi.mailcal_bindings.AutomaticRepliesState
import uniffi.mailcal_bindings.AutomaticReplyMessage

internal const val AUTOMATIC_REPLIES_TAG = "automatic-replies"

@Composable
internal fun AutomaticRepliesCategory(ui: AutomaticRepliesUi) {
    // Quick work draws nothing disabled on this page (docs/waiting.md rule 8).
    CompositionLocalProvider(LocalHeldLookAfterMs provides ui.heldLookAfterMs) { AutomaticRepliesPageContent(ui) }
}

@Composable
private fun AutomaticRepliesPageContent(ui: AutomaticRepliesUi) {
    val ctx = LocalContext.current
    val opened by rememberUpdatedState(ui.onOpened)
    LaunchedEffect(Unit) { opened() }
    val page = ui.page ?: return
    // The message's editor sits above the form, so a form absent for a moment (a read that failed,
    // then succeeded) does not take the editor and what is being written with it. It shows the
    // message as the form last held it, and closes when another account is chosen.
    var writing by remember { mutableStateOf(false) }
    val lastMessage = remember { LastMessage() }
    page.form?.let { lastMessage.value = it.message }
    LaunchedEffect(page.selected) { writing = false }
    if (writing) lastMessage.value?.let { AutomaticReplyMessageEditor(it, ui) { writing = false } }
    // A lasting outcome is a line, said by the announcer; a transient one a snackbar, which says
    // itself and takes no room on the page.
    val said = page.outcome?.let { AutomaticRepliesWords.said(ctx, it) }
    val lasting = said?.takeIf { !it.transient }
    OutcomeAnnouncer(lasting, "$AUTOMATIC_REPLIES_TAG-announcer")
    OutcomeSnackbar(said, "$AUTOMATIC_REPLIES_TAG-snackbar")
    if (page.state == AutomaticRepliesState.NoAccounts) {
        SettingsNote(L10n.automatic_replies_no_accounts(ctx), "$AUTOMATIC_REPLIES_TAG-no-accounts")
        return
    }
    ControlDropdown(
        title = L10n.automatic_replies_account(ctx),
        labels = page.accounts.map { AutomaticRepliesWords.account(ctx, it) },
        selected = page.accounts.indexOfFirst { it.accountId == page.selected },
        control = page.picker,
        tag = "$AUTOMATIC_REPLIES_TAG-account",
    ) { index ->
        page.accounts.getOrNull(index)?.let { ui.onIntent(AutomaticRepliesIntent.SelectAccount(it.accountId)) }
    }
    Spacer(modifier = Modifier.height(8.dp))
    lasting?.let { OutcomeText(it, "$AUTOMATIC_REPLIES_TAG-outcome") }
    when (val state = page.state) {
        AutomaticRepliesState.NoAccounts -> Unit
        AutomaticRepliesState.Loading -> Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier.padding(vertical = 8.dp).testTag("$AUTOMATIC_REPLIES_TAG-loading"),
        ) {
            CircularProgressIndicator(modifier = Modifier.size(18.dp))
            Spacer(modifier = Modifier.width(8.dp))
            Text(L10n.automatic_replies_loading(ctx), style = MaterialTheme.typography.bodyMedium)
        }
        AutomaticRepliesState.NotConnected ->
            SettingsNote(L10n.automatic_replies_not_connected(ctx), "$AUTOMATIC_REPLIES_TAG-not-connected")
        AutomaticRepliesState.NotOffered ->
            SettingsNote(L10n.automatic_replies_not_offered(ctx), "$AUTOMATIC_REPLIES_TAG-not-offered")
        is AutomaticRepliesState.Failed -> SettingsGroupCard(
            L10n.automatic_replies_read_failed(ctx),
            AutomaticRepliesWords.failure(ctx, state.failure),
        ) { AutomaticRepliesFailedControls(page, ui) }
        AutomaticRepliesState.Read -> {
            val readFailed = page.readFailed
            if (readFailed != null) {
                // The reply as last read stays on the page, with why it could not be read again.
                SettingsGroupCard(
                    L10n.automatic_replies_read_again_failed(ctx),
                    AutomaticRepliesWords.failure(ctx, readFailed),
                ) { AutomaticRepliesFailedControls(page, ui) }
                Spacer(modifier = Modifier.height(8.dp))
            } else {
                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                    ControlTextButton(
                        label = L10n.automatic_replies_refresh(ctx),
                        control = page.refresh,
                        tag = "$AUTOMATIC_REPLIES_TAG-refresh",
                    ) { ui.onIntent(AutomaticRepliesIntent.Refresh) }
                }
            }
            page.form?.let { AutomaticRepliesForm(it, ui) { writing = true } }
        }
    }
}

/** Try again, and the remedy the page offers beside it where Try again cannot help. */
@Composable
private fun AutomaticRepliesFailedControls(page: AutomaticRepliesPage, ui: AutomaticRepliesUi) {
    val ctx = LocalContext.current
    val account = page.selected
    if (page.remedy == AutomaticRepliesRemedy.SIGN_IN_AGAIN && account != null) {
        SettingsNote(L10n.automatic_replies_sign_in_again_hint(ctx), "$AUTOMATIC_REPLIES_TAG-sign-in-again-hint")
        // Opens the browser and starts nothing on this page: held with the page, never running.
        ControlButton(
            label = L10n.automatic_replies_sign_in_again(ctx),
            control = page.refresh.copy(running = false),
            tag = "$AUTOMATIC_REPLIES_TAG-sign-in-again",
        ) { ui.onSignInAgain(account) }
        Spacer(modifier = Modifier.height(8.dp))
    }
    ControlButton(
        label = L10n.automatic_replies_try_again(ctx),
        control = page.refresh,
        tag = "$AUTOMATIC_REPLIES_TAG-try-again",
        outlined = page.remedy != null,
    ) { ui.onIntent(AutomaticRepliesIntent.Refresh) }
}

/** The form's message as last drawn, kept while the form is absent. */
private class LastMessage {
    var value: AutomaticReplyMessage? = null
}
