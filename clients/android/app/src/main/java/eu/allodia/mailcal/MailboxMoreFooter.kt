package eu.allodia.mailcal

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import uniffi.mailcal_bindings.MoreOnServer

/**
 * Whether the notice goes under the rows: only when they are all there is. A list that still has
 * local rows to page in is not at its end, and the notice would sit mid-folder
 * (`docs/folder-pane.md`, rule 36).
 */
internal fun moreFooterShown(rowCount: Int, total: ULong, more: MoreOnServer?): Boolean =
    more != null && rowCount > 0 && rowCount.toULong() >= total

/**
 * The end of a bounded folder's list: the server holds more of it, so say so, and offer the two
 * ways to get it. Fetch is this folder only and absent when the core says it cannot (Gmail's
 * archive); the depth route is the account's setting.
 */
@Composable
internal fun MailboxMoreFooter(
    more: MoreOnServer,
    onFetchOlder: (MoreOnServer) -> Unit,
    onChangeDepth: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val ctx = LocalContext.current
    Column(
        modifier = modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 16.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            text = L10n.mailbox_more_footer(ctx),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
        )
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            if (more.canFetchOlder) FetchOlderButton(more, onFetchOlder, filled = false)
            TextButton(onClick = onChangeDepth) { Text(L10n.mailbox_empty_change(ctx)) }
        }
    }
}

/** Marks the spinner of a running fetch, for the tests. */
internal const val FETCH_SPINNER_TAG = "fetch-older-spinner"

/** Holds this one folder further back. Disabled and spinning while the core says a fetch runs. */
@Composable
internal fun FetchOlderButton(
    more: MoreOnServer,
    onFetchOlder: (MoreOnServer) -> Unit,
    filled: Boolean,
    modifier: Modifier = Modifier,
) {
    val ctx = LocalContext.current
    val content: @Composable () -> Unit = {
        if (more.fetching) {
            CircularProgressIndicator(
                modifier = Modifier.size(16.dp).testTag(FETCH_SPINNER_TAG),
                strokeWidth = 2.dp,
            )
            Spacer(Modifier.size(8.dp))
        }
        Text(L10n.mailbox_more_fetch(ctx))
    }
    if (filled) {
        Button(onClick = { onFetchOlder(more) }, enabled = !more.fetching, modifier = modifier, content = { content() })
    } else {
        OutlinedButton(onClick = { onFetchOlder(more) }, enabled = !more.fetching, modifier = modifier, content = { content() })
    }
}
