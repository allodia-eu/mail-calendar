package eu.allodia.mailcal

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import uniffi.mailcal_bindings.ControlState

// What the window shows while the core opens the mailbox at launch (docs/boot-sequence.md): a
// blank page, then, once the open has outlasted `afterMillis` (the core's
// `launchStatusAfterMs()`), a progress indicator and what it is waiting for. A normal open ends
// inside the threshold, so most launches never see it.
@Composable
internal fun LaunchStatus(afterMillis: Long) {
    var showsStatus by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        delay(afterMillis)
        showsStatus = true
    }
    if (showsStatus) {
        OpeningStatus()
    } else {
        Box(modifier = Modifier.fillMaxSize())
    }
}

@Composable
private fun OpeningStatus() {
    Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            CircularProgressIndicator()
            Spacer(modifier = Modifier.height(16.dp))
            Text(
                text = L10n.status_opening_mailbox(LocalContext.current),
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurface,
            )
        }
    }
}

// Why the launch ended without a mailbox, over Retry. It stays while another attempt runs, with
// the button running, and the mailbox or setup replaces it once one succeeds.
@Composable
internal fun LaunchFailureView(failure: LaunchFailure, retrying: Boolean, onRetry: () -> Unit) {
    val ctx = LocalContext.current
    Box(modifier = Modifier.fillMaxSize().padding(24.dp), contentAlignment = Alignment.Center) {
        Column(
            horizontalAlignment = Alignment.CenterHorizontally,
            modifier = Modifier.verticalScroll(rememberScrollState()),
        ) {
            Text(
                text = when (failure) {
                    LaunchFailure.AccountsUnreadable -> L10n.status_accounts_unreadable(ctx)
                    is LaunchFailure.CoreFailed ->
                        L10n.status_connect_failed(ctx, failure.reason ?: L10n.error_unknown(ctx))
                },
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.error,
                textAlign = TextAlign.Center,
            )
            Spacer(modifier = Modifier.height(16.dp))
            ControlButton(
                label = L10n.action_retry(ctx),
                control = ControlState(enabled = !retrying, running = retrying),
                tag = "launch-retry",
                onClick = onRetry,
            )
        }
    }
}
