// The question a page asks before a change that cannot be taken back, worded by the page and
// answered once, however it goes away.
package eu.allodia.mailcal

import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag

/**
 * Asks before a change that deletes something: [action] does it, Cancel does not. [onAnswer] is
 * told which, however the question goes away.
 */
@Composable
internal fun ConfirmDialog(
    title: String,
    message: String,
    action: String,
    tag: String,
    // The action deletes mail for good: drawn in the error colour.
    destructive: Boolean = false,
    onAnswer: (Boolean) -> Unit,
) {
    val ctx = LocalContext.current
    AlertDialog(
        onDismissRequest = { onAnswer(false) },
        title = { Text(title) },
        text = { Text(message, modifier = Modifier.testTag("$tag-message")) },
        confirmButton = {
            TextButton(
                onClick = { onAnswer(true) },
                modifier = Modifier.testTag("$tag-confirm"),
                colors = if (destructive) {
                    ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.error)
                } else {
                    ButtonDefaults.textButtonColors()
                },
            ) { Text(action) }
        },
        dismissButton = {
            TextButton(onClick = { onAnswer(false) }) { Text(L10n.action_cancel(ctx)) }
        },
    )
}
