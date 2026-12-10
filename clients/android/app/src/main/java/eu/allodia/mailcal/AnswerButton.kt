// One of the three answer buttons, on the invitation card and in an event's detail.
//
// The core says which answer was already given (`chosenAnswer`, docs/invitations.md); that button
// is the filled one, carries a check mark and is exposed as selected. It stays enabled: answering
// again with the same answer is how a note reaches the organiser. The other two are outlined.
package eu.allodia.mailcal

import androidx.compose.material3.Button
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics

/** [label] is the verb, [spoken] what it acts on; [chosen] marks the answer already given. */
@Composable
internal fun AnswerButton(
    label: String,
    spoken: String,
    chosen: Boolean,
    enabled: Boolean,
    onClick: () -> Unit,
) {
    val described = Modifier.semantics {
        contentDescription = spoken
        selected = chosen
    }
    if (chosen) {
        Button(onClick = onClick, enabled = enabled, modifier = described) { Text("✓ $label") }
    } else {
        OutlinedButton(onClick = onClick, enabled = enabled, modifier = described) { Text(label) }
    }
}
