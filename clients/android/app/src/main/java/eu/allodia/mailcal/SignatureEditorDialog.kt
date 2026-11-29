// The signature body editor (Settings → Signatures): the name above the shared editor, in the body
// editor's window (BodyEditorWindow.kt), which hosts the bundle with the composer's own gates.
//
// The one thing it does that the composer does not is insert an image as a self-contained `data:`
// URI. That is what a signature stores (one file, no side-car blobs to lose) and what the core
// rewrites to a `cid:` part on send, because Outlook's reader blocks `data:` images.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import uniffi.mailcal_bindings.ControlState
import uniffi.mailcal_bindings.SignatureIntent
import uniffi.mailcal_bindings.SignatureResult

internal const val SIGNATURE_SAVE_TAG = "signature-save"
internal const val SIGNATURE_IMAGE_TAG = "signature-image"
internal const val SIGNATURE_NAME_TAG = "signature-name"

// The editor for one signature: its name, the rich body, and an "add image" button. Save sends a
// `SignatureIntent.Save` under [id] (the entry's, or the page's `newId` for a new signature); the
// page's next outcome for [id] newer than [openedSerial] says what it came to, once: saved,
// deleted meanwhile or not written closes the editor, and refused keeps it open and says why.
@Composable
internal fun SignatureEditorDialog(
    id: String,
    title: String,
    initialName: String,
    // The stored HTML of an existing signature, or null for a new one.
    initialBodyHtml: String?,
    openedSerial: ULong,
    ui: SignaturesUi,
    onDismiss: () -> Unit,
) {
    val ctx = LocalContext.current
    val page = ui.page ?: return
    var name by remember { mutableStateOf(initialName) }
    var message by remember { mutableStateOf<String?>(null) }
    var seenSerial by remember { mutableStateOf(openedSerial) }
    val editor = remember { BodyEditorHandle() }
    val close by rememberUpdatedState(onDismiss)

    val outcome = page.outcome
    LaunchedEffect(outcome) {
        if (outcome == null || outcome.id != id || outcome.serial <= seenSerial) return@LaunchedEffect
        seenSerial = outcome.serial
        when (val result = outcome.result) {
            is SignatureResult.Refused -> message = signatureRefusalText(ctx, result.reason)
            SignatureResult.Saved, SignatureResult.Deleted, SignatureResult.NotWritten -> close()
        }
    }

    val pickImage = rememberBodyEditorPicturePicker(editor, ui.imageRefusal) { message = it }
    val seed = remember(initialBodyHtml) { BodyEditorSeed(initialBodyHtml.orEmpty()) }

    BodyEditorWindow(
        title = title,
        placeholder = L10n.settings_signatures_placeholder(ctx),
        seed = seed,
        seedKey = Unit,
        editor = editor,
        // A signature holds its logo inline (docs/signatures.md).
        picturesAllowed = true,
        closeIcon = R.drawable.ic_close,
        closeLabel = L10n.action_cancel(ctx),
        onClose = onDismiss,
        above = {
            HeldFields(page.save) { enabled ->
                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it },
                    enabled = enabled,
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp)
                        .testTag(SIGNATURE_NAME_TAG),
                    singleLine = true,
                    label = { Text(L10n.settings_signatures_name_label(ctx)) },
                    placeholder = { Text(L10n.settings_signatures_name_placeholder(ctx)) },
                )
            }
            message?.let { text ->
                Text(
                    text = text,
                    color = MaterialTheme.colorScheme.error,
                    style = MaterialTheme.typography.bodySmall,
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp),
                )
            }
        },
    ) {
        // Opens the picker and starts nothing, so it is held with the page and never runs.
        ControlIconButton(
            icon = R.drawable.ic_image,
            label = L10n.settings_signatures_insert_image(ctx),
            control = page.save.copy(running = false),
            tag = SIGNATURE_IMAGE_TAG,
        ) { pickImage.launch(SIGNATURE_IMAGE_TYPES) }
        ControlIconButton(
            icon = R.drawable.ic_check,
            label = L10n.settings_signatures_save(ctx),
            control = ControlState(
                enabled = page.save.enabled && ui.nameRefusal(name) == null,
                running = page.save.running,
            ),
            tag = SIGNATURE_SAVE_TAG,
        ) {
            editor.view?.readEditorBody { body, plain ->
                ui.onChange(SignatureIntent.Save(id, name, body, plain))
            }
        }
    }
}
